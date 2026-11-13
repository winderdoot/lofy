use chumsky::span::SimpleSpan;
use thiserror::Error;

#[derive(Error, Debug, Clone)]
pub enum RecursionError {
    #[error("Couldn't check totality of recursive function (Iteration limit)")]
    IterationLimit {
        span: SimpleSpan,
    },
    #[error("Couldn't verify termination of recursive function")]
    VerificationFail {
        span: SimpleSpan
    },
    #[error("Recursive functions can only be used in full application outside of type hints")]
    InvalidUse {
        span: SimpleSpan
    }
}

impl RecursionError {
    pub fn iteration_limit(span: SimpleSpan) -> Self {
        RecursionError::IterationLimit { span }
    }

    pub fn verification_fail(span: SimpleSpan) -> Self {
        RecursionError::VerificationFail { span }
    }

    pub fn invalid_use(span: SimpleSpan) -> Self {
        Self::InvalidUse { span }
    }
}