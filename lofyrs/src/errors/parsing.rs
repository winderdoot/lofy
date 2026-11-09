use chumsky::span::SimpleSpan;
use thiserror::Error;

#[derive(Error, Debug, Clone)]
// TODO: Add better parsing errors
pub enum ParsingError {
    #[error("{reason}")]
    Spanned {
        span: SimpleSpan,
        reason: String
    },
}

impl ParsingError {
    pub fn spanned(span: SimpleSpan, reason: impl Into<String>) -> Self {
        Self::Spanned {
            span,
            reason: reason.into()
        }
    }
}