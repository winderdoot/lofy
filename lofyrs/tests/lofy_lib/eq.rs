use test_case::test_case;
use lofyrs::elaborator::context::Ctx;

fn eval_eq(prog: &str) -> String {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/std.lofy").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs.len(), 1);
    outputs.into_iter().next().unwrap()
}

#[test_case("symm(Nat, 2, 2, same(Nat, 2))", "same(Nat, 2): Eq(Nat, 2, 2)" ; "nat_refl")]
#[test_case("symm(Nat, add(1, 2), 3, same(Nat, 3))", "same(Nat, 3): Eq(Nat, 3, 3)" ; "computed_lhs")]
#[test_case("symm(Bool, true, true, same(Bool, true))", "same(Bool, true): Eq(Bool, true, true)" ; "bool_refl")]
fn test_symm(prog: &str, expected: &str) {
    assert_eq!(eval_eq(prog), expected);
}

#[test_case("cong(Nat, Nat, 2, 2, S, same(Nat, 2))", "same(Nat, 3): Eq(Nat, 3, 3)" ; "succ_cong")]
#[test_case(
    "cong(Nat, Bool, 0, 0, |n: Nat| -> Bool { eq_nat(n, 0) }, same(Nat, 0))",
    "same(Bool, true): Eq(Bool, true, true)"
    ; "nat_to_bool_cong"
)]
fn test_cong(prog: &str, expected: &str) {
    assert_eq!(eval_eq(prog), expected);
}

#[test_case(
    "eq_nat(replace(Nat, 2, 2, same(Nat, 2), |n: Nat| -> Type { Nat }, 42), 42)",
    "true: Bool"
    ; "const_motive"
)]
#[test_case(
    "eq_vec_nat(2, replace(Nat, 1 + 1, 2, same(Nat, 2), |n: Nat| -> Type { Vec(Nat, n) }, vec![10, 20]), vec![10, 20])",
    "true: Bool"
    ; "dependent_vec_motive"
)]
fn test_replace(prog: &str, expected: &str) {
    assert_eq!(eval_eq(prog), expected);
}

#[test_case(
    "trans(Nat, 1, 1, 1, same(Nat, 1), same(Nat, 1))",
    "same(Nat, 1): Eq(Nat, 1, 1)"
    ; "nat_refl"
)]
#[test_case(
    "trans(Nat, 1 + 1, 2, add(1, 1), same(Nat, 2), same(Nat, 2))",
    "same(Nat, 2): Eq(Nat, 2, 2)"
    ; "computed_endpoints"
)]
fn test_trans(prog: &str, expected: &str) {
    assert_eq!(eval_eq(prog), expected);
}
