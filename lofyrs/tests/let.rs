use test_case::test_case;
use lofyrs::elaborator::context::Ctx;

#[test_case(
    "fun h(x: Nat) -> Nat { let y = x; x } 
    h",
    "|@0| { @0 }: Fun(@0: Nat, Nat)"
    ; "simple_fun_body_let"
)]
#[test_case(
    "fun f(E: Type, f: Fun(E, Type), e: E, a: f(e)) -> Type  { let g = |x: E, y: f(x)| { Nat }; g(e, a) }
    f",
    "|@0, @1, @2, @3| { Nat }: Fun(@0: Type, @1: Fun(@1: @0, Type), @2: @0, @3: @1(@2), Type)"
    ; "long_fun_with_let"
)]
#[test_case(
    "|x: Type| { let a = x; let b = a; let c = b; let d = c; d }",
    "|@0| { @0 }: Fun(@0: Type, Type)"
    ; "multiple_lets"
)]
#[test_case(
    "|x: Nat, g: Fun(Nat, Nat)| -> Nat { let a = g(x); let b = a; let c = |x: Nat| { let z = g(x); z }; c(x) }",
    "|@0, @1| { @1(@0) }: Fun(@0: Nat, @1: Fun(@1: Nat, Nat), Nat)"
    ; "nested_lets"
)]
pub fn program_output_matches(prog: &str, expected: &str) {
    let mut ctx = Ctx::default();
    ctx.load_str("data Nat { Z, S(n : Nat) }
                  data Vec(E: Type)[Nat] { vnil -> Vec(E, Z), vcons(E, n: Nat, Vec(E, n)) -> Vec(E, S(n)) }
                  data Bool { true, false }").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0], expected);
}