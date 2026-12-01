use lofyrs::elaborator::context::Ctx;
use test_case::test_case;

fn eval_eq(prog: &str) -> String {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    ctx.load_file("lofy_lib/eq.lofy").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs.len(), 1);
    outputs.into_iter().next().unwrap()
}

fn eval_nat_proofs(prog: &str) -> String {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/nat_proofs.lofy").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs.len(), 1);
    outputs.into_iter().next().unwrap()
}

#[test_case(
    "symm(Nat, 2, 2, same(Nat, 2))",
    "same(Nat, 2): Eq(Nat, 2, 2)"
    ; "symm_nat"
)]
#[test_case(
    "cong(Nat, Nat, 2, 2, S, same(Nat, 2))",
    "same(Nat, 3): Eq(Nat, 3, 3)"
    ; "cong_succ"
)]
#[test_case(
    "trans(Nat, 1, 1, 1, same(Nat, 1), same(Nat, 1))",
    "same(Nat, 1): Eq(Nat, 1, 1)"
    ; "trans_nat"
)]
#[test_case(
    "replace(Nat, 2, 2, same(Nat, 2), |n: Nat| { Vec(Nat, n) }, vec![10, 20])",
    "vcons(Nat, 10, 1, vcons(Nat, 20, 0, vnil(Nat))): Vec(Nat, 2)"
    ; "replace_vec"
)]
fn test_eq_combinators(prog: &str, expected: &str) {
    assert_eq!(eval_eq(prog), expected);
}

#[test_case("nadd1_eq_sn(2)", "same(Nat, 3): Eq(Nat, 3, 3)" ; "nadd1_eq_sn")]
#[test_case("n_add_zero_eq_zero(3)", "same(Nat, 3): Eq(Nat, 3, 3)" ; "n_add_zero_eq_zero")]
#[test_case("n_add_sm(2, 1)", "same(Nat, 4): Eq(Nat, 4, 4)" ; "n_add_sm")]
#[test_case("add_comm(2, 3)", "same(Nat, 5): Eq(Nat, 5, 5)" ; "add_comm")]
#[test_case("add_comm_1(2, 3)", "same(Nat, 5): Eq(Nat, 5, 5)" ; "add_comm_1")]
fn test_nat_proofs(prog: &str, expected: &str) {
    assert_eq!(eval_nat_proofs(prog), expected);
}
