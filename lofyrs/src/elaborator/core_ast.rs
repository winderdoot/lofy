//! The core expression tree that is produced by elaboration.
//! It is type checked and all parser symbols are replaced by De Brujin indices

use crate::elaborator::checker::type_checker::{Type, Typed};
use crate::elaborator::context::{Ctx, LofyBuiltin};
use crate::elaborator::data_types::GlobalId;
use crate::{common::universe_id::UniId};

#[derive(Clone, Eq, Debug)]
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
    /// Represents a recursive function. The body of this lambda can be read back
    /// in the context `[captured.., self, args..]`, where `self` is refers to a copy of itself.
    /// Number of arguments represents only the base arguments of the lambda.
    RecLambda {
        num_args: usize,
        def_level: usize,
        typ: Box<Expr>,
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

impl PartialEq for Expr {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Expr::Ind(a), Expr::Ind(b)) => a == b,
            (Expr::PiType { domain: d1, range: r1 },
             Expr::PiType { domain: d2, range: r2 }) => {
                d1 == d2 && r1 == r2
            },
            (Expr::App { exp: e1, args: a1 },
             Expr::App { exp: e2, args: a2 }, ) => {
                e1 == e2 && a1 == a2
            },
            (Expr::Lambda { num_args: n1, body: b1 },
             Expr::Lambda { num_args: n2, body: b2 }, ) => {
                n1 == n2 && b1 == b2
            },
            (Expr::RecLambda { num_args: n1, def_level: l1, typ: t1, body: b1 },
             Expr::RecLambda { num_args: n2, def_level: l2, typ: t2, body: b2 }) => {
                /* The only special case: first compare the level (name)
                 * of the rec function. If different compare structure */
                l1 == l2 || (n1 == n2 && t1 == t2 && b1 == b2)
            },
            (Expr::Universe(a), Expr::Universe(b)) => a == b,
            (Expr::Let { bind: b1, body: e1 },
             Expr::Let { bind: b2, body: e2 }) => {
                b1 == b2 && e1 == e2
            },
            (Expr::Match { target: t1, num_params: p1, typ: ty1, branches: br1 },
             Expr::Match { target: t2, num_params: p2, typ: ty2, branches: br2 }) => {
                t1 == t2 && p1 == p2 && ty1 == ty2 && br1 == br2
            },
            _ => false,
        }
    }
}

/// Elaborated branch of a match expression
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Branch {
    pub constructor: GlobalId,
    /// Field types - constructor arguments (not counting family params).
    /// Each type `Expr` depends on the previous one
    pub field_types: Vec<Type<Expr>>,
    /// Body and refined result type in the context with all fields introduced.
    /// `None` for `never!` branches.
    pub body: Option<Typed<Expr>>,
}

impl Branch {
    pub fn never(global: GlobalId, field_types: Vec<Type<Expr>>) -> Self {
        Self {
            constructor: global,
            field_types,
            body: None
        }
    }

    pub fn new(global: GlobalId, field_types: Vec<Type<Expr>>, body: Typed<Expr>) -> Self {
        Self {
            constructor: global,
            field_types,
            body: Some(body)
        }
    }
}

pub trait ExprToString {
    fn to_string(&self, ctx: &mut Ctx) -> String;
}

impl ExprToString for Type<Expr> {
    fn to_string(&self, ctx: &mut Ctx) -> String {
        self.inner.to_string(ctx)
    }
}

impl ExprToString for Expr {
    fn to_string(&self, ctx: &mut Ctx) -> String {
        enum ToStringRes {
            Str(String),
            PiType {
                /// Types stringified
                args: Vec<String>,
                /// Range stringified
                range: String
            }
        }

        enum Local {
            SelfRef(usize),
            Var(usize)
        }

        impl Local {
            fn name(&self) -> String {
                match self {
                    Local::SelfRef(0) => "self".to_string(),
                    Local::SelfRef(n) => format!("self{n}"),
                    Local::Var(n) => format!("@{n}")
                }
            }
        }

        fn next_var(locals: &[Local]) -> usize {
            locals.iter().filter(|l| matches!(l, Local::Var(_))).count()
        }

        fn next_self(locals: &[Local]) -> usize {
            locals.iter().filter(|l| matches!(l, Local::SelfRef(_))).count()
        }

        fn to_string_inner_pitype(locals: &mut Vec<Local>, e: &Expr, ctx: &mut Ctx) -> ToStringRes {
            match e {
                Expr::PiType { domain, range } => {
                    let domain = to_string_inner(locals, &domain.inner, ctx);
                    locals.push(Local::Var(next_var(locals)));
                    let range = to_string_inner_pitype(locals, &range.inner, ctx);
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
                _ => ToStringRes::Str(to_string_inner(locals, e, ctx))
            }
        }

        fn to_string_inner(locals: &mut Vec<Local>, e: &Expr, ctx: &mut Ctx) -> String {
            if let Some(num) = exp_to_num(ctx, e, locals.len()) {
                return num;
            }
            match e {
                Expr::Ind(i) => {
                    // Symbol was introduced by PiType/Lambda/RecLambda in an enclosing call
                    // Retrieve it from the locals stack
                    if *i < locals.len() {
                        locals[locals.len() - i - 1].name()
                    }
                    // It refers to something defined previously,
                    // at the scope from calling `to_string`
                    else {
                        ctx.resolve_level(locals.len(), *i)
                    }
                },
                Expr::PiType { domain, range } => {
                    let level = next_var(locals);
                    let domain = to_string_inner(locals, &domain.inner, ctx);
                    locals.push(Local::Var(level));
                    let range = to_string_inner_pitype(locals, &range.inner, ctx);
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
                    let exp = to_string_inner(locals, exp, ctx);
                    let args = args
                        .iter()
                        .map(|a| to_string_inner(locals, a, ctx))
                        .collect::<Vec<_>>()
                        .join(", ");

                    format!("{exp}({args})")
                },
                Expr::Lambda { num_args, body } => {
                    let base_level = next_var(locals);
                    let mut arg_names = Vec::with_capacity(*num_args);
                    for i in 0..*num_args {
                        let local = Local::Var(base_level + i);
                        arg_names.push(local.name());
                        locals.push(local);
                    }
                    let args = arg_names.join(", ");
                    let string_body = to_string_inner(locals, body, ctx);
                    for _ in 0..*num_args {
                        locals.pop();
                    }
                    format!("|{args}| {{ {string_body} }}")
                },
                Expr::RecLambda { num_args, body, .. } => {
                    let base_level = next_var(locals);
                    let self_num = next_self(locals);
                    /* self reference is introduced before user arguments */
                    locals.push(Local::SelfRef(self_num));
                    let mut arg_names = Vec::with_capacity(*num_args);
                    for i in 0..*num_args {
                        let local = Local::Var(base_level + i);
                        arg_names.push(local.name());
                        locals.push(local);
                    }
                    let args = arg_names.join(", ");
                    let string_body = to_string_inner(locals, body, ctx);
                    let to_keep = locals.len() - num_args - 1;
                    locals.truncate(to_keep);
                    format!("|{args}| {{ {string_body} }}")
                },
                Expr::Match { target, num_params: _, typ: _, branches } => {
                    let target_str = to_string_inner(locals, target, ctx);
                    if branches.is_empty() {
                        return format!("match {} {{}}", target_str);
                    }
                    let mut result = format!("match {} {{ ", target_str);
                    for (i, branch) in branches.iter().enumerate() {
                        let num_fields = branch.field_types.len();
                        let dt_name = ctx.resolve_global(branch.constructor);
                        let base = locals.len();
                        let label_base = next_var(locals);
                        let dt_str = if num_fields == 0 {
                            dt_name
                        } else {
                            let mut field_names = Vec::with_capacity(num_fields);
                            for i in 0..num_fields {
                                let local = Local::Var(label_base + i);
                                field_names.push(local.name());
                                locals.push(local);
                            }
                            let fields_str = field_names.join(", ");
                            format!("{dt_name}({fields_str})")
                        };
                        let body_str = branch.body
                            .as_ref()
                            .map(|body| to_string_inner(locals, &body.inner, ctx))
                            .unwrap_or("never!".to_string());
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
                    let level = next_var(locals);
                    let string_bind = to_string_inner(locals, bind, ctx);
                    locals.push(Local::Var(level));
                    let string_body = to_string_inner(locals, body, ctx);
                    locals.pop();
                    format!("@{level} = {string_bind}; {string_body}")
                },
            }
        } 

        let mut locals: Vec<Local> = Vec::new();
        to_string_inner(&mut locals, self, ctx)
    }
}

fn exp_to_num(ctx: &Ctx, e: &Expr, locals_len: usize) -> Option<String> {
    let z_sym = ctx.builtin_to_sym(&LofyBuiltin::Zero);
    let z_ind = ctx.sym_to_ind(z_sym)? + locals_len;
    match e {
        Expr::Ind(i) => {
            if z_ind == *i {
                Some("0".to_string())
            } else {
                None
            }
        },
        Expr::App { exp, args } => {
            let s_sym = ctx.builtin_to_sym(&LofyBuiltin::Succ);
            let s_ind = ctx.sym_to_ind(s_sym)? + locals_len;

            if let Expr::Ind(rator_ind) = exp.as_ref() && *rator_ind == s_ind  {
                let mut num = 1;
                let mut inner_num = &args[0];
                while let Expr::App { exp, args } = inner_num 
                    && let Expr::Ind(rator_ind) = exp.as_ref() 
                    && *rator_ind == s_ind 
                {
                    inner_num = &args[0];
                    num += 1;
                }
                if let Expr::Ind(i) = inner_num && *i == z_ind {
                    Some(num.to_string())
                } else {
                    None
                }
            } else {
                None
            }
        },
        _ => None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_string_let_inside_rec_lambda_offsets_label() {
        let mut ctx = Ctx::default();
        // Inside RecLambda(1): stack is [self (1), @0 (0)]
        // Inside Let: stack is [self (2), @0 (1), @1 (0)]
        let expr = Expr::RecLambda {
            num_args: 1,
            def_level: 0,
            typ: Box::new(Expr::Universe(UniId::ZERO)),
            body: Box::new(Expr::Let {
                bind: Box::new(Expr::Ind(0)),
                body: Box::new(Expr::App {
                    exp: Box::new(Expr::Ind(2)),
                    args: vec![Expr::Ind(0)],
                }),
            }),
        };
        assert_eq!(expr.to_string(&mut ctx), "|@0| { @1 = @0; self(@1) }");
    }

    #[test]
    fn to_string_nested_rec_lambda_names_self_and_self1() {
        let mut ctx = Ctx::default();
        // Outer RecLambda(1) pushes self (3), @0 (2)
        // Inner RecLambda(1) pushes self1 (1), @1 (0)
        // Body: self(self1(@1), @0) -> App(Ind(3), [App(Ind(1), [Ind(0)]), Ind(2)])
        let expr = Expr::RecLambda {
            num_args: 1,
            def_level: 0,
            typ: Box::new(Expr::Universe(UniId::ZERO)),
            body: Box::new(Expr::RecLambda {
                num_args: 1,
                def_level: 0,
                typ: Box::new(Expr::Universe(UniId::ZERO)),
                body: Box::new(Expr::App {
                    exp: Box::new(Expr::Ind(3)),
                    args: vec![
                        Expr::App {
                            exp: Box::new(Expr::Ind(1)),
                            args: vec![Expr::Ind(0)],
                        },
                        Expr::Ind(2),
                    ],
                }),
            }),
        };
        assert_eq!(expr.to_string(&mut ctx), "|@0| { |@1| { self(self1(@1), @0) } }");
    }

    #[test]
    fn rec_lambda_eq_matches_same_def_level_first() {
        let a = Expr::RecLambda {
            num_args: 1,
            def_level: 3,
            typ: Box::new(Expr::Universe(UniId::ZERO)),
            body: Box::new(Expr::Ind(0)),
        };
        let b = Expr::RecLambda {
            num_args: 2,
            def_level: 3,
            typ: Box::new(Expr::Universe(UniId::ONE)),
            body: Box::new(Expr::Ind(1)),
        };
        assert_eq!(a, b);
    }

    #[test]
    fn rec_lambda_eq_compares_fields_when_def_level_differs() {
        let a = Expr::RecLambda {
            num_args: 1,
            def_level: 2,
            typ: Box::new(Expr::Universe(UniId::ZERO)),
            body: Box::new(Expr::Ind(0)),
        };
        let same_fields_diff_level = Expr::RecLambda {
            num_args: 1,
            def_level: 5,
            typ: Box::new(Expr::Universe(UniId::ZERO)),
            body: Box::new(Expr::Ind(0)),
        };
        let diff_body_diff_level = Expr::RecLambda {
            num_args: 1,
            def_level: 5,
            typ: Box::new(Expr::Universe(UniId::ZERO)),
            body: Box::new(Expr::Ind(1)),
        };
        assert_eq!(a, same_fields_diff_level);
        assert_ne!(a, diff_body_diff_level);
    }

    #[test]
    fn exp_to_num_formats_numerals_and_ignores_non_numerals() {
        let mut ctx = Ctx::default();
        ctx.load_str("data Nat { Z, S(n: Nat) } data Bool { true, false }")
            .unwrap();

        let z_sym = ctx.interner.get_or_intern("Z");
        let s_sym = ctx.interner.get_or_intern("S");
        let true_sym = ctx.interner.get_or_intern("true");
        let z_ind = ctx.sym_to_ind(z_sym).unwrap();
        let s_ind = ctx.sym_to_ind(s_sym).unwrap();
        let true_ind = ctx.sym_to_ind(true_sym).unwrap();

        // Z -> "0"
        assert_eq!(exp_to_num(&ctx, &Expr::Ind(z_ind), 0), Some("0".to_string()));
        // S(S(Z)) -> "2"
        let two = Expr::App {
            exp: Box::new(Expr::Ind(s_ind)),
            args: vec![Expr::App {
                exp: Box::new(Expr::Ind(s_ind)),
                args: vec![Expr::Ind(z_ind)],
            }],
        };
        assert_eq!(exp_to_num(&ctx, &two, 0), Some("2".to_string()));
        // Non-Nat Ind -> None
        assert_eq!(exp_to_num(&ctx, &Expr::Ind(true_ind), 0), None);
        // S(f(Z)) where f != S -> None (must not miscount as "2")
        let s_of_f_z = Expr::App {
            exp: Box::new(Expr::Ind(s_ind)),
            args: vec![Expr::App {
                exp: Box::new(Expr::Ind(true_ind)),
                args: vec![Expr::Ind(z_ind)],
            }],
        };
        assert_eq!(exp_to_num(&ctx, &s_of_f_z, 0), None);
        // S((match ...)(Z)) where inner callee is not Expr::Ind -> None (must not panic)
        let s_of_match_app = Expr::App {
            exp: Box::new(Expr::Ind(s_ind)),
            args: vec![Expr::App {
                exp: Box::new(Expr::Match {
                    target: Box::new(Expr::Ind(true_ind)),
                    num_params: 0,
                    typ: Box::new(Type::new(Expr::Universe(UniId::ZERO), UniId::ONE)),
                    branches: vec![],
                }),
                args: vec![Expr::Ind(z_ind)],
            }],
        };
        assert_eq!(exp_to_num(&ctx, &s_of_match_app, 0), None);
    }
}