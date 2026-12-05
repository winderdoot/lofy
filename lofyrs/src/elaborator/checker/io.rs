use chumsky::span::Spanned;

use crate::{common::{interner::Symbol, universe_id::UniId}, elaborator::{checker::type_checker::{TypeChecker, Typed}, context::{Ctx, LofyBuiltin}, core_ast::{Expr, ExprToString}, evaluation::eval::Eval, read_back::ReadBackType}, errors::{lofy::LofyError, r#type::TypeError}, parsing::ast::{DoStmt, RawExpr}};

impl Ctx {
    pub(super) fn synth_do(&mut self, stmts: &[Spanned<DoStmt>], ret: &Option<Box<Spanned<RawExpr>>>) -> Result<Typed<Expr>, LofyError> {
        let unit_family_ind = self.builtin_to_ind(&LofyBuiltin::UnitFamily).unwrap();
        let unit_ctr_int = self.builtin_to_ind(&LofyBuiltin::UnitConstructor).unwrap();
        let pure = self.builtin_to_ind(&LofyBuiltin::IoPure).unwrap();
        let io_family = self.builtin_to_ind(&LofyBuiltin::IoFamily).unwrap();

        if stmts.is_empty() && ret.is_none() {
            let inner = Expr::App { 
                exp: Box::new(Expr::Ind(pure)), 
                args: vec![Expr::Ind(unit_family_ind), Expr::Ind(unit_ctr_int)] 
            };
            let typ = Expr::App { exp: Box::new(Expr::Ind(io_family)), args: vec![Expr::Ind(unit_family_ind)] };
            let typ = typ.eval(self.as_env()).read_back_type(self);
            Ok(Typed { inner, typ })
        } else if stmts.is_empty() && let Some(e) = ret {
            let synthed = self.synth(e)?;
            let Some(_) = self.extract_io_type(&synthed.typ.inner.eval(self.as_env())) else {
                return Err(TypeError::ExpectedExpr {
                    span: e.span,
                    expected: "IO(_)".to_string(),
                    got: synthed.typ.to_string(self),
                }.into())
            };
            Ok(synthed)
        } else {
            let span = stmts[0].span;
            match &*stmts[0] {
                DoStmt::Bind { name, typ, expr } => {
                    self.bind_action_synth(expr, Some(name), typ, io_family, stmts, ret)
                },
                DoStmt::Let(let_decl) => {
                    let Typed { inner: def_out, typ: def_typ } = self.synth_let_decl(let_decl, span)?;
                    let bind_val = def_out.eval(self.as_env());
                    let bind_typ = def_typ.eval(self.as_env());

                    let (rest_body, rest_typ_val) = self.with_scope(|ctx| -> Result<_, LofyError> {
                        ctx.define(&let_decl.name, bind_val, bind_typ)?;
                        let Typed { inner, typ } = ctx.synth_do(&stmts[1..], ret)?;
                        let t_val = typ.inner.eval(ctx.as_env());
                        Ok((inner, t_val))
                    })?;

                    let rest_typ_expr = rest_typ_val.read_back_type(self);
                    Ok(Typed {
                        inner: Expr::Let { bind: Box::new(def_out), body: Box::new(rest_body) },
                        typ: rest_typ_expr,
                    })
                },
                DoStmt::Action(spanned) => {
                    self.bind_action_synth(spanned, None, &None, io_family, stmts, ret)
                },
            }
        }
    }
    
    pub(super)fn bind_action_synth(
        &mut self,
        expr: &Spanned<RawExpr>, 
        name: Option<&Spanned<Symbol>>, 
        hint: &Option<Spanned<RawExpr>>,
        io_family: usize,
        stmts: &[Spanned<DoStmt>],
        ret: &Option<Box<Spanned<RawExpr>>>
    ) -> Result<Typed<Expr>, LofyError> {
        let span = stmts[0].span;
        let Typed { inner: synthed, typ } = self.synth(expr)?;
        let Some(a_val) = self.extract_io_type(&typ.inner.eval(self.as_env())) else {
            return Err(TypeError::ExpectedExpr { 
                span: expr.span, 
                expected: "IO(_)".to_string(), 
                got: typ.to_string(self) 
            }.into())
        };
        let a_expr = a_val.read_back_type(self).inner;
        if let Some(ann) = hint {
            let ann = self.check_type(ann)?;
            let val_ann = ann.inner.eval(self.as_env());
            if !self.is_subtype(&a_val, &val_ann) {
                return Err(TypeError::ExpectedExpr { 
                    span, 
                    expected: val_ann.read_back_type(self).to_string(self), 
                    got: a_val.read_back_type(self).to_string(self)
                }.into())
            }
        }

        let (rest_body, b_val) = self.with_scope(|ctx| -> Result<_, LofyError> {
            if let Some(name) = name {
                ctx.define_neut(name, a_val)?;
            } else {
                ctx.define_neut_fresh(a_val);
            }
            
            let Typed { inner: rest_body, typ: rest_type } = ctx.synth_do(&stmts[1..], ret)?;
            let rest_type_val = rest_type.inner.eval(ctx.as_env());
            
            let b_val = ctx
                .extract_io_type(&rest_type_val)
                .unwrap();

            let b_in_scope = b_val.read_back_type(ctx);
            if expr_uses_idx(&b_in_scope.inner, 0) {
                return Err(TypeError::do_escape(ctx, span, name.map(|name| name.inner)).into())
            }

            Ok((rest_body, b_val))
        })?;

        let b_expr = b_val.read_back_type(self).inner;

        let res_type = Expr::App { exp: Box::new(Expr::Ind(io_family)), args: vec![b_expr.clone()] };
        let res_type = res_type.eval(self.as_env()).read_back_type(self);
        let bind = self.builtin_to_ind(&LofyBuiltin::IoBind).unwrap();
        Ok(Typed { 
            inner: Expr::App { 
                exp: Box::new(Expr::Ind(bind)), 
                args: vec![a_expr, b_expr, synthed, Expr::Lambda { num_args: 1, body: Box::new(rest_body) }] 
            }, 
            typ: res_type
        })
    }

    pub(super) fn synth_print(&mut self, e: &Spanned<RawExpr>) -> Result<Typed<Expr>, LofyError> {
        let to_print = self.synth(e)?;
        let to_print_typ = to_print.typ.inner.clone();
        let print_ind = self.builtin_to_ind(&LofyBuiltin::IoPrint).unwrap();
        let io_family_ind = self.builtin_to_ind(&LofyBuiltin::IoFamily).unwrap();
        let unit_family_ind = self.builtin_to_ind(&LofyBuiltin::UnitFamily).unwrap();

        if to_print.typ.uni != UniId::ZERO {
            return Err(TypeError::ExpectedExpr { 
                span: e.span, 
                expected: "Type".to_string(), 
                got: format!("Type({})", to_print.typ.uni) 
            }.into())
        }

        let typ = Expr::App { 
            exp: Box::new(Expr::Ind(io_family_ind)), 
            args: vec![Expr::Ind(unit_family_ind)] 
        };
        let typ = typ.eval(self.as_env()).read_back_type(self);

        let inner = Expr::App { 
            exp: Box::new(Expr::Ind(print_ind)), 
            args: vec![to_print_typ, to_print.inner] 
        };

        Ok(Typed { inner, typ })
    }
}

pub(super) fn expr_uses_idx(expr: &Expr, target: usize) -> bool {
    match expr {
        Expr::Ind(ind) => target == *ind,
        Expr::PiType { domain, range } => {
            expr_uses_idx(&domain.inner, target)
            || expr_uses_idx(&range.inner, target + 1)
        },
        Expr::App { exp, args } => {
            expr_uses_idx(exp, target)
            || args.iter().any(|arg| { expr_uses_idx(arg, target) })
        },
        Expr::Lambda { body, num_args } => {
            expr_uses_idx(body, target + num_args)
        },
        Expr::RecLambda { typ, body, num_args, .. } => {
            expr_uses_idx(typ, target)
            || expr_uses_idx(body, target + num_args + 1)
        },
        Expr::Universe(_) => false,
        Expr::Let { bind, body } => {
            expr_uses_idx(bind, target)
            || expr_uses_idx(body, target + 1)
        },
        Expr::Match { target: m_target, typ, branches, .. } => {
            expr_uses_idx(m_target, target)
            || expr_uses_idx(&typ.inner, target)
            || branches.iter().any(|br| { 
                br.field_types.iter().enumerate().any(|(i, ft)| { expr_uses_idx(&ft.inner, target + i) })
                || if let Some(body) = &br.body { 
                    let field_types_len = br.field_types.len();
                    expr_uses_idx(&body.inner, target + field_types_len)
                    || expr_uses_idx(&body.typ.inner, target + field_types_len) 
                } else { false }
             })
        },
    }
}