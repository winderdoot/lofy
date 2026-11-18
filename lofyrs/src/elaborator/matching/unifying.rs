use std::collections::VecDeque;

use chumsky::span::SimpleSpan;

use crate::{elaborator::{checker::Type, context::Ctx, evaluation::{neut::{Neut, NeutKind, NeutMaker}, value::{Val, ValKind, ValMaker}}, matching::occuring::{Occurrence, occurs_in}}, errors::{lofy::LofyError, r#type::TypeError}};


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