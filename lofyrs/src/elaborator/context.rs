#![doc = include_str!("../../docs/context.md")]

use std::collections::HashMap;
use std::rc::Rc;

use chumsky::span::{SimpleSpan, Spanned};
use crate::common::interner::*;
use crate::elaborator::data_types::{GlobalId, Globals};
use crate::elaborator::evaluation::eval::Eval;
use crate::elaborator::evaluation::neut::{Neut, NeutKind, NeutMaker};
use crate::elaborator::read_back::{ReadBackType, ReadBackVal};
use crate::elaborator::recursion::collector::MatrixCollector;
use crate::errors::lofy::LofyError;
use crate::errors::semantic::SemanticError;
use crate::parsing::{ast::*};
use crate::elaborator::evaluation::{value::*};
use crate::lofy_modules::module_loader::ModuleLoader;

#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub enum LofyBuiltin {
    PairFamily,
    PairConstructor,
    VecFamily,
    Vnil,
    Vcons,
    ListFamily,
    Nil,
    Cons,
    Succ,
    Zero,
    NatFamily,
    UnitFamily,
    UnitConstructor,
    OptionFamily,
    NoneConstructor,
    SomeConstructor,
    IoFamily,
    IoPure,
    IoBind,
    IoPrint,
    IoRead,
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
    pub builtin_to_sym: HashMap<LofyBuiltin, Symbol>,
    /// Stored information about global symbols
    pub globals: Globals,
    /// Interner
    pub interner: Interner,
    /// Tracks loaded modules
    pub module_loader: ModuleLoader,
    pub collector: Option<MatrixCollector>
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
            module_loader: ModuleLoader::default(),
            collector: None,
        };

        ctx.insert_builtins();

        ctx
    }
}

/// Basic context operations and translating De Brujin indices
impl Ctx {
    fn insert_builtins(&mut self) {
        let pair_fam = self.interner.get_or_intern("Pair");
        let pair_ctr = self.interner.get_or_intern("pair");
        let vec_fam = self.interner.get_or_intern("Vec");
        let vnil = self.interner.get_or_intern("vnil");
        let vcons = self.interner.get_or_intern("vcons");
        let list_fam = self.interner.get_or_intern("List");
        let nil = self.interner.get_or_intern("nil");
        let cons = self.interner.get_or_intern("cons");
        let nat_fam = self.interner.get_or_intern("Nat");
        let zero = self.interner.get_or_intern(ZERO);
        let succ = self.interner.get_or_intern(SUCC);
        let unit_fam = self.interner.get_or_intern("Unit");
        let unit_ctr = self.interner.get_or_intern("unit");
        let option_fam = self.interner.get_or_intern("Option");
        let none_ctr = self.interner.get_or_intern("none");
        let some_ctr = self.interner.get_or_intern("some");
        let io_fam = self.interner.get_or_intern("IO");
        let io_pure = self.interner.get_or_intern("pure");
        let io_bind = self.interner.get_or_intern("bind");
        let io_print = self.interner.get_or_intern("print");
        let io_read = self.interner.get_or_intern("read");

        self.builtin_to_sym.insert(LofyBuiltin::PairFamily, pair_fam);
        self.builtin_to_sym.insert(LofyBuiltin::PairConstructor, pair_ctr);
        self.builtin_to_sym.insert(LofyBuiltin::VecFamily, vec_fam);
        self.builtin_to_sym.insert(LofyBuiltin::Vnil, vnil);
        self.builtin_to_sym.insert(LofyBuiltin::Vcons, vcons);
        self.builtin_to_sym.insert(LofyBuiltin::ListFamily, list_fam);
        self.builtin_to_sym.insert(LofyBuiltin::Nil, nil);
        self.builtin_to_sym.insert(LofyBuiltin::Cons, cons);
        self.builtin_to_sym.insert(LofyBuiltin::NatFamily, nat_fam);
        self.builtin_to_sym.insert(LofyBuiltin::Zero, zero);
        self.builtin_to_sym.insert(LofyBuiltin::Succ, succ);
        self.builtin_to_sym.insert(LofyBuiltin::UnitFamily, unit_fam);
        self.builtin_to_sym.insert(LofyBuiltin::UnitConstructor, unit_ctr);
        self.builtin_to_sym.insert(LofyBuiltin::OptionFamily, option_fam);
        self.builtin_to_sym.insert(LofyBuiltin::NoneConstructor, none_ctr);
        self.builtin_to_sym.insert(LofyBuiltin::SomeConstructor, some_ctr);
        self.builtin_to_sym.insert(LofyBuiltin::IoFamily, io_fam);
        self.builtin_to_sym.insert(LofyBuiltin::IoPure, io_pure);
        self.builtin_to_sym.insert(LofyBuiltin::IoBind, io_bind);
        self.builtin_to_sym.insert(LofyBuiltin::IoPrint, io_print);
        self.builtin_to_sym.insert(LofyBuiltin::IoRead, io_read);
    }

    pub fn builtin_to_sym(&self, builtin: &LofyBuiltin) -> Symbol {
        self.builtin_to_sym[builtin]
    }

    pub fn current_level(&self) -> usize {
        self.defs.len()
    }

    /// Enter a new scope, calculate `f` and then exit the scope.
    /// If f fails, this guarantees that the context is clean afterwards.
    pub fn with_scope<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> T
    ) -> T {
        /* Enter scope */
        self.maps.push(HashMap::new());
        let saved_globals = self.globals.len();
        
        let res = f(self);
    
        /* Try to exit scope. 
         * If we're in global scope, do nothing */ 
        if self.maps.len() > 1 {
            let to_keep = self.current_level() - self.maps.last().unwrap().len();
            self.maps.pop();
            
            self.defs.truncate(to_keep);
            self.types.truncate(to_keep);
            self.names.truncate(to_keep);
            self.globals.truncate(saved_globals);
        }
        
        res
    }

    /// Define a new symbol in the current scope, maxing it's current De Brujin index 0. 
    /// The index will change as more symbols are introduced.
    /// If a symbol with this name already exists, return an Err.
    /// The only way to get symbol shadowing is to enter a new scope.
    pub fn define(&mut self, sym: &Spanned<Symbol>, val: Val, typ: Val) -> Result<(), LofyError> {
        if self.globals.is_global(sym.inner) {
            return Err(SemanticError::global_shadowing(
                self,
                &sym.inner,
                Some(sym.span)
            )
            .into());
        }
        let len = self.current_level();
        let curr_map = self.maps.last().unwrap();
        if let Some(first_use) = curr_map.get(sym) {
            return Err(SemanticError::name_collision(
                self,
                &sym.inner,
                Some(first_use.defined_at),
                Some(sym.span)
            )
            .into());
        }
        let curr_map = self.maps.last_mut().unwrap();
        curr_map.insert(sym.inner, SymInfo { stack_depth: len, defined_at: sym.span });
        self.defs.push(val);
        self.types.push(typ);
        self.names.push(sym.inner);
        Ok(())
    }

    /// Atomically defines multiple symbols in the current scope.
    /// Checks all symbols for collisions against the current scope and against
    /// each other before mutating the context.
    pub fn define_many(
        &mut self,
        defs: Vec<(Spanned<Symbol>, Val, Val)>,
    ) -> Result<(), LofyError> {
        let mut seen: HashMap<Symbol, SimpleSpan> = HashMap::with_capacity(defs.len());

        for (sym, _, _) in &defs {
            if self.globals.is_global(sym.inner) {
                return Err(SemanticError::global_shadowing(
                    self,
                    &sym.inner,
                    Some(sym.span),
                )
                .into());
            }
            let curr_map = self.maps.last().unwrap();
            if let Some(first_use) = curr_map.get(sym) {
                return Err(SemanticError::name_collision(
                    self,
                    &sym.inner,
                    Some(first_use.defined_at),
                    Some(sym.span),
                )
                .into());
            }
            if let Some(first_span) = seen.insert(sym.inner, sym.span) {
                return Err(SemanticError::name_collision(
                    self,
                    &sym.inner,
                    Some(first_span),
                    Some(sym.span),
                )
                .into());
            }
        }

        for (sym, val, typ) in defs {
            self.define(&sym, val, typ)?;
        }

        Ok(())
    }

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

    /// Find the De Bruijn index of a global symbol in the context stack.
    /// Global symbols (families and constructors) cannot be shadowed, so a direct
    /// symbol lookup always resolves to the global binding.
    pub fn global_to_ind(&self, global: GlobalId) -> Option<usize> {
        let sym = *self.globals.global_to_sym.get(global)?;
        self.sym_to_ind(sym)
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

    pub fn resolve(&mut self, sym: &Symbol) -> String {
        self.interner.resolve(sym).to_string()
    }

    pub fn resolve_global(&mut self, global: GlobalId) -> String {
        let sym = self.globals.global_to_sym[global];
        self.resolve(&sym)
    }

    pub fn resolve_level(&mut self, level: usize, ind: usize) -> String {
        let sym = self.names[self.names.len() + level - ind - 1];
        self.resolve(&sym)
    }

    /* Functions for context refinement */

    /// Saves `defs` and `types`, runs `f` in a new scope and then restores them afterwards.
    pub fn with_refinement<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let saved_defs = self.defs.clone();
        let saved_types = self.types.clone();
        let res = self.with_scope(f);
        self.defs = saved_defs;
        self.types = saved_types;
        res
    }

    /// Normalize a value `v` of type `t` by reading back in `self` and evaluating in `self.as_env()`.
    pub fn normalize(&mut self, v: &Val, t: &Val) -> Val {
        let expr = v.read_back(self, t);
        expr.eval(self.as_env())
    }

    /// Normalize a type value `t` by reading back as a type and evaluating in `self.as_env()`.
    pub fn normalize_type(&mut self, t: &Val) -> Val {
        let expr = t.read_back_type(self);
        expr.inner.eval(self.as_env())
    }

    /// Check whether the binder at depth `level` has been solved to a value.
    pub fn is_solved(&self, level: usize) -> bool {
        match self.defs[level].as_ref() {
            ValKind::Neut { neut, .. } => !matches!(neut.as_ref(), NeutKind::Level(l) if *l == level),
            _ => true,
        }
    }

    /// Set the neutral variable at `level` to `value`, then re-quote and re-evaluate
    /// all newer context entries (`i > level`) that could depend on it. This updates
    /// all dependent types.
    pub fn solve(&mut self, level: usize, value: Val) {
        self.defs[level] = value;
        for i in (level + 1)..self.current_level() {
            let new_typ = self.normalize_type(&self.types[i].clone());
            self.types[i] = new_typ.clone();
            let new_def = self.normalize(&self.defs[i].clone(), &new_typ);
            self.defs[i] = new_def;
        }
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