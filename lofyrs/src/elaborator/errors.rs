use chumsky::span::SimpleSpan;
use thiserror::Error;

use crate::common::interner::Symbol;

#[derive(Error, Debug)]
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
        use_at: SimpleSpan
    },
    #[error("Found cyclic dependency in symbol definitions")]
    CyclicDependency {
        symbols: Vec<Symbol>,
        spans: Vec<SimpleSpan>
    },
}

#[derive(Error, Debug)]
pub enum ElaborationError {
    #[error("{}", .0)]
    Semantic(#[from] SemanticError)
}