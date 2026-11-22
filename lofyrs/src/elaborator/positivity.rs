use std::slice;

use crate::{
    elaborator::{
        checker::Typed,
        context::Ctx,
        data_types::{Constructor, Family, GlobalId},
        evaluation::{
            neut::{Neut, NeutKind},
            value::{RecFun, Val, ValKind},
        },
    },
    errors::{lofy::LofyError, r#type::TypeError},
    parsing::ast::DataDecl,
};

/// Checks strict positivity of all constructor fields and return indices for a family.
pub fn check_family_positivity(
    ctx: &mut Ctx,
    family: &Family,
    constrs: &[Constructor],
    decl: &DataDecl,
) -> Result<(), LofyError> {
    let target = family.base.global;
    let num_params = family.params.len();
    let mut errors: Vec<LofyError> = Vec::new();

    for (ctr, maker) in constrs.iter().zip(&decl.makers) {
        ctx.with_scope(|ctx| {
            let mut typ = ctr.base.typ.clone();
            for _ in 0..num_params {
                let ValKind::PiType { domain, range, .. } = &*typ else {
                    unreachable!("constructor type must start with family parameters");
                };
                let param = ctx.define_neut_fresh(domain.clone());
                typ = range.apply(slice::from_ref(&param));
            }

            for arg in &maker.args {
                let ValKind::PiType { domain, range, .. } = &*typ else {
                    unreachable!("constructor type must match declared fields");
                };
                if !check_strictly_positive(ctx, target, domain) {
                    errors.push(TypeError::non_strictly_positive(ctx, arg.typ.span, target).into());
                }
                let field = ctx.define_neut_fresh(domain.clone());
                typ = range.apply(slice::from_ref(&field));
            }

            if !conclusion_indices_clean(ctx, target, &typ, num_params) {
                let span = maker.range.as_ref().map(|r| r.span).unwrap_or(maker.span);
                errors.push(TypeError::non_strictly_positive(ctx, span, target).into());
            }
        });
    }

    match errors.len() {
        0 => Ok(()),
        1 => Err(errors.pop().unwrap()),
        _ => Err(LofyError::Many(errors)),
    }
}

fn check_strictly_positive(ctx: &mut Ctx, target: GlobalId, val: &Val) -> bool {
    match val.as_ref() {
        ValKind::Universe(_) => true,
        ValKind::PiType { domain, range, .. } => {
            if contains_global_in_type(ctx, target, domain) {
                return false;
            }
            ctx.with_scope(|ctx| {
                let arg = ctx.define_neut_fresh(domain.clone());
                let codomain = range.apply(slice::from_ref(&arg));
                check_strictly_positive(ctx, target, &codomain)
            })
        }
        ValKind::Neut { neut, .. } => check_neut_strictly_positive(ctx, target, neut),
        ValKind::Lambda(_) | ValKind::RecLambda { .. } => {
            unreachable!("constructor field type must be a type")
        }
    }
}

fn check_neut_strictly_positive(ctx: &mut Ctx, target: GlobalId, neut: &Neut) -> bool {
    match neut.as_ref() {
        NeutKind::Global(_) => true,
        NeutKind::App { fun, args } => match fun.as_ref() {
            NeutKind::Global(g) if *g == target => !has_occurrence_in_args(ctx, target, args),
            _ => !contains_global_in_neut(ctx, target, fun) && !has_occurrence_in_args(ctx, target, args),
        },
        NeutKind::Level(_) | NeutKind::RecFun(_) | NeutKind::Match { .. } => {
            !contains_global_in_neut(ctx, target, neut)
        }
    }
}

fn conclusion_indices_clean(
    ctx: &mut Ctx,
    target: GlobalId,
    conclusion: &Val,
    num_params: usize,
) -> bool {
    let ValKind::Neut { neut, .. } = conclusion.as_ref() else {
        unreachable!("constructor return type must be neutral");
    };
    match neut.as_ref() {
        NeutKind::Global(_) => true,
        NeutKind::App { args, .. } => !has_occurrence_in_args(ctx, target, &args[num_params..]),
        _ => unreachable!("constructor return type must apply the family"),
    }
}

fn has_occurrence_in_args(ctx: &mut Ctx, target: GlobalId, args: &[Typed<Val>]) -> bool {
    args.iter()
        .any(|arg| contains_global_in_val(ctx, target, &arg.inner, Some(&arg.typ.inner)))
}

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

fn contains_global_in_type(ctx: &mut Ctx, target: GlobalId, val: &Val) -> bool {
    contains_global_in_val(ctx, target, val, None)
}

fn contains_global_in_val(
    ctx: &mut Ctx,
    target: GlobalId,
    val: &Val,
    typ: Option<&Val>,
) -> bool {
    match val.as_ref() {
        ValKind::Universe(_) => false,
        ValKind::Neut { neut, .. } => contains_global_in_neut(ctx, target, neut),
        ValKind::PiType { domain, range, .. } => {
            if contains_global_in_type(ctx, target, domain) {
                return true;
            }
            ctx.with_scope(|ctx| {
                let arg = ctx.define_neut_fresh(domain.clone());
                let codomain = range.apply(slice::from_ref(&arg));
                contains_global_in_type(ctx, target, &codomain)
            })
        }
        ValKind::Lambda(closure) => {
            let typ = typ.expect("Lambda value must have a PiType");
            ctx.with_scope(|ctx| {
                let (fresh_args, body_typ) = fresh_args_from_pi(ctx, typ, closure.arg_num);
                let body_val = closure.apply(&fresh_args);
                contains_global_in_val(ctx, target, &body_val, Some(&body_typ))
            })
        }
        ValKind::RecLambda { rec, args } => {
            let mut cur_typ = rec.typ.clone();
            for arg in args.iter() {
                let ValKind::PiType { domain, range, .. } = &*cur_typ else {
                    panic!("Expected PiType while checking RecLambda args, found {:?}", cur_typ);
                };
                if contains_global_in_val(ctx, target, arg, Some(domain)) {
                    return true;
                }
                cur_typ = range.apply(slice::from_ref(arg));
            }
            contains_global_in_rec_fun(ctx, target, rec)
        }
    }
}

fn contains_global_in_rec_fun(ctx: &mut Ctx, target: GlobalId, rec: &RecFun) -> bool {
    if contains_global_in_type(ctx, target, &rec.typ) {
        return true;
    }
    ctx.with_scope(|ctx| {
        let self_neut = ctx.define_neut_fresh(rec.typ.clone());
        let (fresh_args, body_typ) = fresh_args_from_pi(ctx, &rec.typ, rec.closure.arg_num);
        let body_val = rec.closure.bind_front(self_neut).apply(&fresh_args);
        contains_global_in_val(ctx, target, &body_val, Some(&body_typ))
    })
}

fn contains_global_in_neut(ctx: &mut Ctx, target: GlobalId, neut: &Neut) -> bool {
    match neut.as_ref() {
        NeutKind::Global(g) => *g == target,
        // No unification variables are solved during data-declaration elaboration.
        NeutKind::Level(_) => false,
        NeutKind::RecFun(rec) => contains_global_in_rec_fun(ctx, target, rec),
        NeutKind::App { fun, args } => {
            contains_global_in_neut(ctx, target, fun) || has_occurrence_in_args(ctx, target, args)
        }
        NeutKind::Match {
            target: match_target,
            expected_type,
            branches,
            ..
        } => {
            if contains_global_in_neut(ctx, target, match_target)
                || contains_global_in_type(ctx, target, &expected_type.inner)
            {
                return true;
            }
            branches.iter().any(|branch| {
                ctx.with_scope(|ctx| {
                    let mut fields = Vec::with_capacity(branch.num_fields());
                    for i in 0..branch.num_fields() {
                        let field_typ = branch.eval_field_type_at(i, &fields);
                        if contains_global_in_type(ctx, target, &field_typ.inner) {
                            return true;
                        }
                        fields.push(ctx.define_neut_fresh(field_typ.inner));
                    }
                    match (branch.apply_body(&fields), branch.result_type(&fields)) {
                        (Some(body_val), Some(result_typ)) => {
                            contains_global_in_type(ctx, target, &result_typ.inner)
                                || contains_global_in_val(
                                    ctx,
                                    target,
                                    &body_val,
                                    Some(&result_typ.inner),
                                )
                        }
                        _ => false,
                    }
                })
            })
        }
    }
}
