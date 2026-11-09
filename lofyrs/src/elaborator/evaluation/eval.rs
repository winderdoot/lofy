use std::{rc::Rc, slice};

use crate::{common::universe_id::UniId, elaborator::{checker::{Type, Typed}, context::Env, core_ast::Expr, evaluation::{branch_closure::BranchClosure, closure::Closure, neut::{Neut, NeutKind, NeutMaker}, value::{Val, ValKind, ValMaker}}}};

pub trait Eval<T> {
    fn eval(&self, env: &[Val]) -> T;
}

impl Eval<Val> for Expr {
    /* Fill out a branch once we decided what the CoreExpression variant looks like.
     * Type checking/elaboration goes first.  */
    fn eval(&self, env: &[Val]) -> Val {
        match self {
            Expr::Ind(i) => env.lookup(*i),
            Expr::PiType { domain, range } => {
                let dom = domain.inner.eval(env);
                let i = UniId::max(domain.uni, range.uni);
                let clos = Closure::wrap_type_expr(env, 1, range.inner.clone(), i);
                Val::pi_type(dom, domain.uni, clos)
            },
            Expr::App { exp, args } => {
                let exp_val = exp.eval(env);
                let arg_vals = args
                    .iter()
                    .map(|a| a.eval(env))
                    .collect::<Vec<_>>();

                exp_val.elim_app(arg_vals)
            }
            Expr::Lambda { num_args, body } => {
                let closure = Closure::wrap_expr(env, *num_args, *body.clone());
                Val::lambda(closure)
            },
            Expr::RecLambda { num_args, body } => {
                let closure = Closure::wrap_expr(env, *num_args, *body.clone());
                Val::rec_lambda(closure)
            },
            match_exp @ Expr::Match { .. } => eval_match(match_exp, env),
            Expr::Universe(id) => Val::universe(*id),
            Expr::Let { bind, body } => {
                let mut env_extenend = env.to_vec();
                env_extenend.push(bind.eval(env));
                body.eval(&env_extenend)
            },
        }
    }
}

fn eval_match(m: &Expr, env: &[Val]) -> Val {
    let Expr::Match { target, num_params, typ: ty, branches } = m else {
        panic!("Never happens")
    };
    let target_val = target.eval(env);

    /* Iota-reduction: check if the target is a constructor application (or bare constructor). */ 

    let ValKind::Neut { neut, .. } = target_val.as_ref() else {
        panic!("Match target value expected to be neutral. Type checker failed.");
    };

    let produce_neut_match = || {
        let branches = branches
            .iter()
            .map(|b| BranchClosure::new(Rc::from(env), Rc::new(b.clone())))
            .collect::<Vec<_>>();

        let ty_val = Type::new(ty.inner.eval(env), ty.uni);
        let neut_val = Neut::match_neut(
            neut.clone(),
            *num_params,
            ty_val.clone(),
            Rc::from(branches)
        );
        return Val::neut(neut_val, ty_val.inner);
    };

    let (dc_global, field_vals): (usize, Vec<Val>) = match neut.as_ref() {
        NeutKind::Global(g) => (*g, vec![]),
        NeutKind::App { fun, args } => {
            match fun.as_ref() {
                /* Found a data constructor */
                NeutKind::Global(g) => {
                    /* Skip params to get fields */
                    let fields = args[*num_params..]
                        .iter()
                        .map(|t| t.inner.clone())
                        .collect();
                    (*g, fields)
                },
                /* Evaluation is stuck - produce a NeutKind::match */
                _ => return produce_neut_match()
            }
        },
        /* Evaluation is stuck - produce a NeutKind::match */
        _ => return produce_neut_match()
    };

    /* We have a constructor application.
     * Find the matching branch */
    if let Some(branch_closure) = branches.iter().find(|b| b.constructor == dc_global) {
        let bc = BranchClosure::new(Rc::from(env), Rc::new(branch_closure.clone()));
        bc.apply_body(&field_vals)
            .expect("Iota-reduction reached a 'never!' branch. Type checker failed.")
    }
    else {
        /* Type checker should guarantee all reachable constructors have a match branch */
        unreachable!("Missing branch for constructor {}. Type checker failed.", dc_global)
    }
}

impl Eval<Val> for Type<Expr> {
    fn eval(&self, env: &[Val]) -> Val {
        self.inner.eval(env)
    }
}

/// Used to group all elimination related operations together
pub trait Elim
    where Self: Sized
{
    fn elim_app(&self, args: Vec<Self>) -> Self;
}

/* TODO: Rethink this. Closures shouldn't have to store an entire copy of the context just to evaluate. */
impl Elim for Val {
    fn elim_app(&self, args: Vec<Val>) -> Val {
        match self.as_ref() {
            ValKind::Lambda(closure) => closure.apply(&args),
            ValKind::RecLambda(closure) => {
                let bound = closure.bind_front(self.clone());
                bound.apply(&args)
            },
            ValKind::Neut { typ, neut: fun } => {
                /* We have a neutral f : Fun(A, B).
                 * A single application 'f(a)' needs to be turned into a Neut::application of type 'B'.
                 * However the aplication can have multiple arguments.
                 * This means that we have to iterate over the arguments
                 * and keep unpacking the range, expecting to find a nested 'Fun' each time.
                 * At the end we can return a 'f(a, b, ...)' that will be of some type 'Z'
                 * that is the range the inner most nested 'Fun'. */

                let ValKind::PiType { domain, domain_uni, range } = &**typ else {
                    panic!("Value is not callable. Type checker failed.");
                };

                /* Outer most range (B) */
                let mut range_val = range.apply(&[args[0].clone()]);
                /* Arguments must have type information */
                let typed_domain = Type::new(domain.clone(), *domain_uni);
                let mut arg_vals = vec![Typed::with_type(args[0].clone(), typed_domain)];

                for arg in args.into_iter().skip(1) {
                    /* B is a 'Fun(C, D)' */
                    let ValKind::PiType { ref domain, ref domain_uni, ref range } = *range_val.clone() else {
                        panic!("Value is not callable. Type checker failed.");
                    };
                    /* Extract 'D' */
                    range_val = range.apply(slice::from_ref(&arg));
                    /* Save arg as a 'C' */
                    let typed_domain = Type::new(domain.clone(), *domain_uni);
                    arg_vals.push(Typed::with_type(arg, typed_domain));
                }

                /* If the neutral being applied is already a neutral application
                 * (e.g. from curried calls like 'f(a)(b)(c)' or 'Vec(E)(n)'),
                 * recursively unroll all nested applications so that the head
                 * 'fun' is never another NeutKind::App, and combine all argument
                 * lists into a single flat NeutKind::App. */
                fn unroll_app(neut: &Neut, all_args: &mut Vec<Typed<Val>>) -> Neut {
                    match neut.as_ref() {
                        NeutKind::App { fun, args } => {
                            let base = unroll_app(fun, all_args);
                            all_args.extend(args.iter().cloned());
                            base
                        },
                        _ => neut.clone(),
                    }
                }

                let mut all_args = Vec::new();
                let base_fun = unroll_app(fun, &mut all_args);
                all_args.extend(arg_vals);
                let app_neut = Neut::app(base_fun, Rc::from(all_args));

                Val::neut(app_neut, range_val)
            },
            _ => panic!("Value is not callable. Type checker failed."),
        }
    }
}