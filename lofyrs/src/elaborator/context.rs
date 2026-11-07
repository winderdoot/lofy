#![doc = include_str!("../../docs/context.md")]

use std::collections::HashMap;
use std::rc::Rc;

use chumsky::span::{SimpleSpan, Spanned};
use crate::common::interner::*;
use crate::elaborator::data_types::{GlobalId, Globals};
use crate::elaborator::evaluation::neut::{Neut, NeutMaker};
use crate::elaborator::{errors::*};
use crate::parsing::{ast::*};
use crate::elaborator::evaluation::{value::*};

#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub enum LofyBuiltin {
    PairFamily,
    PairConstructor
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct SymInfo {
    stack_depth: usize,
    defined_at: SimpleSpan
}

/// Structure that contains information on the definitions and types of all encountered symbols.
/// For each introduced symbol x it will hold it's definition (for example the lambda expression that is represented by a function name)
/// and it's type (Fun(X, Y)).
/// Used to translate symbols to De Brujin indices.
/// See [De Brujin Indices](self) for details.
pub struct Ctx {
    /// Stack of definitons of symbols that were introduced
    defs: Vec<Val>,
    /// Stack of types of symbols that were introduced
    types: Vec<Val>,
    /// Stack of symbols, used to lookup the 'name' associated with
    /// a de Brujin index
    names: Vec<Symbol>,
    /// Counter that is incremented each time a fresh symbol is generated
    used_fresh: usize,
    /// A vector of scopes. Each scope is a map: Symbol -> SymInfo
    maps: Vec<HashMap<Symbol, SymInfo>>,
    builtin_to_sym: HashMap<LofyBuiltin, Symbol>,
    /// Stored information about global symbols
    pub globals: Globals,
    /// Interner
    pub interner: Interner
}

impl Default for Ctx {
    fn default() -> Self {
        let mut ctx = Self { 
            defs: Default::default(), 
            types: Default::default(),
            names: Default::default(),
            maps: vec![HashMap::default()],
            globals: Default::default(),
            builtin_to_sym: Default::default(), 
            interner: Interner::default(),
            used_fresh: 0,
        };

        ctx.insert_builtins();

        ctx
    }
}

/// Basic context operations and translating De Brujin indices
impl Ctx {
    fn insert_builtins(&mut self) {
        let fst = self.interner.get_or_intern("Pair");
        let snd = self.interner.get_or_intern("pair");

        self.builtin_to_sym.insert(LofyBuiltin::PairFamily, fst);
        self.builtin_to_sym.insert(LofyBuiltin::PairConstructor, snd);
    }

    pub fn builtin_to_sym(&self, builtin: &LofyBuiltin) -> Symbol {
        self.builtin_to_sym[builtin]
    }

    pub fn current_level(&self) -> usize {
        self.defs.len()
    }

    pub fn with_scope<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> T
    ) -> T {
        /* Enter scope */
        self.maps.push(HashMap::new());
        
        let res = f(self);
    
        /* Try to exit scope. 
         * If we're in global scope, do nothing */ 
        if self.maps.len() > 1 {
            let to_keep = self.current_level() - self.maps.last().unwrap().len();
            self.maps.pop();
            
            self.defs.truncate(to_keep);
            self.types.truncate(to_keep);
            self.names.truncate(to_keep);
        }
        
        res
    }

    /// Define a new symbol in the current scope, maxing it's current De Brujin index 0. 
    /// The index will change as more symbols are introduced.
    /// If a symbol with this name already exists, return an Err.
    /// The only way to get symbol shadowing is to enter a new scope.
    pub fn define(&mut self, sym: &Spanned<Symbol>, val: Val, typ: Val) -> Result<(), LofyError> {
        let len = self.current_level();
        let curr_map = self.maps.last_mut().unwrap();
        if let Some(duplicate) = curr_map.get(sym) {
            return Err((SemanticError::NameCollision {
                symbol: sym.inner,
                first_use: Some(duplicate.defined_at),
                second_use: Some(sym.span)
            }).into());
        }
        curr_map.insert(sym.inner, SymInfo { stack_depth: len, defined_at: sym.span });
        self.defs.push(val);
        self.types.push(typ);
        self.names.push(sym.inner);
        Ok(())
    }

    // This should not be neccesarry. Keep commented in case I am wrong.
    // pub fn define_fresh(&mut self, val: Val, typ: Val) -> Result<Spanned<Symbol>, LofyError> {
    //     let sym = self.gen_fresh_sym();
    //     self.define(&sym, val, typ)?;
    //     Ok(sym)
    // }

    /// Define a new symbol with a neutral value. This is most commonly a function argument.
    /// The neutral value is NeutKind::Level(current_depth)
    /// It's current De Brujin index is 0. 
    /// The index will change as more symbols are introduced.
    /// If a symbol with this name already exists, return an Err.
    /// The only way to get symbol shadowing is to enter a new scope.
    pub fn define_neut(&mut self, sym: &Spanned<Symbol>, typ: Val) -> Result<(), LofyError> {
        let val = Val::neut(Neut::level(self.current_level()), typ.clone());
        self.define(sym, val, typ)
    }

    /// Define a new symbol (guaranteed to be unique) with a given type and a neutral value
    /// Return it's definition.
    pub fn define_neut_fresh(&mut self, typ: Val) -> Val {
        let sym = self.gen_fresh_sym();
        self.define_neut(&sym, typ).expect("Should never fail");
        let ind = self.sym_to_ind(sym.inner).expect("Should never fail");
        self.def(ind)
    }

    pub fn sym_to_ind(&self, sym: Symbol) -> Option<usize> {
        for map in self.maps.iter().rev() {
            if let Some(info) = map.get(&sym) {
                return Some(self.current_level() - info.stack_depth - 1)
            }
        }

        None
    }

    pub fn def(&self, ind: usize) -> Val {
        self.defs[self.current_level() - ind - 1].clone()
    }

    pub fn typ(&self, ind: usize) -> Val {
        self.types[self.current_level() - ind - 1].clone()
    }

    pub fn name(&mut self, ind: usize) -> &str {
        let sym = self.names[self.current_level() - ind - 1];
        self.interner.resolve(&sym)
    }

    pub fn as_env(&self) -> &[Val] {
        self.defs.as_slice()
    }

    pub fn rc_env(&self) -> Rc<[Val]> {
        Rc::from(self.defs.as_slice())
    }

    fn gen_fresh_sym(&mut self) -> Spanned<Symbol> {
       let sym = self.interner.get_or_intern(&format!("@f{}", self.used_fresh));
       self.used_fresh += 1;
       with_empty_span(sym)
    }

    pub fn get_names(&mut self) -> CtxNames {
        let names = self.names
            .iter()
            .map(|n| { self.interner.resolve(n).to_string() })
            .collect();

        let globals = self.globals
            .get_symbols()
            .iter()
            .map(|s| self.interner.resolve(s).to_string())
            .collect();

        CtxNames::new(names, globals)
    }
}

#[derive(Debug)]
pub struct CtxNames {
    names: Vec<String>,
    globals: Vec<String>
}

impl CtxNames {
    fn new(names: Vec<String>, globals: Vec<String>) -> Self {
        CtxNames { names, globals }
    }

    pub fn resolve(&self, level: usize, ind: usize) -> String {
        self.names[self.names.len() + level - ind - 1].clone()
    }

    pub fn global(&self, global: GlobalId) -> String {
        self.globals[global].clone()
    }
}

/// Represents an execution environment where a De Brujin index can be resolved to a value
pub trait Env {
    fn lookup(&self, ind: usize) -> Val;
}

impl Env for &[Val] {
    fn lookup(&self, ind: usize) -> Val {
        self[self.len() - ind - 1].clone()
    }
}