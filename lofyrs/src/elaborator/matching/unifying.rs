use std::collections::VecDeque;

use chumsky::span::SimpleSpan;

use crate::{elaborator::{checker::type_checker::Type, context::Ctx, evaluation::{neut::{Neut, NeutKind, NeutMaker}, value::{Val, ValKind, ValMaker}}, matching::occuring::{Occurrence, occurs_in}}, errors::{lofy::LofyError, r#type::TypeError}};


pub struct UnificationEq {
    pub lhs: Val,
    pub rhs: Val,
    pub t: Type<Val>
}

pub enum UnifyResult {
    Success,
    Impossible
}

pub fn unify(ctx: &mut Ctx, mut queue: VecDeque<UnificationEq>, span: SimpleSpan) -> Result<UnifyResult, LofyError> {
    while let Some(eq) = queue.pop_front() {
        let UnificationEq { lhs, rhs, t } = eq;
        let t = ctx.normalize_type(&t.inner);
        let lhs = ctx.normalize(&lhs, &t);
        let rhs = ctx.normalize(&rhs, &t);

        /* We learn nothing from 'x' == 'x' so we can just skip it */
        if lhs == rhs {
            continue;
        }

        match (lhs.as_ref(), rhs.as_ref()) {
            /* Type(u1) = Type(u2) */
            (ValKind::Universe(u1), ValKind::Universe(u2)) => {
                if u1 != u2 {
                    return Ok(UnifyResult::Impossible);
                }
            }

            /* Disjoint value kinds */
            (ValKind::Universe(_), ValKind::PiType { .. } | ValKind::Lambda(_) | ValKind::RecLambda { .. })
            | (ValKind::PiType { .. } | ValKind::Lambda(_) | ValKind::RecLambda { .. }, ValKind::Universe(_))
            | (ValKind::PiType { .. }, ValKind::Lambda(_) | ValKind::RecLambda { .. })
            | (ValKind::Lambda(_) | ValKind::RecLambda { .. }, ValKind::PiType { .. }) => {
                return Ok(UnifyResult::Impossible);
            }

            /* Closures and PiTypes are possible to implement but a bit difficult */
            (ValKind::PiType { .. }, ValKind::PiType { .. })
            | (ValKind::Lambda(_), ValKind::Lambda(_))
            | (ValKind::RecLambda { .. }, ValKind::RecLambda { .. })
            | (ValKind::Lambda(_), ValKind::RecLambda { .. })
            | (ValKind::RecLambda { .. }, ValKind::Lambda(_)) => {
                return Err(TypeError::unify_not_implemented(ctx, span, &lhs, &rhs, &t).into());
            }

            /* Neut = Neut */
            (ValKind::Neut { neut: n1, .. }, ValKind::Neut { neut: n2, .. }) => {
                match (n1.as_ref(), n2.as_ref()) {
                    /* Level(i) = Level(j) */
                    (NeutKind::Level(i), NeutKind::Level(j)) => {
                        /* We subsitute the higher level (more recent) variable to be
                         * defined as the lower level one, to keep other things in the
                         * scope well defined. */
                        if *i > *j {
                            ctx.solve(*i, rhs);
                        }
                        else {
                            ctx.solve(*j, lhs)
                        }
                    }

                    /* Level(i) = non-Level neutral (Global, App, Match) */
                    (NeutKind::Level(i), neut) | (neut, NeutKind::Level(i)) => {
                        match neut {
                            NeutKind::Global(_) => {
                                /* For example 'x = Z'. Simple to solve */
                                /* Reconstruct the value that has a neut inside */
                                let neut_val = Val::neut(Neut::kind(neut.clone()), t);
                                ctx.solve(*i, neut_val);
                            },
                            /* If the application is something like S(n) then solving is possible.
                             * If it's x = f(y) then we do not know how to perform it. */
                            NeutKind::App { fun, .. } => match fun.as_ref() {
                                NeutKind::Global(_) => {
                                    /* Constructor application. e.g: x = S(y)
                                     * If lhs occurs rigidly under constructors, we have a contradiction.
                                     * If it occurs inside a stuck subterm, we cannot unify. */
                                    let neut_val = Val::neut(Neut::kind(neut.clone()), t.clone());
                                    match occurs_in(ctx, *i, &neut_val, &t) {
                                        Occurrence::None => ctx.solve(*i, neut_val),
                                        Occurrence::Constructor => return Ok(UnifyResult::Impossible),
                                        Occurrence::Stuck => return Err(TypeError::cannot_unify(ctx, span, &lhs, &rhs, &t).into()),
                                    }
                                },
                                NeutKind::Level(_) | NeutKind::Match { .. } | NeutKind::RecFun(_) => {
                                    /* Neutral app. e.g: x = f(y)
                                     * If x occurs on the rhs then we do not know how to proceed. */
                                    let neut_val = Val::neut(Neut::kind(neut.clone()), t.clone());
                                    if occurs_in(ctx, *i, &neut_val, &t).is_some() {
                                        return Err(TypeError::cannot_unify(ctx, span, &lhs, &rhs, &t).into())
                                    }
                                    ctx.solve(*i, neut_val);
                                }
                                NeutKind::App { .. } => unreachable!("Nested neutral applications are flattened"),
                            },
                            NeutKind::Match { .. } | NeutKind::RecFun(_) => {
                                /* A neutral match or recursive function. e.g: x = match y { ... }
                                 * If x occurs on the rhs then we do not know how to proceed. */
                                let neut_val = Val::neut(Neut::kind(neut.clone()), t.clone());
                                if occurs_in(ctx, *i, &neut_val, &t).is_some() {
                                    return Err(TypeError::cannot_unify(ctx, span, &lhs, &rhs, &t).into())
                                }
                                ctx.solve(*i, neut_val);
                            },
                            NeutKind::Level(_) => unreachable!("Already covered")
                        }
                    }

                    /* Global(i) = Global(j) */
                    (NeutKind::Global(g1), NeutKind::Global(g2)) => {
                        if g1 != g2 {
                            return Ok(UnifyResult::Impossible);
                        }
                    }

                    /* Global vs App */
                    (NeutKind::Global(g1), NeutKind::App { fun, .. })
                    | (NeutKind::App { fun, .. }, NeutKind::Global(g1)) => match fun.as_ref() {
                        NeutKind::Global(g2) => {
                            if g1 != g2 {
                                /* for example Z = S(n) : Nat */
                                return Ok(UnifyResult::Impossible);
                            }
                            unreachable!("Unapplied global and applied global of the same id cannot share a type");
                        }
                        NeutKind::Level(_) | NeutKind::Match { .. } | NeutKind::RecFun(_) => {
                            return Err(TypeError::cannot_unify(ctx, span, &lhs, &rhs, &t).into());
                        }
                        NeutKind::App { .. } => unreachable!("Nested neutral applications are flattened"),
                    },

                    /* app = app */
                    (NeutKind::App { fun: f1, args: args1 }, NeutKind::App { fun: f2, args: args2 }) => {
                        match (f1.as_ref(), f2.as_ref()) {
                            (NeutKind::Global(g1), NeutKind::Global(g2)) => {
                                if g1 != g2 {
                                    return Ok(UnifyResult::Impossible);
                                }
                                /* Equation constructor(a1,...,an) = constructor(b1,...,bn). 
                                 * We remove the constructor and push n new equations */
                                if args1.len() != args2.len() {
                                    return Ok(UnifyResult::Impossible);
                                }
                                /* We iterate through the arguments in reverse order and push their equations
                                 * to the front. This means that we end up processing `a1 = b1 : T` first.
                                 * This matters because the types of later arguments can depend on the earlier ones. */
                                for (a1, a2) in args1.iter().zip(args2.iter()).rev() {
                                    let eq = UnificationEq {
                                        lhs: a1.inner.clone(),
                                        rhs: a2.inner.clone(),
                                        t: a1.typ.clone()
                                    };
                                    queue.push_front(eq);
                                }
                            }
                            (NeutKind::App { .. }, _) | (_, NeutKind::App { .. }) => {
                                unreachable!("Nested neutral applications are flattened")
                            }
                            _ => {
                                /* At least one fun is stuck (Level or Match) */
                                return Err(TypeError::cannot_unify(ctx, span, &lhs, &rhs, &t).into());
                            }
                        }
                    }

                    /* Match or RecFun = non-Level */
                    (NeutKind::Match { .. }, _) | (_, NeutKind::Match { .. })
                    | (NeutKind::RecFun(_), _) | (_, NeutKind::RecFun(_)) => {
                        return Err(TypeError::cannot_unify(ctx, span, &lhs, &rhs, &t).into());
                    }
                }
            }

            /* Neut = non-Neut */
            (ValKind::Neut { neut, .. }, other) | (other, ValKind::Neut { neut, .. }) => {
                match neut.as_ref() {
                    NeutKind::Level(i) => {
                        let other_val = Val::kind(other.clone());
                        if occurs_in(ctx, *i, &other_val, &t).is_some() {
                            /* We are not smart enough to solve it in this case.
                             * Theoretically, the occurence of *i in the lambda/pitype/match could disappear when evaluated. */
                            return Err(TypeError::cannot_unify(ctx, span, &lhs, &rhs, &t).into());
                        }
                        ctx.solve(*i, other_val);
                        /* Do not fall to the match at the bottom */
                        continue;
                    }
                    NeutKind::Global(_) => {},
                    NeutKind::App { fun, .. } => match fun.as_ref() {
                        NeutKind::Global(_) => {},
                        NeutKind::Level(_) | NeutKind::Match { .. } | NeutKind::RecFun(_) => {
                            return Err(TypeError::cannot_unify(ctx, span, &lhs, &rhs, &t).into());
                        }
                        NeutKind::App { .. } => unreachable!("Nested neutral applications are flattened"),
                    },
                    NeutKind::Match { .. } | NeutKind::RecFun(_) => {
                        return Err(TypeError::cannot_unify(ctx, span, &lhs, &rhs, &t).into());
                    }
                }

                /* `neut` is a bare global (Z) or a global application (S(n)) */
                match other {
                    ValKind::Universe(_) | ValKind::PiType { .. } => return Ok(UnifyResult::Impossible),
                    ValKind::Lambda(_) | ValKind::RecLambda { .. } => {
                        return Err(TypeError::unify_not_implemented(ctx, span, &lhs, &rhs, &t).into());
                    }
                    ValKind::Neut { .. } => unreachable!(),
                }
            }
        }
    }

    Ok(UnifyResult::Success)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        common::universe_id::UniId,
        elaborator::evaluation::eval::Elim,
    };

    fn empty_span() -> SimpleSpan {
        SimpleSpan::from(0..0)
    }

    fn setup_ctx() -> Ctx {
        let mut ctx = Ctx::default();
        ctx.load_str(
            "
            data Nat { Z, S(n: Nat) }
            data Bool { true, false }
            data Two { c1(a: Nat), c2(a: Nat) }
            ",
        )
        .unwrap();
        ctx
    }

    fn lookup(ctx: &mut Ctx, name: &str) -> Val {
        let sym = ctx.interner.get_or_intern(name);
        let ind = ctx.sym_to_ind(sym).unwrap();
        ctx.def(ind)
    }

    fn eq_queue(lhs: Val, rhs: Val, t: Type<Val>) -> VecDeque<UnificationEq> {
        let mut q = VecDeque::new();
        q.push_back(UnificationEq { lhs, rhs, t });
        q
    }

    #[test]
    fn unify_identical_skips_without_solving() {
        let mut ctx = setup_ctx();
        let nat = lookup(&mut ctx, "Nat");
        let lvl = ctx.current_level();
        let n = ctx.define_neut_fresh(nat.clone());

        let res = unify(&mut ctx, eq_queue(n.clone(), n, Type::new(nat, UniId::ZERO)), empty_span()).unwrap();
        assert!(matches!(res, UnifyResult::Success));
        assert!(!ctx.is_solved(lvl));
    }

    #[test]
    fn unify_level_with_level_always_solves_higher_to_lower() {
        let mut ctx = setup_ctx();
        let nat = lookup(&mut ctx, "Nat");
        let low_lvl = ctx.current_level();
        let low = ctx.define_neut_fresh(nat.clone());
        let high_lvl = ctx.current_level();
        let high = ctx.define_neut_fresh(nat.clone());

        // Orientation 1: (high, low)
        ctx.with_refinement(|ctx| {
            let res = unify(ctx, eq_queue(high.clone(), low.clone(), Type::new(nat.clone(), UniId::ZERO)), empty_span()).unwrap();
            assert!(matches!(res, UnifyResult::Success));
            assert!(ctx.is_solved(high_lvl));
            assert!(!ctx.is_solved(low_lvl));
        });

        // Orientation 2: (low, high)
        ctx.with_refinement(|ctx| {
            let res = unify(ctx, eq_queue(low.clone(), high.clone(), Type::new(nat.clone(), UniId::ZERO)), empty_span()).unwrap();
            assert!(matches!(res, UnifyResult::Success));
            assert!(ctx.is_solved(high_lvl));
            assert!(!ctx.is_solved(low_lvl));
        });
    }

    #[test]
    fn unify_level_with_global_constructor_and_stuck_app() {
        let mut ctx = setup_ctx();
        let nat = lookup(&mut ctx, "Nat");
        let z = lookup(&mut ctx, "Z");
        let s = lookup(&mut ctx, "S");
        ctx.load_str("let FType = Fun(Nat, Nat);").unwrap();
        let f_type = lookup(&mut ctx, "FType");

        let f = ctx.define_neut_fresh(f_type);
        let y = ctx.define_neut_fresh(nat.clone());
        let x_lvl = ctx.current_level();
        let x = ctx.define_neut_fresh(nat.clone());
        let nat_t = Type::new(nat.clone(), UniId::ZERO);

        // x = Z and Z = x both solve x
        ctx.with_refinement(|ctx| {
            let res = unify(ctx, eq_queue(x.clone(), z.clone(), nat_t.clone()), empty_span()).unwrap();
            assert!(matches!(res, UnifyResult::Success));
            assert!(ctx.is_solved(x_lvl));
        });
        ctx.with_refinement(|ctx| {
            let res = unify(ctx, eq_queue(z.clone(), x.clone(), nat_t.clone()), empty_span()).unwrap();
            assert!(matches!(res, UnifyResult::Success));
            assert!(ctx.is_solved(x_lvl));
        });

        // Rigid constructor cycle x = S(x) -> Impossible (both orientations)
        let sx = s.elim_app(vec![x.clone()]);
        ctx.with_refinement(|ctx| {
            let res = unify(ctx, eq_queue(x.clone(), sx.clone(), nat_t.clone()), empty_span()).unwrap();
            assert!(matches!(res, UnifyResult::Impossible));
        });
        ctx.with_refinement(|ctx| {
            let res = unify(ctx, eq_queue(sx.clone(), x.clone(), nat_t.clone()), empty_span()).unwrap();
            assert!(matches!(res, UnifyResult::Impossible));
        });

        // Stuck occurrence under constructor x = S(f(x)) -> CannotUnify
        let sfx = s.elim_app(vec![f.elim_app(vec![x.clone()])]);
        ctx.with_refinement(|ctx| {
            let err = unify(ctx, eq_queue(x.clone(), sfx, nat_t.clone()), empty_span())
                .err()
                .expect("expected CannotUnify");
            assert!(matches!(err, LofyError::Type(TypeError::CannotUnify { .. })));
        });

        // Stuck app without occurs x = f(y) -> solves x
        let fy = f.elim_app(vec![y]);
        ctx.with_refinement(|ctx| {
            let res = unify(ctx, eq_queue(x.clone(), fy, nat_t.clone()), empty_span()).unwrap();
            assert!(matches!(res, UnifyResult::Success));
            assert!(ctx.is_solved(x_lvl));
        });

        // Stuck app with occurs x = f(x) -> CannotUnify
        let fx = f.elim_app(vec![x.clone()]);
        ctx.with_refinement(|ctx| {
            let err = unify(ctx, eq_queue(x.clone(), fx, nat_t.clone()), empty_span())
                .err()
                .expect("expected CannotUnify");
            assert!(matches!(err, LofyError::Type(TypeError::CannotUnify { .. })));
        });
    }

    #[test]
    fn unify_globals_and_constructor_apps() {
        let mut ctx = setup_ctx();
        let nat = lookup(&mut ctx, "Nat");
        let bool_ty = lookup(&mut ctx, "Bool");
        let two_ty = lookup(&mut ctx, "Two");
        let z = lookup(&mut ctx, "Z");
        let s = lookup(&mut ctx, "S");
        let t_val = lookup(&mut ctx, "true");
        let f_val = lookup(&mut ctx, "false");
        let c1 = lookup(&mut ctx, "c1");
        let c2 = lookup(&mut ctx, "c2");
        ctx.load_str("let FType = Fun(Nat, Nat);").unwrap();
        let f_type = lookup(&mut ctx, "FType");
        let fun_neut = ctx.define_neut_fresh(f_type);
        let x_lvl = ctx.current_level();
        let x = ctx.define_neut_fresh(nat.clone());

        let nat_t = Type::new(nat.clone(), UniId::ZERO);

        // Global == Global vs Global != Global
        assert!(matches!(
            unify(&mut ctx, eq_queue(z.clone(), z.clone(), nat_t.clone()), empty_span()).unwrap(),
            UnifyResult::Success
        ));
        assert!(matches!(
            unify(&mut ctx, eq_queue(t_val, f_val, Type::new(bool_ty, UniId::ZERO)), empty_span()).unwrap(),
            UnifyResult::Impossible
        ));

        // Global vs ConstructorApp (Z = S(x)) -> Impossible; Global vs StuckApp (Z = f(x)) -> CannotUnify
        let sx = s.elim_app(vec![x.clone()]);
        assert!(matches!(
            unify(&mut ctx, eq_queue(z.clone(), sx.clone(), nat_t.clone()), empty_span()).unwrap(),
            UnifyResult::Impossible
        ));
        let fx = fun_neut.elim_app(vec![x.clone()]);
        let err = unify(&mut ctx, eq_queue(z.clone(), fx, nat_t.clone()), empty_span())
            .err()
            .expect("expected CannotUnify");
        assert!(matches!(err, LofyError::Type(TypeError::CannotUnify { .. })));

        // Same constructor app decomposes: S(x) = S(Z) solves x to Z
        let sz = s.elim_app(vec![z.clone()]);
        ctx.with_refinement(|ctx| {
            let res = unify(ctx, eq_queue(sx, sz, nat_t.clone()), empty_span()).unwrap();
            assert!(matches!(res, UnifyResult::Success));
            assert!(ctx.is_solved(x_lvl));
            assert_eq!(ctx.def(ctx.current_level() - x_lvl - 1), z);
        });

        // Different constructor apps: c1(Z) = c2(Z) -> Impossible
        let c1z = c1.elim_app(vec![z.clone()]);
        let c2z = c2.elim_app(vec![z]);
        assert!(matches!(
            unify(&mut ctx, eq_queue(c1z, c2z, Type::new(two_ty, UniId::ZERO)), empty_span()).unwrap(),
            UnifyResult::Impossible
        ));
    }

    #[test]
    fn unify_universes_disjoint_kinds_and_not_implemented() {
        let mut ctx = setup_ctx();
        ctx.load_str(
            "
            let FnNN = Fun(Nat, Nat);
            let FnBB = Fun(Bool, Bool);
            let lam1 = |x: Nat| -> Nat { x };
            let lam2 = |x: Nat| -> Nat { S(x) };
            ",
        )
        .unwrap();

        let nat = lookup(&mut ctx, "Nat");
        let s = lookup(&mut ctx, "S");
        let fn_nn = lookup(&mut ctx, "FnNN");
        let fn_bb = lookup(&mut ctx, "FnBB");
        let lam1 = lookup(&mut ctx, "lam1");
        let lam2 = lookup(&mut ctx, "lam2");
        let u0 = Val::universe(UniId::ZERO);
        let u1 = Val::universe(UniId::ONE);
        let u2_t = Type::new(Val::universe(UniId::new(2)), UniId::new(3));

        // Universes
        assert!(matches!(
            unify(&mut ctx, eq_queue(u0.clone(), u0.clone(), u2_t.clone()), empty_span()).unwrap(),
            UnifyResult::Success
        ));
        assert!(matches!(
            unify(&mut ctx, eq_queue(u0.clone(), u1.clone(), u2_t.clone()), empty_span()).unwrap(),
            UnifyResult::Impossible
        ));

        // Disjoint value kinds
        assert!(matches!(
            unify(&mut ctx, eq_queue(u0.clone(), fn_nn.clone(), u2_t.clone()), empty_span()).unwrap(),
            UnifyResult::Impossible
        ));
        assert!(matches!(
            unify(&mut ctx, eq_queue(nat.clone(), u0, u2_t.clone()), empty_span()).unwrap(),
            UnifyResult::Impossible
        ));
        assert!(matches!(
            unify(&mut ctx, eq_queue(nat, fn_nn.clone(), u2_t.clone()), empty_span()).unwrap(),
            UnifyResult::Impossible
        ));

        // UnifyNotImplemented: PiType=PiType, Lambda=Lambda, Global=Lambda
        let err = unify(&mut ctx, eq_queue(fn_nn.clone(), fn_bb, u2_t), empty_span())
            .err()
            .expect("expected UnifyNotImplemented for PiTypes");
        assert!(matches!(err, LofyError::Type(TypeError::UnifyNotImplemented { .. })));

        let fn_t = Type::new(fn_nn, UniId::ZERO);
        let err = unify(&mut ctx, eq_queue(lam1.clone(), lam2, fn_t.clone()), empty_span())
            .err()
            .expect("expected UnifyNotImplemented for Lambdas");
        assert!(matches!(err, LofyError::Type(TypeError::UnifyNotImplemented { .. })));

        let err = unify(&mut ctx, eq_queue(s, lam1, fn_t), empty_span())
            .err()
            .expect("expected UnifyNotImplemented for Global vs Lambda");
        assert!(matches!(err, LofyError::Type(TypeError::UnifyNotImplemented { .. })));
    }
}