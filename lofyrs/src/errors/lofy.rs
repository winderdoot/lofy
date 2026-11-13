use std::io;

use thiserror::Error;

use crate::errors::{
    module::ModuleError,
    parsing::ParsingError,
    semantic::SemanticError,
    r#type::TypeError,
    value::ValueError,
    recursion::RecursionError
};

#[derive(Error, Debug)]
pub enum LofyError {
    #[error("IO error: {0}")]
    IO(#[from] io::Error),
    #[error("Module error: {0}")]
    Module(#[from] ModuleError),
    #[error("Parsing error: {0}")]
    Parsing(#[from] ParsingError),
    #[error("Semantic error: {0}")]
    Semantic(#[from] SemanticError),
    #[error("Type error: {0}")]
    Type(#[from] TypeError),
    #[error("Value error: {0}")]
    Value(#[from] ValueError),
    #[error("Found multiple errors: {}", .0.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n"))]
    Many(Vec<LofyError>),
    #[error("{path}: {err}")]
    InFile {
        path: String,
        err: Box<LofyError>,
    },
    #[error("Recursion error: {0}")]
    Recursion(#[from] RecursionError),
}

impl LofyError {
    pub fn in_file(self, path: impl Into<String>) -> Self {
        match self {
            LofyError::InFile { .. } | LofyError::IO(_) | LofyError::Module(_) => self,
            other => LofyError::InFile {
                path: path.into(),
                err: Box::new(other),
            },
        }
    }
}