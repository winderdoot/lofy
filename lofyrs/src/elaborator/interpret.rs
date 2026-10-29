use std::rc::Rc;

use chumsky::span::{SimpleSpan, Spanned};
use crate::common::interner::*;
use crate::common::universe_id::UniId;
use crate::elaborator::context::Ctx;
use crate::elaborator::core_ast::ExprToString;
use crate::elaborator::data_types::{DataConstructor, GlobalId, TypeConstructor};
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
        let FunDecl { name, args, range: target, body } = decl;
        let Typed { typ: fun_typ, inner } = self.synth_fun(Some(name), args, Some(target), body, is_recursive)?;

        let fun_val = inner.eval(self.as_env());
        let fun_typ_val = fun_typ.eval(self.as_env());

        self.define(name, fun_val, fun_typ_val)
    }

    pub fn match_expr_to_data_type(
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
    pub fn parse_data_decl(&mut self, decl: &DataDecl) -> Result<(), LofyError> {
        let (tc, dcs) = self.with_scope(|ctx| {
            let tc = TypeConstructor::from_decl(ctx, decl)?;
            ctx.define(&tc.base.name, tc.base.def.clone(), tc.base.typ.clone())?;

            let (dcs, dc_errors): (Vec<_>, Vec<_>) = decl.makers
                .iter()
                .map(|maker| {
                    DataConstructor::from_decl(ctx, &tc, maker)
                })
                .partition(|res| res.is_ok());

            if !dc_errors.is_empty() {
                return Err(LofyError::Many(dc_errors.into_iter().map(Result::unwrap_err).collect()));
            }

            let dcs = dcs.into_iter().map(Result::unwrap).collect::<Vec<_>>();

            Ok((tc, dcs))
        })?;

        /* Redefine type constructor */
        self.define(&tc.base.name, tc.base.def, tc.base.typ)?;
        // self.globals.add_type_constructor(tconstr_glob, maker_globs);

        for dc in dcs {
            self.define(&dc.base.name, dc.base.def, dc.base.typ)?;
        }

        Ok(())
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
                    Definition::Data(data_decl) => self.parse_data_decl(data_decl),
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