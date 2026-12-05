use std::{ops::Deref};

use chumsky::span::{SimpleSpan, Spanned};

use crate::elaborator::checker::type_checker::{Type, TypeChecker, Typed};
use crate::{
    common::{interner::Symbol, universe_id::UniId}, elaborator::{
        context::{Ctx, LofyBuiltin},
        core_ast::{Expr, ExprToString},
        evaluation::{
            closure::Closure,
            eval::{Elim, Eval},
            neut::NeutKind,
            value::{Val, ValKind, ValMaker}
        },
        read_back::{ReadBackType, ReadBackVal},
        recursion::{
            collector::MatrixCollector,
            end_check::check_termination
        }
    }, errors::{
        lofy::LofyError,
        recursion::RecursionError,
        r#type::TypeError
    }, parsing::ast::{AnonArg, FullArg, LetDecl, RawExpr}
};


impl Ctx {
    pub(super) fn synth_vec(&mut self, items: &[Spanned<RawExpr>]) -> Result<Typed<Expr>, LofyError> {
        if items.is_empty() {
            panic!("Parser should not accept empty vector")
        };
        
        let Typed { inner: fst_inner, typ: fst_typ } = self.synth(&items[0])?;
        let fst_typ_val = fst_typ.eval(self.as_env());
        let mut checked_items = Vec::with_capacity(items.len());
        for item in items.iter().skip(1).rev() {
            checked_items.push(self.check(item, &fst_typ_val)?);
        }
        checked_items.push(fst_inner);

        let vnil_sym = self.builtin_to_sym(&LofyBuiltin::Vnil);
        let vnil_ind = self.sym_to_ind(vnil_sym).unwrap();
        let mut res_vec = Expr::App { exp: Box::new(Expr::Ind(vnil_ind)), args: vec![fst_typ.inner.clone()] };
        
        let succ_sym = self.builtin_to_sym(&LofyBuiltin::Succ);
        let succ_ind = self.sym_to_ind(succ_sym).unwrap();
        let z_sym = self.builtin_to_sym(&LofyBuiltin::Zero);
        let z_ind = self.sym_to_ind(z_sym).unwrap();
        let mut len_expr = Expr::Ind(z_ind);

        let vcons_sym = self.builtin_to_sym(&LofyBuiltin::Vcons);
        let vcons_ind = self.sym_to_ind(vcons_sym).unwrap();

        for item in checked_items {
            res_vec = Expr::App { 
                exp: Box::new(Expr::Ind(vcons_ind)), 
                args: vec![
                    fst_typ.inner.clone(),
                    item,
                    len_expr.clone(),
                    res_vec
                ] 
            };
            len_expr = Expr::App { exp: Box::new(Expr::Ind(succ_ind)), args: vec![len_expr] }
        }

        let fam_sym = self.builtin_to_sym(&LofyBuiltin::VecFamily);
        let fam_ind = self.sym_to_ind(fam_sym).unwrap();  
        let vec_type = Expr::App { 
            exp: Box::new(Expr::Ind(fam_ind)), 
            args: vec![fst_typ.inner, len_expr] 
        };
        let res_type = vec_type.eval(self.as_env()).read_back_type(self);
        
        Ok(Typed { 
            inner: res_vec, 
            typ: res_type
        })
    }

    pub(super) fn synth_list(&mut self, items: &[Spanned<RawExpr>]) -> Result<Typed<Expr>, LofyError> {
        if items.is_empty() {
            panic!("Parser should not accept empty list")
        };
        
        let Typed { inner: fst_inner, typ: fst_typ } = self.synth(&items[0])?;
        let fst_typ_val = fst_typ.eval(self.as_env());
        let mut checked_items = Vec::with_capacity(items.len());
        for item in items.iter().skip(1).rev() {
            checked_items.push(self.check(item, &fst_typ_val)?);
        }
        checked_items.push(fst_inner);

        let nil_sym = self.builtin_to_sym(&LofyBuiltin::Nil);
        let nil_ind = self.sym_to_ind(nil_sym).unwrap();
        let mut res_list = Expr::App { exp: Box::new(Expr::Ind(nil_ind)), args: vec![fst_typ.inner.clone()] };
        
        let cons_sym = self.builtin_to_sym(&LofyBuiltin::Cons);
        let cons_ind = self.sym_to_ind(cons_sym).unwrap();

        for item in checked_items {
            res_list = Expr::App { 
                exp: Box::new(Expr::Ind(cons_ind)), 
                args: vec![
                    fst_typ.inner.clone(),
                    item,
                    res_list
                ]
            };
        }

        let fam_sym = self.builtin_to_sym(&LofyBuiltin::ListFamily);
        let fam_ind = self.sym_to_ind(fam_sym).unwrap();  
        let list_type = Expr::App { 
            exp: Box::new(Expr::Ind(fam_ind)), 
            args: vec![fst_typ.inner] 
        };
        let res_type = list_type.eval(self.as_env()).read_back_type(self);
        
        Ok(Typed { 
            inner: res_list, 
            typ: res_type
        })
    }

    /// Check if an expression matches the type of a dependent pair.
    /// This is done by converting the syntax sugar `(a, b)` into the library `pair(X, f, a, b)` syntax.
    pub(super) fn check_pair(&mut self, e: &Spanned<RawExpr>, t: &Val) -> Result<Expr, LofyError> {
        let RawExpr::Pair { fst, snd } = &**e else {
            unreachable!();
        };

        let fam_sym = self.builtin_to_sym(&LofyBuiltin::PairFamily);
        let fam_glob = self.globals.sym_to_global.get(&fam_sym).copied();

        /* Match on the type and verify that it is an application of 'Pair'.
         * Extract X and f out of Pair(X, f). */
        let pair_args = match &**t {
            ValKind::Neut { neut, .. } => match neut.as_ref() {
                NeutKind::App { fun, args }
                    if matches!(
                        fun.as_ref(), 
                        NeutKind::Global(g) if Some(*g) == fam_glob
                    ) && args.len() == 2 => {
                    Some((&args[0], &args[1]))
                }
                _ => None,
            },
            _ => None,
        };

        let Some((x_typed, f_typed)) = pair_args else {
            let expected = t.read_back_type(self);
            return Err(TypeError::ExpectedExpr {
                span: e.span,
                expected: expected.to_string(self),
                got: "Pair".to_string(),
            }
            .into());
        };

        let x_val = &x_typed.inner;
        let f_val = &f_typed.inner;

        let fst_out = self.check(fst, x_val)?;
        let fst_val = fst_out.eval(self.as_env());
        let snd_typ_val = f_val.elim_app(vec![fst_val]);
        let snd_out = self.check(snd, &snd_typ_val)?;

        let x_expr = x_val.read_back_type(self).inner;
        let f_expr = f_val.read_back(self, &f_typed.typ.inner);

        let ctr_sym = self.builtin_to_sym(&LofyBuiltin::PairConstructor);
        let ctr_ind = self.sym_to_ind(ctr_sym).unwrap();

        Ok(Expr::App {
            exp: Box::new(Expr::Ind(ctr_ind)),
            args: vec![x_expr, f_expr, fst_out, snd_out],
        })
    }

    /// Synthesize a "non dependent" pair type out of a (x: X, y: Y) (result is still a dependant pair)
    pub(super) fn synth_pair_constr(&mut self, fst: &Spanned<RawExpr>, snd: &Spanned<RawExpr>) -> Result<Typed<Expr>, LofyError> {
        let Typed { inner: fst_out, typ: fst_typ } = self.synth(fst)?;
        let fst_type_val = fst_typ.eval(self.as_env());
        let Typed { inner: snd_out, typ: snd_typ } = self.synth(snd)?;
        let snd_uni = snd_typ.uni;
        let lam_type_val = self.calc_fun_type(
            &[Type::new(fst_type_val.clone(), fst_typ.uni)], 
            &Type::new(Expr::Universe(snd_uni), snd_uni + 1)
        );

        let snd_type_in_lam = self.with_scope(|ctx| -> Result<_, LofyError> {
            ctx.define_neut_fresh(fst_type_val);
            let Typed { inner: _, typ: snd_typ } = ctx.synth(snd)?;
            Ok(snd_typ.inner)
        })?;
        let lam = Val::lambda(Closure::wrap_type_expr(
            self.as_env(),
            1,
            snd_type_in_lam,
            snd_uni
        ));
        let lam_expr = lam.read_back(self, &lam_type_val);

        let fam_sym = self.builtin_to_sym(&LofyBuiltin::PairFamily);
        let fam_ind = self.sym_to_ind(fam_sym).unwrap();
        let pair_type_app = Expr::App { 
            exp: Box::new(Expr::Ind(fam_ind)), 
            args: vec![
                fst_typ.inner.clone(),
                lam_expr.clone()    
            ] 
        };
        let pair_type = pair_type_app.eval(self.as_env()).read_back_type(self);
        let ctr_sym = self.builtin_to_sym(&LofyBuiltin::PairConstructor);
        let ctr_ind = self.sym_to_ind(ctr_sym).unwrap();

        Ok(Typed::with_type(
            Expr::App { 
                exp: Box::new(Expr::Ind(ctr_ind)), 
                args: vec![
                    fst_typ.inner,
                    lam_expr,
                    fst_out,
                    snd_out
                ] 
            }, 
            pair_type
        ))
    }

    /// Elaborates the local let declaration. Then elaborates the body of the let expression,
    /// by checking it against `t`.
    pub(super) fn check_let_expr(&mut self, e: &Spanned<RawExpr>, t: &Val) -> Result<Expr, LofyError> {
        let RawExpr::Let { bind, exp } = e.deref() else {
            unreachable!();
        };
        let Typed { typ: def_typ, inner: def_out  } = self.synth_let_decl(&bind.inner, e.span)?;
        let bind_val = def_out.eval(self.as_env());
        let bind_typ = def_typ.eval(self.as_env());

        let body_out = self.with_scope(|ctx| -> Result<_, LofyError> {
            ctx.define(&bind.name, bind_val.clone(), bind_typ.clone())?;
            ctx.check(exp, t)
        })?;

        let let_expr = Expr::Let { bind: Box::new(def_out), body: Box::new(body_out) };
        Ok(let_expr)
    }

    pub(super) fn synth_pi_type(
            &mut self,
            args: &Vec<Spanned<AnonArg>>,
            range: &Spanned<RawExpr>
        ) -> Result<Typed<Expr>, LofyError> {
        self.with_scope(|ctx| {

            let mut arg_types = vec![];
            let mut max_i = UniId::ZERO;
            
            for arg in args {
                let Spanned { inner: arg, span: _ } = arg;
                let AnonArg { name, typ } = arg;
                let out_arg_type = ctx.check_type(typ)?;
                max_i = UniId::max(max_i, out_arg_type.uni);

                let arg_typ = out_arg_type.eval(ctx.as_env());

                if let Some(name) = name {
                    ctx.define_neut(name, arg_typ.clone())?;
                } else {
                    ctx.define_neut_fresh(arg_typ.clone());
                }
                
                arg_types.push(out_arg_type);
            }

            let range = ctx.check_type(range)?;
            let inner_uni = UniId::max(max_i, range.uni);
            let inner = Expr::PiType {
                domain: Box::new(arg_types.last().unwrap().clone()),
                range: Box::new(range)
            };

            let pi_type = arg_types
                .into_iter()
                .rev()
                .skip(1)
                .fold(Type::new(inner, inner_uni), |acc, item| {
                    let uni = UniId::max(item.uni, acc.uni);

                    let inner = Expr::PiType {
                        domain: Box::new(item),
                        range: Box::new(acc),
                    };

                    Type::new(inner, uni)
                });

            let type_of_pi = Type::new(Expr::Universe(pi_type.uni), pi_type.uni + 1);
            Ok(Typed::with_type(pi_type.inner, type_of_pi))
        })
        
    }

    /// Helper function to implement let expressions and let declarations
    /// Elaborates the definition (rhs) of a let declaration.
    /// Prioritizes checking if annotation available.
    pub fn synth_let_decl(&mut self, decl: &LetDecl, _span: SimpleSpan) -> Result<Typed<Expr>, LofyError> {
        let LetDecl { name: _, typ, def } = decl;
        
        if let Some(typ_hint) = typ {
            let hint_expr = self.check_type(typ_hint)?;
            let hint_val = hint_expr.eval(self.as_env());
            let def_expr = self.check(def, &hint_val)?;
            Ok(Typed::with_type(def_expr, hint_expr))
        }
        else {
            Ok(self.synth(def)?)
        }
    }

    /// Returns a nested PiType based on a CoreExpr return type (that uses Introduced De Brujin Indices)
    /// Should be called in a context without arguments of the function defined
    pub fn calc_fun_type(&mut self, arg_types: &[Type<Val>], range: &Type<Expr>) -> Val {
        match arg_types {
            [] => panic!("calc_fun_type expects at least one argument"),
            [last] => {
                let env = self.as_env().to_vec();
                Val::pi_type(
                    last.inner.clone(),
                    last.uni,
                    Closure::wrap_type_expr(&env, 1, range.inner.clone(), range.uni),
                )
            }
            [first, rest @ ..] => {
                let inner = self.with_scope(|ctx| {
                    ctx.define_neut_fresh(first.inner.clone());
                    let inner_val = ctx.calc_fun_type(rest, range);
                    inner_val.read_back_type(ctx)
                });
                
                let env = self.as_env().to_vec();
                Val::pi_type(
                    first.inner.clone(),
                    first.uni,
                    Closure::wrap_type_expr(&env, 1, inner.inner, inner.uni),
                )
            }
        }        
    }

    pub fn synth_lam(
        &mut self,
        args: &Vec<Spanned<FullArg>>,
        range: Option<&Spanned<RawExpr>>,
        body: &Spanned<RawExpr>
    ) -> Result<Typed<Expr>, LofyError> {
        let (arg_types, range, body) = self.with_scope(|ctx| -> Result<_, LofyError> {
            let mut arg_types = vec![];
            for spanned_arg in args {
                let Spanned { inner: arg, span: _ } = spanned_arg;
                let FullArg { name: arg_name, typ: arg_type } = arg;
                let out_type = ctx.check_type(arg_type)?;

                /* Neutral binder values contain the de Brujin index. 
                * After introducing a new binder to the context, it's de brujin index is always 0. */
                let typ_val = out_type.eval(ctx.as_env());
                ctx.define_neut(arg_name, typ_val.clone())?;
                //arg_names.push(arg_name);
                arg_types.push(Type::new(typ_val, out_type.uni));
            };
            
            /* If function provides a return type hint, check that it's a 'Type'. */
            let out_range = range
                .map(|t| ctx.check_type(t))
                .transpose()?;

            /* If there is a type hint we type check the body against it,
            * if not, we have to synthesize the type of the body */
            let Typed { typ: out_body_typ, inner: body } = out_range
                .map(|out_t| {
                    let typ_val = out_t.eval(ctx.as_env());
                    ctx
                        .check(body, &typ_val)
                        .map(|body| {
                            let out_range = typ_val.read_back_type(ctx);
                            Typed::with_type(body, out_range)
                        })
                })
                .unwrap_or(ctx.synth(body))?;

            Ok((arg_types, out_body_typ, body))
        })?;

        let fun_type = self.calc_fun_type(&arg_types, &range).read_back_type(self);
        let lambda_expr = Expr::Lambda { num_args: arg_types.len(), body: Box::new(body) };

        Ok(Typed::with_type(lambda_expr, fun_type))
    }

    pub fn synth_rec_lam(
        &mut self,
        name: &Spanned<Symbol>,
        args: &Vec<Spanned<FullArg>>,
        range: &Spanned<RawExpr>,
        body: &Spanned<RawExpr>
    ) -> Result<Typed<Expr>, LofyError> {
        debug_assert!(self.collector.is_none());
        let def_level = self.current_level();

        /* First gather all arguments and check range so we can calculate function type */
        let (arg_types, out_range) = self.with_scope(|ctx| -> Result<_, LofyError> {
            let mut arg_types = vec![];
            for spanned_arg in args {
                let Spanned { inner: arg, span: _ } = spanned_arg;
                let FullArg { name: arg_name, typ: arg_type } = arg;
                let out_type = ctx.check_type(arg_type)?;
                let typ_val = out_type.eval(ctx.as_env());
                ctx.define_neut(arg_name, typ_val.clone())?;
                arg_types.push(Type::new(typ_val, out_type.uni));
            };
            
            /* Check that range is a type */
            let out_range = ctx.check_type(range)?;

            Ok((arg_types, out_range))
        })?;

        /* Calculate it */
        let fun_type = self.calc_fun_type(&arg_types, &out_range);
        // This version of range will not be correct later
        std::mem::drop(out_range);

        self.collector = Some(MatrixCollector::new(
            self.current_level(), 
            (0..args.len()).map(|x| { x + 1 + self.current_level() }).collect()
        ));
        /* Now introduce it in a scope, introduce all arguments again.
        * Note that the function is introduced into scope before each argument.
        * This reflects the arg order in RecLambda */
        let out_body = match self.with_scope(|ctx| -> Result<_, LofyError> {
            
            ctx.define_neut(name, fun_type.clone())?;
            for spanned_arg in args {
                let Spanned { inner: arg, span: _ } = spanned_arg;
                let FullArg { name: arg_name, typ: arg_type } = arg;
                let out_type = ctx.check_type(arg_type)?;
                let typ_val = out_type.eval(ctx.as_env());
                ctx.define_neut(arg_name, typ_val.clone())?;
            };

            /* First we have to elaborate range again because now the context is different (has f) */
            let out_range = ctx.check_type(range)?;
            /* Now with both  can check the body against the range */
            let range_val = out_range.eval(ctx.as_env());
            let body = ctx.check(body, &range_val)?;
            
            Ok(body)
        }) {
            Ok(body) => body,
            Err(err) => {
                self.collector = None;
                return Err(err)
            },
        };
        let collector = self.collector.as_ref().unwrap();
        let res = check_termination(collector, name.span);
        self.collector = None;
        res?;

        let fun_type = fun_type.read_back_type(self);
        let lambda = Expr::RecLambda {
            num_args: arg_types.len(),
            def_level,
            typ: Box::new(fun_type.inner.clone()),
            body: Box::new(out_body)
        };

        Ok(Typed::with_type(lambda, fun_type))
    }

    pub(super) fn check_lam_app_arg_num(
        &self, 
        rator: &Typed<Expr>, 
        span: SimpleSpan,
        applied_args_num: usize
    ) -> Result<(), LofyError> {
        /* This is to enforce using regular nested application in a situation like this:
         * fun f(x: X, y: Y) -> Fun(Z, W) {
         *     |z: Z| { x + y + z }
         * }
         * // Correct usage
         * f(x1, y1)(z1)
         * f(x1)(y1)(z1)
         * // Incorrect usage
         * f(x1, y1, z1)
         * 
         * When it comes to globals such as
         * data Vec(E: Type)[Nat] { ... }
         * The user can use both
         * `Vec(a)(b)` and `Vec(a, b)`
         * There is no restriction
         */

        let args_num = match rator.inner {
            Expr::Lambda { num_args, body: _ } => num_args,
            Expr::RecLambda { num_args, .. } => num_args,
            _ => return Ok(())
        };

        if applied_args_num > args_num {
            return Err(TypeError::too_many_arguments(span, args_num).into());
        } 
        
        Ok(())
    }

    pub(super) fn ident_with_collector(&self, ind: &usize, span: SimpleSpan) -> Result<(), LofyError> {
        if self.collector.as_ref().unwrap().is_inside_app() {
            return Ok(())
        }
        if let ValKind::Neut { ref neut, typ: _ } = *self.def(*ind).clone()
        && let NeutKind::Level(lvl) = neut.as_ref()
        && *lvl == self.collector.as_ref().unwrap().fun_lvl() {
            Err(RecursionError::invalid_use(span).into())
        } else {
            Ok(())
        }
    }
}

