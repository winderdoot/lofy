use chumsky::span::SimpleSpan;

use crate::{elaborator::{checker::type_checker::Typed, context::Ctx, data_types::GlobalId, evaluation::{neut::NeutKind, value::{Val, ValKind}}, read_back::ReadBackType}, errors::{lofy::LofyError, value::ValueError}};

pub struct FamilyInfo {
    pub global: GlobalId,
    pub params: Vec<Typed<Val>>,
    pub indices: Vec<Typed<Val>>
}

/// Verify that type `t` is a neutral application of a user type.
/// Evaluate the parameters and indices
pub fn extract_family(ctx: &mut Ctx, t: &Val, span: SimpleSpan) -> Result<FamilyInfo, LofyError> {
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