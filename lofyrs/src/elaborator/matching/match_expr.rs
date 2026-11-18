use core::slice;
use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Deref;
use std::rc::Rc;

use chumsky::span::{SimpleSpan, Spanned};

use crate::elaborator::checker::{Type, TypeChecker, Typed};
use crate::elaborator::core_ast::{Branch};
use crate::elaborator::data_types::GlobalId;
use crate::elaborator::evaluation::neut::{Neut, NeutKind, NeutMaker};
use crate::elaborator::evaluation::value::{RecFun, ValKind, ValMaker};
use crate::elaborator::read_back::{ReadBackType};
use crate::errors::lofy::LofyError;
use crate::errors::r#type::TypeError;
use crate::errors::value::ValueError;
use crate::parsing::ast::{MatchBranch, RawExpr, UntypedArg};
use crate::elaborator::evaluation::{eval::Eval, value::Val};
use crate::elaborator::{context::Ctx, core_ast::Expr};

struct FamilyInfo {
    global: GlobalId,
    params: Vec<Typed<Val>>,
    indices: Vec<Typed<Val>>
}

struct TargetInfo {
    val: Val,
    typ: Type<Val>
}

/// Verify that type `t` is a neutral application of a user type.
/// Evaluate the parameters and indices
fn extract_family(ctx: &mut Ctx, t: &Val, span: SimpleSpan) -> Result<FamilyInfo, LofyError> {
    let got = t.read_back_type(ctx).inner;
    let expected_user_type = ValueError::expected_str(ctx, span, "An expression with a user defined type", &got);

    let ValKind::Neut { neut, .. } = &**t else {
        return Err(expected_user_type.into());
    };

    let fam = match neut.as_ref() {
        NeutKind::Global(g) => {
            /* Since t is an evaluated type produced by the type checker
             * g must be a global that belongs to a family with no arguments - like 'Nat' */

            /* If these ever panic I am buying you a beer */
            let Some(family) = ctx.globals.families.get(g) else {
                unreachable!()
            };
            if !family.params.is_empty() || !family.indices.is_empty() {
                unreachable!()
            }
            FamilyInfo {
                global: *g,
                params: vec![],
                indices: vec![],
            }
        },
        NeutKind::App { fun, args } => {
            let NeutKind::Global(g) = &**fun else {
                /* Because nested neutral applications are flattened, 
                 * we can assume this never happens. */
                unreachable!()
            };

            let Some(family) = ctx.globals.families.get(g) else {
                unreachable!()
            };

            let num_params = family.params.len();
            let num_indices = family.indices.len();
            if args.len() != num_params + num_indices {
                unreachable!()
            }

            let params = args[..num_params].to_vec();

            let indices = args[num_params..].to_vec();

            FamilyInfo {
                global: *g,
                params,
                indices,
            }
        },
        _ => return Err(expected_user_type.into())
    };
    
    Ok(fam)
}

/// Verifies that user has provided all constructors of the family.
/// Returns a mapping between the order of constructors as defined in the type and
/// their occurrences in the match expression
fn validate_branches(
    ctx: &mut Ctx,
    match_span: SimpleSpan,
    written: &[Spanned<MatchBranch>], 
    family_id: GlobalId
) -> Result<Vec<usize>, LofyError> {
    let family = ctx.globals.families.get(&family_id).unwrap();
    let family_ctrs = &family.constructors;
    let mut found_ctrs = HashMap::<GlobalId, SimpleSpan>::new();
    let mut mapping = vec![0; family_ctrs.len()];

    for (i, branch) in written.iter().enumerate() {
        let Some(ctr) = ctx.globals.sym_to_global.get(&branch.name) else {
            return Err(TypeError::expected_constructor(ctx, branch.span, &branch.name).into());
        };

        let Some(family_ctr_ind) = family_ctrs
            .iter()
            .enumerate()
            .find_map(|(i, glob)| (*glob == *ctr).then_some(i))
        else {
            return Err(TypeError::constructor_not_in_family(
                ctx,
                branch.name.span,
                &branch.name.inner,
                family_id,
            ).into())
        };

        if let Some(span) = found_ctrs.insert(*ctr, branch.span) {
            return Err(TypeError::duplicate_branch(span, branch.span).into())
        }
        mapping[family_ctr_ind] = i;

        let num_fields = ctx.globals.constructors[ctr].num_fields;
        let branch_args_num = branch.args.len();

        if branch_args_num != num_fields {
            return Err(TypeError::invalid_branch_fields(
                branch.span,
                num_fields,
                branch_args_num
            ).into())
        }
    }

    let missing_ctrs = family_ctrs
        .iter()
        .filter_map(|fc| (!found_ctrs.contains_key(fc)).then_some(*fc))
        .collect::<Vec<_>>();

    let errs = missing_ctrs
        .into_iter()
        .map(|fc| LofyError::Type(TypeError::missing_family_constructor(ctx, match_span, fc, family_id)))
        .collect::<Vec<_>>();

    if !errs.is_empty() {
        return Err(LofyError::Many(errs));
    }

    Ok(mapping)
}

struct UnificationEq {
    lhs: Val,
    rhs: Val,
    t: Type<Val>
}

enum UnifyResult {
    Success,
    Impossible
}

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

fn unify(ctx: &mut Ctx, mut queue: VecDeque<UnificationEq>, span: SimpleSpan) -> Result<UnifyResult, LofyError> {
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

fn refine_constructors(
    ctx: &mut Ctx,
    target: TargetInfo,
    expected_typ: &Val,
    branches: &[Spanned<MatchBranch>],
    ctr_to_branch: &[usize],
    family_info: &FamilyInfo
) -> Result<Vec<Branch>, LofyError> {
    let family = &ctx.globals.families[&family_info.global];
    let num_params = family.params.len();
    let num_ctrs = family.constructors.len();

    let mut refined = Vec::with_capacity(family.constructors.len());

    /* For each defined constructor calculate the unified branch */
    for ctr_i in 0..num_ctrs {
        let refined_branch = ctx.with_refinement(|ctx| -> Result<Branch, LofyError> {
            let family = &ctx.globals.families[&family_info.global];
            let ctr_glob = family.constructors[ctr_i];
            let ctr = ctx.globals.constructors.get(&ctr_glob).unwrap();
            let num_fields = ctr.num_fields;
            let mut ctr_typ = ctr.base.typ.clone();

            /* Apply parameters to constructor from the target's type */
            for i in 0..num_params {
                let ValKind::PiType { domain: _, domain_uni: _, range } = &*ctr_typ else {
                    unreachable!();
                };
                ctr_typ = range.apply(&[family_info.params[i].inner.clone()]);
            }

            /* Field types of the branch as Type<Expr>. Used in the final Expr representation  */
            let mut field_types = vec![];
            /* Save constructor arguments to create a neutral application later */
            let mut ctr_args = family_info.params.clone();

            let MatchBranch { name: _, args, body } = &*branches[ctr_to_branch[ctr_i]];

            /* Introduce each field */
            for arg in args.iter().take(num_fields) {
                let ValKind::PiType { domain, domain_uni, range } = &*ctr_typ else {
                    unreachable!();
                };
                field_types.push(domain.read_back_type(ctx));
                
                let UntypedArg { name, typ } = arg.deref();
                /* Check annotation if provided */
                if let Some(annot) = typ {
                    let annot_expr = ctx.check_type(annot)?;
                    let annot_val = annot_expr.eval(ctx.as_env());
                    /* PartialEq check is not enough because of PiTypes */
                    let domain_matches = ctx.is_subtype(domain, &annot_val) && ctx.is_subtype(&annot_val, domain);
                    if !domain_matches {
                        let expected = domain.read_back_type(ctx);
                        return Err(TypeError::wrong_annotation(ctx, arg.span, &expected).into())
                    }
                }

                /* Introduce field neutral */
                ctx.define_neut(name, domain.clone())?;

                /* Save field neutral to constructor arguments */
                let field_val = ctx.def(0);
                ctr_args.push(Typed::new(field_val.clone(), domain.clone(), *domain_uni));

                /* Apply the constructor type to the field neutral */
                ctr_typ = range.apply(&[field_val]);
            }

            /* There will be 2 kinds of unification equations:
             * k equations from learning the concrete index of the family
             * 1 equation from learning the concrete value of the target (it can be used in expressions defined later than itself) */
            let neut = ctr_typ.expect_neut();
            let ctr_indices = match neut.as_ref() {
                NeutKind::Global(_) => &[],
                NeutKind::App { fun: _, args } => {
                    &args[num_params..]
                },
                _ => unreachable!()
            };
            let ctr_val = if ctr_args.is_empty() {
                Val::neut(Neut::global(ctr_glob), ctr_typ.clone())
            } else {
                let app = Neut::app(Neut::global(ctr_glob), Rc::from(ctr_args));
                Val::neut(app, ctr_typ.clone())
            };

            let mut eq_queue = VecDeque::with_capacity(ctr_indices.len() + 1);

            for (target_index, ctr_index) in family_info.indices.iter().zip(ctr_indices.iter()) {
                let eq = UnificationEq {
                    lhs: target_index.inner.clone(),
                    rhs: ctr_index.inner.clone(),
                    t: target_index.typ.clone()
                };
                eq_queue.push_back(eq);

                debug_assert_eq!(target_index.typ, ctr_index.typ);
            }

            /* Push the target equation when the target is a variable (Level) or a
             * constructor (bare global or constructor app), so impossible branches are detected
             * and variables are refined.
             * Skip stuck neutrals (NeutKind::RecFun and NeutKind::Match). */
            let can_unify_target = match &*target.val {
                ValKind::Neut { neut, .. } => match neut.as_ref() {
                    NeutKind::Level(_) | NeutKind::Global(_) => true,
                    NeutKind::App { fun, .. } => matches!(fun.as_ref(), NeutKind::Global(_)),
                    _ => false,
                },
                _ => false,
            };
            if can_unify_target {
                let eq = UnificationEq { lhs: target.val.clone(), rhs: ctr_val.clone(), t: target.typ.clone() };
                eq_queue.push_back(eq);
            }

            let branch_span = &branches[ctr_to_branch[ctr_i]].span;
            let unify_result = unify(ctx, eq_queue, *branch_span)?;

            match (unify_result, &body) {
                (UnifyResult::Success, Some(raw_body)) => {
                    let refined_expected = ctx.normalize_type(expected_typ);
                    let checked_body = ctx.check(raw_body, &refined_expected)?;

                    let expected_expr = refined_expected.read_back_type(ctx);
                    let typed_body = Typed::with_type(checked_body, expected_expr);
                    Ok(Branch::new(ctr_glob, field_types, typed_body))
                },
                (UnifyResult::Success, None) => Err(TypeError::no_branch_body(ctx, ctr_glob, *branch_span).into()),
                (UnifyResult::Impossible, Some(_)) => Err(TypeError::branch_impossible(ctx, ctr_glob, *branch_span).into()),
                (UnifyResult::Impossible, None) => Ok(Branch::never(ctr_glob, field_types))
            }
        })?;

        refined.push(refined_branch);
    }

    Ok(refined)
}

impl Ctx {
    pub fn check_match(&mut self, e: &Spanned<RawExpr>, t: &Val) -> Result<Expr, LofyError> {
        let RawExpr::Match { target, branches } = &**e else {
            unreachable!();
        };
        
        let Typed { inner, typ } = self.synth(target)?;
        let target_val = inner.eval(self.as_env());
        let target_typ_val = typ.eval(self.as_env());
        let target_typ_val = Type::new(target_typ_val.clone(), self.expect_uni(&target_typ_val));

        let family_info = extract_family(&mut *self, &target_typ_val.inner, target.span)?;

        /* Validate written branches and map them to data constructors */
        let ctr_to_branch = validate_branches(self, e.span, branches, family_info.global)?;
        
        let target_info = TargetInfo {
            val: target_val,
            typ: target_typ_val
        };

        let refined = refine_constructors(self, target_info, t, branches, &ctr_to_branch, &family_info)?;
        
        let res = Expr::Match { 
            target: Box::new(inner), 
            num_params: family_info.params.len(),
            typ: Box::new(t.read_back_type(self)),
            branches: refined
        };

        Ok(res)
    }
}

#[cfg(test)]
#[path = "./tests.rs"]
mod tests;
