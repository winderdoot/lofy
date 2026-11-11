use test_case::test_case;
use lofyrs::elaborator::context::Ctx;

/*
Nat
Z
S
0
1
10
let x : Nat = 2;
*/

#[test_case(
    "Nat",
    "Nat: Type"
    ; "nat_is_type"
)]
#[test_case(
    "Z",
    "0: Nat"
    ; "z_is_nat"
)]
#[test_case(
    "S",
    "S: Fun(@0: Nat, Nat)"
    ; "s_is_fun_nat"
)]
#[test_case(
    "0",
    "0: Nat"
    ; "0_is_nat"
)]
#[test_case(
    "1",
    "1: Nat"
    ; "1_is_nat"
)]
#[test_case(
    "10",
    "10: Nat"
    ; "10_is_nat"
)]
#[test_case(
    "let x : Nat = 2; x",
    "2: Nat"
    ; "let_nat_typechecks"
)]
pub fn program_output_matches(prog: &str, expected: &str) {
    let mut ctx = Ctx::default();
    ctx.load_str("data Nat { Z, S(n : Nat) }").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0], expected);
}