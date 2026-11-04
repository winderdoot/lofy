//! The core expression tree that is produced by elaboration.
//! It is type checked and all parser symbols are replaced by De Brujin indices

use itertools::Itertools;

use crate::elaborator::context::{CtxNames};
use crate::{common::universe_id::UniId, elaborator::{checker::{ExtractUni, Type}}};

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
        enum ToStringRes {
            Str(String),
            PiType {
                /// Types stringified
                args: Vec<String>,
                /// Range stringified
                range: String
            }
        }

        fn to_string_inner_pitype(level: usize, e: &Expr, names: &CtxNames) -> ToStringRes {
            match e {
                Expr::PiType { domain, range } => {
                    let domain = to_string_inner(level, &domain.inner, names);
                    let range = to_string_inner_pitype(level + 1, &range.inner, names);
                    match range {
                        ToStringRes::Str(range) => {
                            ToStringRes::PiType { args: vec![domain], range }
                        },
                        ToStringRes::PiType { args, range } => {
                            let mut new_args = Vec::with_capacity(args.len() + 1);
                            new_args.push(domain);
                            new_args.extend(args);
                            ToStringRes::PiType { args: new_args, range }
                        },
                    }
                },
                _ => ToStringRes::Str(to_string_inner(level, e, names))
            }
        }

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
                    let range = to_string_inner_pitype(level + 1, &range.inner, names);

                    match range {
                        ToStringRes::Str(range) => {
                            format!("Fun(@{}: {}, {})", level, domain, range)
                        },
                        ToStringRes::PiType { args, range } => {
                            let mut res = format!("Fun(@{}: {}, ", level, domain);
                            for (i, arg) in args.iter().enumerate() {
                                res.push_str(&format!("@{}: {}, ", level + i + 1, arg));
                            }
                            res.push_str(&format!("{range})"));
                            res
                        }
                    }
                    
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