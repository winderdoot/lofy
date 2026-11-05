use chumsky::span::{SimpleSpan, Spanned};
use crate::common::interner::*;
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
    fn interpret_let_decl(&mut self, decl: &LetDecl, span: SimpleSpan) -> Result<(), LofyError> {
        let Typed { typ: typ_out, inner: def_out  } = self.synth_let(decl, span)?;
        let env = self.as_env();
        let bind_val = def_out.eval(env);
        let bind_typ = typ_out.eval(env);

        self.define(&decl.name, bind_val, bind_typ)
    }

    fn interpret_fun_decl(&mut self, decl: &FunDecl, _span: SimpleSpan, is_recursive: bool) -> Result<(), LofyError> {
        let FunDecl { name, args, range, body } = decl;
        let Typed { typ, inner } = if is_recursive {
            todo!("Add synthesizing recursive lambdas")
        } else {
            self.synth_lam(args, Some(range), body)?
        };

        let fun_val = inner.eval(self.as_env());
        let fun_typ_val = typ.eval(self.as_env());

        self.define(name, fun_val, fun_typ_val)
    }

    /// TODO: Move/refactor this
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
    fn interpret_data_decl(&mut self, decl: &DataDecl) -> Result<(), LofyError> {
        let (tc, dcs) = self.with_scope(|ctx| {
            // TODO: check if this should be with scope or 
            // can we just remove the defines that is inside
            let tc = TypeConstructor::from_decl(ctx, decl)?; 
            
            /* Temporarily insert the type constructor into context.
            * This is so that individual data constructors can make use of
            * it's type and value. It will be dropped with the declaration scope
            * and reintroduced later. The data constructors don't mind this as the type and value
            * will remain consistent with the new definitions that happen at the end of this function. */
            ctx.define(&tc.base.name, tc.base.def.clone(), tc.base.typ.clone())?;
            /* After introducing typeconstructor we can introduce parameters into scope.
            * As they are later needed as constructors' arguments, they need to be introduced here
            * so their temporary position in environment will miror the postition they will be in
            * when acting as explicit argument of constructors */
            for param in &tc.params {
                ctx.define_neut(&param.name, param.typ.inner.clone())?;
            }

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

    fn load_definitions(&mut self, symbols: &SymbolTable) -> Result<(), LofyError> {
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
                    Definition::Let(let_decl) => self.interpret_let_decl(let_decl, def.span),
                    Definition::Fun(fun_decl) => {
                        let is_recursive = symbols.recursive.contains(&fun_decl.name);
                        if is_recursive {
                            panic!("Recursion not yet supported.");
                        }
                        self.interpret_fun_decl(fun_decl, def.span, is_recursive)
                    },
                    Definition::Data(data_decl) => self.interpret_data_decl(data_decl),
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

    /// Interpret a [`crate::parsing::ast::RawAst`] program, add all defenitions inside it
    /// and return all free expressions evaluated and turned into strings.
    fn eval_program(&mut self, ast: RawAst) -> Result<Vec<String>, LofyError> {
        let symbols = SymbolTable::from_program(&ast)?;
        
        self.load_definitions(&symbols)?;

        let (output, errs): (Vec<_>, Vec<_>) = symbols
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

                        let output_str = format!("{}: {}", exp_out.to_string(&self.get_names()), typ_out.to_string(&self.get_names()));
                        Ok(output_str)
                    },
                    Err(err) => Err(err),
                }
            })
            .partition(|r| r.is_ok());

        if !errs.is_empty() {
            let errs = errs.into_iter().map(Result::unwrap_err).collect::<Vec<_>>();
            Err(LofyError::Many(errs))
        } else {
            let output = output.into_iter().map(Result::unwrap).collect::<Vec<_>>();
            Ok(output)
        }
    }

    /// Loads a program from a file
    pub fn load_file(&mut self, path: &str) -> Result<(), LofyError> {
        let prog = std::fs::read_to_string(path)?;
        let ast = RawAst::from_source(&prog, self)?;
        let symbols = SymbolTable::from_program(&ast)?;
        self.load_definitions(&symbols)
    }

    /// Loads and evaluates a program from a file
    pub fn eval_file(&mut self, path: &str) -> Result<Vec<String>, LofyError> {
        let prog = std::fs::read_to_string(path)?;
        let ast = RawAst::from_source(&prog, self)?;
        self.eval_program(ast)
    }

    /// Loads a program from a string slice
    pub fn load_str(&mut self, src: &str) -> Result<(), LofyError> {
        let ast = RawAst::from_source(src, self)?;
        let symbols = SymbolTable::from_program(&ast)?;
        self.load_definitions(&symbols)
    }

    /// Loads and evaluates a program from a string slice
    pub fn eval_str(&mut self, src: &str) -> Result<Vec<String>, LofyError> {
        let ast = RawAst::from_source(src, self)?;
        self.eval_program(ast)
    }
}