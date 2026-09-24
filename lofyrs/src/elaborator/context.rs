use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use chumsky::span::{SimpleSpan, Spanned};

use crate::common::interner::*;
use crate::elaborator::{checker::*, errors::*, read_back::{ReadBackNeut, ReadBackVal}, symbol_order::{SymbolTable, *}};
use crate::parser::ast::*;
use crate::runtime::{closure::Closure, value::*};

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

/// Basic context operations and translating de Brujin indices
impl Ctx {
    pub fn insert_builtins(&mut self, interner: &mut Interner) {
        let nat_name = "Nat".to_string();
        let add_name = "add".to_string();
        let mul_name = "mul".to_string();

        let nat = interner.get_or_intern(&nat_name);
        let add = interner.get_or_intern(&add_name);
        let mul = interner.get_or_intern(&mul_name);

        self.built_ins.insert(nat_name, nat);
        self.built_ins.insert(add_name, add);
        self.built_ins.insert(mul_name, mul);
    }

    pub fn builtin_sym(&self, str: &str) -> Symbol {
        self.built_ins[str]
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

    pub fn define(&mut self, sym: Symbol, val: Val, typ: Val) {
        let len = self.len();
        self.map.entry(sym).or_default().push(len);
        if let Some(current_scope) = self.scope_symbols.last_mut() {
            current_scope.push(sym);
        }
        self.vals.push(val);
        self.types.push(typ);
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

    pub fn swap_val(&mut self, ind: usize, val: Val) {
        let len = self.len();
        self.vals[len - ind - 1] = val;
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
    pub fn parse_let_decl(&mut self, decl: &LetDecl, span: SimpleSpan) {
        let TypedExpr { typ: typ_out, val: def_out  } = match self.synth_let(&decl, span) {
            Ok(res) => res,
            Err(err) => {
                todo!("Handle err")
            },
        };
        let env = self.as_env();
        let bind_val = def_out.eval(env);
        let bind_typ = typ_out.eval(&env);

        if let Err(err) = self.define_unique(*decl.name, bind_val, bind_typ) {
            todo!("Handle err")
        }
    }

    pub fn parse_fun_decl(&mut self, decl: &FunDecl, span: SimpleSpan, is_recursive: bool) {
        let FunDecl { name, args, target, body } = decl;
        let prev_env = self.as_env().to_vec();

        /* Begin new scope and introduce all function arguments, checking their types */
        self.enter_scope();
        let arg_types = args
            .iter()
            .map(|s| (&s.inner, s.span))
            .map(|(arg, span)| {
                let FullArg { name: arg_name, typ: arg_type } = arg;
                let out_arg_type = match self.check(arg_type, Val::Universe) {
                    Ok(e) => e,
                    Err(err) => todo!("Print error"),
                };
                /* Neutral binder values contain the de Brujin index. 
                 * After introducing a new binder to the context, it's de brujin index is always 0,
                 * so there's no need to look it up */
                let env = self.as_env();
                let arg_typ = out_arg_type.eval(&env);
                let arg_val = Val::Neut { typ: Rc::new(arg_typ.clone()), neut: Neut::Ind(0) };
                if let Err(err) = self.define_unique(arg_name.inner, arg_val, arg_typ.clone()) {
                    todo!("Error");
                }

                arg_typ
            })
            .collect::<Vec<_>>();

        /* Verify that range is a type */
        let out_target = match self.check(target, Val::Universe) {
            Ok(e) => e,
            Err(err) => todo!("Print error"),
        };
        
        /* If function is recursive then we need to introduce it's symbol as a neutral Ind.
         * We do so after the last argument, so that we can evaluate the type of the recusrive function.
         * This way a recursive lambda can look up the Ind representing itself. */
        let inner_pitype = Val::PiType(PiType { 
            domain: Rc::new(arg_types.last().unwrap().clone()),
            range: Closure::wrap_expr(&prev_env, 1, out_target.clone())
        });
        let fun_type = arg_types
            .into_iter()
            .rev()
            .skip(1)
            .fold(inner_pitype, |acc, typ| {
                Val::PiType(PiType { 
                    domain: Rc::new(typ), 
                    range: Closure::wrap_expr(&prev_env, 1, acc.read_back(self, Val::Universe)) 
                })
            });
        if is_recursive {        
            let res = self.define_unique(name.inner, Val::Neut { typ: Rc::new(fun_type.clone()), neut: Neut::Ind(0) }, fun_type.clone());
            if let Err(err) = res {
                todo!("Report error - this shouldn't happen though")
            }
        }
        /* Now we can check it's body */
        let target_val = out_target.eval(self.as_env());
        let body_out = match self.check(body, target_val) {
            Ok(res) => res,
            Err(err) => todo!("err"),
        };

        /* Here we exit the function declaration scope.
         * fun_typ still uses indices that belong to this scope, but it's built up by
         * nesting closures that bind to those indices, so the resulting values are meaningfull. */
        self.exit_scope();

        let fun_val =
        if is_recursive {
            /* A recursive lambda is meant to be applied with one extra argument that is it's own copy. */
            Val::RecLambda(Closure::wrap_expr(self.as_env(), args.len() + 1, body_out))
        } else {
            Val::Lambda(Closure::wrap_expr(self.as_env(), args.len(), body_out))
        };

        if let Err(err) = self.define_unique(name.inner, fun_val, fun_type) {
            todo!("{}", err)
        }
    }

    pub fn extend_from_symbol_table(&mut self, symbols: &SymbolTable) -> Result<(), ()> {
        symbols
            .order
            .clone()
            .into_iter()
            .for_each(|s| {
                let Some(def) = &symbols.definitions.get(&s) else {
                    /* Symbol present in symbol order is not defined in this program.
                     * Check if it exists, otherwise throw error. */
                    if self.sym_to_ind(s).is_none() {
                        todo!("Print error with ariadne");
                    }
                    return;
                };
                match def.inner {
                    Definition::Let(let_decl) => self.parse_let_decl(let_decl, def.span),
                    Definition::Fun(fun_decl) => {
                        let is_recursive = symbols.recursive.contains(&fun_decl.name);
                        self.parse_fun_decl(fun_decl, def.span, is_recursive)
                    },
                    Definition::Data(data_decl) => todo!(),
                }
            });

        Ok(())
    }

    pub fn parse_program(&mut self, program: Program) {
        let symbols = match SymbolTable::from_program(&program) {
            Ok(res) => res,
            Err(_) => {
                todo!("Print error")
            },
        };
        
        match self.extend_from_symbol_table(&symbols) {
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
                    Ok(TypedExpr { typ, val: exp }) => {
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