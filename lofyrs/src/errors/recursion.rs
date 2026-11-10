use chumsky::span::SimpleSpan;
use thiserror::Error;

#[derive(Error, Debug, Clone)]
pub enum RecursionError {
    #[error("Couldn't check totality of recursive function (Iteration limit)")]
    IterationLimit {
        span: SimpleSpan,
    },
}

impl RecursionError {
    pub fn iteration_limit(span: SimpleSpan) -> Self {
        RecursionError::IterationLimit { span }
    }
}