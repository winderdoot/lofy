use std::{collections::HashSet, slice};

use crate::elaborator::{checker::type_checker::TypeChecker, context::Ctx, evaluation::{neut::{Neut, NeutKind}, value::{RecFun, Val, ValKind, ValMaker}}};

/// Describes how a neutral binder (level) can occur inside
/// another value
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Occurrence {
    /// The binder never occurs
    None,
    /// The binder occurs in at least one place where it is a field
    /// of a data constructor. This yields an equation `x = constr(..., x, ...)` that is  impossible.
    Constructor,
    /// The binder occurs in some path under a stuck neutral application,
    /// match, pitype, lambda or recursive lambda.
    /// It's possible a reduction could eliminate the occurrence.
    /// We can't decide if the equation `level = val` is solvable
    Stuck
}

impl Occurrence {
    pub fn is_some(self) -> bool {
        self != Self::None
    }

    /// [`Self::Constructor`] has higher priority because it causes the equation to be unsolvable.
    fn combine(self, other: Self) -> Self {
        match (self, other) {
            (Self::Constructor, _) | (_, Self::Constructor) => Self::Constructor,
            (Self::Stuck, _) | (_, Self::Stuck) => Self::Stuck,
            (Self::None, Self::None) => Self::None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Path {
    Root,
    Constr,
    Stuck
}

impl Path {
    fn step_inside_constr(self) -> Self {
        match self {
            Self::Root | Self::Constr => Self::Constr,
            Self::Stuck => Self::Stuck,
        }
    }
}

fn fold_occurs<T>(items: impl IntoIterator<Item = T>, mut f: impl FnMut(T) -> Occurrence) -> Occurrence {
    let mut acc = Occurrence::None;
    for item in items {
        acc = acc.combine(f(item));
        if acc == Occurrence::Constructor {
            break;
        }
    }
    acc
}

/// Unpacks `arg_num` parameter domains from a `PiType` chain, introduces a fresh
/// neutral variable for each parameter, and returns `(fresh_args, body_typ)`.
fn fresh_args_from_pi(ctx: &mut Ctx, typ: &Val, arg_num: usize) -> (Vec<Val>, Val) {
    let mut args = Vec::with_capacity(arg_num);
    let mut cur_typ = typ.clone();
    for _ in 0..arg_num {
        let ValKind::PiType { domain, range, .. } = &*cur_typ else {
            panic!("Expected PiType while unpacking {} arguments, found {:?}", arg_num, cur_typ);
        };
        let fresh = ctx.define_neut_fresh(domain.clone());
        cur_typ = range.apply(slice::from_ref(&fresh));
        args.push(fresh);
    }
    (args, cur_typ)
}

pub fn occurs_in(ctx: &mut Ctx, level: usize, val: &Val, typ: &Val) -> Occurrence {
    let mut visited = HashSet::new();
    occurs_in_val(ctx, level, val, typ, Path::Root, &mut visited)
}

fn occurs_in_rec_fun(
    ctx: &mut Ctx,
    level: usize,
    rec: &RecFun,
    visited: &mut HashSet<(usize, Path)>,
) -> Occurrence {
    let uni_id = ctx.expect_uni(&rec.typ);
    let typs_type = Val::universe(uni_id);
    let in_typ = occurs_in_val(ctx, level, &rec.typ, &typs_type, Path::Stuck, visited);
    if in_typ.is_some() {
        return in_typ;
    }
    ctx.with_scope(|ctx| {
        let self_neut = ctx.define_neut_fresh(rec.typ.clone());
        let (fresh_args, body_typ) = fresh_args_from_pi(ctx, &rec.typ, rec.closure.arg_num);
        let body_val = rec.closure.bind_front(self_neut).apply(&fresh_args);
        occurs_in_val(ctx, level, &body_val, &body_typ, Path::Stuck, visited)
    })
}

fn occurs_in_val(
    ctx: &mut Ctx,
    level: usize,
    val: &Val,
    typ: &Val,
    path: Path,
    visited: &mut HashSet<(usize, Path)>,
) -> Occurrence {
    match val.as_ref() {
        ValKind::Neut { neut, .. } => occurs_in_neut(ctx, level, neut, path, visited),
        ValKind::PiType { domain, domain_uni, range } => {
            let dom_typ = Val::universe(*domain_uni);
            let in_dom = occurs_in_val(ctx, level, domain, &dom_typ, Path::Stuck, visited);
            if in_dom.is_some() {
                return in_dom;
            }
            ctx.with_scope(|ctx| {
                let fresh = ctx.define_neut_fresh(domain.clone());
                let applied_range = range.apply(&[fresh]);
                let uni_id = ctx.expect_uni(&applied_range);
                let range_typ = Val::universe(uni_id);
                occurs_in_val(ctx, level, &applied_range, &range_typ, Path::Stuck, visited)
            })
        }
        ValKind::Lambda(closure) => {
            ctx.with_scope(|ctx| {
                let (fresh_args, body_typ) = fresh_args_from_pi(ctx, typ, closure.arg_num);
                let body_val = closure.apply(&fresh_args);
                occurs_in_val(ctx, level, &body_val, &body_typ, Path::Stuck, visited)
            })
        }
        ValKind::RecLambda { rec, args } => {
            let mut cur_typ = rec.typ.clone();
            let mut in_args = Occurrence::None;
            for arg in args.iter() {
                let ValKind::PiType { domain, range, .. } = &*cur_typ else {
                    panic!("Expected PiType while checking RecLambda args, found {:?}", cur_typ);
                };
                in_args = in_args.combine(occurs_in_val(ctx, level, arg, domain, Path::Stuck, visited));
                if in_args == Occurrence::Constructor {
                    return in_args;
                }
                cur_typ = range.apply(slice::from_ref(arg));
            }
            in_args.combine(occurs_in_rec_fun(ctx, level, rec, visited))
        }
        ValKind::Universe(_) => Occurrence::None,
    }
}

fn occurs_in_neut(ctx: &mut Ctx, level: usize, neut: &Neut, path: Path, visited: &mut HashSet<(usize, Path)>) -> Occurrence {
    match neut.as_ref() {
        NeutKind::Global(_) => Occurrence::None,
        NeutKind::RecFun(rec) => occurs_in_rec_fun(ctx, level, rec, visited),
        NeutKind::Level(l) => {
            if *l == level {
                match path {
                    Path::Constr => Occurrence::Constructor,
                    Path::Root | Path::Stuck => Occurrence::Stuck,
                }
            } else if visited.insert((*l, path))
                && *l < ctx.current_level()
                && ctx.is_solved(*l)
            {
                /* Track visited (level, path) pairs so we don't loop infinitely
                 * if solved variables form a cycle. */
                let solved_val = ctx.as_env()[*l].clone();
                let solved_typ = ctx.typ(ctx.current_level() - 1 - *l);
                occurs_in_val(ctx, level, &solved_val, &solved_typ, path, visited)
            } else {
                Occurrence::None
            }
        },
        NeutKind::App { fun, args } => {
            if let NeutKind::Global(g) = fun.as_ref() && let Some(ctr) = ctx.globals.constructors.get(g) {
                let num_params = ctx.globals.families[&ctr.family].params.len();
                let field_path = path.step_inside_constr();
                return fold_occurs(args.iter().enumerate(), |(i, arg)| {
                    let p = if i < num_params {
                        /* If level occurs in one of the parameters, then
                         * it occurs in the application of the type 'Family(...)'.
                         * This means it's stuck */
                        Path::Stuck
                    } else { 
                        field_path
                    };
                    occurs_in_val(ctx, level, &arg.inner, &arg.typ.inner, p, visited)
                });
            }
            let in_fun = occurs_in_neut(ctx, level, fun, Path::Stuck, visited);
            let in_args = fold_occurs(args.iter(), |arg| {
                occurs_in_val(ctx, level, &arg.inner, &arg.typ.inner, Path::Stuck, visited)
            });
            in_fun.combine(in_args)
        },
        NeutKind::Match { target, expected_type, branches, .. } => {
            let in_target = occurs_in_neut(ctx, level, target, Path::Stuck, visited);
            let expected_typ_of_typ = Val::universe(expected_type.uni);
            let in_expected = occurs_in_val(ctx, level, &expected_type.inner, &expected_typ_of_typ, Path::Stuck, visited);
            let in_branches = fold_occurs(branches.iter(), |branch| {
                ctx.with_scope(|ctx| {
                    let mut fields = Vec::with_capacity(branch.num_fields());
                    for i in 0..branch.num_fields() {
                        let field_typ = branch.eval_field_type_at(i, &fields);
                        fields.push(ctx.define_neut_fresh(field_typ.inner));
                    }
                    match (branch.apply_body(&fields), branch.result_type(&fields)) {
                        (Some(body_val), Some(result_typ)) => {
                            occurs_in_val(ctx, level, &body_val, &result_typ.inner, Path::Stuck, visited)
                        }
                        _ => Occurrence::None,
                    }
                })
            });
            in_target
                .combine(in_expected)
                .combine(in_branches)
        }
    }
}

#[cfg(test)]
mod tests {
    use chumsky::span::Spanned;
    use crate::{elaborator::{checker::type_checker::TypeChecker, context::Ctx, evaluation::{eval::Eval, value::Val}, matching::occuring::{Occurrence, occurs_in}}, parsing::ast::{RawAst, RawItem, with_empty_span}};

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
}