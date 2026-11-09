use test_case::test_case;
use lofyrs::elaborator::context::Ctx;

#[test_case(
    "Vec",
    "Vec: Fun(@0: Type, @1: Nat, Type)"
    ; "vec is fun"
)]
#[test_case(
    "vnil",
    "vnil: Fun(@0: Type, Vec(@0, Z))"
    ; "vnil is fun"
)]
#[test_case(
    "vcons",
    "vcons: Fun(@0: Type, @1: @0, @2: Nat, @3: Vec(@0, @2), Vec(@0, S(@2)))"
    ; "vcons is fun"
)]
#[test_case(
    "vnil(Nat)",
    "vnil(Nat): Vec(Nat, Z)"
    ; "empty_nat_vec"
)]
#[test_case(
    "vcons(Nat, 4, 2, vcons(Nat, 2, 1, vcons(Nat, 3, 0, (vnil(Nat)))))",
    "vcons(Nat, S(S(S(S(Z)))), S(S(Z)), vcons(Nat, S(S(Z)), S(Z), vcons(Nat, S(S(S(Z))), Z, vnil(Nat)))): Vec(Nat, S(S(S(Z))))"
    ; "vec_len_3"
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


#[test_case(
    "vcons(Nat, 2, 1, vnil(Nat))"
    ; "vec len in vcons too big"
)]
#[test_case(
    "vcons(Nat, 2, 1, vcons(Nat, 4, 2, vcons(Nat, 2, 1, vcons(Nat, 3, 0, (vnil(Nat))))))"
    ; "vec len in vcons too small"
)]
#[test_case(
    "vcons(Bool, true, 1, vcons(Nat, 2, 0, vnil(Nat)))"
    ; "vcons types missmatch"
)]
#[test_case(
    "vcons(Nat, true, 0, vnil(Nat))"
    ; "vec items type and added value type missmatch" 
)]
pub fn program_fails(prog: &str) {
    let mut ctx = Ctx::default();
    ctx.load_str("data Nat { Z, S(n : Nat) }
                data Vec(E: Type)[Nat] { vnil -> Vec(E, Z), vcons(E, n: Nat, Vec(E, n)) -> Vec(E, S(n)) }
                    data Bool { true, false }").unwrap();
    if let Ok(_) = ctx.eval_str(prog) {
        panic!()
    }
}
