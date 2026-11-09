use chumsky::span::SimpleSpan;
use thiserror::Error;

use crate::{elaborator::{context::CtxNames, core_ast::{Expr, ExprToString}}, errors::reporter::ErrorMessage};

#[derive(Error, Debug)]
pub enum ValueError {
    #[error("Expression has value 'got', when 'expected' was expected")]
    ExpectedStr {
        span: SimpleSpan,
        expected: String,
        got: Expr,
        names: CtxNames
    },
    #[error("Expected a function (value of type Fun), but found 'found'")]
    ExpectedFun {
        span: SimpleSpan,
        found_typ: Expr,
        names: CtxNames
    }
}

impl ErrorMessage for ValueError {
    fn msg(&self) -> String {
        match self {
            ValueError::ExpectedStr { span: _, expected, got, names } => {
                format!("Expected {} but got '{}'", expected, got.to_string(names))
            },
            ValueError::ExpectedFun { span: _, found_typ: found, names } => {
                let found_out = found.to_string(names);
                format!("Expected a function (value of type Fun), but found '{}' instead", found_out)
            }
        }
    }
}