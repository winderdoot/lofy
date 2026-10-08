#![doc = include_str!("../../docs/context.md")]

use std::collections::HashMap;
use std::rc::Rc;

use chumsky::span::{SimpleSpan, Spanned};
use crate::common::interner::*;
use crate::elaborator::globals::{GlobalCtx, GlobalId};
use crate::elaborator::symbol_order::{Definition, SymbolTable};
use crate::elaborator::{core_ast::CoreExpr, checker::*, errors::*, read_back::{ReadBackNeut, ReadBackVal}};
use crate::parser::{DUMMY, ast::*};
use crate::elaborator::evaluation::{value::*};

#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub enum LofyBuiltin {
    PairTCtr,
    PairDCtr
}

/// Structure that contains information on the definitions and types of all encountered symbols.
/// For each introduced symbol x it will hold it's definition (for example the lambda expression that is represented by a function name)
/// and it's type (Fun(X, Y)).
/// Used to translate symbols to De Brujin indices.
/// See [De Brujin Indices](self) for details.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ctx {
    /// Stack of definitons of symbols that were introduced
    defs: Vec<Val>,
    /// Stack of types of symbols that were introduced
    types: Vec<Val>,
    /// Symbol -> List of stack depths for each shadowing definition
    // TODO  change this to Vec<HashMap<Symbol, usize>> - vector is a stack of scopes. Inside each scope no shadowing
    map: HashMap<Symbol, Vec<usize>>,
    /// List of symbols present in each scope
    scope_symbols: Vec<Vec<Symbol>>,
    builtin_to_sym: HashMap<LofyBuiltin, Symbol>,
    /// Stored information about global symbols
    pub globals: GlobalCtx
}

impl Default for Ctx {
    fn default() -> Self {
        Self { 
            defs: Default::default(), 
            types: Default::default(),
            map: Default::default(),
            scope_symbols: Default::default(),
            globals: Default::default(),
            builtin_to_sym: Default::default(), 
        }
    }
}

/// Basic context operations and translating De Brujin indices
impl Ctx {
    pub fn insert_builtins(&mut self, interner: &mut Interner) {
        let fst = interner.get_or_intern("Pair");
        let snd = interner.get_or_intern("pair");

        self.builtin_to_sym.insert(LofyBuiltin::PairTCtr, fst);
        self.builtin_to_sym.insert(LofyBuiltin::PairDCtr, snd);
    }

    pub fn builtin_to_sym(&self, builtin: &LofyBuiltin) -> Symbol {
        self.builtin_to_sym[builtin]
    }

    pub fn current_level(&self) -> usize {
        self.defs.len()
    }

    pub fn enter_scope(&mut self) {
        self.scope_symbols.push(Vec::new());
    }

    /// TODO: FIX THIS so that we actually remove things from defs and types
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

    /// Define a new symbol in the current scope, maxing it's current De Brujin index 0. 
    /// The index will change as more symbols are introduced.
    /// If a symbol with this name already exists, return an Err.
    pub fn define_unique(&mut self, sym: Symbol, val: Val, typ: Val) -> Result<(), ElaborationError> {
        let len = self.current_level();
        if self.map.contains_key(&sym) {
            return Err((SemanticError::NameCollision { symbol: sym, first_use: None, second_use: None }).into());
        }
        self.map.entry(sym).or_default().push(len);
        if let Some(current_scope) = self.scope_symbols.last_mut() {
            current_scope.push(sym);
        }
        self.defs.push(val);
        self.types.push(typ);
        Ok(())
    }

    /// Define a new symbol in the current scope, maxing it's current De Brujin Index 0. The index will change as more symbols are introduced
    pub fn define(&mut self, sym: Symbol, val: Val, typ: Val) {
        let len = self.current_level();
        self.map.entry(sym).or_default().push(len);
        if let Some(current_scope) = self.scope_symbols.last_mut() {
            current_scope.push(sym);
        }
        self.defs.push(val);
        self.types.push(typ);
    }

    /* TODO: Function for introducing a local binder with a neutral value 
     * it should disallow this binder getting shadowed in the same scope.
    */

    pub fn sym_to_ind(&self, sym: Symbol) -> Option<usize> {
        let Some(vec) = self.map.get(&sym) else {
            return None;
        };
        let Some(depth) = vec.last() else {
            return None;
        };
        Some(self.current_level() - depth - 1)
    }

    pub fn def(&self, ind: usize) -> Val {
        self.defs[self.current_level() - ind - 1].clone()
    }

    pub fn typ(&self, ind: usize) -> Val {
        self.types[self.current_level() - ind - 1].clone()
    }

    pub fn as_env(&self) -> &[Val] {
        self.defs.as_slice()
    }

    pub fn rc_env(&self) -> Rc<[Val]> {
        Rc::from(self.defs.as_slice())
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

    fn match_expr_to_data_type(&mut self, target: &Spanned<Expr>, ct_global: GlobalId, params: &[Symbol]) -> Result<CoreExpr, ElaborationError> {
        let target_out = self.check(&target, Val::universe())?;
        let target_val = target_out.eval(self.as_env());
        let target_ret = target_val.read_back(&self, &Val::universe());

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
            .collect::<Vec<ElaborationError>>();

        if errs.len() != 0 {
            Err(ElaborationError::Many(errs))
        } else {
            Ok(target_ret)
        }
    }

    pub fn parse_data_decl(&mut self, decl: &DataDecl, span: SimpleSpan) -> Result<(), ElaborationError> {
        let DataDecl { name, params, indices, makers } = decl;
        let prev_env = self.as_env().to_vec();

        /* Begin new scope and go over all parameters/indices, checking their types */
        self.enter_scope();

        let mut arg_types = vec![];
        let mut param_names = vec![];
        /* Introduce all parameters and check their types */
        for spanned_arg in params {
            let Spanned { inner: arg, span } = spanned_arg;
            let FullArg { name: arg_name, typ: arg_typ } = arg;
            let out_arg_type = self.check(arg_typ, Val::universe())?;
            let arg_typ_val = out_arg_type.eval(self.as_env());

            let arg_val = Val::neut(arg_typ_val.clone(), Neut::ind(0));
            self.define_unique(arg_name.inner, arg_val, arg_typ_val.clone())?;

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

        self.define_unique(name.inner, tconstr_val.clone(), tconstr_typ.clone())?;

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
            self.enter_scope();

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
                    let arg_val = Val::neut(arg_typ_val.clone(), Neut::ind(0));
                    self.define_unique(name.inner, arg_val, arg_typ_val.clone())?;
                }

                maker_arg_types.push(arg_typ_val);
            }

            /* If provided, get the returned type of the data constructor */
            let target = target
                .as_ref()
                .map(|target| {
                    Ok(self.match_expr_to_data_type(&target, tconstr_glob, &param_names)?)
                })
                /* If not, get it by taking the value of the type constructor
                 * and applying a list of it's parameters to itself */
                .unwrap_or_else(|| {
                    if indices.len() != 0 {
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
                    let target_out = target_val.read_back(&self, &Val::universe());
                    
                    Ok::<CoreExpr, ElaborationError>(target_out)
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
                
            self.exit_scope();
        }

        self.exit_scope();

        /* Redefine type constructor */
        self.define_unique(name.inner, tconstr_val, tconstr_typ)?;
        self.globals.add_type_constructor(tconstr_glob, maker_globs);
        
        let errs = maker_names
            .into_iter()
            .zip(maker_vals.into_iter())
            .zip(maker_types.into_iter())
            .filter_map(|((name, val), typ)| {
                self.define_unique(**name, val, typ).err()
            })
            .collect::<Vec<_>>();
    
        if errs.len() != 0 {
            Err(ElaborationError::Many(errs))
        } else {
            Ok(())
        }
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
                    Definition::Data(data_decl) => self.parse_data_decl(data_decl, def.span),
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

    pub fn run_program(&mut self, program: RawAst) {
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
                let env = self.rc_env();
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