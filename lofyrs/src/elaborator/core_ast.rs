//! The core expression tree that is produced by elaboration.
//! It is type checked and all parser symbols are replaced by De Brujin indices

use itertools::Itertools;

use crate::elaborator::context::{CtxNames};
use crate::{common::universe_id::UniId, elaborator::{checker::{ExtractUni, Type}, context::Ctx}};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Expr {
    /// De Brujin Index that is backed up by a value in the environment.
    /// Represents both global and local bindings.
    Ind(usize),
    PiType {
        domain: Box<Type<Expr>>,
        range: Box<Type<Expr>>
    },
    App {
        exp: Box<Expr>,
        args: Vec<Expr>
    },
    Lambda {
        num_args: usize,
        body: Box<Expr>
    },
    /* Number of arguments includes the
     * recursive reference to itself */
    RecLambda {
        num_args: usize,
        body: Box<Expr>
    },
    Match,
    Universe(UniId)
}

// impl ExtractUni for Expr {
//     fn uni_id(&self) -> UniId {
//         let Expr::Universe(i) = self else {
//             panic!("Should never fail");
//         };
//         *i
//     }
// }

impl ExtractUni for Type<Expr> {
    fn extract_id(&self) -> UniId {
        let Expr::Universe(i) = self.inner else {
            panic!("Should never fail");
        };
        i
    }
}

pub trait ExprToString {
    fn to_string(&self, names: &CtxNames) -> String;
}

impl ExprToString for Type<Expr> {
    fn to_string(&self, names: &CtxNames) -> String {
        self.inner.to_string(names)
    }
}

impl ExprToString for Expr {
    fn to_string(&self, names: &CtxNames) -> String {
        fn to_string_inner(level: usize, e: &Expr, names: &CtxNames) -> String {
            match e {
                Expr::Ind(i) => {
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
                Expr::PiType { domain, range } => {
                    let domain = to_string_inner(level, &domain.inner, names);
                    let range = to_string_inner(level + 1, &range.inner, names);
                    // TODO: Print nested Pi types as a 'Fun(x, y, z, ..., X)'
                    format!("Fun(@{}: {}, {})", level, domain, range)
                },
                Expr::App { exp, args } => {
                    let exp = to_string_inner(level, exp, names);
                    let args = args
                        .iter()
                        .map(|a| to_string_inner(level, a, names))
                        .collect::<Vec<_>>()
                        .join(", ");

                    format!("{exp}({args})")
                },
                Expr::Lambda { num_args, body } => {
                    let args = (0..*num_args).map(|i| { format!("@{}", level + i) }).join(", ");
                    let string_body = to_string_inner(level + num_args, body, names);
                    format!("|{args}| {{ {string_body} }}")
                },
                Expr::RecLambda { num_args: _, body: _ } => {
                    "rec".to_string()
                },
                Expr::Match => todo!(),
                Expr::Universe(id) => {
                    if *id == UniId::ZERO {
                        "Type".to_string()
                    } else {
                        format!("Type({})", *id)
                    }
                },
            }
        } 

        to_string_inner(0, self, names)
    }
}
