use std::assert_matches;

use lofyrs::elaborator::context::Ctx;
use lofyrs::errors::{lofy::LofyError, r#type::TypeError};

fn setup_ctx() -> Ctx {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    ctx
}

#[test]
fn test_match_branch_pitype_annotation() {
    let mut ctx = setup_ctx();
    let program = "
    data Wrap { wrap(f: Fun(Nat, Nat)) }
    fun apply_zero(w: Wrap) -> Nat {
        match w {
            wrap(f: Fun(Nat, Nat)) => f(Z)
        }
    }
    apply_zero(wrap(|n: Nat| { S(n) }))
    ";
    let out = ctx.eval_str(program).unwrap();
    assert_eq!(out, vec!["1: Nat"]);
}

#[test]
fn test_match_bare_constructor_with_indices() {
    let mut ctx = setup_ctx();
    let program = "
    data IsZero[Nat] {
        is_zero -> IsZero(Z)
    }
    fun absurd(p: IsZero(S(Z))) -> Bool {
        match p {
            is_zero => never!
        }
    }
    fun extract(n: Nat, p: IsZero(n)) -> Nat {
        match p {
            is_zero => n
        }
    }
    extract(Z, is_zero)
    ";
    let out = ctx.eval_str(program).unwrap();
    assert_eq!(out, vec!["0: Nat"]);
}

#[test]
fn test_match_stuck_occurs_under_constructor_errors() {
    let mut ctx = setup_ctx();
    let program = "
    data EqNat[Nat, Nat] {
        eq_nat(n: Nat) -> EqNat(n, n)
    }
    fun bad(f: Fun(Nat, Nat), n: Nat, p: EqNat(n, S(f(n)))) -> Bool {
        match p {
            eq_nat(k) => never!
        }
    }
    ";
    assert!(ctx.load_str(program).is_err());
}

#[test]
fn test_match_eq_nat_is_impossible() {
    let mut ctx = setup_ctx();
    let program = "
    data EqNat[Nat, Nat] {
        eq_nat(n: Nat) -> EqNat(n, n)
    }
    fun never(n: Nat, p: EqNat(n, S(n))) -> Bool {
        match p {
            eq_nat(k) => never!
        }
    }
    ";
    assert!(ctx.load_str(program).is_ok());
}

#[test]
fn test_match_stuck_rec_fun_cannot_unify() {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/peano.lofy").unwrap();
    let program = "
    data EqNat[Nat, Nat] {
        eq_nat_constr(n: Nat) -> EqNat(n, n)
    }
    fun bad(x: Nat, y: Nat, p: EqNat(Z, add(x, y))) -> Nat {
        match p {
            eq_nat_constr(k) => never!
        }
    }
    ";
    let res = ctx.load_str(program);
    let Err(LofyError::Many(errs)) = res else {
        panic!();
    };
    assert_eq!(errs.len(), 1);
    assert_matches!(&errs[0], LofyError::Type(TypeError::CannotUnify { .. }));
}

#[test]
fn test_rec_fun_too_many_args_error() {
    let mut ctx = setup_ctx();
    let program = "
    fun f(n: Nat) -> Fun(Nat, Nat) {
        |m: Nat| { n }
    }
    f(Z, Z)
    ";
    assert!(ctx.eval_str(program).is_err());
}

#[test]
fn test_match_target_bare_constructor() {
    let mut ctx = setup_ctx();
    let outputs = ctx.eval_str("
        let a: Nat = match Z { Z => 42, S(k) => never! };
        let b: Nat = match true { true => 1, false => never! };
        a
        b
    ").unwrap();
    assert_eq!(outputs, vec!["42: Nat", "1: Nat"]);
}

#[test]
fn test_match_target_constructor_app() {
    let mut ctx = setup_ctx();
    let outputs = ctx.eval_str("
        let a: Nat = match 1 { Z => never!, S(k) => 10 };
        let b: Nat = match S(S(Z)) { Z => never!, S(k) => k };
        a
        b
    ").unwrap();
    assert_eq!(outputs, vec!["10: Nat", "1: Nat"]);
}

#[test]
fn test_match_target_neutral_app() {
    let mut ctx = setup_ctx();
    ctx.load_file("lofy_lib/peano.lofy").unwrap();
    ctx.load_str("
        fun apply_match(f: Fun(Nat, Bool), x: Nat) -> Nat {
            let res: Nat = match f(x) {
                true => 1,
                false => 0
            };
            res
        }
        fun eq_to_nat(x: Nat, y: Nat) -> Nat {
            let eq = eq_nat(x, y);
            let res: Nat = match eq {
                true => 1,
                false => 0
            };
            res
        }
    ").unwrap();
    let outputs = ctx.eval_str("
        eq_to_nat(2, 2)
        eq_to_nat(2, 3)
        apply_match(|n: Nat| -> Bool { eq_nat(n, 0) }, 0)
    ").unwrap();
    assert_eq!(outputs, vec!["1: Nat", "0: Nat", "1: Nat"]);
}

#[test]
fn test_occurs_in_multi_arg_rec_fun_unify() {
    let mut ctx = setup_ctx();
    ctx.load_file("lofy_lib/peano.lofy").unwrap();
    ctx.load_str("
        fun vtake_like(E: Type, n: Nat, m: Nat, v: Vec(E, add(n, m))) -> Vec(E, n) {
            match n {
                Z => vnil(E),
                S(k) => match v {
                    vnil => never!,
                    vcons(x, l, xs) => vcons(E, x, k, vtake_like(E, k, m, xs))
                }
            }
        }
    ").unwrap();
    let outputs = ctx.eval_str("
        vtake_like(Nat, 2, 1, vcons(Nat, 10, 2, vcons(Nat, 20, 1, vcons(Nat, 30, 0, vnil(Nat)))))
    ").unwrap();
    assert_eq!(
        outputs,
        vec!["vcons(Nat, 10, 1, vcons(Nat, 20, 0, vnil(Nat))): Vec(Nat, 2)"]
    );
}
