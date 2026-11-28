use test_case::test_case;
use lofyrs::{
    elaborator::context::Ctx,
    errors::{lofy::LofyError, semantic::SemanticError},
};

#[test_case(
    "fun h(x: Nat) -> Nat { let y = x; x } 
    h",
    "|@0| { @0 }: Fun(@0: Nat, Nat)"
    ; "simple_fun_body_let"
)]
#[test_case(
    "fun f(E: Type, f: Fun(E, Type), e: E, a: f(e)) -> Type  { let g = |x: E, y: f(x)| { Nat }; g(e, a) }
    f",
    "|@0, @1, @2, @3| { Nat }: Fun(@0: Type, @1: Fun(@1: @0, Type), @2: @0, @3: @1(@2), Type)"
    ; "long_fun_with_let"
)]
#[test_case(
    "|x: Type| { let a = x; let b = a; let c = b; let d = c; d }",
    "|@0| { @0 }: Fun(@0: Type, Type)"
    ; "multiple_lets"
)]
#[test_case(
    "|x: Nat, g: Fun(Nat, Nat)| -> Nat { let a = g(x); let b = a; let c = |x: Nat| { let z = g(x); z }; c(x) }",
    "|@0, @1| { @1(@0) }: Fun(@0: Nat, @1: Fun(@1: Nat, Nat), Nat)"
    ; "nested_lets"
)]
pub fn program_output_matches(prog: &str, expected: &str) {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0], expected);
}

fn assert_global_shadowing(err: LofyError, expected_sym: &str) {
    match err {
        LofyError::Semantic(SemanticError::GlobalShadowing { symbol, .. }) => {
            assert_eq!(symbol, expected_sym);
        }
        LofyError::Many(errs) => {
            assert!(
                errs.iter().any(|e| matches!(
                    e,
                    LofyError::Semantic(SemanticError::GlobalShadowing { symbol, .. }) if symbol == expected_sym
                )),
                "Expected GlobalShadowing('{expected_sym}'), got: {errs:?}"
            );
        }
        other => panic!("Expected GlobalShadowing('{expected_sym}'), got: {other:?}"),
    }
}

#[test_case(
    "|x: Nat| { let Nat = Type; x }",
    "Nat"
    ; "local_let_shadows_family"
)]
#[test_case(
    "|x: Nat| { let Z = x; Z }",
    "Z"
    ; "local_let_shadows_constructor"
)]
#[test_case(
    "let Nat = Type;",
    "Nat"
    ; "global_let_shadows_loaded_family"
)]
#[test_case(
    "let S = Type;",
    "S"
    ; "global_let_shadows_loaded_constructor"
)]
#[test_case(
    "|Nat: Type| { Z }",
    "Nat"
    ; "lambda_param_shadows_family"
)]
#[test_case(
    "fun f(Z: Nat) -> Nat { Z }",
    "Z"
    ; "fun_param_shadows_constructor"
)]
#[test_case(
    "fun f(n: Nat) -> Nat { match n { Z => Z, S(Z) => Z } }",
    "Z"
    ; "match_field_shadows_constructor"
)]
#[test_case(
    "Fun(Nat: Type, Nat)",
    "Nat"
    ; "pi_param_shadows_family"
)]
pub fn shadowing_loaded_global_is_disallowed(prog: &str, expected_sym: &str) {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    let err = ctx
        .eval_str(prog)
        .expect_err("Expected GlobalShadowing error");
    assert_global_shadowing(err, expected_sym);
}

#[test_case(
    "data Foo { bar } let Foo = Type;",
    "Foo"
    ; "same_file_global_let_shadows_family"
)]
#[test_case(
    "data Foo { bar } let bar = Type;",
    "bar"
    ; "same_file_global_let_shadows_constructor"
)]
#[test_case(
    "data Foo { Foo }",
    "Foo"
    ; "data_constructor_same_name_as_family"
)]
#[test_case(
    "data Foo(Foo: Type) { bar(x: Foo) }",
    "Foo"
    ; "data_param_shadows_own_family"
)]
pub fn shadowing_same_file_global_is_disallowed(prog: &str, expected_sym: &str) {
    let mut ctx = Ctx::default();
    let err = ctx
        .eval_str(prog)
        .expect_err("Expected GlobalShadowing error");
    assert_global_shadowing(err, expected_sym);
}

#[test]
pub fn shadowing_let_alias_to_global_is_still_allowed() {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    let outputs = ctx
        .eval_str("let zero = Z; |x: Nat| { let zero = x; zero }")
        .unwrap();
    assert_eq!(outputs, vec!["|@0| { @0 }: Fun(@0: Nat, Nat)"]);
}