use chumsky::span::{SimpleSpan, Spanned};

use crate::{elaborator::{context::Ctx, core_ast::CoreExpr, errors::*, read_back::{ReadBackNeut, ReadBackVal}}, parser::ast::{Expr, LetDecl}, runtime::value::{Eval, TypedVal, Val}};

#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub struct Typed<T>
{
    pub typ: T,
    pub val: T
}

impl<T> Typed<T> {
    pub fn new(typ: T, val: T) -> Self {
        Self {
            typ,
            val,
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
            Expr::NumLit(n) => {
                /* We need to store a map between strings (built in symbols such as add/Z/S/mul) and their symbols/indices.
                 * Also need to add a lofy-lib file with basic definitions */
                todo!()
            },
            Expr::Ident(symbol) => {
                let Some(ind) = self.sym_to_ind(*symbol) else {
                    return Err(SemanticError::UndefinedSymbol { symbol: *symbol, use_at: e.span }.into())
                };
                let typ_val = self.typ(ind);
                let typ_out = typ_val.clone().read_back(&self, Val::Universe);
                let expr_out = self.val(ind).read_back(&self, typ_val);
                Ok(TypedExpr::new(typ_out, expr_out))
            },
            Expr::Let { bind, exp } => {
                let TypedExpr { typ: typ_out, val: def_out  } = self.synth_let(&bind.inner, e.span)?;
                let env = self.as_env();
                let bind_val = def_out.eval(env);
                let bind_typ = typ_out.eval(&env);

                self.enter_scope();
                self.define(*bind.name, bind_val, bind_typ);
                let expr_out = self.synth(exp)?;
                self.exit_scope();

                Ok(expr_out)
            },
            Expr::BinOp { operation, left, right } => todo!(),
            Expr::Application { exp, args } => todo!(),
            Expr::PiType { args, target } => todo!(),
            Expr::SigmaType { arg, target } => todo!(),
            Expr::Match { target, branches } => todo!(),
            Expr::Lambda { args, target, body } => todo!(),
            Expr::Pair { fst, snd } => todo!(),
        }
    }

    fn check(&mut self, e: &Spanned<Expr>, t: Val) -> Result<CoreExpr, ElaborationError> {
        todo!()
    }
}

impl Ctx {
    /// Helper function to implement let expressions and let declarations
    pub fn synth_let(&mut self, decl: &LetDecl, span: SimpleSpan) -> Result<TypedExpr, ElaborationError> {
        let LetDecl { name: _, typ: typ_hint, def } = decl;
        let TypedExpr { typ: out_typ, val: out_exp } = match self.synth(def) {
            Ok(ret) => ret,
            Err(err) => return Err(err)
        };
        if let Some(typ_hint) = typ_hint {
            let out_hint = match self.check(&typ_hint, Val::Universe) {
                Ok(ret) => ret,
                Err(err) => return Err(err)
            };
            if out_hint != out_typ {
                return Err(TypeError::MismatchedTypes { span, exp: out_exp, expected: out_hint, got: out_typ }.into())
            }
        }
        
        Ok(TypedExpr::new(out_typ, out_exp))
    }
}