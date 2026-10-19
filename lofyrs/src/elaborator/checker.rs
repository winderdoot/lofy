use core::slice;
use std::rc::Rc;

use chumsky::extra::Err;
use chumsky::span::{SimpleSpan, Spanned};

use crate::elaborator::context::LofyBuiltin;
use crate::common::interner::Symbol;
use crate::elaborator::evaluation::value::ValKind;
use crate::error_reporting::LofyError;
use crate::parser::ast::{AnonArg, Expr, FullArg, LetDecl};
use crate::elaborator::evaluation::{value::{Eval, Neut, NeutMaker, TypedVal, Val, ValMaker}, closure::Closure};
use crate::elaborator::{context::Ctx, core_ast::CoreExpr, errors::*, read_back::{ReadBackVal}};

#[derive(Clone, PartialEq, Eq, Debug, Hash)]
/// Convenient wrapper that stores both a thing and it's type
pub struct Typed<T>
{
    pub typ: T,
    pub inner: T
}

impl<T> Typed<T> {
    pub fn new(typ: T, inner: T) -> Self {
        Self {
            typ,
            inner,
        }
    }
}

/// Convenient wrapper that stores both a [`CoreExpr`] and it's type
pub type TypedExpr = Typed<CoreExpr>;

pub trait TypeChecker {
    /// Elaborates raw expression and discovers it's type. Returns elaborated version of the
    /// expression and it's type.
    fn synth(&mut self, e: &Spanned<Expr>) -> Result<TypedExpr, ElaborationError>;
    /// Elaborates raw expression and check's it's type. Returns elaborated version of the expression.
    fn check(&mut self, e: &Spanned<Expr>, t: Val) -> Result<CoreExpr, ElaborationError>;
}

impl TypeChecker for Ctx {
    fn synth(&mut self, e: &Spanned<Expr>) -> Result<TypedExpr, ElaborationError> {
        match &e.inner {
            Expr::Ident(symbol) => {
                /* Lookup De Brujin Index */
                let Some(ind) = self.sym_to_ind(*symbol) else {
                    return Err(SemanticError::UndefinedSymbol { symbol: *symbol, use_at: Some(e.span) }.into())
                };
                let typ_val = self.typ(ind);
                let typ_out = typ_val.clone().read_back(self, &Val::universe());
                let expr_out = self.def(ind).read_back(self, &typ_val);
                Ok(TypedExpr::new(typ_out, expr_out))
            },
            Expr::Let { bind, exp } => {
                let TypedExpr { typ: typ_out, inner: def_out  } = self.synth_let(&bind.inner, e.span)?;
                let env = self.as_env();
                let bind_val = def_out.eval(env);
                let bind_typ = typ_out.eval(&env);

                self.enter_scope();
                self.define(&bind.name, bind_val, bind_typ)?;
                let expr_out = self.synth(exp)?;
                self.exit_scope();

                Ok(expr_out)
            },
            Expr::PiType { args, target } => {
                self.synth_pi_type(args, target)
            },
            Expr::Lambda { args, target, body } => {
                Ok(self.synth_fun(None, args, target.as_deref(), body, false)?)
            },
            Expr::Application { exp, args } => {
                let rator: Typed<CoreExpr> = self.synth(exp)?;
                let mut elaborated_args = Vec::new();
                let mut working_type = rator.typ.eval(self.as_env());
                // Placeholder value; I believe that it will be always changed, 
                // however compiler can't verify that, so it needs to be initizalized
                let mut final_type = CoreExpr::Universe; 

                for (i, arg) in args.iter().enumerate() {
                    match working_type.as_ref() {
                        ValKind::PiType { domain, range } => {
                            let elab_arg = self.check(arg, domain.clone())?;
                            elaborated_args.push(elab_arg.clone());
                            let eval_arg = elab_arg.eval(self.as_env());
                            let clos_result = range.apply(&[eval_arg]);
                            if i == args.len() {
                                final_type = clos_result.read_back(self, &Val::universe());
                            } else {
                                working_type = clos_result.clone();
                            }
                        },
                        _ => return Err(ElaborationError::Custom(
                            format!("Expected some kind of pi type, found {:?}", working_type.read_back(self, &Val::universe())),
                            arg.span
                        ))
                    }
                }

                let inner = CoreExpr::App { exp: Box::new(rator.inner), args: elaborated_args };
                Ok(TypedExpr::new(final_type, inner))
            },
            Expr::Pair { fst, snd } => self.synth_pair_constr(fst, snd),
            Expr::Match { target, branches } => todo!(),
        }
    }

    fn check(&mut self, e: &Spanned<Expr>, t: Val) -> Result<CoreExpr, ElaborationError> {
        match &e.inner {
            // TODO: should i do sth with target?
            Expr::Lambda { args, target: _, body } => {
                let mut searched_type = t;
                self.enter_scope();
                for arg in args {
                    let ValKind::PiType { domain, range } = searched_type.as_ref() else {
                        return Err(ElaborationError::Custom(
                            format!("Expected some kind of pi type, found {:?}", 
                                searched_type.read_back(self, &Val::universe())),
                            arg.span))
                    };
                    let Ok(sym) = self.define_neut_fresh(domain.clone()) else {
                        return Err(ElaborationError::Custom(
                            format!("Couldn't define fresh symbol"),
                            arg.span)
                        )
                    };
                    let Some(ind) = self.sym_to_ind(*sym) else {
                        panic!("Couldn't find just defined symbol in context")
                    };
                    let tmp = self.def(ind).clone();
                    searched_type = range.apply(&[tmp]);
                }

                let elab_body = self.check(body, searched_type)?;

                Ok(CoreExpr::Lambda { num_args: args.len(), body: Box::new(elab_body) })
            },
            //Expr::Pair { fst, snd } => todo!(),
            _ => {
                let synthed = self.synth(e)?;
                let evaled_type = synthed.typ.eval(self.as_env());

                if evaled_type == t {
                    Ok(synthed.inner)
                } else {
                    todo!()
                }
            },
        }
    }
}

impl Ctx {
    

    // Only allows synthesizing non dependent pairs
    fn synth_pair_constr(&mut self, fst: &Spanned<Expr>, snd: &Spanned<Expr>) -> Result<TypedExpr, ElaborationError> {
        let TypedExpr { typ: fst_typ, inner: fst_out } = self.synth(fst)?;
        let TypedExpr { typ: snd_typ, inner: snd_out } = self.synth(snd)?;

        let env = self.as_env();
        
        let fst_typ_val = fst_typ.eval(env);
        let fst_val = fst_out.eval(env);
        let snd_typ_val = snd_typ.eval(env);
        let snd_val = snd_out.eval(env);

        let dctr_sym = self.builtin_to_sym(&LofyBuiltin::PairDCtr);
        let dcts_glob = self.globals.sym_to_global[&dctr_sym];

        let tctr_sym = self.builtin_to_sym(&LofyBuiltin::PairTCtr);
        let tctr_glob = self.globals.sym_to_global[&tctr_sym];

        /* Construct the non dependent pair type */
        /* Fun(X, Type) as a val */
        let f_typ = self.calc_fun_type(&self.rc_env(), slice::from_ref(&fst_typ_val), &CoreExpr::Universe);
        /* f as |x: X| -> Type { Y } */
        let f_val = Val::lambda(Closure::wrap_expr(self.clone().as_env(), 1, snd_val.clone().read_back(self, &fst_typ_val)));
        let args = [TypedVal::new(Val::universe(), fst_typ_val.clone()), TypedVal::new(f_typ, f_val)];
        /* Pair(X, f) */
        let typ_val = Val::neut(Val::universe(), Neut::app(Neut::global(tctr_glob), Rc::new(args.clone())));

        /* Construct the value of the pair */
        /* pair(X, f, x, y) */
        let args = [args[0].clone(), args[1].clone(), TypedVal::new(fst_typ_val.clone(), fst_val), TypedVal::new(snd_typ_val, snd_val)];
        let val = Val::neut(typ_val.clone(), Neut::app(Neut::global(dcts_glob), Rc::new(args)));
        
        let typ = typ_val.read_back(self, &Val::universe());
        let pair = val.read_back(self, &typ_val);

        Ok(TypedExpr::new(typ, pair))
    }

    fn synth_pi_type(
            &mut self,
            args: &Vec<Spanned<AnonArg>>,
            target: &Spanned<Expr>
        ) -> Result<TypedExpr, ElaborationError> {
        self.enter_scope();

        let mut arg_types = vec![];
        for arg in args {
            let Spanned { inner: arg, span } = arg;
            let AnonArg { name, typ } = arg;
            let out_arg_type = self.check(typ, Val::universe())?;

            let env = self.as_env();
            let arg_typ = out_arg_type.eval(env);

            /* TODO:
            Rethink how symbols are defined and shadowed. Do we want to allow shadowing here?
            Maybe add a parameter that marks if a symbol can be shadowed in the future. */
            if let Some(name) = name {
                self.define_neut(name, arg_typ.clone())?;
            }
            
            arg_types.push(out_arg_type);
        }

        let range = self.check(target, Val::universe())?;
        let inner = CoreExpr::PiType {
            domain: Box::new(arg_types.last().unwrap().clone()),
            range: Box::new(range)
        };
        let pi_type = arg_types
            .into_iter()
            .rev()
            .skip(1)
            .fold(inner, |acc, item| {
                CoreExpr::PiType {
                    domain: Box::new(item),
                    range: Box::new(acc),
                }
            });

        self.exit_scope();
        
        Ok(TypedExpr::new(CoreExpr::Universe, pi_type))
    }

    /// Helper function to implement let expressions and let declarations
    pub fn synth_let(&mut self, decl: &LetDecl, span: SimpleSpan) -> Result<TypedExpr, ElaborationError> {
        let LetDecl { name: _, typ: typ_hint, def } = decl;
        let TypedExpr { typ: out_typ, inner: out_exp } = self.synth(def)?;
        if let Some(typ_hint) = typ_hint {
            let out_hint = self.check(&typ_hint, Val::universe())?;
            if out_hint != out_typ {
                return Err(TypeError::ExpectedExpr { span: def.span, expected: out_hint, got: out_typ }.into())
            }
        }
        
        Ok(TypedExpr::new(out_typ, out_exp))
    }

    /// Returns a nested PiType based on a CoreExpr return type (that uses Introduced De Brujin Indices)
    pub fn calc_fun_type(&mut self, clean_env: &[Val], arg_types: &[Val], range: &CoreExpr) -> Val {
        let inner_pitype = Val::pi_type( 
            arg_types.last().unwrap().clone(),
            Closure::wrap_expr(clean_env, 1, range.clone())
        );

        arg_types
            .iter()
            .rev()
            .skip(1)
            .fold(inner_pitype, |acc, typ| {
                Val::pi_type(
                    typ.clone(),
                    Closure::wrap_expr(clean_env, 1, acc.read_back(self, &Val::universe()))
                )
            })
    }

    pub fn synth_fun(
        &mut self,
        name: Option<&Spanned<Symbol>>,
        args: &Vec<Spanned<FullArg>>,
        target: Option<&Spanned<Expr>>,
        body: &Spanned<Expr>,
        is_recursive: bool
    ) -> Result<TypedExpr, ElaborationError> {
        let prev_env = self.as_env().to_vec();

        /* Begin new scope and introduce all function arguments, checking their types */
        self.enter_scope();

        let mut arg_types = vec![];
        for spanned_arg in args {
            let Spanned { inner: arg, span } = spanned_arg;
            let FullArg { name: arg_name, typ: arg_type } = arg;
            let out_arg_type = self.check(arg_type, Val::universe())?;

            /* Neutral binder values contain the de Brujin index. 
             * After introducing a new binder to the context, it's de brujin index is always 0. */
            let env = self.as_env();
            let arg_typ = out_arg_type.eval(env);
            self.define_neut(arg_name, arg_typ.clone())?;

            arg_types.push(arg_typ);
        }

        /* If function provides a return type hint, check that it's a 'Type'. */
        let out_target = target
            .map(|t| self.check(t, Val::universe()))
            .transpose()?;
        
        /* If return type is available, then calculate function type as a nested Val::PiType */
        let fun_type = out_target.as_ref().map(|t| self.calc_fun_type(&prev_env, &arg_types, t));
        
        /* If function is recursive then we need to introduce it's symbol as a neutral Ind.
         * We do so after the last argument, so that we can evaluate the type of the recusrive function.
         * This way a recursive lambda can look up the Ind representing itself. */
        if is_recursive {        
            let name = name.expect("recursive functions must have a name");
            let typ = fun_type.as_ref().expect("recursive functions must have a type");
            self.define_neut(name, typ.clone())?;
        }
        
        /* If there is a type hint we type check the body against it,
         * if not, we have to synthesize the type of the body */
        let TypedExpr { typ: out_body_typ, inner: out_body } = out_target
            .map(|out_t| {
                let typ_val = out_t
                    .clone()
                    .eval(self.as_env());
                self
                    .check(body, typ_val.clone())
                    .map(|body| TypedExpr::new(typ_val.read_back(self, &Val::universe()), body))
            })
            .unwrap_or(self.synth(body))?;

        /* Recursive lambda expressions evaluate to Val::RecLam closure.
         * Such closures remember that they have one additional argument and when applied, need one additional argument,
         * that is a copy themselves. */
        let lambda_expr = 
        if is_recursive {
            CoreExpr::RecLambda { num_args: args.len() + 1, body: Box::new(out_body) }
        } else {
            CoreExpr::Lambda { num_args: args.len(), body: Box::new(out_body) }
        };

        /* If PiType not yet calculated, get it out of the function body */
        let fun_type = fun_type.unwrap_or(self.calc_fun_type(&prev_env, &arg_types, &out_body_typ)).read_back(self, &Val::universe());

        /* Here we exit the function declaration scope.
         * fun_typ still uses indices that belong to this scope, but it's built up by
         * nesting closures that bind to those indices, so the resulting values are meaningfull. */
        self.exit_scope();

        Ok(TypedExpr::new(fun_type, lambda_expr))
    }
}