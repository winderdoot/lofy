use test_case::test_case;
use lofyrs::elaborator::context::Ctx;

fn eval_pair(prog: &str) -> String {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/std.lofy").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs.len(), 1);
    outputs.into_iter().next().unwrap()
}

#[test_case(
    "eq_nat(fst(Nat, |n: Nat| -> Type { Bool }, pair(Nat, |n: Nat| -> Type { Bool }, 5, true)), 5)",
    "true: Bool"
    ; "non_dependent"
)]
#[test_case(
    "eq_nat(fst(Nat, |n: Nat| -> Type { Vec(Nat, n) }, pair(Nat, |n: Nat| -> Type { Vec(Nat, n) }, 2, vec![10, 20])), 2)",
    "true: Bool"
    ; "dependent"
)]
fn test_fst(prog: &str, expected: &str) {
    assert_eq!(eval_pair(prog), expected);
}

#[test_case(
    "snd(Nat, |n: Nat| -> Type { Bool }, pair(Nat, |n: Nat| -> Type { Bool }, 5, true))",
    "true: Bool"
    ; "non_dependent"
)]
#[test_case(
    "eq_vec_nat(2, snd(Nat, |n: Nat| -> Type { Vec(Nat, n) }, pair(Nat, |n: Nat| -> Type { Vec(Nat, n) }, 2, vec![10, 20])), vec![10, 20])",
    "true: Bool"
    ; "dependent"
)]
fn test_snd(prog: &str, expected: &str) {
    assert_eq!(eval_pair(prog), expected);
}
