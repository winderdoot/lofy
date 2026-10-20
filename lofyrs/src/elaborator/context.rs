#![doc = include_str!("../../docs/context.md")]

use std::collections::HashMap;
use std::rc::Rc;

use chumsky::span::{SimpleSpan, Spanned};
use itertools::Itertools;
use crate::common::interner::*;
use crate::elaborator::core_ast::ExprToString;
use crate::elaborator::globals::{GlobalCtx, GlobalId};
use crate::elaborator::symbol_order::{Definition, SymbolTable};
use crate::elaborator::{core_ast::CoreExpr, checker::*, errors::*, read_back::{ReadBackVal}};
use crate::parser::{ast::*};
use crate::elaborator::evaluation::{value::*};

#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub enum LofyBuiltin {
    PairTCtr,
    PairDCtr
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
    pub globals: GlobalCtx,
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
        let typ = self.interner.get_or_intern("Type");

        self.define(&with_empty_span(typ), Val::universe(), Val::universe()).expect("Should never fail");

        let fst = self.interner.get_or_intern("Pair");
        let snd = self.interner.get_or_intern("pair");

        self.builtin_to_sym.insert(LofyBuiltin::PairTCtr, fst);
        self.builtin_to_sym.insert(LofyBuiltin::PairDCtr, snd);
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
        // enter scope
        self.maps.push(HashMap::new());
        
        let res = f(self);
    
        // exit scope    
        /* If we're in global scope, do nothing */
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
        let val = Val::neut(typ.clone(), Neut::level(self.current_level()));
        self.define(sym, val, typ)
    }

    pub fn define_neut_fresh(&mut self, typ: Val) -> Result<Spanned<Symbol>, LofyError> {
        let sym = self.gen_fresh_sym();
        self.define_neut(&sym, typ)?;
        Ok(sym)
    }

    pub fn sym_to_ind(&self, sym: Symbol) -> Option<usize> {
        for map in self.maps.iter().rev() {
            if let Some(info) = map.get(&sym) {
                return Some(self.current_level() - info.stack_depth - 1)
            }
        }

        return None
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

/// Parsing language elements
impl Ctx {
    pub fn parse_let_decl(&mut self, decl: &LetDecl, span: SimpleSpan) -> Result<(), LofyError> {
        let TypedExpr { typ: typ_out, inner: def_out  } = self.synth_let(decl, span)?;
        let env = self.as_env();
        let bind_val = def_out.eval(env);
        let bind_typ = typ_out.eval(env);

        self.define(&decl.name, bind_val, bind_typ)
    }

    pub fn parse_fun_decl(&mut self, decl: &FunDecl, span: SimpleSpan, is_recursive: bool) -> Result<(), LofyError> {
        let FunDecl { name, args, target, body } = decl;
        let TypedExpr { typ: fun_typ, inner } = self.synth_fun(Some(name), args, Some(target), body, is_recursive)?;

        let fun_val = inner.eval(self.as_env());
        let fun_typ_val = fun_typ.eval(self.as_env());

        self.define(name, fun_val, fun_typ_val)
    }

    fn match_expr_to_data_type(&mut self, target: &Spanned<Expr>, ct_global: GlobalId, params: &[Symbol]) -> Result<CoreExpr, LofyError> {
        let target_out = self.check(target, Val::universe())?;
        let target_val = target_out.eval(self.as_env());
        let target_ret = target_val.read_back(self, &Val::universe());

        /* We have to ensure that:
         * 1. The expression returned by a DC is a Type
         * 2. The expressions value is a neutral application of the TC
         * Note: Ctx::check already ensures that the types of the values
         * in the application are correct. We still need to check that each 
         * argument that corresponds to a parameter is excatly the same as
         * in the declaration of the type. */

        let ValKind::Neut { typ: _, neut } = target_val.as_ref() else {
            return Err(ValueError::ExpectedStr {
                span: target.span,
                expected: "a neutral".to_string(),
                got: target_ret.clone() 
            }.into());
        };
        let NeutKind::App { fun, args } = neut.as_ref() else {
            return Err(ValueError::ExpectedStr {
                span: target.span,
                expected: "a neutral application".to_string(),
                got: target_ret.clone() 
            }.into());
        };
        let NeutKind::Global(glob) = fun.as_ref() else {
            return Err(ValueError::ExpectedStr {
                span: target.span,
                expected: format!("global '{}'", ct_global),
                got: target_ret.clone() 
            }.into());
        };
        if *glob != ct_global {
            return Err(ValueError::ExpectedStr {
                span: target.span,
                expected: format!("global '{}'", ct_global),
                got: target_ret.clone() 
            }.into());
        }
        if args.len() != params.len() {
            return Err(ValueError::ExpectedStr {
                span: target.span,
                expected: format!("'{}' parameters", params.len()),
                got: target_ret.clone() 
            }.into());
        }
        
        let errs = args
            .iter()
            .zip(params.iter())
            .filter_map(|(arg, param)| {
                let i = self.sym_to_ind(*param).unwrap();
                let expected = TypedVal::new(self.typ(i), self.def(i));
                if *arg != expected {
                    return Some(ValueError::ExpectedStr {
                        span: target.span,
                        expected: format!("'{}' parameters", params.len()),
                        got: target_ret.clone() 
                    }.into());
                }
                None
            })
            .collect::<Vec<LofyError>>();

        if !errs.is_empty() {
            Err(LofyError::Many(errs))
        } else {
            Ok(target_ret)
        }
    }

    pub fn parse_data_decl(&mut self, decl: &DataDecl, span: SimpleSpan) -> Result<(), LofyError> {
        let DataDecl { name, params, indices, makers } = decl;
        let prev_env = self.as_env().to_vec();

        /* Begin new scope and go over all parameters/indices, checking their types */
        // self.enter_scope();

        let mut arg_types = vec![];
        let mut param_names = vec![];
        /* Introduce all parameters and check their types */
        for spanned_arg in params {
            let Spanned { inner: arg, span } = spanned_arg;
            let FullArg { name: arg_name, typ: arg_typ } = arg;
            let out_arg_type = self.check(arg_typ, Val::universe())?;
            let arg_typ_val = out_arg_type.eval(self.as_env());

            self.define_neut(arg_name, arg_typ_val.clone())?;

            arg_types.push(arg_typ_val);
            param_names.push(arg_name.inner);
        }
        /* Indices are not brought into scope, but still need their types checked */
        for arg_typ in indices {
            let out_arg_type = self.check(arg_typ, Val::universe())?;
            let arg_typ_val = out_arg_type.eval(self.as_env());
            
            arg_types.push(arg_typ_val);
        }

        let tconstr_glob = self.globals.define(**name);
        let tconstr_typ = self.calc_fun_type(&prev_env, &arg_types, &CoreExpr::Universe);
        let tconstr_val = Val::neut(tconstr_typ.clone(), Neut::global(tconstr_glob));

        /* Temporarily insert the type constructor into context.
         * This is so that individual data constructors can make use of
         * it's type and value. It will be dropped with the declaration scope
         * and reintroduced later. The data constructors don't mind this as the type and value
         * will remain consistent with the new definitions that happen at the end of this function. */

        self.define(name, tconstr_val.clone(), tconstr_typ.clone())?;

        /* Save an environment that will be used to define data maker function types.
         * It contains the De Brujin Index of the data type definition. */
        let dt_env = self.rc_env();

        /* Save types and values for all data constructors. They will be properly defined,
         * once we exit the declaration scope. */
        let mut maker_globs = vec![];
        let mut maker_types = vec![];
        let mut maker_vals = vec![];
        let mut maker_names = vec![];

        for maker in makers {
            /* Each data constructor has it's own scope for
             * introducing new binders */
            // self.enter_scope();

            let DataMaker { name: maker_name, args, target } = &**maker;
            let mut maker_arg_types = vec![];

            /* If an argument is named then we introduce it into scope,
             * collect the type anyway. */
            for arg in args {
                let Spanned { inner, span: _ } = arg;
                let AnonArg { name, typ } = inner;
                let out_arg_type = self.check(typ, Val::universe())?;
                let arg_typ_val = out_arg_type.eval(self.as_env());

                if let Some(name) = name {
                    self.define_neut(name, arg_typ_val.clone())?;
                }

                maker_arg_types.push(arg_typ_val);
            }

            /* If provided, get the returned type of the data constructor */
            let target = target
                .as_ref()
                .map(|target| {
                    self.match_expr_to_data_type(target, tconstr_glob, &param_names)
                })
                /* If not, get it by taking the value of the type constructor
                 * and applying a list of it's parameters to itself */
                .unwrap_or_else(|| {
                    if !indices.is_empty() {
                        return Err(TypeError::DataMakerReturnTypeMissing {
                            whole: span,
                            type_constr: name.span,
                            data_constr: maker_name.span 
                        }.into())
                    }
                    
                    let tc_typed_params = param_names 
                        .iter()
                        .map(|name| {
                            let i = self.sym_to_ind(*name).unwrap();
                            TypedVal::new(self.typ(i), self.def(i))
                        })
                        .collect::<Vec<_>>();
                    
                    let target_val = Val::neut(Val::universe(), Neut::app(Neut::global(tconstr_glob), Rc::from(tc_typed_params)));
                    let target_out = target_val.read_back(self, &Val::universe());
                    
                    Ok::<CoreExpr, LofyError>(target_out)
                })?;

            /* Create the type signature of the data constructor, prepending parameters from 
                * the top of the data type declaration. */
            let dconstr_glob = self.globals.define(**maker_name);
            let dconstr_typ = self.calc_fun_type(&dt_env, &maker_arg_types, &target);
            let dconstr_val = Val::neut(dconstr_typ.clone(), Neut::global(dconstr_glob));

            /* Save information about each data constructor so that they can be remade after we exit the declaration scope. */
            maker_globs.push(dconstr_glob);
            maker_types.push(dconstr_typ);
            maker_vals.push(dconstr_val);
            maker_names.push(maker_name);
                
            //self.exit_scope();
        }

        //self.exit_scope();

        /* Redefine type constructor */
        self.define(name, tconstr_val, tconstr_typ)?;
        self.globals.add_type_constructor(tconstr_glob, maker_globs);
        
        let errs = maker_names
            .into_iter()
            .zip(maker_vals)
            .zip(maker_types)
            .filter_map(|((name, val), typ)| {
                self.define(name, val, typ).err()
            })
            .collect::<Vec<_>>();
    
        if !errs.is_empty() {
            Err(LofyError::Many(errs))
        } else {
            Ok(())
        }
    }

    pub fn parse_definitions(&mut self, symbols: &SymbolTable) -> Result<(), LofyError> {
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
                        if is_recursive {
                            panic!("Recursion not yet supported.");
                        }
                        self.parse_fun_decl(fun_decl, def.span, is_recursive)
                    },
                    Definition::Data(data_decl) => self.parse_data_decl(data_decl, def.span),
                };

                Some(res)
            })
            .filter_map(|r| r.err())
            .collect::<Vec<_>>();

        if !errors.is_empty() {
            Err(LofyError::Many(errors))
        }
        else {
            Ok(())
        }
    }

    pub fn run_program(&mut self, program: RawAst) -> Result<(), LofyError> {
        let symbols = SymbolTable::from_program(&program)?;
        
        self.parse_definitions(&symbols)?;
    
        let vec: Vec<_> = symbols
            .expressions
            .into_iter()
            .map(|e| {
                let env = self.rc_env();
                /* This is sad. Fix this? (;_;) */
                let cloned = Spanned { inner: e.inner.clone(), span: e.span };

                // TODO: DEBUG this 'Fun(x: Fun(Type, Type), Fun(x, Type))'

                match self.synth(&cloned) {
                    Ok(TypedExpr { typ, inner: exp }) => {

                        let typ_val = typ.eval(&env);
                        let typ_out = typ_val.read_back(self, &Val::universe());
                        let exp_out = exp.eval(&env).read_back(self, &typ_val);

                        println!("{}: {}", exp_out.to_string(self), typ_out.to_string(self));

                        Ok(())
                    },
                    Err(err) => Err(err),
                }
            })
            .filter(|res| {
                match res {
                    Ok(_) => false,
                    Err(_) => true,
                }})
            .map(|res| {
                let Err(err) = res else {
                    panic!() // after filtering only Err() wariant there is no object of type Ok()
                };
                err
            })
            .collect();     

        if vec.is_empty() {
            Ok(())
        } else {
            Err(LofyError::Many(vec))
        }            
    }
}

#[cfg(test)]
mod ctx_tests {
    use std::num::NonZeroU32;
    use super::*;

    fn parse_de_brujin_indices() {
        _ = [1, 2, 3, 4]
            .into_iter()
            .map(NonZeroU32::new)
            .map(|x| x.unwrap())
            .map(Symbol)
            .collect::<Vec<_>>();

        todo!("Finish this test")
    }
}