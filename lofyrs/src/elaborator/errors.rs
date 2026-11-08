use std::io;

use chumsky::{span::SimpleSpan};
use thiserror::Error;

use crate::{common::interner::Symbol, elaborator::{checker::Type, context::{Ctx, CtxNames}, core_ast::{Expr, ExprToString}, data_types::GlobalId, evaluation::value::Val, read_back::ReadBackType}, parsing::errors::ParsingError};

pub trait ErrorMessage {
    fn msg(&self, ctx: &mut Ctx) -> String;
}

#[derive(Error, Debug, Clone)]
pub enum SemanticError {
    #[error("Symbol '{symbol}' already defined")]
    NameCollision {
        symbol: Symbol,
        first_use: Option<SimpleSpan>,
        second_use: Option<SimpleSpan>
    },
    #[error("Symbol '{symbol}' is not defined")]
    UndefinedSymbol {
        symbol: Symbol,
        use_at: Option<SimpleSpan>
    },
    #[error("Found cyclic dependency in symbol definitions")]
    CyclicDependency {
        symbols: Vec<Symbol>,
        spans: Vec<SimpleSpan>
    }
}

impl ErrorMessage for SemanticError {
    fn msg(&self, ctx: &mut Ctx) -> String {
        let mut msg = "Semantic error: ".to_string();
        
        let postfix = match self {
            SemanticError::NameCollision { symbol, first_use: _, second_use: _ } => {
                format!("Symbol '{}' is already defined", ctx.interner.resolve(symbol))
            },
            SemanticError::UndefinedSymbol { symbol, use_at: _ } => {
                format!("Symbol '{}' is not defined", ctx.interner.resolve(symbol))
            },
            SemanticError::CyclicDependency { symbols, spans: _ } => {
                let mut msg = "Cyclic dependency found:\n".to_string();
                for s in symbols {
                    msg.push_str(" -> ");
                    msg.push_str(ctx.interner.resolve(s));
                }
                msg.push_str(ctx.interner.resolve(&symbols[0]));

                msg
            }
        };

        msg.push_str(&postfix);
        
        msg
    }
}

#[derive(Error, Debug)]
pub enum TypeError {
    #[error("Expression has type 'got', when 'expected' was expected")]
    ExpectedExpr {
        names: CtxNames,
        span: SimpleSpan,
        expected: Type<Expr>,
        got: Type<Expr>
    },
    #[error("Data type has indices that need to be provided. Can't deduce the type returned by this data constructor.")]
    DataConstructorReturnTypeMissing {
        span: SimpleSpan,
        names: CtxNames
    },
    #[error("Expression 'span' was expected to be a type")]
    ExpectedType {
        span: SimpleSpan,
        names: CtxNames
    },
    #[error("Too many arguments supplied at once")]
    TooManyArguments {
        span: SimpleSpan,
        expected: usize
    },
    #[error("Can't deduce the typ of 'span'. Consider adding a type annotation")]
    MissingTypeHint {
        span: SimpleSpan
    },
    #[error("Match target must be a variable or constructor application")]
    InvalidMatchTarget {
        span: SimpleSpan,
        names: CtxNames
    },
    #[error("Constructor in match branch is not of target family")]
    ConstructorNotInFamily {
        span: SimpleSpan,
        names: CtxNames,
        target_family: GlobalId
    },
    #[error("Two branches with the same contructor")]
    DuplicateBranch {
        span_first: SimpleSpan,
        span_duplicate: SimpleSpan
    },
    #[error("Invalid number of arguments for contructor, expected: {expected}, got: {got}")]
    InvalidArgsNum4Constructor {
        span: SimpleSpan,
        expected: usize,
        got: usize
    }
}

impl ErrorMessage for TypeError {
    // TODO: delete _ctx. All errors that don't use their fields should be handled via their to string message
    fn msg(&self, _ctx: &mut Ctx) -> String {
        let pref = "Type error:".to_string();

        match self {
            TypeError::ExpectedExpr { span: _, expected, got, names } => {
                format!("Expected {}, got {}", expected.to_string(names), got.to_string(names))
            },
            //TypeError::ExpectedStr { span, expected, got } => todo!(),
            TypeError::DataConstructorReturnTypeMissing { span: _, names: _ } => {
                "Data contructor missing return type".to_string()
            },
            TypeError::ExpectedType { span: _ , names: _} => {
                format!("{pref} Expected a type here")
            }
            TypeError::TooManyArguments { span: _, expected } => {
                format!("Too many arguments supplied at once, expected up to {} arguments", expected)
            },
            TypeError::MissingTypeHint { span: _ } => {
                format!("Can't deduce the type of the expression. Add a type annotation")
            },
            TypeError::InvalidMatchTarget { span: _, names: _ } => {
                format!("{pref} Match target must be a variable or constructor application")
            },
            TypeError::ConstructorNotInFamily { span: _, names, target_family } => {
                format!("Branch contructor does not belong to target type family; type family: {}", 
                    names.global(*target_family))
            },
            TypeError::DuplicateBranch { span_first: _, span_duplicate: _ } => {
                format!("{self}")
            },
            TypeError::InvalidArgsNum4Constructor { span, expected, got } => format!("{self}"),
        }
    }
}

#[derive(Error, Debug)]
pub enum ValueError {
    /* This error needs a custom message that cannot be constructed via 'Display' */
    // #[error("Expression has value 'got', when 'expected' was expected")]
    // ExpectedExpr {
    //     span: SimpleSpan,
    //     expected: CoreExpr,
    //     got: CoreExpr,
    // },
    #[error("Expression has value 'got', when 'expected' was expected")]
    ExpectedStr {
        span: SimpleSpan,
        expected: String,
        got: Expr,
        names: CtxNames
    },
    // #[error("Data type has indices that need to be provided. Can't deduce the type returned by this data constructor.")]
    // DataMakerReturnTypeMissing {
    //     whole: SimpleSpan,
    //     type_constr: SimpleSpan,
    //     data_constr: SimpleSpan
    // },
    #[error("Expected a function (value of type Fun), but found 'found'")]
    ExpectedFun {
        span: SimpleSpan,
        found_typ: Val,
        names: CtxNames
    }
}

impl ErrorMessage for ValueError {
    fn msg(&self, ctx: &mut Ctx) -> String {
        let pref = "Value error:".to_string();

        match self {
            //ValueError::ExpectedExpr { span, expected, got } => todo!(),
            ValueError::ExpectedStr { span: _, expected, got, names } => {
                format!("Expected {} but got '{}'", expected, got.to_string(names))
            },
            //ValueError::DataMakerReturnTypeMissing { whole, type_constr, data_constr } => todo!(),
            ValueError::ExpectedFun { span: _, found_typ: found, names } => {
                // TODO: Why the hell are we reading back here? How can we guarantee that the value will read back to the same thing?
                // The context could have changed by now (unwinding)
                let found_out = found.read_back_type(ctx);
                format!("{pref} Expected a function (value of type Fun), but found '{}' instead", found_out.to_string(names))
            }
        }
    }
}

impl ErrorMessage for ParsingError {
    fn msg(&self, _ctx: &mut Ctx) -> String {
        let pref = "Parsing error:".to_string();
        match self {
            ParsingError::Spanned { span: _, reason } => {
                format!("{pref} {reason}")
            }
        }
    }
}

#[derive(Error, Debug)]
pub enum LofyError {
    #[error(transparent)]
    IO(#[from] io::Error),
    #[error(transparent)]
    Parsing(#[from] ParsingError),
    #[error(transparent)]
    Semantic(#[from] SemanticError),
    #[error(transparent)]
    Type(#[from] TypeError),
    #[error(transparent)]
    Value(#[from] ValueError),
    #[error("Found multiple errors")]
    Many(Vec<LofyError>)
}

impl ErrorMessage for LofyError {
    fn msg(&self, ctx: &mut Ctx) -> String {
        match self {
            LofyError::IO(error) => error.to_string(),
            LofyError::Parsing(parsing_error) => parsing_error.msg(ctx),
            LofyError::Semantic(semantic_error) => semantic_error.msg(ctx),
            LofyError::Type(type_error) => type_error.msg(ctx),
            LofyError::Value(value_error) => value_error.msg(ctx),
            LofyError::Many(lofy_errors) => {
                let mut msg = "Multiple errors:\n".to_string();
                for e in lofy_errors {
                    msg.push_str(&e.msg(ctx));
                    msg.push('\n');
                }
                msg
            }
        }
    }
}