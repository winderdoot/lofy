use test_case::test_case;
use lofyrs::elaborator::context::Ctx;

fn eval_vec(prog: &str) -> String {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/vec.lofy").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs.len(), 1);
    outputs.into_iter().next().unwrap()
}

#[test_case("eq_vec_nat(0, vnil(Nat), vnil(Nat))", "true: Bool" ; "empty")]
#[test_case("eq_vec_nat(3, vec![1, 2, 3], vec![1, 2, 3])", "true: Bool" ; "equal_three")]
#[test_case("eq_vec_nat(3, vec![1, 2, 3], vec![1, 4, 3])", "false: Bool" ; "diff_middle")]
#[test_case("eq_vec_nat(2, vec![1, 2], vec![1, 3])", "false: Bool" ; "diff_last")]
fn test_eq_vec_nat(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case("vhead(Nat, 0, vec![7])", "7: Nat" ; "single_elem")]
#[test_case("vhead(Nat, 2, vec![4, 5, 6])", "4: Nat" ; "multi_elem")]
#[test_case("vhead(Bool, 1, vec![true, false])", "true: Bool" ; "bool_elem")]
fn test_vhead(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case("vtail(Nat, 0, vec![7])", "vnil(Nat): Vec(Nat, 0)" ; "single_elem")]
#[test_case("eq_vec_nat(2, vtail(Nat, 2, vec![4, 5, 6]), vec![5, 6])", "true: Bool" ; "multi_elem")]
#[test_case("vtail(Bool, 1, vec![true, false])", "vcons(Bool, false, 0, vnil(Bool)): Vec(Bool, 1)" ; "bool_elem")]
fn test_vtail(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case("vlast(Nat, 0, vec![9])", "9: Nat" ; "len_1")]
#[test_case("vlast(Nat, 2, vec![1, 2, 3])", "3: Nat" ; "len_3")]
#[test_case("vlast(Bool, 1, vec![true, false])", "false: Bool" ; "bool_len_2")]
fn test_vlast(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case("vinit(Nat, 0, vec![9])", "vnil(Nat): Vec(Nat, 0)" ; "len_1")]
#[test_case("eq_vec_nat(2, vinit(Nat, 2, vec![1, 2, 3]), vec![1, 2])", "true: Bool" ; "len_3")]
#[test_case("vinit(Bool, 1, vec![true, false])", "vcons(Bool, true, 0, vnil(Bool)): Vec(Bool, 1)" ; "bool_len_2")]
fn test_vinit(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case("eq_vec_nat(1, vsnoc(Nat, 0, vnil(Nat), 5), vec![5])", "true: Bool" ; "empty")]
#[test_case("eq_vec_nat(3, vsnoc(Nat, 2, vec![1, 2], 3), vec![1, 2, 3])", "true: Bool" ; "non_empty")]
fn test_vsnoc(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case("eq_vec_nat(0, vrev(Nat, 0, vnil(Nat)), vnil(Nat))", "true: Bool" ; "empty")]
#[test_case("eq_vec_nat(1, vrev(Nat, 1, vec![7]), vec![7])", "true: Bool" ; "single_elem")]
#[test_case("eq_vec_nat(4, vrev(Nat, 4, vec![1, 2, 3, 4]), vec![4, 3, 2, 1])", "true: Bool" ; "four_elems")]
fn test_vrev(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case("eq_vec_nat(0, vtake(Nat, 0, 3, vec![1, 2, 3]), vnil(Nat))", "true: Bool" ; "take_zero")]
#[test_case("eq_vec_nat(2, vtake(Nat, 2, 2, vec![1, 2, 3, 4]), vec![1, 2])", "true: Bool" ; "take_two")]
#[test_case("eq_vec_nat(3, vtake(Nat, 3, 0, vec![1, 2, 3]), vec![1, 2, 3])", "true: Bool" ; "take_all")]
fn test_vtake(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case("eq_vec_nat(3, vdrop(Nat, 0, 3, vec![1, 2, 3]), vec![1, 2, 3])", "true: Bool" ; "drop_zero")]
#[test_case("eq_vec_nat(2, vdrop(Nat, 2, 2, vec![1, 2, 3, 4]), vec![3, 4])", "true: Bool" ; "drop_two")]
#[test_case("eq_vec_nat(0, vdrop(Nat, 3, 0, vec![1, 2, 3]), vnil(Nat))", "true: Bool" ; "drop_all")]
fn test_vdrop(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case("vmap(Nat, Nat, S, 0, vnil(Nat))", "vnil(Nat): Vec(Nat, 0)" ; "empty")]
#[test_case("eq_vec_nat(3, vmap(Nat, Nat, S, 3, vec![0, 1, 2]), vec![1, 2, 3])", "true: Bool" ; "succ_nat")]
#[test_case("eq_vec_nat(2, vmap(Nat, Nat, |x: Nat| -> Nat { x + 2 }, 2, vec![1, 3]), vec![3, 5])", "true: Bool" ; "add_two")]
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
#[test_case("eq_vec_nat(2, vcat(Nat, 0, 2, vnil(Nat), vec![3, 4]), vec![3, 4])", "true: Bool" ; "left_empty")]
#[test_case("eq_vec_nat(3, vcat(Nat, 2, 1, vec![1, 2], vec![3]), vec![1, 2, 3])", "true: Bool" ; "non_empty")]
fn test_vcat(prog: &str, expected: &str) {
    assert_eq!(eval_vec(prog), expected);
}

#[test_case("vrepeat(Nat, 5, 0)", "vnil(Nat): Vec(Nat, 0)" ; "zero_times")]
#[test_case("eq_vec_nat(3, vrepeat(Nat, 5, 3), vec![5, 5, 5])", "true: Bool" ; "three_times")]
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
