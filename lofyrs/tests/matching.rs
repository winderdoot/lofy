use chumsky::span::Spanned;
use lofyrs::elaborator::checker::TypeChecker;
use lofyrs::elaborator::context::Ctx;
use lofyrs::elaborator::evaluation::eval::Eval;
use lofyrs::elaborator::evaluation::value::Val;
use lofyrs::elaborator::matching::occurs_in;
use lofyrs::parsing::ast::{with_empty_span, RawAst, RawItem};

fn setup_ctx() -> Ctx {
    let mut ctx = Ctx::default();
    let program = "
    data Nat { Z, S(n: Nat) }
    data Bool { true, false }
    data Vec(E: Type)[Nat] {
        vnil -> Vec(E, Z),
        vcons(E, n: Nat, Vec(E, n)) -> Vec(E, S(n))
    }";
    ctx.load_str(program).unwrap();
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

    assert!(occurs_in(&mut ctx, x, &x_val));
    assert!(!occurs_in(&mut ctx, x, &y_val));
    assert!(occurs_in(&mut ctx, y, &y_val));
    assert!(!occurs_in(&mut ctx, y, &x_val));
}

#[test]
fn test_occurs_in_constructor_application() {
    let mut ctx = setup_ctx();
    let x = define_neut(&mut ctx, "x", "Nat");
    let y = define_neut(&mut ctx, "y", "Nat");

    let sx = eval_expr(&mut ctx, "S(x)");
    let sssx = eval_expr(&mut ctx, "S(S(S(x)))");
    let ssz = eval_expr(&mut ctx, "S(S(Z))");

    assert!(occurs_in(&mut ctx, x, &sx));
    assert!(occurs_in(&mut ctx, x, &sssx));
    assert!(!occurs_in(&mut ctx, x, &ssz));
    assert!(!occurs_in(&mut ctx, y, &sx));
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

    assert!(occurs_in(&mut ctx, x, &vcons_with_x));
    assert!(!occurs_in(&mut ctx, k, &vcons_with_x));

    assert!(occurs_in(&mut ctx, k, &vcons_with_k));
    assert!(occurs_in(&mut ctx, xs, &vcons_with_k));
    assert!(!occurs_in(&mut ctx, x, &vcons_with_k));

    assert!(!occurs_in(&mut ctx, x, &vcons_const));
    assert!(!occurs_in(&mut ctx, k, &vcons_const));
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

    assert!(!occurs_in(&mut ctx, x, &z));
    assert!(!occurs_in(&mut ctx, x, &nat_type));
    assert!(!occurs_in(&mut ctx, x, &type_0));
    assert!(!occurs_in(&mut ctx, x, &type_1));
    assert!(!occurs_in(&mut ctx, x, &type_5));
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
    assert!(!occurs_in(&mut ctx, x, &y_val));
    assert!(!occurs_in(&mut ctx, x, &sy));
    assert!(!occurs_in(&mut ctx, x, &sz));

    /* Solve z := S(y) while y is still unsolved */
    ctx.solve(z, sy.clone());

    /* y transitively occurs in sz through z */
    assert!(occurs_in(&mut ctx, y, &sz));
    assert!(!occurs_in(&mut ctx, x, &sz));

    /* Now solve y := S(x). Context normalization updates z's definition to S(S(x)) */
    let sx = eval_expr(&mut ctx, "S(x)");
    ctx.solve(y, sx);

    /* Now x transitively occurs in y_val, sy, and sz! */
    assert!(occurs_in(&mut ctx, x, &y_val));
    assert!(occurs_in(&mut ctx, x, &sy));
    assert!(occurs_in(&mut ctx, x, &sz));
    assert!(occurs_in(&mut ctx, z, &sz));
    assert!(!occurs_in(&mut ctx, w, &sz));
}

#[test]
fn test_occurs_in_pi_types() {
    let mut ctx = setup_ctx();
    let t = define_neut(&mut ctx, "T", "Type");
    let x = define_neut(&mut ctx, "x", "Nat");

    /* Occurs in domain */
    let pi_domain = eval_expr(&mut ctx, "Fun(a: T, Nat)");
    assert!(occurs_in(&mut ctx, t, &pi_domain));
    assert!(!occurs_in(&mut ctx, x, &pi_domain));

    /* Occurs in range */
    let pi_range_type = eval_expr(&mut ctx, "Fun(a: Nat, T)");
    assert!(occurs_in(&mut ctx, t, &pi_range_type));
    assert!(!occurs_in(&mut ctx, x, &pi_range_type));

    let pi_range_dep = eval_expr(&mut ctx, "Fun(a: Nat, Vec(Nat, x))");
    assert!(occurs_in(&mut ctx, x, &pi_range_dep));
    assert!(!occurs_in(&mut ctx, t, &pi_range_dep));

    /* Does not occurs in pitype */
    let pi_const = eval_expr(&mut ctx, "Fun(a: Nat, Bool)");
    assert!(!occurs_in(&mut ctx, t, &pi_const));
    assert!(!occurs_in(&mut ctx, x, &pi_const));
}

#[test]
fn test_occurs_in_lambdas() {
    let mut ctx = setup_ctx();
    let x = define_neut(&mut ctx, "x", "Nat");
    let y = define_neut(&mut ctx, "y", "Nat");

    /* Occurs in single-arg lambda body */
    let lam_single = eval_expr(&mut ctx, "|n: Nat| { S(x) }");
    assert!(occurs_in(&mut ctx, x, &lam_single));
    assert!(!occurs_in(&mut ctx, y, &lam_single));

    /* Occurs in multi-arg lambda body */
    let lam_multi = eval_expr(&mut ctx, "|a: Nat, b: Nat| { S(x) }");
    assert!(occurs_in(&mut ctx, x, &lam_multi));
    assert!(!occurs_in(&mut ctx, y, &lam_multi));

    /* Doesn't occur in lambda body */
    let lam_closed = eval_expr(&mut ctx, "|n: Nat| { S(n) }");
    assert!(!occurs_in(&mut ctx, x, &lam_closed));

    /* Inner x shadows outer x */
    let lam_shadow = eval_expr(&mut ctx, "|x: Nat| { x }");
    assert!(!occurs_in(&mut ctx, x, &lam_shadow));

    let lam_shadow_succ = eval_expr(&mut ctx, "|x: Nat| { S(x) }");
    assert!(!occurs_in(&mut ctx, x, &lam_shadow_succ));
}

#[test]
fn test_occurs_in_recursive_lambdas() {
    let mut ctx = setup_ctx();
    let x = define_neut(&mut ctx, "x", "Nat");
    let y = define_neut(&mut ctx, "y", "Nat");

    // Body uses neutral variable x
    let rec_uses_x = eval_rec_fun(&mut ctx, "fun f(n: Nat) -> Nat { S(x) }");
    assert!(occurs_in(&mut ctx, x, &rec_uses_x));
    assert!(!occurs_in(&mut ctx, y, &rec_uses_x));

    // Body calls recursive function with x
    let rec_calls_with_x = eval_rec_fun(&mut ctx, "fun f(n: Nat) -> Nat { f(x) }");
    assert!(occurs_in(&mut ctx, x, &rec_calls_with_x));
    assert!(!occurs_in(&mut ctx, y, &rec_calls_with_x));

    // Body calls itself with its argument, does not use x
    let rec_closed = eval_rec_fun(&mut ctx, "fun f(n: Nat) -> Nat { f(n) }");
    assert!(!occurs_in(&mut ctx, x, &rec_closed));
    assert!(!occurs_in(&mut ctx, y, &rec_closed));
}

#[test]
fn test_occurs_in_let_expressions() {
    let mut ctx = setup_ctx();
    let x = define_neut(&mut ctx, "x", "Nat");
    let y = define_neut(&mut ctx, "y", "Nat");

    let let_with_x = eval_expr(&mut ctx, "|dummy: Nat| { let a = S(x); a }");
    assert!(occurs_in(&mut ctx, x, &let_with_x));
    assert!(!occurs_in(&mut ctx, y, &let_with_x));

    let let_nested = eval_expr(&mut ctx, "|dummy: Nat| { let a = S(x); let b = S(a); b }");
    assert!(occurs_in(&mut ctx, x, &let_nested));

    let let_closed = eval_expr(&mut ctx, "|dummy: Nat| { let a = S(Z); S(a) }");
    assert!(!occurs_in(&mut ctx, x, &let_closed));
}
