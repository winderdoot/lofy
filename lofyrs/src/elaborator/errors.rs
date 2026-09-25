use chumsky::span::SimpleSpan;
use thiserror::Error;

use crate::{common::interner::Symbol, elaborator::core_ast::CoreExpr};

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
        use_at: Option<SimpleSpan>
    },
    #[error("Found cyclic dependency in symbol definitions")]
    CyclicDependency {
        symbols: Vec<Symbol>,
        spans: Vec<SimpleSpan>
    },
}

#[derive(Error, Debug)]
pub enum TypeError {
    /* This error needs a custom message that cannot be constructed via 'Display' */
    #[error("Expression 'val' has type 'got', but 'expected' was expected")]
    MismatchedTypes{
        span: SimpleSpan,
        exp: CoreExpr,
        expected: CoreExpr,
        got: CoreExpr,
    }
}

#[derive(Error, Debug)]
pub enum ElaborationError {
    #[error("{}", .0)]
    Semantic(#[from] SemanticError),
    #[error("{}", .0)]
    Type(#[from] TypeError),
    #[error("Found multiple errors")]
    Many(Vec<ElaborationError>)
}