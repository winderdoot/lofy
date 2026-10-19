use chumsky::span::SimpleSpan;
use thiserror::Error;

use crate::{common::interner::Symbol, elaborator::core_ast::CoreExpr};

#[derive(Error, Debug, Clone)]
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
    ExpectedExpr {
        span: SimpleSpan,
        expected: CoreExpr,
        got: CoreExpr,
    },
    #[error("Expression has type 'got', when 'expected' was expected")]
    ExpectedStr {
        span: SimpleSpan,
        expected: String,
        got: CoreExpr,
    },
    #[error("Data type has indices that need to be provided. Can't deduce the type returned by this data constructor.")]
    DataMakerReturnTypeMissing {
        whole: SimpleSpan,
        type_constr: SimpleSpan,
        data_constr: SimpleSpan
    }
}

#[derive(Error, Debug)]
pub enum ValueError {
    /* This error needs a custom message that cannot be constructed via 'Display' */
    #[error("Expression has value 'got', when 'expected' was expected")]
    ExpectedExpr {
        span: SimpleSpan,
        expected: CoreExpr,
        got: CoreExpr,
    },
    #[error("Expression has value 'got', when 'expected' was expected")]
    ExpectedStr {
        span: SimpleSpan,
        expected: String,
        got: CoreExpr,
    },
    #[error("Data type has indices that need to be provided. Can't deduce the type returned by this data constructor.")]
    DataMakerReturnTypeMissing {
        whole: SimpleSpan,
        type_constr: SimpleSpan,
        data_constr: SimpleSpan
    }
}

#[derive(Error, Debug)]
pub enum LibError {
    #[error("Missing reference to library symbol '{sym}'.")]
    MissingLibSymbol {
        span: SimpleSpan,
        sym: Symbol
    }
}

#[derive(Error, Debug)]
pub enum ElaborationError {
    #[error("{}", .0)]
    Semantic(#[from] SemanticError),
    #[error("{}", .0)]
    Type(#[from] TypeError),
    #[error("{}", .0)]
    Value(#[from] ValueError),
    #[error("{}", .0)]
    Library(#[from] LibError),
    #[error("Found multiple errors")]
    Many(Vec<ElaborationError>),
    #[error("{0}")]
    Custom(String, SimpleSpan)
}