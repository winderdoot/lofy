use chumsky::span::SimpleSpan;
use thiserror::Error;

use crate::errors::reporter::ErrorMessage;

#[derive(Error, Debug, Clone)]
// TODO: Add better parsing errors
pub enum ParsingError {
    #[error("Parsing error {reason} as location {span}")]
    Spanned {
        span: SimpleSpan,
        reason: String
    }
}

impl ErrorMessage for ParsingError {
    fn msg(&self) -> String {
        let pref = "Parsing error:".to_string();
        match self {
            ParsingError::Spanned { span: _, reason } => {
                format!("{pref} {reason}")
            }
        }
    }
}