use lofyrs::elaborator::context::Ctx;
use test_case::test_case;

fn eval_pair(prog: &str) -> String {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/pair.lofy").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs.len(), 1);
    outputs.into_iter().next().unwrap()
}

#[test_case(
    "let p: Pair(Nat, |x: Nat| { Bool }) = (4, true); fst(Nat, |x: Nat| { Bool }, p)",
    "4: Nat"
    ; "fst_non_dependent"
)]
#[test_case(
    "let p: Pair(Nat, |x: Nat| { Bool }) = (4, true); snd(Nat, |x: Nat| { Bool }, p)",
    "true: Bool"
    ; "snd_non_dependent"
)]
#[test_case(
    "let p: Pair(Nat, |n: Nat| { Vec(Nat, n) }) = (2, vec![1, 2]); fst(Nat, |n: Nat| { Vec(Nat, n) }, p)",
    "2: Nat"
    ; "fst_dependent"
)]
#[test_case(
    "let p: Pair(Nat, |n: Nat| { Vec(Nat, n) }) = (2, vec![1, 2]); snd(Nat, |n: Nat| { Vec(Nat, n) }, p)",
    "vcons(Nat, 1, 1, vcons(Nat, 2, 0, vnil(Nat))): Vec(Nat, 2)"
    ; "snd_dependent"
)]
fn test_pair_projections(prog: &str, expected: &str) {
    assert_eq!(eval_pair(prog), expected);
}
