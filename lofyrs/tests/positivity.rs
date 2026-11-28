use lofyrs::{
    common::universe_id::UniId,
    elaborator::context::Ctx,
    errors::{lofy::LofyError, semantic::SemanticError, r#type::TypeError},
};

fn setup_ctx() -> Ctx {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    ctx.load_file("lofy_lib/never.lofy").unwrap();
    ctx.load_file("lofy_lib/eq.lofy").unwrap();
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
fn rejects_local_shadowing_of_family_name() {
    let mut ctx = setup_ctx();
    let err = ctx
        .load_str(
            "
            data Shadow {
                mk_shadow(Shadow: Type, f: Fun(Shadow, Never))
            }
            ",
        )
        .expect_err("shadowing family name in constructor field should be rejected");
    let errs = collect_errors(&err);
    assert!(matches!(
        errs.as_slice(),
        [LofyError::Semantic(SemanticError::GlobalShadowing { symbol, .. })] if symbol == "Shadow"
    ));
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

#[test]
fn accepts_nested_list_and_matrix() {
    let mut ctx = setup_ctx();
    ctx.load_str(
        "
        data Tree {
            leaf(n: Nat),
            node(children: List(Tree))
        }
        data Matrix {
            cell(n: Nat),
            grid(rows: List(List(Matrix)))
        }
        ",
    )
    .unwrap();
}

#[test]
fn accepts_nested_indexed_vec() {
    let mut ctx = setup_ctx();
    ctx.load_str(
        "
        data VTree[Nat] {
            vleaf -> VTree(Z),
            vnode(n: Nat, children: Vec(VTree(Z), n)) -> VTree(S(n))
        }
        ",
    )
    .unwrap();
}

#[test]
fn accepts_nested_pair_and_equality() {
    let mut ctx = setup_ctx();
    ctx.load_str(
        "
        data BinTree {
            bleaf(n: Nat),
            bnode(p: NPair(BinTree, BinTree))
        }
        data Weird {
            wbase,
            wstep(x: Weird, y: Weird, eq: Eq(Weird, x, y))
        }
        ",
    )
    .unwrap();
}

#[test]
fn accepts_transitively_nested_uniform_container() {
    let mut ctx = setup_ctx();
    ctx.load_str(
        "
        data Wrap(A: Type) {
            nil_w,
            cons_w(a: A, rest: List(Wrap(A)))
        }
        data WTree {
            wnode(w: Wrap(WTree))
        }
        ",
    )
    .unwrap();
}

#[test]
fn accepts_phantom_container_with_negative_argument() {
    let mut ctx = setup_ctx();
    ctx.load_str(
        "
        data Phantom(A: Type) { phantom }
        data GoodPhantom {
            mk_phantom(p: Phantom(Fun(GoodPhantom, Never)))
        }
        ",
    )
    .unwrap();
}

#[test]
fn rejects_negative_pair() {
    let mut ctx = setup_ctx();
    assert_non_strictly_positive(ctx.load_str(
        "
        data BadPair {
            mk(p: NPair(Nat, Fun(BadPair, Never)))
        }
        ",
    ));
}

#[test]
fn rejects_deeply_nested_negative_container() {
    let mut ctx = setup_ctx();
    assert_non_strictly_positive(ctx.load_str(
        "
        data BadMatrix {
            mk(x: List(List(Fun(BadMatrix, Never))))
        }
        ",
    ));
}

#[test]
fn rejects_recursive_occurrence_in_nested_index() {
    let mut ctx = setup_ctx();
    assert_non_strictly_positive(ctx.load_str(
        "
        data EqType[Type(1), Type(1)] {
            eq_nat -> EqType(Nat, Nat)
        }
        data BadEq {
            mk(eq: EqType(Nat, Fun(BadEq, Never)))
        }
        ",
    ));
}

#[test]
fn rejects_container_smuggling_parameter_into_index() {
    let mut ctx = setup_ctx();
    ctx.load_str(
        "
        data IdxHolder(A: Type)[Type] {
            hold -> IdxHolder(A, A)
        }
        ",
    )
    .unwrap();

    let program = "
    data Sneaky {
        mk(h: IdxHolder(Fun(Sneaky, Never), Nat))
    }
    ";
    assert_non_strictly_positive(ctx.load_str(program));
}

#[test]
fn rejects_non_uniform_container() {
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

    assert_non_strictly_positive(ctx.load_str(
        "
        data Boom {
            boom(s: Square(Boom))
        }
        ",
    ));
}

#[test]
fn rejects_indirectly_non_uniform_container() {
    let mut ctx = setup_ctx();
    ctx.load_str(
        "
        data NonUnif(A: Type) {
            nu_mk(xs: List(NonUnif(Nat)))
        }
        ",
    )
    .unwrap();

    assert_non_strictly_positive(ctx.load_str(
        "
        data Boom {
            boom(x: NonUnif(Boom))
        }
        ",
    ));
}

#[test]
fn infers_universe_for_nested_containers() {
    let mut ctx = setup_ctx();
    ctx.load_str(
        "
        data BigList(E: Type(1)) {
            bnil,
            bcons(e: E, es: BigList(E))
        }
        data Tree {
            leaf,
            node(xs: BigList(Tree))
        }
        ",
    )
    .unwrap();
    assert_family_universe(&mut ctx, "Tree", UniId::ONE);

    let err = ctx
        .load_str(
            "
            data Big {
                big(A: Type(2)),
                bad(xs: List(Big))
            }
            ",
        )
        .expect_err("expected universe mismatch when passing Type(3) family to List");
    let errs = collect_errors(&err);
    assert!(
        errs.iter()
            .all(|e| matches!(e, LofyError::Type(TypeError::ExpectedExpr { .. }))),
        "expected ExpectedExpr universe mismatch, got: {errs:?}"
    );
}
