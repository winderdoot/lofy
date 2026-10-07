use std::collections::HashMap;

use crate::common::interner::Symbol;

pub type GlobalId = usize;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TypeConstr {
    pub constructors: Vec<GlobalId>
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DataConstr {

}


/// Collection of metadata regarding global symbols,
/// used to implement Values for data and type constructors
#[derive(Default, Clone, PartialEq, Eq, Debug)]
pub struct GlobalCtx {
    /* Counter of global symbols */
    globals: GlobalId,
    pub sym_to_global: HashMap<Symbol, GlobalId>,
    pub global_to_sym: Vec<Symbol>,
    type_constructors: HashMap<GlobalId, TypeConstr>,
    data_constructors: HashMap<GlobalId, DataConstr>
}

impl GlobalCtx {
    /// Define a global symbol and return it's index.
    /// Global symbols are used to back up Neut::global values
    /// Ctx stores a mapping between Symbols and globals
    pub fn define(&mut self, sym: Symbol) -> GlobalId { 
        self.sym_to_global.insert(sym, self.globals);
        self.global_to_sym.push(sym);
        let ret = self.globals;
        self.globals += 1;
        ret
    }

    pub fn add_type_constructor(&mut self, type_constr: GlobalId, data_constr: Vec<GlobalId>) {
        self.type_constructors.insert(type_constr, TypeConstr { constructors: data_constr });
    }
}