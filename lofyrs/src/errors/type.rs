use chumsky::span::SimpleSpan;
use thiserror::Error;

use crate::{elaborator::{checker::Type, context::CtxNames, core_ast::{Expr, ExprToString}, data_types::GlobalId}, errors::reporter::ErrorMessage};

#[derive(Error, Debug)]
pub enum TypeError {
    #[error("Expression has type 'got', when 'expected' was expected")]
    ExpectedExpr {
        names: CtxNames,
        span: SimpleSpan,
        expected: Type<Expr>,
        got: Type<Expr>
    },
    #[error("Data contructor missing return type")]
    DataConstructorReturnTypeMissing {
        span: SimpleSpan,
        names: CtxNames
    },
    #[error("Expected a type here")]
    ExpectedType {
        span: SimpleSpan,
        names: CtxNames
    },
    #[error("Too many arguments supplied at once, expected up to {expected} arguments")]
    TooManyArguments {
        span: SimpleSpan,
        expected: usize
    },
    #[error("Can't deduce the type of the expression. Add a type annotation")]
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
    fn msg(&self) -> String {
        match self {
            TypeError::ExpectedExpr { span: _, expected, got, names } => {
                format!("Expected {}, got {}", expected.to_string(names), got.to_string(names))
            },
            TypeError::ConstructorNotInFamily { span: _, names, target_family } => {
                format!("Branch contructor does not belong to target type family; type family: {}", 
                    names.global(*target_family))
            },
            _ => self.to_string()
        }
    }
}