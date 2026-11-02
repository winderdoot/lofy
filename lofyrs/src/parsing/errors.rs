use chumsky::span::SimpleSpan;
use thiserror::Error;

#[derive(Error, Debug, Clone)]
// TODO: Add better parsing errors
pub enum ParsingError {
    #[error("Parsing error {reason} as location {span}")]
    Spanned {
        span: SimpleSpan,
        reason: String
    }
}