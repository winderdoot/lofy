use std::ops::Deref;
use std::rc::Rc;

use chumsky::span::{SimpleSpan, Spanned};

use crate::elaborator::context::{Eliminator};
use crate::runtime::closure::Closure;
use crate::{common::interner::Symbol};
use crate::parser::ast::{AnonArg, BinOp, Expr, FullArg, LetDecl, with_span};
use crate::runtime::value::{Elim, Eval, Neut, NeutMaker, Val, ValKind, ValMaker};
use crate::elaborator::{context::Ctx, core_ast::CoreExpr, errors::*, read_back::{ReadBackNeut, ReadBackVal}};

#[derive(Clone, PartialEq, Eq, Debug, Hash)]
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
                /* Eliminators without an application are illegal */
                if let Some(_) = self.is_eliminator(symbol) {
                    return Err(SemanticError::BareEliminator { symbol: symbol.clone(), span: e.span }.into())
                }
                
                /* Lookup De Brujin Index */
                let Some(ind) = self.sym_to_ind(*symbol) else {
                    return Err(SemanticError::UndefinedSymbol { symbol: *symbol, use_at: Some(e.span) }.into())
                };
                let typ_val = self.typ(ind);
                let typ_out = typ_val.clone().read_back(&self, Val::universe());
                let expr_out = self.val(ind).read_back(&self, typ_val);
                Ok(TypedExpr::new(typ_out, expr_out))
            },
            Expr::Let { bind, exp } => {
                let TypedExpr { typ: typ_out, inner: def_out  } = self.synth_let(&bind.inner, e.span)?;
                let env = self.as_env();
                let bind_val = def_out.eval(env);
                let bind_typ = typ_out.eval(&env);

                self.enter_scope();
                self.define(*bind.name, bind_val, bind_typ);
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
                /* Special case: check for fst() and snd() */
                if let Expr::Ident(sym) = exp.as_ref().inner && let Some(intrinsic) = self.is_eliminator(&sym) {
                    return self.synth_eliminator_app(sym, e.span, &intrinsic, &args);
                }

                todo!()
            },
            Expr::SigmaType { arg, target } => todo!(),
            Expr::Pair { fst, snd } => todo!(),
            Expr::Match { target, branches } => todo!(),
        }
    }

    fn check(&mut self, e: &Spanned<Expr>, t: Val) -> Result<CoreExpr, ElaborationError> {
        todo!()
    }
}

impl Ctx {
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
            let arg_typ = out_arg_type.eval(&env);
            let arg_val = Val::neut(arg_typ.clone(), Neut::ind(0));

            /* TODO:
            Rethink how symbols are defined and shadowed. Do we want to allow shadowing here?
            Maybe add a parameter that marks if a symbol can be shadowed in the future. */
            if let Some(name) = name {
                self.define_unique(**name, arg_val, arg_typ.clone())?;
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

    fn synth_eliminator_app(
        &mut self,
        symbol: Symbol, span: SimpleSpan,
        i: &Eliminator, 
        args: &[Spanned<Expr>]
    ) -> Result<TypedExpr, ElaborationError> {
        if args.len() != 1 {
            return Err(SemanticError::InvalidEliminatorApp { symbol, num_args: 1, found: args.len(), span }.into())
        }

        let TypedExpr { typ, inner } = self.synth(&args[0])?;
        let arg_typ_val = typ.clone().eval(self.as_env());
        let ValKind::SigType { fst_typ, snd_typ } = arg_typ_val.as_ref() else {
            return Err(TypeError::ExpectedStr { expected: "Pair".to_string(),span, got: typ.clone() }.into());
        };

        let res_typ = match i {
            Eliminator::Fst => fst_typ.read_back(&self, Val::universe()),
            Eliminator::Snd => {
                let fst_val = inner
                    .eval(self.as_env())
                    .elim_fst();
                snd_typ
                    .apply(&[fst_val])
                    .read_back(&self, Val::universe())
            },
        };
        let res_inner = match i {
            Eliminator::Fst => CoreExpr::Fst(Box::new(inner)),
            Eliminator::Snd => CoreExpr::Snd(Box::new(inner)),
        };

        Ok(TypedExpr::new(res_typ, res_inner))
    }

    /// Helper function to implement let expressions and let declarations
    pub fn synth_let(&mut self, decl: &LetDecl, span: SimpleSpan) -> Result<TypedExpr, ElaborationError> {
        let LetDecl { name: _, typ: typ_hint, def } = decl;
        let TypedExpr { typ: out_typ, inner: out_exp } = match self.synth(def) {
            Ok(ret) => ret,
            Err(err) => return Err(err)
        };
        if let Some(typ_hint) = typ_hint {
            let out_hint = match self.check(&typ_hint, Val::universe()) {
                Ok(ret) => ret,
                Err(err) => return Err(err)
            };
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
            .into_iter()
            .rev()
            .skip(1)
            .fold(inner_pitype, |acc, typ| {
                Val::pi_type(
                    typ.clone(),
                    Closure::wrap_expr(clean_env, 1, acc.read_back(self, Val::universe()))
                )
            })
    }

    pub fn synth_fun(
        &mut self,
        name: Option<Symbol>,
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
            let arg_typ = out_arg_type.eval(&env);
            let arg_val = Val::neut(arg_typ.clone(), Neut::ind(0));
            self.define_unique(arg_name.inner, arg_val, arg_typ.clone())?;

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
            self.define_unique(name, Val::neut(typ.clone(), Neut::ind(0)), typ.clone())?;
        }
        
        /* If there is a type hint we type check the body against it,
         * if not, we have to synthesize the type of the body */
        let TypedExpr { typ: out_body_typ, inner: out_body } = out_target
            .map(|out_t| {
                let typ_val = out_t
                    .clone()
                    .eval(self.as_env());
                self
                    .check(body, typ_val)
                    .map(|body| TypedExpr::new(out_t, body))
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
        let fun_type = fun_type.unwrap_or(self.calc_fun_type(&prev_env, &arg_types, &out_body_typ)).read_back(&self, Val::universe());

        /* Here we exit the function declaration scope.
         * fun_typ still uses indices that belong to this scope, but it's built up by
         * nesting closures that bind to those indices, so the resulting values are meaningfull. */
        self.exit_scope();

        Ok(TypedExpr::new(fun_type, lambda_expr))
    }
}