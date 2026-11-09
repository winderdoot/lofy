use std::io;

use thiserror::Error;

use crate::errors::{parsing::ParsingError, reporter::ErrorMessage, semantic::SemanticError, r#type::TypeError, value::ValueError};

#[derive(Error, Debug)]
pub enum LofyError {
    #[error(transparent)]
    IO(#[from] io::Error),
    #[error(transparent)]
    Parsing(#[from] ParsingError),
    #[error(transparent)]
    Semantic(#[from] SemanticError),
    #[error(transparent)]
    Type(#[from] TypeError),
    #[error(transparent)]
    Value(#[from] ValueError),
    #[error("Found multiple errors")]
    Many(Vec<LofyError>)
}

impl ErrorMessage for LofyError {
    fn msg(&self) -> String {
        match self {
            LofyError::IO(error) => error.to_string(),
            LofyError::Parsing(parsing_error) => parsing_error.msg(),
            LofyError::Semantic(semantic_error) => semantic_error.msg(),
            LofyError::Type(type_error) => type_error.msg(),
            LofyError::Value(value_error) => value_error.msg(),
            LofyError::Many(lofy_errors) => {
                let mut msg = "Multiple errors:\n".to_string();
                for e in lofy_errors {
                    msg.push_str(&e.msg());
                    msg.push('\n');
                }
                msg
            }
        }
    }
}