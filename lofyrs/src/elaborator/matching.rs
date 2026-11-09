use std::collections::HashMap;

use chumsky::span::{SimpleSpan, Spanned};

use crate::elaborator::checker::{TypeChecker, Typed};
use crate::elaborator::data_types::GlobalId;
use crate::elaborator::evaluation::neut::NeutKind;
use crate::elaborator::evaluation::value::ValKind;
use crate::elaborator::read_back::ReadBackType;
use crate::errors::lofy::LofyError;
use crate::errors::r#type::TypeError;
use crate::errors::value::ValueError;
use crate::parsing::ast::{MatchBranch, RawExpr};
use crate::elaborator::evaluation::{eval::Eval, value::Val};
use crate::elaborator::{context::Ctx, core_ast::Expr};

struct FamilyInfo {
    global: GlobalId,
    params: Vec<Typed<Val>>,
    indices: Vec<Typed<Val>>
}

struct ConstructorInfo {
    global: GlobalId,
    args: Vec<Typed<Val>>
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
                panic!("Assert failed!")
            };
            if !family.params.is_empty() || !family.indices.is_empty() {
                panic!("Assert failed!")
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
                panic!("Assert failed!")
            };

            let num_params = family.params.len();
            let num_indices = family.indices.len();
            if args.len() != num_params + num_indices {
                panic!("Assert failed")
            }

            let params = args[..num_params]
                .iter()
                .map(|a| a.clone())
                .collect();

            let indices = args[num_params..]
                .iter()
                .map(|a| a.clone())
                .collect();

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

/// Verifies that user has provided all constructors of the family. Returns a `Vec<GlobalId>` of the constructors not marked as "never!".
fn validate_branches(
    ctx: &mut Ctx, 
    written: &Vec<Spanned<MatchBranch>>, 
    family_id: GlobalId
) -> Result<Vec<GlobalId>, LofyError> {
    let family = ctx.globals.families.get(&family_id).unwrap();
    let family_constrs = &family.constructors;
    let mut visited = family_constrs
        .iter()
        .map(|g| -> (GlobalId, Option<SimpleSpan>) { (*g, None) })
        .collect::<HashMap<_, _>>();

    for branch in written {
        let Some(glob) = ctx.globals.sym_to_global.get(&branch.name) else {
            panic!("TODO: Can this happen?")
        };

        if !visited.contains_key(glob) {
            return Err(TypeError::constructor_not_in_family(
                ctx,
                branch.name.span,
                &branch.name.inner,
                family_id,
            )
            .into())
        }

        if let Some(Some(span)) = visited.insert(*glob, Some(branch.name.span)) {
            return Err(TypeError::duplicate_branch(span, branch.span).into())
        }

        let num_fields = ctx.globals.constructors[glob].num_fields;
        let branch_args_num = branch.args.len();
        if branch_args_num != num_fields {
            return Err(TypeError::invalid_args_num_4_constructor(
                branch.span,
                num_fields,
                branch_args_num,
            )
            .into())
        }
    }

    Ok(visited.iter()
        .filter_map(|(g, opt)| -> Option<GlobalId> { 
            match opt {
                Some(_) => Some(*g),
                None => None,
            }
        }).collect()
    )
}

impl Ctx {
    pub fn check_match(&mut self, e: &Spanned<RawExpr>, t: &Val) -> Result<Expr, LofyError> {
        let RawExpr::Match { target, branches } = &**e else {
            unreachable!();
        };
        
        let Typed { inner, typ } = self.synth(target)?;
        let target_val = inner.eval(self.as_env());
        let target_typ_val = typ.eval(self.as_env());

        let family_info = extract_family(&mut *self, &target_typ_val, target.span)?;

        let ValKind::Neut { neut, .. } = &*target_val else {
            return Err(TypeError::invalid_match_target(target.span).into());
        };

        let target_level = match neut.as_ref() {
            NeutKind::Level(level) => *level,
            _ => return Err(TypeError::invalid_match_target(target.span).into()),
        };

        /* Validate written branches */
        let found_branches = validate_branches(self, branches, family_info.global);

        todo!()
    } 
}