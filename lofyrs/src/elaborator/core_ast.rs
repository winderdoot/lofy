//! The core expression tree that is produced by elaboration.
//! It is type checked and all parser symbols are replaced by De Brujin indices

use core::num;

use crate::elaborator::context::{Ctx, Env};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CoreExpr {
    /// De Brujin Index that is backed up by a value in the environment.
    /// Represents both global and local bindings.
    Ind(usize),
    PiType {
        domain: Box<CoreExpr>,
        range: Box<CoreExpr>
    },
    App {
        exp: Box<CoreExpr>,
        args: Vec<CoreExpr>
    },
    Lambda {
        num_args: usize,
        body: Box<CoreExpr>
    },
    /* Number of arguments includes the
     * recursive reference to itself */
    RecLambda {
        num_args: usize,
        body: Box<CoreExpr>
    },
    Match,
    Universe
}

pub trait ExprToString {
    fn to_string(&self, ctx: &mut Ctx) -> String;
}


impl ExprToString for CoreExpr {
    fn to_string(&self, ctx: &mut Ctx) -> String {
        fn to_string_inner(level: usize, e: &CoreExpr, ctx: &mut Ctx) -> String {
            match e {
                CoreExpr::Ind(i) => {
                    // Symbol was introduced by PiType/Lambda in a previous call `to_string_inner`
                    if *i < level {
                        format!("@{}", level - i - 1)
                    }
                    // It refers to something defined previously,
                    // at the scope from calling `to_string`
                    else {
                        ctx.name(*i).to_string()
                    }
                },
                CoreExpr::PiType { domain, range } => {
                    let domain = to_string_inner(level, domain, ctx);
                    let range = to_string_inner(level + 1, range, ctx);
                    // TODO: Print nested Pi types as a 'Fun(x, y, z, ..., X)'
                    format!("Fun(@{}: {}, {})", level, domain, range)
                },
                CoreExpr::App { exp, args } => {
                    let exp = to_string_inner(level, exp, ctx);
                    let args = args
                        .iter()
                        .map(|a| to_string_inner(level, a, ctx))
                        .collect::<Vec<_>>()
                        .join(", ");

                    format!("{exp}({args})")
                },
                CoreExpr::Lambda { num_args, body } => {
                    let mut stringified = "|".to_string();
                    for i in 0..*num_args {
                        stringified.push_str(&format!("@{}", level + i));
                        if i != *num_args - 1 {
                            stringified.push_str(", ")
                        }
                    }
                    stringified.push_str("|");
                    stringified.push_str(" { ");
                    stringified.push_str(&to_string_inner(level + num_args, body, ctx));
                    stringified.push_str(" }");
                    
                    stringified
                },
                CoreExpr::RecLambda { num_args, body } => {
                    // let mut stringified = "rec |".to_string();
                    // for i in 0..*num_args {
                    //     stringified.push_str(&format!("@{}", level + i));
                    //     if i != *num_args - 1 {
                    //         stringified.push_str(", ")
                    //     }
                    // }
                    // stringified.push_str("|");
                    // stringified.push_str(" { ");
                    // stringified.push_str(&to_string_inner(level + num_args, body, ctx));
                    // stringified.push_str(" }");
                    
                    // stringified

                    "rec".to_string()
                },
                CoreExpr::Match => todo!(),
                CoreExpr::Universe => "Type".to_string(),
            }
        } 

        to_string_inner(0, self, ctx)
    }
}
