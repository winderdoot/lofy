use std::assert_matches;

use chumsky::span::Spanned;
use crate::elaborator::checker::TypeChecker;
use crate::elaborator::context::Ctx;
use crate::elaborator::evaluation::eval::Eval;
use crate::elaborator::evaluation::value::Val;
use crate::elaborator::matching::match_expr::{Occurrence, occurs_in};
use crate::errors::{lofy::LofyError, r#type::TypeError};
use crate::parsing::ast::{with_empty_span, RawAst, RawItem};

fn setup_ctx() -> Ctx {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    ctx
}

fn define_neut(ctx: &mut Ctx, name: &str, type_src: &str) -> usize {
    let typ_val = eval_expr(ctx, type_src);
    let level = ctx.current_level();
    let sym = ctx.interner.get_or_intern(name);
    let spanned = with_empty_span(sym);
    ctx.define_neut(&spanned, typ_val).unwrap();
    level
}

fn eval_expr(ctx: &mut Ctx, src: &str) -> Val {
    eval_typed(ctx, src).0
}

fn eval_typed(ctx: &mut Ctx, src: &str) -> (Val, Val) {
    let ast = RawAst::from_source(src, ctx).unwrap();
    let RawItem::Expr(expr) = &ast.items[0].inner else {
        panic!("Expected expression item in '{}'", src);
    };
    let spanned = Spanned {
        inner: expr.clone(),
        span: ast.items[0].span,
    };
    let typed = ctx.synth(&spanned).unwrap();
    (
        typed.inner.eval(ctx.as_env()),
        typed.typ.inner.eval(ctx.as_env()),
    )
}

fn eval_rec_fun_typed(ctx: &mut Ctx, src: &str) -> (Val, Val) {
    let ast = RawAst::from_source(src, ctx).unwrap();
    let RawItem::Fun(fun_decl) = &ast.items[0].inner else {
        panic!("Expected fun item in '{}'", src);
    };
    let typed = ctx
        .synth_rec_lam(
            &fun_decl.name,
            &fun_decl.args,
            &fun_decl.range,
            &fun_decl.body,
        )
        .unwrap();
    (
        typed.inner.eval(ctx.as_env()),
        typed.typ.inner.eval(ctx.as_env()),
    )
}

#[test]
fn test_occurs_in_direct_variable() {
    let mut ctx = setup_ctx();
    let x = define_neut(&mut ctx, "x", "Nat");
    let y = define_neut(&mut ctx, "y", "Nat");

    let (x_val, x_typ) = eval_typed(&mut ctx, "x");
    let (y_val, y_typ) = eval_typed(&mut ctx, "y");

    assert_eq!(occurs_in(&mut ctx, x, &x_val, &x_typ), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, x, &y_val, &y_typ), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, y, &y_val, &y_typ), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, y, &x_val, &x_typ), Occurrence::None);
}

#[test]
fn test_occurs_in_constructor_application() {
    let mut ctx = setup_ctx();
    let x = define_neut(&mut ctx, "x", "Nat");
    let y = define_neut(&mut ctx, "y", "Nat");
    let f = define_neut(&mut ctx, "f", "Fun(Nat, Nat)");

    let (sx, sx_typ) = eval_typed(&mut ctx, "S(x)");
    let (sssx, sssx_typ) = eval_typed(&mut ctx, "S(S(S(x)))");
    let (sfx, sfx_typ) = eval_typed(&mut ctx, "S(f(x))");
    let (ssz, ssz_typ) = eval_typed(&mut ctx, "S(S(Z))");

    assert_eq!(occurs_in(&mut ctx, x, &sx, &sx_typ), Occurrence::Constructor);
    assert_eq!(occurs_in(&mut ctx, x, &sssx, &sssx_typ), Occurrence::Constructor);
    assert_eq!(occurs_in(&mut ctx, x, &sfx, &sfx_typ), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, x, &ssz, &ssz_typ), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, y, &sx, &sx_typ), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, f, &sfx, &sfx_typ), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, f, &ssz, &ssz_typ), Occurrence::None);
}

#[test]
fn test_occurs_in_multi_arg_constructors() {
    let mut ctx = setup_ctx();
    let x = define_neut(&mut ctx, "x", "Nat");
    let k = define_neut(&mut ctx, "k", "Nat");
    let xs = define_neut(&mut ctx, "xs", "Vec(Nat, k)");

    let (vcons_with_x, vcons_with_x_typ) = eval_typed(&mut ctx, "vcons(Nat, x, Z, vnil(Nat))");
    let (vcons_with_k, vcons_with_k_typ) = eval_typed(&mut ctx, "vcons(Nat, Z, k, xs)");
    let (vcons_const, vcons_const_typ) = eval_typed(&mut ctx, "vcons(Nat, Z, Z, vnil(Nat))");

    assert_eq!(occurs_in(&mut ctx, x, &vcons_with_x, &vcons_with_x_typ), Occurrence::Constructor);
    assert_eq!(occurs_in(&mut ctx, k, &vcons_with_x, &vcons_with_x_typ), Occurrence::None);

    assert_eq!(occurs_in(&mut ctx, k, &vcons_with_k, &vcons_with_k_typ), Occurrence::Constructor);
    assert_eq!(occurs_in(&mut ctx, xs, &vcons_with_k, &vcons_with_k_typ), Occurrence::Constructor);
    assert_eq!(occurs_in(&mut ctx, x, &vcons_with_k, &vcons_with_k_typ), Occurrence::None);

    assert_eq!(occurs_in(&mut ctx, x, &vcons_const, &vcons_const_typ), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, k, &vcons_const, &vcons_const_typ), Occurrence::None);
}

#[test]
fn test_occurs_in_constants_and_universes() {
    let mut ctx = setup_ctx();
    let x = define_neut(&mut ctx, "x", "Nat");

    let (z, z_typ) = eval_typed(&mut ctx, "Z");
    let (nat_type, nat_type_typ) = eval_typed(&mut ctx, "Nat");
    let (type_0, type_0_typ) = eval_typed(&mut ctx, "Type");
    let (type_1, type_1_typ) = eval_typed(&mut ctx, "Type(1)");
    let (type_5, type_5_typ) = eval_typed(&mut ctx, "Type(5)");

    assert_eq!(occurs_in(&mut ctx, x, &z, &z_typ), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, x, &nat_type, &nat_type_typ), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, x, &type_0, &type_0_typ), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, x, &type_1, &type_1_typ), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, x, &type_5, &type_5_typ), Occurrence::None);
}

#[test]
fn test_occurs_in_transitive_solved_variables() {
    let mut ctx = setup_ctx();
    let x = define_neut(&mut ctx, "x", "Nat");
    let y = define_neut(&mut ctx, "y", "Nat");
    let z = define_neut(&mut ctx, "z", "Nat");
    let w = define_neut(&mut ctx, "w", "Nat");

    /* Capture neutral values while y and z are still unsolved */
    let (y_val, y_typ) = eval_typed(&mut ctx, "y");
    let (sy, sy_typ) = eval_typed(&mut ctx, "S(y)");
    let (sz, sz_typ) = eval_typed(&mut ctx, "S(z)");

    /* Initially x does not occur in y_val or sy or sz */
    assert_eq!(occurs_in(&mut ctx, x, &y_val, &y_typ), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, x, &sy, &sy_typ), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, x, &sz, &sz_typ), Occurrence::None);

    /* Solve z := S(y) while y is still unsolved */
    ctx.solve(z, sy.clone());

    /* y transitively occurs in sz through z */
    assert_eq!(occurs_in(&mut ctx, y, &sz, &sz_typ), Occurrence::Constructor);
    assert_eq!(occurs_in(&mut ctx, x, &sz, &sz_typ), Occurrence::None);

    /* Now solve y := S(x). Context normalization updates z's definition to S(S(x)) */
    let sx = eval_expr(&mut ctx, "S(x)");
    ctx.solve(y, sx);

    /* Now x transitively occurs in y_val, sy, and sz! */
    assert_eq!(occurs_in(&mut ctx, x, &y_val, &y_typ), Occurrence::Constructor);
    assert_eq!(occurs_in(&mut ctx, x, &sy, &sy_typ), Occurrence::Constructor);
    assert_eq!(occurs_in(&mut ctx, x, &sz, &sz_typ), Occurrence::Constructor);
    assert_eq!(occurs_in(&mut ctx, z, &sz, &sz_typ), Occurrence::Constructor);
    assert_eq!(occurs_in(&mut ctx, w, &sz, &sz_typ), Occurrence::None);
}

#[test]
fn test_occurs_in_pi_types() {
    let mut ctx = setup_ctx();
    let t = define_neut(&mut ctx, "T", "Type");
    let x = define_neut(&mut ctx, "x", "Nat");

    /* Occurs in domain */
    let (pi_domain, pi_domain_typ) = eval_typed(&mut ctx, "Fun(a: T, Nat)");
    assert_eq!(occurs_in(&mut ctx, t, &pi_domain, &pi_domain_typ), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, x, &pi_domain, &pi_domain_typ), Occurrence::None);

    /* Occurs in range */
    let (pi_range_type, pi_range_type_typ) = eval_typed(&mut ctx, "Fun(a: Nat, T)");
    assert_eq!(occurs_in(&mut ctx, t, &pi_range_type, &pi_range_type_typ), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, x, &pi_range_type, &pi_range_type_typ), Occurrence::None);

    let (pi_range_dep, pi_range_dep_typ) = eval_typed(&mut ctx, "Fun(a: Nat, Vec(Nat, x))");
    assert_eq!(occurs_in(&mut ctx, x, &pi_range_dep, &pi_range_dep_typ), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, t, &pi_range_dep, &pi_range_dep_typ), Occurrence::None);

    /* Does not occurs in pitype */
    let (pi_const, pi_const_typ) = eval_typed(&mut ctx, "Fun(a: Nat, Bool)");
    assert_eq!(occurs_in(&mut ctx, t, &pi_const, &pi_const_typ), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, x, &pi_const, &pi_const_typ), Occurrence::None);
}

#[test]
fn test_occurs_in_lambdas() {
    let mut ctx = setup_ctx();
    let x = define_neut(&mut ctx, "x", "Nat");
    let y = define_neut(&mut ctx, "y", "Nat");

    /* Occurs in single-arg lambda body */
    let (lam_single, lam_single_typ) = eval_typed(&mut ctx, "|n: Nat| { S(x) }");
    assert_eq!(occurs_in(&mut ctx, x, &lam_single, &lam_single_typ), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, y, &lam_single, &lam_single_typ), Occurrence::None);

    /* Occurs in multi-arg lambda body */
    let (lam_multi, lam_multi_typ) = eval_typed(&mut ctx, "|a: Nat, b: Nat| { S(x) }");
    assert_eq!(occurs_in(&mut ctx, x, &lam_multi, &lam_multi_typ), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, y, &lam_multi, &lam_multi_typ), Occurrence::None);

    /* Doesn't occur in lambda body */
    let (lam_closed, lam_closed_typ) = eval_typed(&mut ctx, "|n: Nat| { S(n) }");
    assert_eq!(occurs_in(&mut ctx, x, &lam_closed, &lam_closed_typ), Occurrence::None);

    /* Inner x shadows outer x */
    let (lam_shadow, lam_shadow_typ) = eval_typed(&mut ctx, "|x: Nat| { x }");
    assert_eq!(occurs_in(&mut ctx, x, &lam_shadow, &lam_shadow_typ), Occurrence::None);

    let (lam_shadow_succ, lam_shadow_succ_typ) = eval_typed(&mut ctx, "|x: Nat| { S(x) }");
    assert_eq!(occurs_in(&mut ctx, x, &lam_shadow_succ, &lam_shadow_succ_typ), Occurrence::None);
}

#[test]
fn test_occurs_in_recursive_lambdas() {
    let mut ctx = setup_ctx();
    let x = define_neut(&mut ctx, "x", "Nat");
    let y = define_neut(&mut ctx, "y", "Nat");

    /* Body uses neutral variable x */
    let (rec_uses_x, rec_uses_x_typ) = eval_rec_fun_typed(&mut ctx, "fun f(n: Nat) -> Nat { S(x) }");
    assert_eq!(occurs_in(&mut ctx, x, &rec_uses_x, &rec_uses_x_typ), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, y, &rec_uses_x, &rec_uses_x_typ), Occurrence::None);

    /* Body calls recursive function with x */
    let (rec_calls_with_x, rec_calls_with_x_typ) = eval_rec_fun_typed(
        &mut ctx,
        "fun f(n: Nat, m: Nat) -> Nat { match n { Z => Z, S(k) => f(k, x) } }",
    );
    assert_eq!(occurs_in(&mut ctx, x, &rec_calls_with_x, &rec_calls_with_x_typ), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, y, &rec_calls_with_x, &rec_calls_with_x_typ), Occurrence::None);

    /* Body calls itself with its argument, does not use x */
    let (rec_closed, rec_closed_typ) = eval_rec_fun_typed(&mut ctx, "fun f(n: Nat) -> Nat { match n { Z => Z, S(k) => f(k) } }");
    assert_eq!(occurs_in(&mut ctx, x, &rec_closed, &rec_closed_typ), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, y, &rec_closed, &rec_closed_typ), Occurrence::None);
}

#[test]
fn test_occurs_in_let_expressions() {
    let mut ctx = setup_ctx();
    let x = define_neut(&mut ctx, "x", "Nat");
    let y = define_neut(&mut ctx, "y", "Nat");

    let (let_with_x, let_with_x_typ) = eval_typed(&mut ctx, "|dummy: Nat| { let a = S(x); a }");
    assert_eq!(occurs_in(&mut ctx, x, &let_with_x, &let_with_x_typ), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, y, &let_with_x, &let_with_x_typ), Occurrence::None);

    let (let_nested, let_nested_typ) = eval_typed(&mut ctx, "|dummy: Nat| { let a = S(x); let b = S(a); b }");
    assert_eq!(occurs_in(&mut ctx, x, &let_nested, &let_nested_typ), Occurrence::Stuck);

    let (let_closed, let_closed_typ) = eval_typed(&mut ctx, "|dummy: Nat| { let a = S(Z); S(a) }");
    assert_eq!(occurs_in(&mut ctx, x, &let_closed, &let_closed_typ), Occurrence::None);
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

#[test]
fn test_occurs_in_lambda_function_param_applied() {
    let mut ctx = setup_ctx();
    let x = define_neut(&mut ctx, "x", "Nat");
    let y = define_neut(&mut ctx, "y", "Nat");

    let (lam_with_x, lam_with_x_typ) =
        eval_typed(&mut ctx, "|f: Fun(Nat, Nat)| -> Nat { f(x) }");
    assert_eq!(occurs_in(&mut ctx, x, &lam_with_x, &lam_with_x_typ), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, y, &lam_with_x, &lam_with_x_typ), Occurrence::None);

    let (lam_closed, lam_closed_typ) =
        eval_typed(&mut ctx, "|f: Fun(Nat, Nat)| -> Nat { f(Z) }");
    assert_eq!(occurs_in(&mut ctx, x, &lam_closed, &lam_closed_typ), Occurrence::None);
}

#[test]
fn test_occurs_in_match_function_field_applied() {
    let mut ctx = setup_ctx();
    ctx.load_str("
        data Wrap { wrap(f: Fun(Nat, Nat)) }
    ").unwrap();
    let w = define_neut(&mut ctx, "w", "Wrap");
    let x = define_neut(&mut ctx, "x", "Nat");
    let y = define_neut(&mut ctx, "y", "Nat");

    let (match_with_x, match_with_x_typ) = eval_typed(
        &mut ctx,
        "|dummy: Nat| -> Nat { match w { wrap(f) => f(x) } }",
    );
    assert_eq!(occurs_in(&mut ctx, w, &match_with_x, &match_with_x_typ), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, x, &match_with_x, &match_with_x_typ), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, y, &match_with_x, &match_with_x_typ), Occurrence::None);
}
