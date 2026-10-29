use crate::{elaborator::{context::Ctx, errors::LofyError, symbol_order::SymbolTable}, parsing::ast::RawAst};

// error handling will be done properly after mergin with error handling branch
impl Ctx {
    pub fn load_lofy_file(&mut self, path: &str) -> Result<(), LofyError> {
        let prog = std::fs::read_to_string(path).unwrap();
        
        let ast = RawAst::from_source(&prog, self).unwrap();

        let Ok(symbols) = SymbolTable::from_program(&ast) else {
            todo!("Handle error");
        };

        self.parse_definitions(&symbols)
    }
}

