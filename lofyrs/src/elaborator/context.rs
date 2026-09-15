use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use chumsky::span::Spanned;

use crate::common::interner::*;
use crate::elaborator::core_ast::CoreExpr;
use crate::elaborator::errors::TypeError;
use crate::elaborator::symbol_order::SymbolTable;
use crate::parser::ast::{Expr, LetDecl};
use crate::runtime::value::*;
use crate::elaborator::symbol_order::*;

/// Structure that contains type and value information. Used to translate symbols to De Brujin
#[derive(Default, Clone, PartialEq, Eq, Debug)]
pub struct Ctx {
    vals: Vec<Val>,
    types: Vec<Val>,
    /* Symbol -> List of stack depths for each shadowing definitions */
    map: HashMap<Symbol, Vec<usize>>,
    /* List of symbols present in a scope */
    scope_symbols: Vec<Vec<Symbol>>,
    built_ins: HashMap<String, Symbol>
}

impl Ctx {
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

    pub fn define_unique(&mut self, sym: Symbol, val: Val, typ: Val) -> Option<usize> {
        let len = self.len();
        if self.map.contains_key(&sym) {
            return None;
        }
        self.map.entry(sym).or_default().push(len);
        if let Some(current_scope) = self.scope_symbols.last_mut() {
            current_scope.push(sym);
        }
        self.vals.push(val);
        self.types.push(typ);
        let ind = self.sym_to_ind(sym);
        Some(ind.expect("The symbol was defined and but is missing from the stack"))
    }

    pub fn define(&mut self, sym: Symbol, val: Val, typ: Val) -> usize {
        let len = self.len();
        self.map.entry(sym).or_default().push(len);
        if let Some(current_scope) = self.scope_symbols.last_mut() {
            current_scope.push(sym);
        }
        self.vals.push(val);
        self.types.push(typ);
        let ind = self.sym_to_ind(sym);
        ind.expect("The symbol was defined and but is missing from the stack")
    }

    fn sym_to_ind(&self, sym: Symbol) -> Option<usize> {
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

    pub fn as_env(&self) -> &Vec<Val> {
        &self.vals
    }
}

impl Ctx {
    pub fn synth(&mut self, e: &Spanned<Expr>) -> Result<(CoreExpr, CoreExpr), TypeError> {
        match &e.inner {
            Expr::NumLit(n) => {
                let val = CoreExpr::Constr;
                let typ = CoreExpr::TConstr;
                Ok((val, typ))
            },
            Expr::Ident(symbol) => todo!(),
            Expr::BinOp { operation, left, right } => todo!(),
            Expr::Application { exp, args } => todo!(),
            Expr::PiType { args, target } => todo!(),
            Expr::SigmaType { arg, target } => todo!(),
            Expr::Match { target, branches } => todo!(),
            Expr::Lambda { args, target, body } => todo!(),
            Expr::Pair { fst, snd } => todo!(),
        }
    }

    pub fn check(&mut self, e: &Spanned<Expr>, t: Val) -> Result<CoreExpr, TypeError> {
        todo!()
    }

    pub fn parse_symbols<'a>(&mut self, symbols: SymbolTable<'a>) {
        symbols
            .order
            .into_iter()
            .for_each(|s| {
                let def = &symbols.definitions[&s];
                match def.inner {
                    Definition::Let(let_decl) => {
                        let LetDecl { name, typ: typ_hint, def } = let_decl;
                        let (out_exp, out_typ) = match self.synth(def) {
                            Ok(ret) => ret,
                            Err(err) => {
                                // TODO: Error report
                                println!("{}", err);
                                return;
                            }
                        };
                        if let Some(typ_hint) = typ_hint {
                            let out_hint = match self.check(typ_hint, Val::Universe) {
                                Ok(ret) => ret,
                                Err(err) => {
                                    // TODO: Error report
                                    println!("{}", err);
                                    return;
                                }
                            };
                            if out_hint != out_typ {
                                // TODO: Error report
                                println!("bad type");
                                return;
                            }
                        }
                        let env = self.as_env().clone();
                        let val = out_exp.eval(&env);
                        let typ = out_typ.eval(&env);
                        if let None = self.define_unique(name.inner, val, typ) {
                            println!("");
                            // TODO: Error report
                        }
                    },
                    Definition::Fun(fun_decl) => todo!(),
                    Definition::Data(data_decl) => todo!(),
                }
            });
        
        symbols
            .expressions
            .into_iter()
            .for_each(|e| {
                let env = self.as_env().clone();
                /* This is sad. Fix this? (;_;) */
                let cloned = Spanned { inner: e.inner.clone(), span: e.span };
                match self.synth(&cloned) {
                    Ok((exp, typ)) => {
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