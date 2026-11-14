use std::assert_matches;

use chumsky::span::Spanned;
use lofyrs::elaborator::checker::TypeChecker;
use lofyrs::elaborator::context::Ctx;
use lofyrs::elaborator::evaluation::eval::Eval;
use lofyrs::elaborator::evaluation::value::Val;
use lofyrs::elaborator::matching::{occurs_in, Occurrence};
use lofyrs::errors::{lofy::LofyError, r#type::TypeError};
use lofyrs::parsing::ast::{with_empty_span, RawAst, RawItem};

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
    let ast = RawAst::from_source(src, ctx).unwrap();
    let RawItem::Expr(expr) = &ast.items[0].inner else {
        panic!("Expected expression item in '{}'", src);
    };
    let spanned = Spanned {
        inner: expr.clone(),
        span: ast.items[0].span,
    };
    let typed = ctx.synth(&spanned).unwrap();
    typed.inner.eval(ctx.as_env())
}

fn eval_rec_fun(ctx: &mut Ctx, src: &str) -> Val {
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
    typed.inner.eval(ctx.as_env())
}

#[test]
fn test_occurs_in_direct_variable() {
    let mut ctx = setup_ctx();
    let x = define_neut(&mut ctx, "x", "Nat");
    let y = define_neut(&mut ctx, "y", "Nat");

    let x_val = eval_expr(&mut ctx, "x");
    let y_val = eval_expr(&mut ctx, "y");

    assert_eq!(occurs_in(&mut ctx, x, &x_val), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, x, &y_val), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, y, &y_val), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, y, &x_val), Occurrence::None);
}

#[test]
fn test_occurs_in_constructor_application() {
    let mut ctx = setup_ctx();
    let x = define_neut(&mut ctx, "x", "Nat");
    let y = define_neut(&mut ctx, "y", "Nat");
    let f = define_neut(&mut ctx, "f", "Fun(Nat, Nat)");

    let sx = eval_expr(&mut ctx, "S(x)");
    let sssx = eval_expr(&mut ctx, "S(S(S(x)))");
    let sfx = eval_expr(&mut ctx, "S(f(x))");
    let ssz = eval_expr(&mut ctx, "S(S(Z))");

    assert_eq!(occurs_in(&mut ctx, x, &sx), Occurrence::Constructor);
    assert_eq!(occurs_in(&mut ctx, x, &sssx), Occurrence::Constructor);
    assert_eq!(occurs_in(&mut ctx, x, &sfx), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, x, &ssz), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, y, &sx), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, f, &sfx), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, f, &ssz), Occurrence::None);
}

#[test]
fn test_occurs_in_multi_arg_constructors() {
    let mut ctx = setup_ctx();
    let x = define_neut(&mut ctx, "x", "Nat");
    let k = define_neut(&mut ctx, "k", "Nat");
    let xs = define_neut(&mut ctx, "xs", "Vec(Nat, k)");

    let vcons_with_x = eval_expr(&mut ctx, "vcons(Nat, x, Z, vnil(Nat))");
    let vcons_with_k = eval_expr(&mut ctx, "vcons(Nat, Z, k, xs)");
    let vcons_const = eval_expr(&mut ctx, "vcons(Nat, Z, Z, vnil(Nat))");

    assert_eq!(occurs_in(&mut ctx, x, &vcons_with_x), Occurrence::Constructor);
    assert_eq!(occurs_in(&mut ctx, k, &vcons_with_x), Occurrence::None);

    assert_eq!(occurs_in(&mut ctx, k, &vcons_with_k), Occurrence::Constructor);
    assert_eq!(occurs_in(&mut ctx, xs, &vcons_with_k), Occurrence::Constructor);
    assert_eq!(occurs_in(&mut ctx, x, &vcons_with_k), Occurrence::None);

    assert_eq!(occurs_in(&mut ctx, x, &vcons_const), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, k, &vcons_const), Occurrence::None);
}

#[test]
fn test_occurs_in_constants_and_universes() {
    let mut ctx = setup_ctx();
    let x = define_neut(&mut ctx, "x", "Nat");

    let z = eval_expr(&mut ctx, "Z");
    let nat_type = eval_expr(&mut ctx, "Nat");
    let type_0 = eval_expr(&mut ctx, "Type");
    let type_1 = eval_expr(&mut ctx, "Type(1)");
    let type_5 = eval_expr(&mut ctx, "Type(5)");

    assert_eq!(occurs_in(&mut ctx, x, &z), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, x, &nat_type), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, x, &type_0), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, x, &type_1), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, x, &type_5), Occurrence::None);
}

#[test]
fn test_occurs_in_transitive_solved_variables() {
    let mut ctx = setup_ctx();
    let x = define_neut(&mut ctx, "x", "Nat");
    let y = define_neut(&mut ctx, "y", "Nat");
    let z = define_neut(&mut ctx, "z", "Nat");
    let w = define_neut(&mut ctx, "w", "Nat");

    /* Capture neutral values while y and z are still unsolved */
    let y_val = eval_expr(&mut ctx, "y");
    let sy = eval_expr(&mut ctx, "S(y)");
    let sz = eval_expr(&mut ctx, "S(z)");

    /* Initially x does not occur in y_val or sy or sz */
    assert_eq!(occurs_in(&mut ctx, x, &y_val), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, x, &sy), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, x, &sz), Occurrence::None);

    /* Solve z := S(y) while y is still unsolved */
    ctx.solve(z, sy.clone());

    /* y transitively occurs in sz through z */
    assert_eq!(occurs_in(&mut ctx, y, &sz), Occurrence::Constructor);
    assert_eq!(occurs_in(&mut ctx, x, &sz), Occurrence::None);

    /* Now solve y := S(x). Context normalization updates z's definition to S(S(x)) */
    let sx = eval_expr(&mut ctx, "S(x)");
    ctx.solve(y, sx);

    /* Now x transitively occurs in y_val, sy, and sz! */
    assert_eq!(occurs_in(&mut ctx, x, &y_val), Occurrence::Constructor);
    assert_eq!(occurs_in(&mut ctx, x, &sy), Occurrence::Constructor);
    assert_eq!(occurs_in(&mut ctx, x, &sz), Occurrence::Constructor);
    assert_eq!(occurs_in(&mut ctx, z, &sz), Occurrence::Constructor);
    assert_eq!(occurs_in(&mut ctx, w, &sz), Occurrence::None);
}

#[test]
fn test_occurs_in_pi_types() {
    let mut ctx = setup_ctx();
    let t = define_neut(&mut ctx, "T", "Type");
    let x = define_neut(&mut ctx, "x", "Nat");

    /* Occurs in domain */
    let pi_domain = eval_expr(&mut ctx, "Fun(a: T, Nat)");
    assert_eq!(occurs_in(&mut ctx, t, &pi_domain), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, x, &pi_domain), Occurrence::None);

    /* Occurs in range */
    let pi_range_type = eval_expr(&mut ctx, "Fun(a: Nat, T)");
    assert_eq!(occurs_in(&mut ctx, t, &pi_range_type), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, x, &pi_range_type), Occurrence::None);

    let pi_range_dep = eval_expr(&mut ctx, "Fun(a: Nat, Vec(Nat, x))");
    assert_eq!(occurs_in(&mut ctx, x, &pi_range_dep), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, t, &pi_range_dep), Occurrence::None);

    /* Does not occurs in pitype */
    let pi_const = eval_expr(&mut ctx, "Fun(a: Nat, Bool)");
    assert_eq!(occurs_in(&mut ctx, t, &pi_const), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, x, &pi_const), Occurrence::None);
}

#[test]
fn test_occurs_in_lambdas() {
    let mut ctx = setup_ctx();
    let x = define_neut(&mut ctx, "x", "Nat");
    let y = define_neut(&mut ctx, "y", "Nat");

    /* Occurs in single-arg lambda body */
    let lam_single = eval_expr(&mut ctx, "|n: Nat| { S(x) }");
    assert_eq!(occurs_in(&mut ctx, x, &lam_single), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, y, &lam_single), Occurrence::None);

    /* Occurs in multi-arg lambda body */
    let lam_multi = eval_expr(&mut ctx, "|a: Nat, b: Nat| { S(x) }");
    assert_eq!(occurs_in(&mut ctx, x, &lam_multi), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, y, &lam_multi), Occurrence::None);

    /* Doesn't occur in lambda body */
    let lam_closed = eval_expr(&mut ctx, "|n: Nat| { S(n) }");
    assert_eq!(occurs_in(&mut ctx, x, &lam_closed), Occurrence::None);

    /* Inner x shadows outer x */
    let lam_shadow = eval_expr(&mut ctx, "|x: Nat| { x }");
    assert_eq!(occurs_in(&mut ctx, x, &lam_shadow), Occurrence::None);

    let lam_shadow_succ = eval_expr(&mut ctx, "|x: Nat| { S(x) }");
    assert_eq!(occurs_in(&mut ctx, x, &lam_shadow_succ), Occurrence::None);
}

#[test]
fn test_occurs_in_recursive_lambdas() {
    let mut ctx = setup_ctx();
    let x = define_neut(&mut ctx, "x", "Nat");
    let y = define_neut(&mut ctx, "y", "Nat");

    /* Body uses neutral variable x */
    let rec_uses_x = eval_rec_fun(&mut ctx, "fun f(n: Nat) -> Nat { S(x) }");
    assert_eq!(occurs_in(&mut ctx, x, &rec_uses_x), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, y, &rec_uses_x), Occurrence::None);

    /* Body calls recursive function with x */
    // let rec_calls_with_x = eval_rec_fun(&mut ctx, "fun f(n: Nat, m: Nat) -> Nat { match n { Z => Z, S(k) => f(k, x) } }");
    // assert_eq!(occurs_in(&mut ctx, x, &rec_calls_with_x), Occurrence::Stuck);
    // assert_eq!(occurs_in(&mut ctx, y, &rec_calls_with_x), Occurrence::None);

    /* Body calls itself with its argument, does not use x */
    let rec_closed = eval_rec_fun(&mut ctx, "fun f(n: Nat) -> Nat { match n { Z => Z, S(k) => f(k) } }");
    assert_eq!(occurs_in(&mut ctx, x, &rec_closed), Occurrence::None);
    assert_eq!(occurs_in(&mut ctx, y, &rec_closed), Occurrence::None);
}

#[test]
fn test_occurs_in_let_expressions() {
    let mut ctx = setup_ctx();
    let x = define_neut(&mut ctx, "x", "Nat");
    let y = define_neut(&mut ctx, "y", "Nat");

    let let_with_x = eval_expr(&mut ctx, "|dummy: Nat| { let a = S(x); a }");
    assert_eq!(occurs_in(&mut ctx, x, &let_with_x), Occurrence::Stuck);
    assert_eq!(occurs_in(&mut ctx, y, &let_with_x), Occurrence::None);

    let let_nested = eval_expr(&mut ctx, "|dummy: Nat| { let a = S(x); let b = S(a); b }");
    assert_eq!(occurs_in(&mut ctx, x, &let_nested), Occurrence::Stuck);

    let let_closed = eval_expr(&mut ctx, "|dummy: Nat| { let a = S(Z); S(a) }");
    assert_eq!(occurs_in(&mut ctx, x, &let_closed), Occurrence::None);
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