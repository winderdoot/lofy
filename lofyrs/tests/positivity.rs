use lofyrs::{
    common::universe_id::UniId,
    elaborator::context::Ctx,
    errors::{lofy::LofyError, r#type::TypeError},
};

fn setup_ctx() -> Ctx {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    ctx.load_file("lofy_lib/never.lofy").unwrap();
    ctx
}

fn flatten_errors<'a>(err: &'a LofyError, out: &mut Vec<&'a LofyError>) {
    match err {
        LofyError::Many(errs) => {
            for e in errs {
                flatten_errors(e, out);
            }
        }
        LofyError::InFile { err, .. } => flatten_errors(err, out),
        other => out.push(other),
    }
}

fn collect_errors(err: &LofyError) -> Vec<&LofyError> {
    let mut errs = Vec::new();
    flatten_errors(err, &mut errs);
    errs
}

fn assert_non_strictly_positive(res: Result<(), LofyError>) {
    let err = res.expect_err("expected NonStrictlyPositive error");
    let errs = collect_errors(&err);
    assert!(!errs.is_empty(), "expected at least one error, got {err}");
    assert!(
        errs.iter()
            .all(|e| matches!(e, LofyError::Type(TypeError::NonStrictlyPositive { .. }))),
        "expected only NonStrictlyPositive errors, got: {errs:?}"
    );
}

fn assert_contains_non_strictly_positive(res: Result<(), LofyError>) {
    let err = res.expect_err("expected NonStrictlyPositive error");
    let errs = collect_errors(&err);
    assert!(
        errs.iter()
            .any(|e| matches!(e, LofyError::Type(TypeError::NonStrictlyPositive { .. }))),
        "expected NonStrictlyPositive among errors, got: {errs:?}"
    );
}

fn assert_family_universe(ctx: &mut Ctx, name: &str, expected: UniId) {
    let sym = ctx.interner.get_or_intern(name);
    let global = ctx.globals.sym_to_global[&sym];
    assert_eq!(ctx.globals.families[&global].uni, expected);
}

#[test]
fn rejects_negative_fun_domain() {
    let mut ctx = setup_ctx();
    // `Bad` appears on the left-hand side of `Fun`, allowing non-termination without `fun` recursion.
    let program = "
    data Bad {
        mk(f: Fun(Bad, Never))
    }
    ";
    assert_non_strictly_positive(ctx.load_str(program));
}

#[test]
fn rejects_negative_via_type_function_parameter() {
    let mut ctx = setup_ctx();
    // Passing `Fix` as an argument to a type-level parameter `F` hides potential negativity (e.g. `Neg`).
    let program = "
    data Fix(F: Fun(Type, Type)) {
        in_fix(x: F(Fix(F)))
    }
    ";
    assert_non_strictly_positive(ctx.load_str(program));
}

#[test]
fn rejects_negative_nested_container() {
    let mut ctx = setup_ctx();
    // `Consumer` itself is valid and non-recursive, but uses `A` negatively.
    ctx.load_str("data Consumer(A: Type) { consume(f: Fun(A, Never)) }")
        .unwrap();

    // Nesting `BadNested` inside `Consumer` hides a negative occurrence of `BadNested`.
    let program = "
    data BadNested {
        wrap(c: Consumer(BadNested))
    }
    ";
    assert_non_strictly_positive(ctx.load_str(program));
}

#[test]
fn rejects_double_negation_non_strictly_positive() {
    let mut ctx = setup_ctx();
    // Double negation is covariant (even number of arrows), yet still not strictly positive.
    let program = "
    data Cantor {
        mk(h: Fun(Fun(Cantor, Bool), Bool))
    }
    ";
    assert_non_strictly_positive(ctx.load_str(program));
}

#[test]
fn rejects_recursive_occurrence_in_constructor_return_index() {
    let mut ctx = setup_ctx();
    // The defined family must not appear inside its own constructor return indices.
    let program = "
    data Loop[Type] {
        mk -> Loop(Fun(Loop(Never), Never))
    }
    ";
    assert_non_strictly_positive(ctx.load_str(program));
}

#[test]
fn accepts_higher_order_strictly_positive_and_infers_universe() {
    let mut ctx = setup_ctx();
    ctx.load_str(
        "
        data Ord {
            zero,
            succ(o: Ord),
            lim(f: Fun(Nat, Ord))
        }
        data BigOrd {
            bzero,
            blim(f: Fun(A: Type(2), BigOrd))
        }
        ",
    )
    .unwrap();
    assert_family_universe(&mut ctx, "Ord", UniId::ZERO);
    assert_family_universe(&mut ctx, "BigOrd", UniId::new(3));
}

#[test]
fn accepts_positive_type_alias() {
    let mut ctx = setup_ctx();
    ctx.load_str(
        "
        let Id = |A: Type| { A };
        data GoodAlias {
            mk_alias(x: Id(GoodAlias))
        }
        ",
    )
    .unwrap();
}

#[test]
fn accepts_non_uniform_self_recursion() {
    let mut ctx = setup_ctx();
    ctx.load_str(
        "
        data Square(A: Type) {
            sq_z(a: A),
            sq_s(rest: Square(NPair(A, A)))
        }
        ",
    )
    .unwrap();
}

#[test]
fn accepts_local_shadowing_of_family_name() {
    let mut ctx = setup_ctx();
    ctx.load_str(
        "
        data Shadow {
            mk_shadow(Shadow: Type, f: Fun(Shadow, Never))
        }
        ",
    )
    .unwrap();
    assert_family_universe(&mut ctx, "Shadow", UniId::ONE);
}

#[test]
fn rejects_negative_type_alias() {
    let mut ctx = setup_ctx();
    let program = "
    let Neg = |A: Type| { Fun(A, Never) };
    data BadAlias {
        mk(x: Neg(BadAlias))
    }
    ";
    assert_non_strictly_positive(ctx.load_str(program));
}

#[test]
fn rejects_nested_self_application() {
    let mut ctx = setup_ctx();
    let program = "
    data Bush(A: Type) {
        leaf,
        cons(a: A, rest: Bush(Bush(A)))
    }
    ";
    assert_non_strictly_positive(ctx.load_str(program));
}

#[test]
fn rejects_stuck_match_containing_family() {
    let mut ctx = setup_ctx();
    let program = "
    let Select = |A: Type, b: Bool| -> Type {
        match b { true => A, false => Nat }
    };
    data D {
        leaf,
        node(b: Bool, value: Select(D, b))
    }
    ";
    assert_non_strictly_positive(ctx.load_str(program));
}

#[test]
fn rejects_multiple_violations_in_single_family() {
    let mut ctx = setup_ctx();
    let program = "
    data MultiBad {
        c1(f: Fun(MultiBad, Never)),
        c2(g: Fun(MultiBad, Nat))
    }
    ";
    let err = ctx
        .load_str(program)
        .expect_err("expected multiple NonStrictlyPositive errors");
    let errs = collect_errors(&err);
    assert_eq!(errs.len(), 2, "expected 2 errors, got: {errs:?}");
    assert!(
        errs.iter()
            .all(|e| matches!(e, LofyError::Type(TypeError::NonStrictlyPositive { .. }))),
        "expected only NonStrictlyPositive errors, got: {errs:?}"
    );
}

#[test]
fn rejects_bad_lofy_example() {
    let mut ctx = Ctx::default();
    assert_contains_non_strictly_positive(ctx.load_file("lofy_lib/bad.lofy"));
}
