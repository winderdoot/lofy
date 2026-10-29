use std::rc::Rc;

use chumsky::span::{SimpleSpan, Spanned};
use crate::common::interner::*;
use crate::common::universe_id::UniId;
use crate::elaborator::context::Ctx;
use crate::elaborator::core_ast::ExprToString;
use crate::elaborator::data_types::{GlobalId};
use crate::elaborator::read_back::ReadBackType;
use crate::elaborator::symbol_order::{Definition, SymbolTable};
use crate::elaborator::{core_ast::Expr, checker::*, errors::*, read_back::{ReadBackVal}};
use crate::parsing::{ast::*};
use crate::elaborator::evaluation::{value::*};

/// Parsing language elements
impl Ctx {
    pub fn parse_let_decl(&mut self, decl: &LetDecl, span: SimpleSpan) -> Result<(), LofyError> {
        let Typed { typ: typ_out, inner: def_out  } = self.synth_let(decl, span)?;
        let env = self.as_env();
        let bind_val = def_out.eval(env);
        let bind_typ = typ_out.eval(env);

        self.define(&decl.name, bind_val, bind_typ)
    }

    pub fn parse_fun_decl(&mut self, decl: &FunDecl, _span: SimpleSpan, is_recursive: bool) -> Result<(), LofyError> {
        let FunDecl { name, args, target, body } = decl;
        let Typed { typ: fun_typ, inner } = self.synth_fun(Some(name), args, Some(target), body, is_recursive)?;

        let fun_val = inner.eval(self.as_env());
        let fun_typ_val = fun_typ.eval(self.as_env());

        self.define(name, fun_val, fun_typ_val)
    }

    fn match_expr_to_data_type(
        &mut self, target: &Spanned<RawExpr>, 
        ct_global: GlobalId, 
        params: &[Symbol],
        indices_num: usize
    ) -> Result<Type<Expr>, LofyError> {
        let target_out = self.check_type(target)?;
        let target_val = target_out.eval(self.as_env());
        let target_ret = target_val.read_back_type(self);

        /* We have to ensure that:
         * 1. The expression returned by a DC is a Type
         * 2. The expressions value is a neutral application of the TC or a Global
         * Note: Ctx::check already ensures that the types of the values
         * in the application are correct. We still need to check that each 
         * argument that corresponds to a parameter is exactly the same as
         * in the declaration of the type. */   
        
        let ValKind::Neut { typ: _, neut } = target_val.as_ref() else {
            return Err(ValueError::ExpectedStr {
                span: target.span,
                expected: "type that is being defined".to_string(),
                got: target_ret.inner.clone(),
                names: self.get_names()
            }.into());
        };
        
        if let NeutKind::Global(glob) = neut.as_ref() {
            if *glob != ct_global {
                return Err(ValueError::ExpectedStr {
                    span: target.span,
                    expected: format!("global '{}'", ct_global),
                    got: target_ret.inner.clone(),
                    names: self.get_names()
                }.into());
            }
            return Ok(target_ret)
        }

        let NeutKind::App { fun, args } = neut.as_ref() else {
            return Err(ValueError::ExpectedStr {
                span: target.span,
                expected: "a neutral application or global".to_string(),
                got: target_ret.inner.clone(),
                names: self.get_names() 
            }.into());
        };
        let NeutKind::Global(glob) = fun.as_ref() else {
            return Err(ValueError::ExpectedStr {
                span: target.span,
                expected: format!("global '{}'", ct_global),
                got: target_ret.inner.clone(),
                names: self.get_names()
            }.into());
        };

        if *glob != ct_global {
            return Err(ValueError::ExpectedStr {
                span: target.span,
                expected: format!("global '{}'", ct_global),
                got: target_ret.inner.clone(),
                names: self.get_names()
            }.into());
        }

        if args.len() != params.len() + indices_num {
            return Err(ValueError::ExpectedStr {
                span: target.span,
                expected: format!("'{}' parameters", params.len()),
                got: target_ret.inner.clone(),
                names: self.get_names()
            }.into());
        }
        
        let errs = args
            .iter()
            .zip(params.iter())
            .filter_map(|(arg, param)| {
                let i = self.sym_to_ind(*param).unwrap();
                let expected = self.def(i);
                if arg.inner != expected {
                    return Some(ValueError::ExpectedStr {
                        span: target.span,
                        expected: format!("'{}' parameters", params.len()),
                        got: target_ret.inner.clone(),
                        names: self.get_names()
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

    /* 
        1. Save information about the TCtr
        2. Parse each DCtr
           - Check each field
             - Get it's type
             - Check for soundness
             - If sound, calculate universe level (can save as 0 if it refers to TCtr soundly)
        3. After all DCtr checked, calculate TCtr instance universe level
        4. Then exit scope, redefine the TCtr with the proper universe level
        5. Redefine each DCtr again, using the proper TCtr definiton
     */
    pub fn parse_data_decl(&mut self, decl: &DataDecl, span: SimpleSpan) -> Result<(), LofyError> {
        let DataDecl { name, params, indices, makers } = decl;
        let prev_env = self.as_env().to_vec();

        struct DatatypeInfo<'a> {
            tconstr_val: Val,
            tconstr_typ: Val,
            tconstr_glob: GlobalId,
            maker_globs: Vec<GlobalId>,
            maker_vals: Vec<Val>,
            maker_types: Vec<Val>,
            maker_names: Vec<&'a Spanned<Symbol>>
        }

        /* Begin new scope and go over all parameters/indices, checking their types */
        let result = self.with_scope(|ctx| -> Result<DatatypeInfo, LofyError> {

            let mut arg_types = vec![];
            let mut param_names = vec![];
            let mut param_types = vec![];
            /* Introduce all parameters and check their types */
            for spanned_arg in params {
                let Spanned { inner: arg, span: _ } = spanned_arg;
                let FullArg { name: arg_name, typ: arg_typ } = arg;
                let out_arg_type = ctx.check_type(arg_typ)?;
                let arg_typ_val = out_arg_type.eval(ctx.as_env());

                ctx.define_neut(arg_name, arg_typ_val.clone())?;

                let typ = Type::new(arg_typ_val, out_arg_type.uni);
                arg_types.push(typ.clone());
                param_types.push(typ);
                param_names.push(arg_name);
            }
            /* Indices are not brought into scope, but still need their types checked */
            for arg_typ in indices {
                let out_arg_type = ctx.check_type(arg_typ)?;
                let arg_typ_val = out_arg_type.eval(ctx.as_env());
                
                arg_types.push(Type::new(arg_typ_val, out_arg_type.uni));
            }

            let tconstr_glob = ctx.globals.define(**name);
            let tconstr_typ = if !arg_types.is_empty() {
                /* TODO: Algorithm to calculate universe of the tconstr application */
                ctx.calc_fun_type(&prev_env, &arg_types, &Type::new(Expr::Universe(UniId::ZERO), UniId::ONE))
            } else {
                Val::universe(UniId::ZERO)
            };
            let tconstr_val = Val::neut(tconstr_typ.clone(), Neut::global(tconstr_glob));

            /* Temporarily insert the type constructor into context.
            * This is so that individual data constructors can make use of
            * it's type and value. It will be dropped with the declaration scope
            * and reintroduced later. The data constructors don't mind this as the type and value
            * will remain consistent with the new definitions that happen at the end of this function. */

            ctx.define(name, tconstr_val.clone(), tconstr_typ.clone())?;

            /* Save an environment that will be used to define data maker function types.
            * It contains the De Brujin Index of the data type definition. */
            let dt_env = ctx.rc_env();

            /* Save types and values for all data constructors. They will be properly defined,
            * once we exit the declaration scope. */
            let mut maker_globs = vec![];
            let mut maker_types = vec![];
            let mut maker_vals = vec![];
            let mut maker_names = vec![];

            for maker in makers {
                let DataMaker { name: maker_name, args, target } = &**maker;
                
                if args.is_empty() && params.is_empty() {
                    if let None = target.as_ref() && !indices.is_empty() {
                        return Err(TypeError::DataMakerReturnTypeMissing {
                            whole: span,
                            type_constr: name.span,
                            data_constr: maker_name.span,
                            names: ctx.get_names()
                        }.into())
                    }

                    let dconstr_glob = ctx.globals.define(**maker_name);
                    let dconstr_typ = Val::neut(Val::universe(UniId::ZERO), Neut::global(tconstr_glob));
                    let dconstr_val = Val::neut(dconstr_typ.clone(), Neut::global(dconstr_glob));

                    /* Save information about each data constructor so that they can be remade after we exit the declaration scope. */
                    maker_globs.push(dconstr_glob);
                    maker_types.push(dconstr_typ);
                    maker_vals.push(dconstr_val);
                    maker_names.push(maker_name);
                } else {
                    /* Each data constructor has it's own scope for
                    * introducing new binders */
                    ctx.with_scope(|ctx| -> Result<(), LofyError> {
                        let mut maker_arg_types = param_types.clone();
                        // TODO: is this even needed?
                        // TODO: is it good idea to have original spans here? Alternative: define_neut_fresh
                        for (name, typ) in param_names.iter().zip(&param_types) {
                            ctx.define_neut(*name, typ.inner.clone())?;
                        }

                        /* If an argument is named then we introduce it into scope,
                        * collect the type anyway. */
                        for arg in args {
                            let Spanned { inner, span: _ } = arg;
                            let AnonArg { name, typ } = inner;
                            let out_arg_type = ctx.check_type(typ)?;
                            let arg_typ_val = out_arg_type.eval(ctx.as_env());

                            if let Some(name) = name {
                                ctx.define_neut(name, arg_typ_val.clone())?;
                            }

                            maker_arg_types.push(Type::new(arg_typ_val, out_arg_type.uni));
                        }

                        /* If provided, get the returned type of the data constructor */
                        let target = target
                            .as_ref()
                            .map(|target| {
                                ctx.match_expr_to_data_type(
                                    target, 
                                    tconstr_glob, 
                                    &param_names.iter()
                                        .map(|x| { x.inner })
                                        .collect::<Vec::<Symbol>>(), indices.len()
                                    )
                            })
                            /* If not, get it by taking the value of the type constructor
                            * and applying a list of it's parameters to itself */
                            .unwrap_or_else(|| -> Result<Type<Expr>, LofyError> {
                                if !indices.is_empty() {
                                    return Err(TypeError::DataMakerReturnTypeMissing {
                                        whole: span,
                                        type_constr: name.span,
                                        data_constr: maker_name.span,
                                        names: ctx.get_names()
                                    }.into())
                                }
                                
                                let tc_typed_params = param_names 
                                    .iter()
                                    .map(|name| {
                                        let i = ctx.sym_to_ind(name.inner).unwrap();
                                        let typ = ctx.typ(i);
                                        Typed::new(ctx.def(i), typ.clone(), ctx.expect_uni(&typ))
                                    })
                                    .collect::<Vec<_>>();
                                
                                let target_val = if param_names.is_empty() {
                                    Val::neut(Val::universe(UniId::ZERO), Neut::global(tconstr_glob))
                                } else {
                                    Val::neut(
                                        Val::universe(UniId::ZERO), 
                                        Neut::app(Neut::global(tconstr_glob), Rc::from(tc_typed_params))
                                    )
                                };
                                let target_out = target_val.read_back_type(ctx);     
                                Ok(target_out)
                            })?;

                        /* Create the type signature of the data constructor, prepending parameters from 
                            * the top of the data type declaration. */
                        let dconstr_glob = ctx.globals.define(**maker_name);
                        let dconstr_typ = ctx.calc_fun_type(&dt_env, &maker_arg_types, &target);
                        let dconstr_val = Val::neut(dconstr_typ.clone(), Neut::global(dconstr_glob));

                        /* Save information about each data constructor so that they can be remade after we exit the declaration scope. */
                        maker_globs.push(dconstr_glob);
                        maker_types.push(dconstr_typ);
                        maker_vals.push(dconstr_val);
                        maker_names.push(maker_name);
                        
                        Ok(())
                    })?;
                }
            }

            Ok(DatatypeInfo { 
                tconstr_val, 
                tconstr_typ, 
                tconstr_glob, 
                maker_globs, 
                maker_vals, 
                maker_types,
                maker_names
            })
        })?;

        let DatatypeInfo { 
            tconstr_val,
            tconstr_typ,
            tconstr_glob,
            maker_globs,
            maker_vals,
            maker_types,
            maker_names 
        } = result;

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
                /* This is sad. Fix this? (;_;) */
                let cloned = Spanned { inner: e.inner.clone(), span: e.span };

                match self.synth(&cloned) {
                    Ok(Typed { typ, inner: exp }) => {

                        let typ_val = typ.eval(self.as_env());
                        let typ_out = typ_val.read_back_type(self);
                        let exp_out = exp.eval(self.as_env()).read_back(self, &typ_val);

                        println!("{}: {}", exp_out.to_string(&self.get_names()), typ_out.to_string(&self.get_names()));

                        Ok(())
                    },
                    Err(err) => Err(err),
                }
            })
            .filter(|res| {
                res.is_err()
            })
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