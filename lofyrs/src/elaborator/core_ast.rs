//! The core expression tree that is produced by elaboration.
//! It is type checked and all parser symbols are replaced by De Brujin indices

use itertools::Itertools;

use crate::elaborator::context::{CtxNames};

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
    fn to_string(&self, names: &CtxNames) -> String;
}


impl ExprToString for CoreExpr {
    fn to_string(&self, names: &CtxNames) -> String {
        fn to_string_inner(level: usize, e: &CoreExpr, names: &CtxNames) -> String {
            match e {
                CoreExpr::Ind(i) => {
                    // Symbol was introduced by PiType/Lambda in a previous call `to_string_inner`
                    if *i < level {
                        format!("@{}", level - i - 1)
                    }
                    // It refers to something defined previously,
                    // at the scope from calling `to_string`
                    else {
                        names.resolve(level, *i)
                    }
                },
                CoreExpr::PiType { domain, range } => {
                    let domain = to_string_inner(level, domain, names);
                    let range = to_string_inner(level + 1, range, names);
                    // TODO: Print nested Pi types as a 'Fun(x, y, z, ..., X)'
                    format!("Fun(@{}: {}, {})", level, domain, range)
                },
                CoreExpr::App { exp, args } => {
                    let exp = to_string_inner(level, exp, names);
                    let args = args
                        .iter()
                        .map(|a| to_string_inner(level, a, names))
                        .collect::<Vec<_>>()
                        .join(", ");

                    format!("{exp}({args})")
                },
                CoreExpr::Lambda { num_args, body } => {
                    let args = (0..*num_args).map(|i| { format!("@{}", level + i) }).join(", ");
                    let string_body = to_string_inner(level + num_args, body, names);
                    format!("|{args}| {{ {string_body} }}")
                },
                CoreExpr::RecLambda { num_args: _, body: _ } => {
                    "rec".to_string()
                },
                CoreExpr::Match => todo!(),
                CoreExpr::Universe => "Type".to_string(),
            }
        } 

        to_string_inner(0, self, names)
    }
}
