use lofyrs::elaborator::context::Ctx;

fn setup_ctx() -> Ctx {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    ctx.load_file("lofy_lib/never.lofy").unwrap();
    ctx
}

// Note: Assertions currently check `.is_err()` until a dedicated
// non-strict-positivity variant is added to `TypeError`.

#[test]
fn rejects_negative_fun_domain() {
    let mut ctx = setup_ctx();
    // `Bad` appears on the left-hand side of `Fun`, allowing non-termination without `fun` recursion.
    let program = "
    data Bad {
        mk(f: Fun(Bad, Never))
    }
    ";
    assert!(ctx.load_str(program).is_err());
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
    assert!(ctx.load_str(program).is_err());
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
    assert!(ctx.load_str(program).is_err());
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
    assert!(ctx.load_str(program).is_err());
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
    assert!(ctx.load_str(program).is_err());
}
