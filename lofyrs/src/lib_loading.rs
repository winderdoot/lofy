use anyhow::{Context, Error, Result};
use chumsky::primitive::todo;

use crate::{common::interner::Interner, elaborator::{context::Ctx, symbol_order::SymbolTable}, parser::ast::Program};

use thiserror::Error;


#[derive(Error, Debug)]
pub enum NonLofyError {
    #[error("Failed to open '{0}'")]
    FileRead(String)
}

// error handling will be done properly after mergin with error handling branch
pub fn load_std_lib(path: &str) -> Result<Ctx, ()> {
    let prog = std::fs::read_to_string(path).unwrap();
    
    let interner = Interner::default();
    let (program, mut interner) = Program::from_source(&prog, interner).unwrap();

    let mut ctx = Ctx::default();
    
    let Ok(symbols) = SymbolTable::from_program(&program) else {
        todo!("Handle error");
    };

    ctx.parse_definitions(&symbols).expect("Type checking lofylib failed");
    ctx.insert_builtins(&mut interner);

    Ok(ctx)
}