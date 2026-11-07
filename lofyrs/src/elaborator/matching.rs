use chumsky::span::{SimpleSpan, Spanned};

use crate::elaborator::checker::{TypeChecker, Typed};
use crate::elaborator::data_types::GlobalId;
use crate::elaborator::evaluation::neut::NeutKind;
use crate::elaborator::evaluation::value::ValKind;
use crate::elaborator::read_back::ReadBackType;
use crate::parsing::ast::RawExpr;
use crate::elaborator::evaluation::{eval::Eval, value::Val};
use crate::elaborator::{context::Ctx, core_ast::Expr, errors::*};

struct FamilyInfo {
    global: GlobalId,
    params: Vec<Typed<Val>>,
    indices: Vec<Typed<Val>>
}

struct ConstructorInfo {
    global: GlobalId,
    args: Vec<Typed<Val>>
}

fn extract_constructor(ctx: &mut Ctx, v: &Val, span: SimpleSpan) -> Result<ConstructorInfo, LofyError> {
    let error = TypeError::InvalidMatchTarget {
        span,
        names: ctx.get_names(),
    }.into();

    let ValKind::Neut { neut, .. } = &**v else {
        return Err(error);
    };

    match neut.as_ref() {
        NeutKind::Global(g) if ctx.globals.constructors.contains_key(g) => {
            Ok(ConstructorInfo {
                global: *g,
                args: vec![],
            })
        },
        NeutKind::App { fun, args } => {
            let NeutKind::Global(g) = &**fun else {
                return Err(error);
            };
            if !ctx.globals.constructors.contains_key(g) {
                return Err(error);
            }
            Ok(ConstructorInfo {
                global: *g,
                args: args.iter().cloned().collect(),
            })
        },
        _ => Err(error),
    }
}

/// Verify that type `t` is a neutral application of a user type.
/// Evaluate the parameters and indices
fn extract_family(ctx: &mut Ctx, t: &Val, span: SimpleSpan) -> Result<FamilyInfo, LofyError> {
    let expected_user_type = ValueError::ExpectedStr {
        span,
        expected: "An expression with a user defined type".to_string(),
        got: t.read_back_type(ctx).inner,
        names: ctx.get_names() 
    };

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

enum MatchTarget {
    Variable(usize),
    Constructor(ConstructorInfo)
}

impl Ctx {
    pub fn check_match(&mut self, e: &Spanned<RawExpr>, t: &Val) -> Result<Expr, LofyError> {
        let RawExpr::Match { target, branches: _branches } = &**e else {
            unreachable!();
        };
        
        let Typed { inner, typ } = self.synth(target)?;
        let target_val = inner.eval(self.as_env());
        let target_typ_val = typ.eval(self.as_env());

        let family_info = extract_family(&mut *self, &target_typ_val, target.span)?;

        let ValKind::Neut { neut, .. } = &*target_val else {
            return Err(TypeError::InvalidMatchTarget {
                span: target.span,
                names: self.get_names(),
            }.into());
        };

        let match_target = match neut.as_ref() {
            NeutKind::Level(level) => MatchTarget::Variable(*level),
            _ => {
                let info = extract_constructor(&mut *self, &target_val, target.span)?;
                let constr = &self.globals.constructors[&info.global];
                if constr.family != family_info.global {
                    return Err(TypeError::InvalidMatchTarget {
                        span: target.span,
                        names: self.get_names(),
                    }.into());
                }
                MatchTarget::Constructor(info)
            }
        };

        /* TODO: Check if extract_uni(t) <= universe level of the family */

        /* Then the rest of the algorithm... */

        todo!()
    } 
}