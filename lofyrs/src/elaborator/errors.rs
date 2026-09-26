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
    #[error("{symbol} is an eliminator and cannot be evaluated on it's own")]
    BareEliminator { 
        symbol: Symbol,
        span: SimpleSpan
    },
    #[error("{symbol} is an eliminator and must be applied with {num_args} arguments, found: {found}")]
    InvalidEliminatorApp { 
        symbol: Symbol,
        num_args: usize,
        found: usize,
        span: SimpleSpan
    }
}

#[derive(Error, Debug)]
pub enum TypeError {
    /* This error needs a custom message that cannot be constructed via 'Display' */
    #[error("Expression has type 'got', when 'expected' was expected")]
    MismatchedTypes {
        span: SimpleSpan,
        expected: CoreExpr,
        got: CoreExpr,
    },
    #[error("Expression has type 'got', when 'Pair' was expected")]
    ExpectedPair {
        span: SimpleSpan,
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