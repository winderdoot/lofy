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
    "Z: Nat"
    ; "z_is_nat"
)]
#[test_case(
    "S",
    "S: Fun(@0: Nat, Nat)"
    ; "s_is_fun_nat"
)]
#[test_case(
    "0",
    "Z: Nat"
    ; "0_is_nat"
)]
#[test_case(
    "1",
    "S(Z): Nat"
    ; "1_is_nat"
)]
#[test_case(
    "10",
    "S(S(S(S(S(S(S(S(S(S(Z)))))))))): Nat"
    ; "10_is_nat"
)]
#[test_case(
    "let x : Nat = 2; x",
    "S(S(Z)): Nat"
    ; "let_nat_typechecks"
)]
pub fn program_output_matches(prog: &str, expected: &str) {
    let mut ctx = Ctx::default();
    ctx.load_str("data Nat { Z, S(n : Nat) }").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0], expected);
}