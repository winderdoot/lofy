mod common;

use common::{assert_error_variant, empty_span};
use test_case::test_case;
use lofyrs::{
    elaborator::context::{Ctx, LofyBuiltin},
    errors::{lofy::LofyError, parsing::ParsingError, r#type::TypeError},
};

#[test_case(
    "vec![0]",
    "vcons(Nat, 0, 0, vnil(Nat)): Vec(Nat, 1)"
    ; "vec_single_nat"
)]
#[test_case(
    "vec![4, 2, 3]",
    "vcons(Nat, 4, 2, vcons(Nat, 2, 1, vcons(Nat, 3, 0, vnil(Nat)))): Vec(Nat, 3)"
    ; "vec_len_3_nat"
)]
#[test_case(
    "vec![true, false]",
    "vcons(Bool, true, 1, vcons(Bool, false, 0, vnil(Bool))): Vec(Bool, 2)"
    ; "vec_bool"
)]
#[test_case(
    "vec![S(0), 2]",
    "vcons(Nat, 1, 1, vcons(Nat, 2, 0, vnil(Nat))): Vec(Nat, 2)"
    ; "vec_with_expr_items"
)]
#[test_case(
    "let v : Vec(Nat, 2) = vec![1, 2]; v",
    "vcons(Nat, 1, 1, vcons(Nat, 2, 0, vnil(Nat))): Vec(Nat, 2)"
    ; "let_vec_typechecks"
)]
#[test_case(
    "list![0]",
    "cons(Nat, 0, nil(Nat)): List(Nat)"
    ; "list_single_nat"
)]
#[test_case(
    "list![1, 2, 3]",
    "cons(Nat, 1, cons(Nat, 2, cons(Nat, 3, nil(Nat)))): List(Nat)"
    ; "list_len_3_nat"
)]
#[test_case(
    "list![true, false]",
    "cons(Bool, true, cons(Bool, false, nil(Bool))): List(Bool)"
    ; "list_bool"
)]
#[test_case(
    "let l : List(Nat) = list![1, 2]; l",
    "cons(Nat, 1, cons(Nat, 2, nil(Nat))): List(Nat)"
    ; "let_list_typechecks"
)]
#[test_case(
    "vec![list![1, 2], list![3]]",
    "vcons(List(Nat), cons(Nat, 1, cons(Nat, 2, nil(Nat))), 1, vcons(List(Nat), cons(Nat, 3, nil(Nat)), 0, vnil(List(Nat)))): Vec(List(Nat), 2)"
    ; "vec_of_lists"
)]
#[test_case(
    "list![vec![1], vec![2]]",
    "cons(Vec(Nat, 1), vcons(Nat, 1, 0, vnil(Nat)), cons(Vec(Nat, 1), vcons(Nat, 2, 0, vnil(Nat)), nil(Vec(Nat, 1)))): List(Vec(Nat, 1))"
    ; "list_of_vecs"
)]
pub fn program_output_matches(prog: &str, expected: &str) {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0], expected);
}

#[test_case(
    "vec![]",
    ParsingError::spanned(empty_span(), "")
    ; "empty_vec_fails"
)]
#[test_case(
    "list![]",
    ParsingError::spanned(empty_span(), "")
    ; "empty_list_fails"
)]
#[test_case(
    "vec![1, true]",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "vec_items_type_mismatch"
)]
#[test_case(
    "list![1, true]",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "list_items_type_mismatch"
)]
#[test_case(
    "let v : Vec(Nat, 2) = vec![1]; v",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "let_vec_length_mismatch"
)]
#[test_case(
    "let v : Vec(Bool, 2) = vec![1, 2]; v",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "let_vec_type_mismatch"
)]
#[test_case(
    "let l : List(Bool) = list![1, 2]; l",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "let_list_type_mismatch"
)]
#[test_case(
    "list![vec![1], vec![1, 2]]",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "list_of_vecs_length_mismatch"
)]
pub fn program_fails(prog: &str, expected: impl Into<LofyError>) {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    let err = ctx
        .eval_str(prog)
        .expect_err("Expected program to fail");
    assert_error_variant(err, expected);
}

#[test_case(
    "let p : Pair(Nat, |x: Nat| { Bool }) = (1, true); p",
    "pair(Nat, |@0| { Bool }, 1, true): Pair(Nat, |@0| { Bool })"
    ; "checked_non_dependent_pair"
)]
#[test_case(
    "let p : Pair(Nat, |n: Nat| { Vec(Nat, n) }) = (2, vec![1, 2]); p",
    "pair(Nat, |@0| { Vec(Nat, @0) }, 2, vcons(Nat, 1, 1, vcons(Nat, 2, 0, vnil(Nat)))): Pair(Nat, |@0| { Vec(Nat, @0) })"
    ; "checked_dependent_pair_vec"
)]
#[test_case(
    "let p : Pair(Nat, |n: Nat| { Vec(Nat, n) }) = (0, vnil(Nat)); p",
    "pair(Nat, |@0| { Vec(Nat, @0) }, 0, vnil(Nat)): Pair(Nat, |@0| { Vec(Nat, @0) })"
    ; "checked_dependent_pair_empty_vec"
)]
#[test_case(
    "let p : Pair(Nat, |n: Nat| { Pair(Vec(Nat, n), |v: Vec(Nat, n)| { Bool }) }) = (1, (vec![5], true)); p",
    "pair(Nat, |@0| { Pair(Vec(Nat, @0), |@1| { Bool }) }, 1, pair(Vec(Nat, 1), |@0| { Bool }, vcons(Nat, 5, 0, vnil(Nat)), true)): Pair(Nat, |@0| { Pair(Vec(Nat, @0), |@1| { Bool }) })"
    ; "checked_nested_dependent_pair"
)]
#[test_case(
    "fun mk(X: Type, f: Fun(X, Type), x: X, y: f(x)) -> Pair(X, f) { (x, y) } mk",
    "|@0, @1, @2, @3| { pair(@0, @1, @2, @3) }: Fun(@0: Type, @1: Fun(@1: @0, Type), @2: @0, @3: @1(@2), Pair(@0, @1))"
    ; "checked_pair_with_neutral_family_args"
)]
#[test_case(
    "fun mk_vec_pair(n: Nat, v: Vec(Nat, n)) -> Pair(Nat, |k: Nat| { Vec(Nat, k) }) { (n, v) } mk_vec_pair(2, vec![1, 2])",
    "pair(Nat, |@0| { Vec(Nat, @0) }, 2, vcons(Nat, 1, 1, vcons(Nat, 2, 0, vnil(Nat)))): Pair(Nat, |@0| { Vec(Nat, @0) })"
    ; "checked_pair_returned_from_fun"
)]
#[test_case(
    "(1, true)",
    "pair(Nat, |@0| { Bool }, 1, true): Pair(Nat, |@0| { Bool })"
    ; "synth_non_dependent_pair"
)]
#[test_case(
    "(true, vec![1, 2])",
    "pair(Bool, |@0| { Vec(Nat, 2) }, true, vcons(Nat, 1, 1, vcons(Nat, 2, 0, vnil(Nat)))): Pair(Bool, |@0| { Vec(Nat, 2) })"
    ; "synth_pair_with_vec"
)]
#[test_case(
    "(1, (true, 2))",
    "pair(Nat, |@0| { Pair(Bool, |@1| { Nat }) }, 1, pair(Bool, |@0| { Nat }, true, 2)): Pair(Nat, |@0| { Pair(Bool, |@1| { Nat }) })"
    ; "synth_nested_pair"
)]
pub fn pair_program_output_matches(prog: &str, expected: &str) {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0], expected);
}

#[test_case(
    "let p : Nat = (1, 2); p",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "pair_expected_nat"
)]
#[test_case(
    "let p : List(Nat) = (1, 2); p",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "pair_expected_list"
)]
#[test_case(
    "let p : Fun(Nat, Nat) = (1, 2); p",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "pair_expected_fun_type"
)]
#[test_case(
    "let p : Type = (1, 2); p",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "pair_expected_universe"
)]
#[test_case(
    "let p : Pair(Nat, |n: Nat| { Vec(Nat, n) }) = (true, vnil(Nat)); p",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "pair_fst_type_mismatch"
)]
#[test_case(
    "let p : Pair(Nat, |n: Nat| { Vec(Nat, n) }) = (2, vec![1]); p",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "pair_snd_dependent_length_mismatch"
)]
#[test_case(
    "let p : Pair(Nat, |n: Nat| { Vec(Nat, n) }) = (2, list![1, 2]); p",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "pair_snd_type_mismatch"
)]
#[test_case(
    "let p : Pair(Nat, |n: Nat| { Pair(Vec(Nat, n), |v: Vec(Nat, n)| { Bool }) }) = (2, (vec![1], true)); p",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "nested_pair_dependent_length_mismatch"
)]
pub fn pair_program_fails(prog: &str, expected: TypeError) {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    let err = ctx
        .eval_str(prog)
        .expect_err("Expected pair program to fail");
    assert_error_variant(err, expected);
}

#[test_case("1 + 2 * 3", "7: Nat" ; "mul_precedence_right")]
#[test_case("2 * 3 + 1", "7: Nat" ; "mul_precedence_left")]
#[test_case("(1 + 2) * 3", "9: Nat" ; "parens_override_precedence")]
#[test_case("1 + 2 + 3", "6: Nat" ; "chained_add")]
#[test_case("2 * 3 * 4", "24: Nat" ; "chained_mul")]
#[test_case(
    "let v: Vec(Nat, 1 + 2) = vec![10, 20, 30]; v",
    "vcons(Nat, 10, 2, vcons(Nat, 20, 1, vcons(Nat, 30, 0, vnil(Nat)))): Vec(Nat, 3)"
    ; "add_in_vec_length_type"
)]
#[test_case(
    "let v: Vec(Nat, 2 * 2) = vec![1, 2, 3, 4]; v",
    "vcons(Nat, 1, 3, vcons(Nat, 2, 2, vcons(Nat, 3, 1, vcons(Nat, 4, 0, vnil(Nat))))): Vec(Nat, 4)"
    ; "mul_in_vec_length_type"
)]
pub fn binop_sugar_output_matches(prog: &str, expected: &str) {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/peano.lofy").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs, vec![expected]);
}

#[test_case("vec![Type]", LofyBuiltin::Vnil ; "vec_without_stdlib")]
#[test_case("list![Type]", LofyBuiltin::Nil ; "list_without_stdlib")]
#[test_case("(Type, Type)", LofyBuiltin::PairFamily ; "synth_pair_without_stdlib")]
#[test_case("let p : Type = (Type, Type); p", LofyBuiltin::PairFamily ; "check_pair_without_stdlib")]
#[test_case("do {}", LofyBuiltin::UnitFamily ; "do_without_stdlib")]
pub fn builtin_syntax_without_stdlib_returns_builtin_err(prog: &str, expected_builtin: LofyBuiltin) {
    let mut ctx = Ctx::default();
    let err = ctx
        .eval_str(prog)
        .expect_err("Expected missing builtin error");
    assert_error_variant(err, LofyError::BuiltinErr { builtin: expected_builtin });
}