use anyhow::{Result};

use crate::{common::interner::Interner, elaborator::{context::Ctx, symbol_order::SymbolTable}, parser::ast::RawAst};

use thiserror::Error;


#[derive(Error, Debug)]
pub enum NonLofyError {
    #[error("Failed to open '{0}'")]
    FileRead(String)
}

// error handling will be done properly after mergin with error handling branch
impl Ctx {
    pub fn load_std_lib(&mut self, path: &str) {
        let prog = std::fs::read_to_string(path).unwrap();
        
        let ast = RawAst::from_source(&prog, self).unwrap();

        let Ok(symbols) = SymbolTable::from_program(&ast) else {
            todo!("Handle error");
        };

        self.parse_definitions(&symbols).expect("Type checking lofylib failed");
    }
}

