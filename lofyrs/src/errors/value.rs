use chumsky::span::SimpleSpan;
use thiserror::Error;

use crate::elaborator::{
    context::Ctx,
    core_ast::{Expr, ExprToString}
};

#[derive(Error, Debug)]
pub enum ValueError {
    #[error("Expected value '{expected}', found '{got}' instead")]
    ExpectedStr {
        span: SimpleSpan,
        expected: String,
        got: String
    },
    #[error("Expected a function, but found '{found_typ}' instead")]
    ExpectedFun {
        span: SimpleSpan,
        found_typ: String
    },
}

impl ValueError {
    pub fn expected_str(
        ctx: &mut Ctx,
        span: SimpleSpan,
        expected: impl ToString,
        got: &Expr
    ) -> Self {
        Self::ExpectedStr {
            span,
            expected: expected.to_string(),
            got: got.to_string(ctx)
        }
    }

    pub fn expected_fun(ctx: &mut Ctx, span: SimpleSpan, found_typ: &Expr) -> Self {
        Self::ExpectedFun {
            span,
            found_typ: found_typ.to_string(ctx)
        }
    }
}
