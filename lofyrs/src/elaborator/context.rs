use std::collections::HashMap;
use std::ops::Add;
use std::rc::Rc;

use chumsky::span::{SimpleSpan, Spanned};
use crate::common::interner::*;
use crate::elaborator::symbol_order::{Definition, SymbolTable};
use crate::elaborator::{checker::*, errors::*, read_back::{ReadBackNeut, ReadBackVal}};
use crate::parser::ast::*;
use crate::runtime::{closure::Closure, value::*};

/// Special identifiers which are implemented by the interpreter
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Eliminator {
    Fst,
    Snd
}

// Symbols that are syntax sugar and map onto symbols defined in lofy_lib
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub enum SugarSym {
    Add,
    Mul,
    Zero,
    Succ
}

impl SugarSym {
    pub fn from_binop(op: BinOp) -> Self {
        match op {
            BinOp::Add => Self::Add,
            BinOp::Mul => Self::Mul,
        }
    }
}

/// Structure that contains type and value information. Used to translate symbols to De Brujin
#[derive(Default, Clone, PartialEq, Eq, Debug)]
pub struct Ctx {
    /* Value/type stacks representing a growing environment*/
    vals: Vec<Val>,
    types: Vec<Val>,
    /* Symbol -> List of stack depths for each shadowing definition */
    map: HashMap<Symbol, Vec<usize>>,
    /* List of symbols present in each scope */
    scope_symbols: Vec<Vec<Symbol>>,
    sym_to_intrinsic: HashMap<Symbol, Eliminator>,
    sugar_to_sym: HashMap<SugarSym, Symbol>,
    /* Counter of global symbols */
    globals: usize
}

/// Basic context operations and translating de Brujin indices
impl Ctx {
    pub fn insert_builtins(&mut self, interner: &mut Interner) {
        let add = interner.get_or_intern("add");
        let mul = interner.get_or_intern("mul");
        // let zero = interner.get_or_intern("Z");
        // let succ = interner.get_or_intern("S");

        self.sugar_to_sym.insert(SugarSym::Add, add);
        self.sugar_to_sym.insert(SugarSym::Mul, mul);

        let fst = interner.get_or_intern("fst");
        let snd = interner.get_or_intern("snd");

        self.sym_to_intrinsic.insert(fst, Eliminator::Fst);
        self.sym_to_intrinsic.insert(snd, Eliminator::Snd);
    }

    pub fn is_eliminator(&self, sym: &Symbol) -> Option<Eliminator> {
        self.sym_to_intrinsic.get(sym).cloned()
    }

    pub fn desugar(&self, sugar: &SugarSym) -> Symbol {
        self.sugar_to_sym[sugar]
    }

    pub fn len(&self) -> usize {
        self.vals.len()
    }

    pub fn enter_scope(&mut self) {
        self.scope_symbols.push(Vec::new());
    }

    pub fn exit_scope(&mut self) {
        if let Some(symbols) = self.scope_symbols.pop() {
            for sym in symbols {
                if let Some(stack) = self.map.get_mut(&sym) {
                    stack.pop();
                    if stack.is_empty() {
                        self.map.remove(&sym);
                    }
                }
            }
        }
    }

    /// Define a new symbol in the current scope, maxing it's current De Brujin Index 0. 
    /// The index will change as more symbols are introduced.
    /// If a symbol with this name already exists, return an Err.
    pub fn define_unique(&mut self, sym: Symbol, val: Val, typ: Val) -> Result<(), ElaborationError> {
        let len = self.len();
        if self.map.contains_key(&sym) {
            return Err((SemanticError::NameCollision { symbol: sym, first_use: None, second_use: None }).into());
        }
        self.map.entry(sym).or_default().push(len);
        if let Some(current_scope) = self.scope_symbols.last_mut() {
            current_scope.push(sym);
        }
        self.vals.push(val);
        self.types.push(typ);
        Ok(())
    }

    /// Define a new symbol in the current scope, maxing it's current De Brujin Index 0. The index will change as more symbols are introduced
    pub fn define(&mut self, sym: Symbol, val: Val, typ: Val) {
        let len = self.len();
        self.map.entry(sym).or_default().push(len);
        if let Some(current_scope) = self.scope_symbols.last_mut() {
            current_scope.push(sym);
        }
        self.vals.push(val);
        self.types.push(typ);
    }

    /// Define a global symbol and return it's index.
    /// Global symbols are unsocped and aren't backed by De Brujin Indices.
    pub fn define_global(&mut self) -> usize {
        self.globals.add(1)
    }

    pub fn sym_to_ind(&self, sym: Symbol) -> Option<usize> {
        let Some(vec) = self.map.get(&sym) else {
            return None;
        };
        let Some(depth) = vec.last() else {
            return None;
        };
        Some(self.len() - depth - 1)
    }

    pub fn val(&self, ind: usize) -> Val {
        self.vals[self.len() - ind - 1].clone()
    }

    pub fn typ(&self, ind: usize) -> Val {
        self.types[self.len() - ind - 1].clone()
    }

    pub fn as_env(&self) -> &[Val] {
        self.vals.as_slice()
    }

    pub fn clone_env(&self) -> Rc<[Val]> {
        Rc::from(self.vals.as_slice())
    }
}

pub trait Env {
    fn lookup(&self, ind: usize) -> Val;
}

impl Env for &[Val] {
    fn lookup(&self, ind: usize) -> Val {
        self[self.len() - ind - 1].clone()
    }
}

impl Ctx {
    pub fn parse_let_decl(&mut self, decl: &LetDecl, span: SimpleSpan) -> Result<(), ElaborationError> {
        let TypedExpr { typ: typ_out, inner: def_out  } = self.synth_let(&decl, span)?;
        let env = self.as_env();
        let bind_val = def_out.eval(env);
        let bind_typ = typ_out.eval(&env);

        self.define_unique(*decl.name, bind_val, bind_typ)
    }

    pub fn parse_fun_decl(&mut self, decl: &FunDecl, span: SimpleSpan, is_recursive: bool) -> Result<(), ElaborationError> {
        let FunDecl { name, args, target, body } = decl;
        let TypedExpr { typ: fun_typ, inner } = self.synth_fun(Some(**name), args, Some(target), body, is_recursive)?;

        let fun_val = inner.eval(self.as_env());
        let fun_typ_val = fun_typ.eval(self.as_env());

        self.define_unique(name.inner, fun_val, fun_typ_val)
    }

    pub fn parse_data_decl(&mut self, decl: &DataDecl, span: SimpleSpan) -> Result<(), ElaborationError> {
        let DataDecl { name, params, indices, makers } = decl;
        
        
        todo!()
    }

    pub fn parse_definitions(&mut self, symbols: &SymbolTable) -> Result<(), ElaborationError> {
        let errors = 
        symbols
            .order
            .clone()
            .into_iter()
            .filter_map(|s| {
                let Some(def) = &symbols.definitions.get(&s) else {
                    /* Symbol is not defined in this program. Lookup in the context */
                    if self.sym_to_ind(s).is_none() {
                        return Some(Err(SemanticError::UndefinedSymbol { symbol: s, use_at: None }.into()))
                    }
                    /* Symbol is defined elsewhere */
                    return None;
                };
                let res = match def.inner {
                    Definition::Let(let_decl) => self.parse_let_decl(let_decl, def.span),
                    Definition::Fun(fun_decl) => {
                        let is_recursive = symbols.recursive.contains(&fun_decl.name);
                        self.parse_fun_decl(fun_decl, def.span, is_recursive)
                    },
                    Definition::Data(data_decl) => todo!(),
                };

                Some(res)
            })
            .filter_map(|r| r.err())
            .collect::<Vec<_>>();

        if errors.len() > 0 {
            Err(ElaborationError::Many(errors))
        }
        else {
            Ok(())
        }
    }

    pub fn run_program(&mut self, program: Program) {
        let symbols = match SymbolTable::from_program(&program) {
            Ok(res) => res,
            Err(_) => {
                todo!("Print error")
            },
        };
        
        match self.parse_definitions(&symbols) {
            Ok(_) => (),
            Err(_) => todo!("Error handling"),
        }
        
        symbols
            .expressions
            .into_iter()
            .for_each(|e| {
                let env = self.clone_env();
                /* This is sad. Fix this? (;_;) */
                let cloned = Spanned { inner: e.inner.clone(), span: e.span };

                match self.synth(&cloned) {
                    Ok(TypedExpr { typ, inner: exp }) => {
                        println!("Type: {}", typ.eval(&env));
                        println!("Normal form: {}", exp.eval(&env));
                    },
                    Err(err) => todo!("Print error report with ariadne"),
                }
            })
    }
}

#[cfg(test)]
mod ctx_tests {
    use std::num::NonZeroU32;
    use super::*;

    fn parse_de_brujin_indices() {
        let syms = [1, 2, 3, 4]
            .into_iter()
            .map(NonZeroU32::new)
            .map(|x| x.unwrap())
            .map(Symbol)
            .collect::<Vec<_>>();

        todo!("Finish this test")
    }
}