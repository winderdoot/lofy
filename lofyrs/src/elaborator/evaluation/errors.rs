use thiserror::Error;

use crate::common::interner::Symbol;

#[derive(Error, Debug)]
pub enum RuntimeErr {
    #[error("This closure accepts between 1 and {max_args}. Found {provided}")]
    AppArgCount { max_args: usize, provided: usize }
}