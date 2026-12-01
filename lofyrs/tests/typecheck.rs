mod common;

use common::{assert_error_variant, empty_span};
use lofyrs::{
    elaborator::context::Ctx,
    errors::{lofy::LofyError, r#type::TypeError, value::ValueError},
};
use test_case::test_case;

#[test_case(
    "let T: Type(1) = Type; T",
    "Type: Type(1)"
    ; "universe_cumulativity_0_to_1"
)]
#[test_case(
    "let T: Type(2) = Type; T",
    "Type: Type(2)"
    ; "universe_cumulativity_0_to_2"
)]
#[test_case(
    "let T: Type(2) = Nat; T",
    "Nat: Type(2)"
    ; "data_family_cumulativity_0_to_2"
)]
#[test_case(
    "let f: Fun(Nat, Type(1)) = |x: Nat| -> Type { Nat }; f",
    "|@0| { Nat }: Fun(@0: Nat, Type(1))"
    ; "covariant_pi_range_subtyping"
)]
#[test_case(
    "let f: Fun(Nat, Nat, Type(2)) = |x: Nat, y: Nat| -> Type { Nat }; f",
    "|@0, @1| { Nat }: Fun(@0: Nat, @1: Nat, Type(2))"
    ; "covariant_multi_arg_pi_range_subtyping"
)]
#[test_case(
    "Vec(Nat)(0)",
    "Vec(Nat, 0): Type"
    ; "curried_family_application"
)]
#[test_case(
    "vcons(Nat)(1)(0)(vnil(Nat))",
    "vcons(Nat, 1, 0, vnil(Nat)): Vec(Nat, 1)"
    ; "curried_constructor_application"
)]
#[test_case(
    "(|x: Nat, y: Nat| -> Nat { x })(1)(2)",
    "1: Nat"
    ; "curried_multi_arg_lambda_application"
)]
#[test_case(
    "(|x: Nat, y: Nat| -> Nat { x })(1, 2)",
    "1: Nat"
    ; "uncurried_multi_arg_lambda_application"
)]
#[test_case(
    "(|x: Nat| -> Fun(Nat, Nat) { |y: Nat| { x } })(1)(2)",
    "1: Nat"
    ; "nested_lambda_application"
)]
fn typecheck_accepts(prog: &str, expected: &str) {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs, vec![expected]);
}

#[test_case(
    "let T: Type = Type; T",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "rejects_type_in_type"
)]
#[test_case(
    "let T: Type = Type(1); T",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "rejects_type1_in_type0"
)]
#[test_case(
    "let T: Type(1) = Type(2); T",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "rejects_type2_in_type1"
)]
#[test_case(
    "let f: Fun(Type(1), Type) = |x: Type| -> Type { x }; f",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "rejects_pi_domain_mismatch_narrower"
)]
#[test_case(
    "let f: Fun(Type, Type) = |x: Type(1)| -> Type { Nat }; f",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "rejects_pi_domain_mismatch_wider"
)]
#[test_case(
    "let f: Fun(Nat, Type) = |x: Nat| -> Type(1) { Type }; f",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "rejects_pi_range_downcast"
)]
#[test_case(
    "0(1)",
    ValueError::ExpectedFun { span: empty_span(), found_typ: String::new() }
    ; "apply_nat_literal"
)]
#[test_case(
    "true(Z)",
    ValueError::ExpectedFun { span: empty_span(), found_typ: String::new() }
    ; "apply_bool_constructor"
)]
#[test_case(
    "Nat(0)",
    ValueError::ExpectedFun { span: empty_span(), found_typ: String::new() }
    ; "apply_non_function_family"
)]
#[test_case(
    "let x: 0 = 0; x",
    TypeError::expected_type(empty_span())
    ; "term_as_let_type_annotation"
)]
#[test_case(
    "Fun(0, Nat)",
    TypeError::expected_type(empty_span())
    ; "term_as_pi_domain"
)]
#[test_case(
    "|x: true| { x }",
    TypeError::expected_type(empty_span())
    ; "term_as_lambda_param_type"
)]
#[test_case(
    "fun f(x: Nat) -> 0 { x }",
    TypeError::expected_type(empty_span())
    ; "term_as_fun_return_type"
)]
#[test_case(
    "(|x: Nat| -> Fun(Nat, Nat) { |y: Nat| { x } })(0, 1)",
    TypeError::too_many_arguments(empty_span(), 0)
    ; "direct_lambda_too_many_args"
)]
#[test_case(
    "let f = |x: Nat| -> Fun(Nat, Nat) { |y: Nat| { x } }; f(0, 1)",
    TypeError::too_many_arguments(empty_span(), 0)
    ; "bound_lambda_too_many_args"
)]
fn typecheck_fails(prog: &str, expected: impl Into<LofyError>) {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    let err = ctx
        .eval_str(prog)
        .expect_err("Expected program to fail typechecking");
    assert_error_variant(err, expected);
}
