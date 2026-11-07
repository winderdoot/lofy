//! The core expression tree that is produced by elaboration.
//! It is type checked and all parser symbols are replaced by De Brujin indices

use crate::elaborator::context::{CtxNames};
use crate::elaborator::data_types::GlobalId;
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
    Universe(UniId),
    Let {
        bind: Box<Expr>,
        body: Box<Expr>
    },
    Match {
        target: Box<Expr>,
        /// Number of family parameters. Skip them to get to fields
        num_params: usize,
        /// The return type of the whole match, to be read back in the same
        /// context as the match expression itself.
        typ: Box<Type<Expr>>,
        /// All reachable constructors, in declaration order.
        branches: Vec<Branch>,
    }
}

/// Elaborated branch of a match expression
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Branch {
    pub constructor: GlobalId,
    /// Field types - constructor arguments (not counting family params).
    /// Each type `Expr` depends on the previous one
    pub field_types: Vec<Type<Expr>>,
    /// Body and refined result type in the context with all fields introduced
    pub body: Expr,
    pub typ: Type<Expr>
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

        fn to_string_inner_pitype(locals: &mut Vec<String>, e: &Expr, names: &CtxNames) -> ToStringRes {
            match e {
                Expr::PiType { domain, range } => {
                    let domain = to_string_inner(locals, &domain.inner, names);
                    let param_name = format!("@{}", locals.len());
                    locals.push(param_name);
                    let range = to_string_inner_pitype(locals, &range.inner, names);
                    locals.pop();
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
                _ => ToStringRes::Str(to_string_inner(locals, e, names))
            }
        }

        fn to_string_inner(locals: &mut Vec<String>, e: &Expr, names: &CtxNames) -> String {
            match e {
                Expr::Ind(i) => {
                    // Symbol was introduced by PiType/Lambda/RecLambda in an enclosing call
                    // Retrieve it from the locals stack
                    if *i < locals.len() {
                        locals[locals.len() - i - 1].clone()
                    }
                    // It refers to something defined previously,
                    // at the scope from calling `to_string`
                    else {
                        names.resolve(locals.len(), *i)
                    }
                },
                Expr::PiType { domain, range } => {
                    let level = locals.len();
                    let domain = to_string_inner(locals, &domain.inner, names);
                    locals.push(format!("@{}", level));
                    let range = to_string_inner_pitype(locals, &range.inner, names);
                    locals.pop();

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
                    let exp = to_string_inner(locals, exp, names);
                    let args = args
                        .iter()
                        .map(|a| to_string_inner(locals, a, names))
                        .collect::<Vec<_>>()
                        .join(", ");

                    format!("{exp}({args})")
                },
                Expr::Lambda { num_args, body } => {
                    let base_level = locals.len();
                    let mut arg_names = Vec::with_capacity(*num_args);
                    for i in 0..*num_args {
                        let name = format!("@{}", base_level + i);
                        locals.push(name.clone());
                        arg_names.push(name);
                    }
                    let args = arg_names.join(", ");
                    let string_body = to_string_inner(locals, body, names);
                    for _ in 0..*num_args {
                        locals.pop();
                    }
                    format!("|{args}| {{ {string_body} }}")
                },
                Expr::RecLambda { num_args, body } => {
                    let base_level = locals.len();
                    /* self reference is introduced before user arguments */
                    locals.push("self".to_string());
                    let mut arg_names = Vec::with_capacity(*num_args);
                    for i in 0..*num_args {
                        let name = format!("@{}", base_level + i);
                        locals.push(name.clone());
                        arg_names.push(name);
                    }
                    let args = arg_names.join(", ");
                    let string_body = to_string_inner(locals, body, names);
                    let to_keep = locals.len() - num_args - 1;
                    locals.truncate(to_keep);
                    format!("|{args}| {{ {string_body} }}")
                },
                Expr::Match { target, num_params: _, typ: _, branches } => {
                    let target_str = to_string_inner(locals, target, names);
                    if branches.is_empty() {
                        return format!("match {} {{}}", target_str);
                    }
                    let mut result = format!("match {} {{ ", target_str);
                    for (i, branch) in branches.iter().enumerate() {
                        let num_fields = branch.field_types.len();
                        let dt_name = names.global(branch.constructor);
                        let base = locals.len();
                        let dt_str = if num_fields == 0 {
                            dt_name
                        } else {
                            let mut field_names = Vec::with_capacity(num_fields);
                            for i in 0..num_fields {
                                let name = format!("@{}", base + i);
                                locals.push(name.clone());
                                field_names.push(name);
                            }
                            let fields_str = field_names.join(", ");
                            format!("{dt_name}({fields_str})")
                        };
                        let body_str = to_string_inner(locals, &branch.body, names);
                        locals.truncate(base);
                        result.push_str(&format!("{dt_str} => {}", body_str));
                        if i != branches.len() - 1 {
                            result.push_str(", ");
                        }
                    }
                    result.push('}');
                    result
                },
                Expr::Universe(id) => {
                    if *id == UniId::ZERO {
                        "Type".to_string()
                    } else {
                        format!("Type({})", *id)
                    }
                },
                Expr::Let { bind, body } => {
                    let level = locals.len();
                    let string_bind = to_string_inner(locals, bind, names);
                    locals.push("@{level}".to_string());
                    let string_body = to_string_inner(locals, body, names);
                    locals.pop();
                    format!("@{level} = {string_bind}; {string_body}")
                },
            }
        } 

        let mut locals = Vec::new();
        to_string_inner(&mut locals, self, names)
    }
}