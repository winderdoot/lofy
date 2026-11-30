#![doc = include_str!("../docs/elaborator.md")]

pub mod core_ast;

/// Pre-processing
pub mod symbol_order;

pub mod context;

pub mod read_back;
pub mod checker;
pub mod data_types;
pub mod positivity;
pub mod matching;

pub mod evaluation;
pub mod interpret;

pub mod recursion;
pub mod io;