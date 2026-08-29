use chumsky::span::{SimpleSpan, Span};
use thiserror::Error;

use crate::common::interner::Symbol;

#[derive(Error, Debug)]
pub enum SemanticError {
    #[error("")]
    NameCollision {
        symbol: Symbol,
        first_use: SimpleSpan,
        second_use: SimpleSpan
    }
}