use std::path::Path;

use chumsky::span::{SimpleSpan, Spanned};
use crate::common::universe_id::UniId;
use crate::elaborator::checker::type_checker::{TypeChecker, Typed};
use crate::elaborator::context::{Ctx, LofyBuiltin};
use crate::elaborator::core_ast::ExprToString;
use crate::elaborator::data_types::{Constructor, Family};
use crate::elaborator::evaluation::eval::{Elim, Eval};
use crate::elaborator::evaluation::neut::NeutKind;
use crate::elaborator::evaluation::value::{Val, ValKind};
use crate::elaborator::positivity::check_family_positivity;
use crate::elaborator::read_back::ReadBackType;
use crate::elaborator::symbol_order::{Definition, SymbolTable};
use crate::elaborator::{read_back::{ReadBackVal}};
use crate::errors::lofy::LofyError;
use crate::errors::semantic::SemanticError;
use crate::lofy_modules::module_loader::ModuleLoader;
use crate::parsing::{ast::*};

/// Parsing language elements
impl Ctx {
    fn interpret_let_decl(&mut self, decl: &LetDecl, span: SimpleSpan) -> Result<(), LofyError> {
        let Typed { typ: typ_out, inner: def_out  } = self.synth_let_decl(decl, span)?;
        let env = self.as_env();
        let bind_val = def_out.eval(env);
        let bind_typ = typ_out.eval(env);

        self.define(&decl.name, bind_val, bind_typ)
    }

    fn interpret_fun_decl(&mut self, decl: &FunDecl, _span: SimpleSpan, is_recursive: bool) -> Result<(), LofyError> {
        let FunDecl { name, args, range, body } = decl;
        let Typed { typ, inner } = if is_recursive {
            self.synth_rec_lam(name, args, range, body)?
        } else {
            self.synth_lam(args, Some(range), body)?
        };

        let fun_val = inner.eval(self.as_env());
        let fun_typ_val = typ.eval(self.as_env());

        self.define(name, fun_val, fun_typ_val)
    }

    /// First infer the universe with a temporary family so recursive fields can be checked.
    /// Then rebuild the family and constructors at that universe, discarding temporary values
    /// whose stored types would not be updated by changing `family.uni` alone.
    fn interpret_data_decl(&mut self, decl: &DataDecl) -> Result<(), LofyError> {
        // First infer the universe with a temporary family, then rebuild the family and
        // constructors at that universe so their stored types use the final universe.
        let uni = self.with_scope(|ctx| -> Result<_, LofyError> {
            let family = Family::from_decl(ctx, decl, UniId::ZERO)?;
            ctx.define(&family.base.name, family.base.def.clone(), family.base.typ.clone())?;
            family.infer_universe(ctx, decl)
        })?;

        // Rebuild in a fresh scope so temporary values do not enter the final constructors.
        let (family, constrs) = self.with_scope(|ctx| {
            let mut family = Family::from_decl(ctx, decl, uni)?;
            ctx.define(&family.base.name, family.base.def.clone(), family.base.typ.clone())?;
        
            let (constrs, constr_errors): (Vec<_>, Vec<_>) = decl.makers
                .iter()
                .map(|maker| {
                    Constructor::from_decl(ctx, &family, maker)
                })
                .partition(|res| res.is_ok());

            if !constr_errors.is_empty() {
                return Err(LofyError::Many(constr_errors.into_iter().map(Result::unwrap_err).collect()));
            }

            let constrs = constrs.into_iter().map(Result::unwrap).collect::<Vec<_>>();
            family.param_uniformity = check_family_positivity(ctx, &family, &constrs, decl)?;

            Ok((family, constrs))
        })?;

        /* Redefine family and introduce constructors */
        let mut defs = Vec::with_capacity(1 + constrs.len());
        defs.push((
            family.base.name,
            family.base.def.clone(),
            family.base.typ.clone(),
        ));
        for constr in &constrs {
            defs.push((
                constr.base.name,
                constr.base.def.clone(),
                constr.base.typ.clone(),
            ));
        }

        self.define_many(defs)?;

        /* Register family and constructors in globals for future match elaboration */
        self.globals.register_family(family, constrs);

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
                        return Some(Err(SemanticError::undefined_symbol(self, &s, None).into()))
                    }

                    /* Symbol was defined earlier so we can assume it exists */
                    return None;
                };
                let res = match def.inner {
                    Definition::Let(let_decl) => self.interpret_let_decl(let_decl, def.span),
                    Definition::Fun(fun_decl) => {
                        let is_recursive = symbols.recursive.contains(&fun_decl.name);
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

    fn eval_expressions(&mut self, expressions: Vec<Spanned<&RawExpr>>) -> Result<Vec<String>, LofyError> {
        let (output, errs): (Vec<_>, Vec<_>) = expressions
            .into_iter()
            .map(|e| {
                let cloned = Spanned { inner: e.inner.clone(), span: e.span };

                match self.synth(&cloned) {
                    Ok(Typed { typ, inner: exp }) => {
                        let typ_val = typ.eval(self.as_env());
                        let exp_val = exp.eval(self.as_env());
                        let typ_out;
                        let exp_out;
                        
                        if let Some(io_type) = self.extract_io_type(&typ_val) {
                            let res_val = self.exec_io(&exp_val)?;
                            let g_unit = self.globals.sym_to_global[&self.builtin_to_sym[&LofyBuiltin::UnitFamily]];
                            if let ValKind::Neut { neut, .. } = io_type.as_ref()
                            && let NeutKind::Global(g) = neut.as_ref()
                            && g == &g_unit 
                            { 
                                return Ok("".to_string()); 
                            } else {
                                exp_out = res_val.read_back(self, &io_type);
                                typ_out = io_type.read_back_type(self);
                            }
                        } else {
                            typ_out = typ_val.read_back_type(self);
                            exp_out = exp_val.read_back(self, &typ_val);
                        }

                        let output_str = format!("{}: {}", exp_out.to_string(self), typ_out.to_string(self));
                        Ok(output_str)
                    },
                    Err(err) => Err(err),
                }
            })
            .filter(|x| {
                if let Ok(string) = x 
                && string.is_empty() {
                    false
                } else {
                    true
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

    /// Interpret a [`crate::parsing::ast::RawAst`] program, add all defenitions inside it
    /// and return all free expressions evaluated and turned into strings.
    fn eval_program(&mut self, ast: RawAst) -> Result<Vec<String>, LofyError> {
        let symbols = SymbolTable::from_program(&ast, self)?;
        self.load_definitions(&symbols)?;
        self.eval_expressions(symbols.expressions)
    }

    fn load_imports(&mut self, abs_path: &str, imports: &[Spanned<String>]) -> Result<(), LofyError> {
        let base = Path::new(abs_path);
        for import in imports {
            let abs_import = ModuleLoader::resolve_path(Some(base), &import.inner)?;
            if self.module_loader.is_loaded(&abs_import) {
                continue;
            }
            self.module_loader
                .add_dependency(abs_path.to_string(), abs_import.clone())?;
            self.load_file_abs(&abs_import)?;
        }
        Ok(())
    }

    fn load_file_abs(&mut self, abs_path: &str) -> Result<(), LofyError> {
        if self.module_loader.is_loaded(abs_path) {
            return Ok(());
        }
        self.module_loader.add_vertex(abs_path.to_string());

        let prog = std::fs::read_to_string(abs_path)?;
        self.module_loader.add_source(abs_path.to_string(), prog.clone());
        
        let ast = RawAst::from_source(&prog, self).map_err(|e| e.in_file(abs_path))?;
        let symbols = SymbolTable::from_program(&ast, self).map_err(|e| e.in_file(abs_path))?;

        self.load_imports(abs_path, &symbols.imports).map_err(|e| e.in_file(abs_path))?;
        self.load_definitions(&symbols).map_err(|e| e.in_file(abs_path))?;
        self.module_loader.mark_loaded(abs_path.to_string());
        Ok(())
    }

    /// Loads a program from a file, recursively resolving its `import` statements.
    pub fn load_file(&mut self, path: &str) -> Result<(), LofyError> {
        let abs_path = ModuleLoader::resolve_path(None, path)?;
        self.load_file_abs(&abs_path)
    }

    /// Loads and evaluates a program from a file, recursively resolving its `import` statements.
    pub fn eval_file(&mut self, path: &str) -> Result<Vec<String>, LofyError> {
        let abs_path = ModuleLoader::resolve_path(None, path)?;
        if self.module_loader.is_loaded(&abs_path) {
            return Ok(vec![]);
        }
        self.module_loader.add_vertex(abs_path.clone());

        let prog = std::fs::read_to_string(&abs_path)?;
        self.module_loader.add_source(abs_path.clone(), prog.clone());
        
        let ast = RawAst::from_source(&prog, self).map_err(|e| e.in_file(&abs_path))?;
        let symbols = SymbolTable::from_program(&ast, self).map_err(|e| e.in_file(&abs_path))?;

        self.load_imports(&abs_path, &symbols.imports).map_err(|e| e.in_file(&abs_path))?;
        self.load_definitions(&symbols).map_err(|e| e.in_file(&abs_path))?;
        self.module_loader.mark_loaded(abs_path.clone());
        self.eval_expressions(symbols.expressions).map_err(|e| e.in_file(&abs_path))
    }

    /// Loads a program from a string slice
    pub fn load_str(&mut self, src: &str) -> Result<(), LofyError> {
        let ast = RawAst::from_source(src, self)?;
        let symbols = SymbolTable::from_program(&ast, self)?;
        self.load_definitions(&symbols)
    }

    /// Loads and evaluates a program from a string slice
    pub fn eval_str(&mut self, src: &str) -> Result<Vec<String>, LofyError> {
        let ast = RawAst::from_source(src, self)?;
        self.eval_program(ast)
    }

    fn exec_io(&mut self, val: &Val) -> Result<Val, LofyError> {
        let bind = self.globals.sym_to_global[&self.builtin_to_sym[&LofyBuiltin::IoBind]];
        let pure = self.globals.sym_to_global[&self.builtin_to_sym[&LofyBuiltin::IoPure]];
        let print = self.globals.sym_to_global[&self.builtin_to_sym[&LofyBuiltin::IoPrint]];
        let read = self.globals.sym_to_global[&self.builtin_to_sym[&LofyBuiltin::IoRead]];
        
        let mut val = val.clone();
        loop {
            let ValKind::Neut { neut, .. } = val.as_ref() else { panic!() };
            let NeutKind::App { fun, args } = neut.as_ref() else { panic!() };
            let NeutKind::Global(g) = fun.as_ref() else { panic!() };
            if g == &pure {
                return Ok(args[1].inner.clone())
            } else if g == &print {
                let stringified = args[1].inner.clone()
                    .read_back(self, &args[0].inner)
                    .to_string(self);
                self.io_handler.write_line(&stringified);
                let unit_ind = self.builtin_to_ind(&LofyBuiltin::UnitConstructor).unwrap();
                return Ok(self.def(unit_ind))
            } else if g == &read {
                let read_typ = args[0].inner.clone();
                let none_val = self.def(self.builtin_to_ind(&LofyBuiltin::NoneConstructor).unwrap());
                let none = none_val.elim_app(vec![read_typ.clone()]);

                let stringified_typ = read_typ.read_back_type(self).to_string(self);
                let Some(line) = self.io_handler.read_line(&format!("{}>> ", stringified_typ)) else {
                    return Ok(none)
                };
                let Ok(ast) = RawAst::from_source(&line, self) else {
                    return Ok(none)
                };
                if ast.items.len() != 1 {
                    return Ok(none)
                }

                let span = ast.items[0].span;
                let RawItem::Expr(raw_expr) = ast.items[0].inner.clone() else {
                    return Ok(none)
                };
                let Ok(checked) = self.check(&Spanned { inner: raw_expr, span }, &args[0].inner) else {
                    return Ok(none)
                };
                let res_val = checked.eval(self.as_env());
                let some_val = self.def(self.builtin_to_ind(&LofyBuiltin::SomeConstructor).unwrap());
                return Ok(some_val.elim_app(vec![args[0].inner.clone(), res_val]))
            } else if g == &bind {
                let res = self.exec_io(&args[2].inner.clone())?;
                val = args[3].inner.elim_app(vec![res]);
            }
        }
    }

    pub fn extract_io_type(&self, typ: &Val) -> Option<Val> {
        if let ValKind::Neut { neut, .. } = typ.as_ref()
        && let NeutKind::App { fun, args } = neut.as_ref()
        && let NeutKind::Global(g) = fun.as_ref() {
            let io_sym = self.builtin_to_sym.get(&LofyBuiltin::IoFamily)?;
            let io_glob = self.globals.sym_to_global.get(io_sym)?;
            if g == io_glob && args.len() == 1 {
                 Some(args[0].inner.clone())
            } else {
                None
            }
        } else {
            None
        }
    }
}
