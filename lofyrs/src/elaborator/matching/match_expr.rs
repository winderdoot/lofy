use std::collections::{HashMap, VecDeque};
use std::ops::Deref;
use std::rc::Rc;

use chumsky::span::{SimpleSpan, Spanned};

use crate::elaborator::checker::type_checker::{Type, TypeChecker, Typed};
use crate::elaborator::core_ast::{Branch};
use crate::elaborator::data_types::GlobalId;
use crate::elaborator::evaluation::neut::{Neut, NeutKind, NeutMaker};
use crate::elaborator::evaluation::value::{ValKind, ValMaker};
use crate::elaborator::matching::family_info::{FamilyInfo, extract_family};
use crate::elaborator::matching::unifying::{UnificationEq, UnifyResult, unify};
use crate::elaborator::read_back::{ReadBackType};
use crate::errors::lofy::LofyError;
use crate::errors::r#type::TypeError;
use crate::parsing::ast::{MatchBranch, RawExpr, UntypedArg};
use crate::elaborator::evaluation::{eval::Eval, value::Val};
use crate::elaborator::{context::Ctx, core_ast::Expr};

struct TargetInfo {
    val: Val,
    typ: Type<Val>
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
