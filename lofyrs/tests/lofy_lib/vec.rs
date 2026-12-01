use crate::common::{assert_error_variant, empty_span};
use lofyrs::{elaborator::context::Ctx, errors::r#type::TypeError};
use test_case::test_case;

fn eval_vec(prog: &str) -> String {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/vec.lofy").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs.len(), 1);
    outputs.into_iter().next().unwrap()
}

#[test_case("vhead(Nat, 0, vec![7])", "7: Nat" ; "single_elem")]
#[test_case("vhead(Nat, 2, vec![4, 5, 6])", "4: Nat" ; "multi_elem")]
#[test_case("vhead(Bool, 1, vec![true, false])", "true: Bool" ; "bool_elem")]
fn test_vhead(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case("vtail(Nat, 0, vec![7])", "vnil(Nat): Vec(Nat, 0)" ; "single_elem")]
#[test_case("vtail(Nat, 2, vec![4, 5, 6])", "vcons(Nat, 5, 1, vcons(Nat, 6, 0, vnil(Nat))): Vec(Nat, 2)" ; "multi_elem")]
#[test_case("vtail(Bool, 1, vec![true, false])", "vcons(Bool, false, 0, vnil(Bool)): Vec(Bool, 1)" ; "bool_elem")]
fn test_vtail(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case("vinit(Nat, 0, vec![9])", "vnil(Nat): Vec(Nat, 0)" ; "len_1")]
#[test_case("vinit(Nat, 2, vec![1, 2, 3])", "vcons(Nat, 1, 1, vcons(Nat, 2, 0, vnil(Nat))): Vec(Nat, 2)" ; "len_3")]
#[test_case("vinit(Bool, 1, vec![true, false])", "vcons(Bool, true, 0, vnil(Bool)): Vec(Bool, 1)" ; "bool_len_2")]
fn test_vinit(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case("vlast(Nat, 0, vec![9])", "9: Nat" ; "len_1")]
#[test_case("vlast(Nat, 2, vec![1, 2, 3])", "3: Nat" ; "len_3")]
#[test_case("vlast(Bool, 1, vec![true, false])", "false: Bool" ; "bool_len_2")]
fn test_vlast(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case("vmap(Nat, Nat, S, 0, vnil(Nat))", "vnil(Nat): Vec(Nat, 0)" ; "empty")]
#[test_case("vmap(Nat, Nat, S, 3, vec![0, 1, 2])", "vcons(Nat, 1, 2, vcons(Nat, 2, 1, vcons(Nat, 3, 0, vnil(Nat)))): Vec(Nat, 3)" ; "succ_nat")]
#[test_case("vmap(Nat, Nat, |x: Nat| -> Nat { x + 2 }, 2, vec![1, 3])", "vcons(Nat, 3, 1, vcons(Nat, 5, 0, vnil(Nat))): Vec(Nat, 2)" ; "add_two")]
fn test_vmap(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case(
    "vzip(Nat, Bool, 0, vnil(Nat), vnil(Bool))",
    "vnil(Pair(Nat, |@0| { Bool })): Vec(Pair(Nat, |@0| { Bool }), 0)"
    ; "empty"
)]
#[test_case(
    "vzip(Nat, Bool, 2, vec![1, 2], vec![true, false])",
    "vcons(Pair(Nat, |@0| { Bool }), pair(Nat, |@0| { Bool }, 1, true), 1, vcons(Pair(Nat, |@0| { Bool }), pair(Nat, |@0| { Bool }, 2, false), 0, vnil(Pair(Nat, |@0| { Bool })))): Vec(Pair(Nat, |@0| { Bool }), 2)"
    ; "two_elems"
)]
fn test_vzip(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case("vcat(Nat, 0, 0, vnil(Nat), vnil(Nat))", "vnil(Nat): Vec(Nat, 0)" ; "both_empty")]
#[test_case("vcat(Nat, 0, 2, vnil(Nat), vec![3, 4])", "vcons(Nat, 3, 1, vcons(Nat, 4, 0, vnil(Nat))): Vec(Nat, 2)" ; "left_empty")]
#[test_case("vcat(Nat, 2, 1, vec![1, 2], vec![3])", "vcons(Nat, 1, 2, vcons(Nat, 2, 1, vcons(Nat, 3, 0, vnil(Nat)))): Vec(Nat, 3)" ; "non_empty")]
fn test_vcat(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case("vrepeat(Nat, 5, 0)", "vnil(Nat): Vec(Nat, 0)" ; "zero_times")]
#[test_case("vrepeat(Nat, 5, 3)", "vcons(Nat, 5, 2, vcons(Nat, 5, 1, vcons(Nat, 5, 0, vnil(Nat)))): Vec(Nat, 3)" ; "three_times")]
#[test_case("vrepeat(Bool, true, 2)", "vcons(Bool, true, 1, vcons(Bool, true, 0, vnil(Bool))): Vec(Bool, 2)" ; "bool_two_times")]
fn test_vrepeat(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case("vfold(Nat, 0, vnil(Nat), add, 10)", "10: Nat" ; "empty_sum")]
#[test_case("vfold(Nat, 3, vec![1, 2, 3], add, 0)", "6: Nat" ; "sum_1_2_3")]
#[test_case("vfold(Nat, 3, vec![2, 3, 4], mul, 1)", "24: Nat" ; "prod_2_3_4")]
fn test_vfold(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case("eq_vec_nat(0, vnil(Nat), vnil(Nat))", "true: Bool" ; "both_empty")]
#[test_case("eq_vec_nat(3, vec![1, 2, 3], vec![1, 2, 3])", "true: Bool" ; "equal_non_empty")]
#[test_case("eq_vec_nat(3, vec![1, 2, 3], vec![1, 4, 3])", "false: Bool" ; "different_middle")]
#[test_case("eq_vec_nat(2, vec![1, 2], vec![2, 2])", "false: Bool" ; "different_head")]
fn test_eq_vec_nat(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case("vsnoc(Nat, 0, vnil(Nat), 5)", "vcons(Nat, 5, 0, vnil(Nat)): Vec(Nat, 1)" ; "into_empty")]
#[test_case("vsnoc(Nat, 2, vec![1, 2], 3)", "vcons(Nat, 1, 2, vcons(Nat, 2, 1, vcons(Nat, 3, 0, vnil(Nat)))): Vec(Nat, 3)" ; "into_len_2")]
fn test_vsnoc(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case("vrev(Nat, 0, vnil(Nat))", "vnil(Nat): Vec(Nat, 0)" ; "empty")]
#[test_case("vrev(Nat, 1, vec![7])", "vcons(Nat, 7, 0, vnil(Nat)): Vec(Nat, 1)" ; "single")]
#[test_case("vrev(Nat, 3, vec![1, 2, 3])", "vcons(Nat, 3, 2, vcons(Nat, 2, 1, vcons(Nat, 1, 0, vnil(Nat)))): Vec(Nat, 3)" ; "three_elems")]
fn test_vrev(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case("vtake(Nat, 0, 2, vec![10, 20])", "vnil(Nat): Vec(Nat, 0)" ; "take_zero")]
#[test_case("vtake(Nat, 2, 1, vec![10, 20, 30])", "vcons(Nat, 10, 1, vcons(Nat, 20, 0, vnil(Nat))): Vec(Nat, 2)" ; "take_prefix")]
#[test_case("vtake(Nat, 2, 0, vec![10, 20])", "vcons(Nat, 10, 1, vcons(Nat, 20, 0, vnil(Nat))): Vec(Nat, 2)" ; "take_all")]
fn test_vtake(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case(
    "vhead(Nat, 0, vnil(Nat))",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "vhead_empty_rejected"
)]
#[test_case(
    "vtail(Nat, 0, vnil(Nat))",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "vtail_empty_rejected"
)]
#[test_case(
    "vlast(Nat, 0, vnil(Nat))",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "vlast_empty_rejected"
)]
#[test_case(
    "vinit(Nat, 0, vnil(Nat))",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "vinit_empty_rejected"
)]
#[test_case(
    "vzip(Nat, Bool, 2, vec![1, 2], vec![true])",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "vzip_length_mismatch_rejected"
)]
fn vec_lib_fails(prog: &str, expected: TypeError) {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/vec.lofy").unwrap();
    let err = ctx
        .eval_str(prog)
        .expect_err("Expected vec library call to fail");
    assert_error_variant(err, expected);
}
