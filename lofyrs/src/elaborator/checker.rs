use std::{ops::Deref};
use std::slice::{self};

use chumsky::span::{SimpleSpan, Spanned};

use crate::{
    common::{interner::Symbol, universe_id::UniId}, elaborator::{
        context::{Ctx, LofyBuiltin},
        core_ast::{Expr, ExprToString},
        data_types::GlobalId,
        evaluation::{
            closure::Closure,
            eval::{Elim, Eval},
            neut::NeutKind,
            value::{Val, ValKind, ValMaker}
        },
        read_back::{ReadBackType, ReadBackVal},
        recursion::{
            arg_rel::ArgRel,
            call_matrix::CallMtrx,
            collector::MatrixCollector,
            end_check::check_termination
        }
    }, errors::{
        lofy::LofyError,
        recursion::RecursionError,
        semantic::SemanticError,
        r#type::TypeError,
        value::ValueError
    }, parsing::ast::{AnonArg, DoStmt, FullArg, LetDecl, RawExpr}
};

/// Used to hold an object that is a type. Holds the level of the universe that the type occupies.
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub struct Type<T> {
    pub inner: T,
    pub uni: UniId
}

impl<T> Type<T> {
    pub fn new(inner: T, uni: UniId) -> Self {
        Self {
            inner,
            uni
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Hash)]
/// Stores both a an object and it's type as `T`
pub struct Typed<T>
{
    pub inner: T,
    pub typ: Type<T>
}

impl<T> Typed<T> {
    pub fn new(inner: T, typ: T, uni: UniId) -> Self {
        Self {
            typ: Type::new(typ, uni),
            inner,
        }
    }

    pub fn with_type(inner: T, typ: Type<T>) -> Self {
        Self {
            typ,
            inner,
        }
    }
}

pub trait ExtractUni {
    /// Treat object as an universe and extract it's id
    fn extract_id(&self) -> UniId;
}

pub trait TypeChecker {
    /// Elaborates raw expression and discovers it's type. Returns elaborated version of the
    /// expression and it's type.
    fn synth(&mut self, e: &Spanned<RawExpr>) -> Result<Typed<Expr>, LofyError>;

    // Checks that a `t1` is a subtype of `t2`. For most types this means that they're syntactically the same.
    // This also includes subtyping under a bigger type universe.
    fn is_subtype(&mut self, t1: &Val, t2: &Val) -> bool;

    /// Elaborates raw expression and check's that it's type is a subtype of `t`.
    /// This is the same as checking `e` has type `t` but generalized for universe hierarchies.
    /// Returns elaborated version of the expression.
    fn check(&mut self, e: &Spanned<RawExpr>, t: &Val) -> Result<Expr, LofyError>;

    /// Elaborates a raw expression and check's that it's a type. Returns elaborated version of the
    /// expression and it's universe id.
    fn check_type(&mut self, e: &Spanned<RawExpr>) -> Result<Type<Expr>, LofyError>;

    /// Check's if value `t` is a type and returns the id of the universe it inhabits. 
    /// Return none if `t` is not a type
    fn get_uni(&mut self, t: &Val) -> Option<UniId>;

    /// Assert that `t` is a type and get the id of the universe it inhabits. 
    /// Non failing version of [`Self::get_uni`]. Panics if t is not a type
    fn expect_uni(&mut self, t: &Val) -> UniId;
}

impl TypeChecker for Ctx {
    fn synth(&mut self, e: &Spanned<RawExpr>) -> Result<Typed<Expr>, LofyError> {
        match &e.inner {
            RawExpr::Universe(ind) => {
                let typ = Expr::Universe(*ind + 1);
                let exp = Expr::Universe(*ind);
                Ok(Typed::new(exp, typ, *ind + 2))
            },
            RawExpr::Ident(symbol) => {
                /* Lookup De Brujin Index */
                let Some(ind) = self.sym_to_ind(*symbol) else {
                    return Err(SemanticError::undefined_symbol(self, symbol, Some(e.span)).into())
                };

                if self.collector.is_some() {
                    self.ident_with_collector(&ind, e.span)?;
                }

                let typ_val = self.typ(ind);
                let typ_out = typ_val.read_back_type(self);
                let expr_out = self.def(ind).read_back(self, &typ_val);
                Ok(Typed::with_type(expr_out, typ_out))
            },
            RawExpr::Let { bind, exp } => {
                let Typed { typ: def_typ, inner: def_out  } = self.synth_let_decl(&bind.inner, e.span)?;
                let bind_val = def_out.eval(self.as_env());
                let bind_typ = def_typ.eval(self.as_env());

                let (body_out, body_type) = self.with_scope(|ctx| -> Result<_, LofyError> {
                    ctx.define(&bind.name, bind_val.clone(), bind_typ.clone())?;
                    let expr_out = ctx.synth(exp)?;
                    Ok((expr_out.inner, expr_out.typ))
                })?;

                let mut extended_env = self.as_env().to_vec();
                extended_env.push(bind_val);
                let type_out = body_type.eval(&extended_env).read_back_type(self);

                let let_expr = Expr::Let { bind: Box::new(def_out), body: Box::new(body_out) };
                Ok(Typed::with_type(let_expr, type_out))
            },
            RawExpr::PiType { args, range } => {
                self.synth_pi_type(args, range)
            },
            RawExpr::Lambda { args, range, body  } => {
                self.synth_lam(args, range.as_deref(), body)
            },
            RawExpr::Application { exp, args } => {
                if self.collector.is_some() && let RawExpr::Ident(_) = exp.inner { 
                    self.collector.as_mut().unwrap().inside_app_start(); 
                }
                let tmp = self.synth(exp);
                if let Some(collectior) = &mut self.collector {
                    collectior.inside_app_stop();
                }
                let rator: Typed<Expr> = tmp?;
                let mut rator_type = rator.typ.inner.eval(self.as_env());
                let mut elab_args = Vec::with_capacity(args.len());
                let mut evaled_args = Vec::with_capacity(args.len());
                let mut evaled_args_types = Vec::with_capacity(args.len());

                self.check_lam_app_arg_num(&rator, exp.span, args.len())?;

                for arg in args.iter() {
                    match rator_type.as_ref() {
                        ValKind::PiType { domain, domain_uni: _ , range } => {
                            evaled_args_types.push(domain.clone());
                            let elab_arg = self.check(arg, domain)?;
                            elab_args.push(elab_arg.clone());
                            let eval_arg = elab_arg.eval(self.as_env());
                            rator_type = range.apply(slice::from_ref(&eval_arg));
                            evaled_args.push(eval_arg);
                        }
                        _ => {
                            let found_typ = rator_type.read_back_type(self).inner;
                            return Err(ValueError::expected_fun(self, exp.span, &found_typ).into())
                        }
                    }
                }

                let final_type = rator_type.read_back_type(self);

                if self.collector.is_some() {
                    self.app_with_collector(&evaled_args, &evaled_args_types, &rator.inner, exp.span)?;
                }

                let inner = Expr::App { exp: Box::new(rator.inner), args: elab_args };
                Ok(Typed::with_type(inner, final_type))
            },
            RawExpr::Pair { fst, snd } => self.synth_pair_constr(fst, snd),
            RawExpr::Match { target: _, branches: _ } => {
                /* Match synthesis is impossible because syntax does not provide
                 * an explicit motive - a way to construct the type in each branch. */
                Err(TypeError::missing_type_hint(e.span).into())
            }
            RawExpr::Vec { items } => self.synth_vec(items),
            RawExpr::List { items } => self.synth_list(items),
            RawExpr::Do { stmts, ret  } => self.synth_do(stmts, ret), 
            RawExpr::Print(e) => self.synth_print(e),
        }
    }

    fn is_subtype(&mut self, t1: &Val, t2: &Val) -> bool {
        /* IMPORTANT: To compare values we need to read them back, because Valkind
         * contains implementation details that prevent from properly judging if two expressions
         * are structurally the same. We need to first eval, then read_back, then compare. */
        match (t1.as_ref(), t2.as_ref()) {
            /* Universe cumulativity */
            (ValKind::Universe(i), ValKind::Universe(j)) => *i <= *j,
            (ValKind::PiType { domain: d1, domain_uni: _, range: r1 }, ValKind::PiType { domain: d2, domain_uni: _, range: r2 }) => {
                /* Check that domains are the same */
                let d1_expr = d1.read_back_type_eta(self);
                let d2_expr = d2.read_back_type_eta(self);
                if d1_expr != d2_expr {
                    return false;
                }
                /* 2. Once the argument is introduced, check that r1 is subtype of r2 */
                self.with_scope(|ctx| {
                    let x = ctx.define_neut_fresh(d1.clone());
                    let r1_val = r1.apply(slice::from_ref(&x));
                    let r2_val = r2.apply(&[x]);
                    ctx.is_subtype(&r1_val, &r2_val)
                })
            },
            /* In all other cases, normal forms of the expressions need to be the same */
            (_, _) => {
                let t1_expr = t1.read_back_type_eta(self);
                let t2_expr = t2.read_back_type_eta(self);
                t1_expr == t2_expr
            }
        }
    }

    fn check(&mut self, e: &Spanned<RawExpr>, t: &Val) -> Result<Expr, LofyError> {
        match &**e {
            RawExpr::Match { .. } => return self.check_match(e, t),
            RawExpr::Pair { .. } => return self.check_pair(e, t),
            /* This branch ensures that the body of the let expression is also checked */
            RawExpr::Let { .. } => return self.check_let_expr(e, t),
            _ => {}
        }

        let synthed = self.synth(e)?;
        let typ_val = synthed.typ.inner.eval(self.as_env());

        /* We can't directly compare the values yet. Due to universe
         * hierarchies, we need to check if typ_val is a `subtype` of t.
         * For example, Type(i) is a subtype of Type(j) for all j >= i.
         * This means that if x : Type(i) then also x : Type(j) */
        if self.is_subtype(&typ_val, t) {
            Ok(synthed.inner)
        }
        else {
            let expected = t.read_back_type(self);
            let got = typ_val.read_back_type(self);
            Err(TypeError::expected_expr(self, e.span, &expected, &got).into())
        }
    }

    fn check_type(&mut self, e: &Spanned<RawExpr>) -> Result<Type<Expr>, LofyError> {
        let synthed = self.synth(e)?;

        let typ_val = synthed.typ.eval(self.as_env());
        let ValKind::Universe(i) = typ_val.as_ref() else {
            return Err(TypeError::expected_type(e.span).into())
        };

        Ok(Type::new(synthed.inner, *i))
    }
    
    fn get_uni(&mut self, t: &Val) -> Option<UniId>  {
        match &**t {
            /* Type(i) : Type(i+1) */
            ValKind::Universe(i) => Some(*i + 1),
            /* Fun(x: A, B) : Type(max(level(A), level(B)))  */
            ValKind::PiType { domain, domain_uni: _, range } => {
                let i = self.expect_uni(domain);
                self.with_scope(|ctx| {
                    let x = ctx.define_neut_fresh(domain.clone());
                    let range_val = range.apply(&[x]);
                    let j = ctx.expect_uni(&range_val);
                    Some(UniId::max(i, j))
                })
            },
            /* Since neutrals contain type information, we can use it */
            ValKind::Neut { typ, neut: _ } => {
                let ValKind::Universe(i) = &**typ else {
                    panic!("Value '{:#?}' was expected to be a type", t)
                };
                Some(*i)
            },
            _ => None
        }
    }
    
    fn expect_uni(&mut self, t: &Val) -> UniId {
        self.get_uni(t).expect("Called expect_uni() on a non type")
    }
}

impl Ctx {
    fn synth_do(&mut self, stmts: &[Spanned<DoStmt>], ret: &Option<Box<Spanned<RawExpr>>>) -> Result<Typed<Expr>, LofyError> {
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
    
    fn bind_action_synth(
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

    fn synth_print(&mut self, e: &Spanned<RawExpr>) -> Result<Typed<Expr>, LofyError> {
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

    fn synth_vec(&mut self, items: &[Spanned<RawExpr>]) -> Result<Typed<Expr>, LofyError> {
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

     fn synth_list(&mut self, items: &[Spanned<RawExpr>]) -> Result<Typed<Expr>, LofyError> {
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
    fn check_pair(&mut self, e: &Spanned<RawExpr>, t: &Val) -> Result<Expr, LofyError> {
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
    fn synth_pair_constr(&mut self, fst: &Spanned<RawExpr>, snd: &Spanned<RawExpr>) -> Result<Typed<Expr>, LofyError> {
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
    fn check_let_expr(&mut self, e: &Spanned<RawExpr>, t: &Val) -> Result<Expr, LofyError> {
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

    fn synth_pi_type(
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
            /* Todo: Eval range here and in the fold? */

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

    fn check_lam_app_arg_num(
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

        fn ident_with_collector(&self, ind: &usize, span: SimpleSpan) -> Result<(), LofyError> {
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

    fn app_with_collector(
        &mut self,
        args: &[Val],
        args_types: &[Val],
        rator: &Expr,
        span: SimpleSpan
    ) -> Result<(), LofyError> {
        let Some(collector) = &self.collector else {
            return Ok(())
        };

        if let Expr::Ind(i) = rator
        && let ValKind::Neut { ref neut, typ: _ } = *self.def(*i).clone()
        && let NeutKind::Level(lvl) = neut.as_ref()
        && *lvl == collector.fun_lvl() {} else {
            return Ok(())
        }

        let args_lvls = collector.args_lvls().clone();
        if args_lvls.len() != args.len() {
            return Err(RecursionError::invalid_use(span).into());
        }

        let mut normalized_og_args = Vec::new();
        for lvl in args_lvls {
            let ind = self.current_level() - lvl - 1;
            let arg_def = self.def(ind);
            let typ = self.typ(ind);
            normalized_og_args.push(self.normalize(&arg_def, &typ));
        }

        let mut mtrx = CallMtrx::new(args.len());

        for (j, (arg, typ)) in args.iter().zip(args_types).enumerate() {
            let arg = self.normalize(arg, typ);
            for (i, og_arg) in normalized_og_args.iter().enumerate() {
                mtrx[(i, j)] = self.calc_rel(&arg, og_arg);
            }
        }

        self.collector.as_mut().unwrap().add_matrix(mtrx);

        Ok(())
    }

    fn calc_rel(&self, v: &Val, w: &Val) -> ArgRel {
        if v == w {
            return ArgRel::Eq;
        } 
        
        let Some((g_w, args_w)) = self.deconstruct_glob_app(w) else {
            return ArgRel::None;
        };

        if let Some((g_v, args_v)) = self.deconstruct_glob_app(v) && g_w == g_v {
            let mut rel = ArgRel::Eq;
            for (v, w) in args_v.iter().zip(args_w) {
                rel = ArgRel::compose(&rel, &self.calc_rel(&v.inner, &w.inner));
                if rel == ArgRel::None {
                    break;
                }
            }
            
            if rel != ArgRel::None {
                return rel;
            }
        }
        
        let family = &self.globals.constructors[&g_w].family;
        if args_w.iter().any(|arg| { 
            (self.calc_rel(v, &arg.inner) != ArgRel::None) || self.pi_type_elim_test(v, arg, family)
        }) {
            ArgRel::Lt
        } else {
            ArgRel::None
        }
    }

    fn deconstruct_glob_app<'a>(&self, v: &'a Val) -> Option<(GlobalId, &'a[Typed<Val>])> {
        if let ValKind::Neut { neut, typ: _ } = v.as_ref() 
        && let NeutKind::App { fun, args } = neut.as_ref()
        && let NeutKind::Global(g) = fun.as_ref() {
            let ctr = &self.globals.constructors.get(g)?;
            let params_num = &self.globals.families[&ctr.family].params.len();
            
            if args.len() != params_num + ctr.num_fields {
                return None;
            }

            Some((*g, &args[args.len() - ctr.num_fields..]))
        } else {
            None
        }
    }

    fn pi_type_elim_test(&self, v: &Val, q: &Typed<Val>, family: &GlobalId) -> bool {
        let ValKind::PiType { range, .. } = q.typ.inner.as_ref() else { return false };
        let ValKind::Neut { neut, .. } = v.as_ref() else { return false };
        let mut f = neut;
        let mut collected_args = Vec::new();
        while let NeutKind::App { fun, args } = f.as_ref() {
            if let NeutKind::Global(_) = fun.as_ref() {
                break;
            }
            collected_args.extend(args.iter().rev());
            f = fun;
        }

        let NeutKind::Level(lvl) = f.as_ref() else { return false };
        let f_val = self.def(self.current_level() - lvl - 1);
        if self.calc_rel(&f_val, &q.inner) == ArgRel::None {
            return false
        }

        let mut iter_range = range.clone();
        let mut final_type = None;
        for (i, arg) in collected_args.iter().rev().enumerate() {
            let x = iter_range.apply(slice::from_ref(&arg.inner));
            if i != collected_args.len() - 1 {
                let ValKind::PiType { range, .. } = x.as_ref() else {
                    return false
                };
                iter_range = range.clone();
            } else {
                final_type = Some(x);
            }
        }
        let Some(final_type) = final_type else {
            return false
        };
        
        self.is_in_family(&final_type, family)
    }

    fn is_in_family(&self, val: &Val, family: &GlobalId) -> bool {
        let ValKind::Neut { neut, .. } = val.as_ref() else {
            return false
        };

        let g = match neut.as_ref() {
            NeutKind::Global(g) => g,
            NeutKind::App { fun, .. } => {
                let NeutKind::Global(g) = fun.as_ref() else {
                    return false
                };
                g
            },
            _ => return false,
        };

        g == family
    }
}

fn expr_uses_idx(expr: &Expr, target: usize) -> bool {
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

#[cfg(test)]
mod tests {
    use crate::{
        common::universe_id::UniId, elaborator::{
            checker::{Type, TypeChecker, Typed, expr_uses_idx}, context::Ctx, core_ast::{Branch, Expr::{self, Universe}}, data_types::{Constructor, Family}, evaluation::value::{Val, ValMaker},
        }, errors::{lofy::LofyError, semantic::SemanticError, r#type::TypeError}, parsing::ast::{DataDecl, DataMaker, RawAst, RawExpr, RawItem, with_empty_span},
    };

    #[test]
    fn synth_universe_preserves_universe_levels() {
        let mut ctx = Ctx::default();

        for (input, expected) in [
            (
                UniId::ZERO,
                Typed::new(
                    Expr::Universe(UniId::ZERO),
                    Expr::Universe(UniId::ONE),
                    UniId::new(2),
                ),
            ),
            (
                UniId::new(2),
                Typed::new(
                    Expr::Universe(UniId::new(2)),
                    Expr::Universe(UniId::new(3)),
                    UniId::new(4),
                ),
            ),
        ] {
            let raw = with_empty_span(RawExpr::Universe(input));
            assert_eq!(ctx.synth(&raw).unwrap(), expected);
        }
    }

    #[test]
    fn check_universe_respects_cumulativity() {
        let mut ctx = Ctx::default();
        let raw = with_empty_span(RawExpr::Universe(UniId::ZERO));

        for expected in [UniId::ONE, UniId::new(2)] {
            assert_eq!(
                ctx.check(&raw, &Val::universe(expected)).unwrap(),
                Expr::Universe(UniId::ZERO)
            );
        }

        assert!(matches!(
            ctx.check(&raw, &Val::universe(UniId::ZERO)),
            Err(LofyError::Type(TypeError::ExpectedExpr { .. }))
        ));
    }

    #[test]
    fn let_annotation_respects_cumulativity_and_restores_scope() {
        let mut ctx = Ctx::default();
        ctx.load_str("let x = Type(1);").unwrap();

        for (annotation, succeeds, expected_uni) in [
            ("", true, UniId::ONE),
            (": Type(1)", true, UniId::ONE),
            (": Type(2)", true, UniId::new(2)),
            (": Type(0)", false, UniId::ZERO),
        ] {
            let prog = format!("|dummy: Nat| {{ let x {annotation} = Type; x }}");
            let ast = RawAst::from_source(&prog, &mut ctx).unwrap();
            let RawItem::Expr(RawExpr::Lambda { body, .. }) = &ast.items[0].inner else {
                panic!("Expected lambda expression");
            };

            let result = ctx.synth(body);
            if succeeds {
                assert_eq!(
                    result.unwrap(),
                    Typed::with_type(
                        Expr::Let {
                            bind: Box::new(Universe(UniId::ZERO)),
                            body: Box::new(Universe(UniId::ZERO))
                        },
                        Type::new(Expr::Universe(expected_uni), expected_uni + 1),
                    )
                );
            } else {
                assert!(matches!(
                    result,
                    Err(LofyError::Type(TypeError::ExpectedExpr { .. }))
                ));
            }

            assert_eq!(ctx.current_level(), 1);
            let x_expr = RawAst::from_source("x", &mut ctx).unwrap();
            let RawItem::Expr(raw_x) = &x_expr.items[0].inner else {
                panic!("Expected expression");
            };
            assert_eq!(
                ctx.synth(&with_empty_span(raw_x.clone())).unwrap(),
                Typed::with_type(
                    Expr::Universe(UniId::ONE),
                    Type::new(Expr::Universe(UniId::new(2)), UniId::new(3)),
                )
            );
        }
    }

    #[test]
    fn user_data_type_distinguishes_type_from_constructor() {
        let mut ctx = Ctx::default();
        let unit_sym = ctx.interner.get_or_intern("Unit");
        let unit_ctor_sym = ctx.interner.get_or_intern("unit");

        let decl = DataDecl {
            name: with_empty_span(unit_sym),
            params: vec![],
            indices: vec![],
            makers: vec![with_empty_span(DataMaker {
                name: with_empty_span(unit_ctor_sym),
                args: vec![],
                range: None,
            })],
        };

        let tc = Family::from_decl(&mut ctx, &decl, UniId::ZERO).unwrap();
        ctx.define(&tc.base.name, tc.base.def.clone(), tc.base.typ.clone())
            .unwrap();

        let dc = Constructor::from_decl(&mut ctx, &tc, &decl.makers[0]).unwrap();
        ctx.define(&dc.base.name, dc.base.def, dc.base.typ).unwrap();

        let unit_ty = with_empty_span(RawExpr::Ident(unit_sym));
        let unit_val = with_empty_span(RawExpr::Ident(unit_ctor_sym));

        assert_eq!(
            ctx.synth(&unit_ty).unwrap(),
            Typed::with_type(
                Expr::Ind(1),
                Type::new(Expr::Universe(UniId::ZERO), UniId::ONE),
            )
        );
        assert_eq!(
            ctx.synth(&unit_val).unwrap(),
            Typed::with_type(Expr::Ind(0), Type::new(Expr::Ind(1), UniId::ZERO))
        );
        assert_eq!(
            ctx.check_type(&unit_ty).unwrap(),
            Type::new(Expr::Ind(1), UniId::ZERO)
        );
        assert!(matches!(
            ctx.check_type(&unit_val),
            Err(LofyError::Type(TypeError::ExpectedType { .. }))
        ));
    }

    #[test]
    fn data_decl_constructor_collision_is_atomic() {
        let mut ctx = Ctx::default();
        ctx.load_str("let S = Type;").unwrap();
        let level_before = ctx.current_level();
        let globals_before = ctx.globals.len();

        let err = ctx
            .load_str("data Nat { Z, S(n: Nat) }")
            .expect_err("constructor S should collide with existing global S");
        assert!(matches!(
            err,
            LofyError::Many(ref errs)
                if matches!(errs.as_slice(), [LofyError::Semantic(SemanticError::NameCollision { .. })])
        ));

        assert_eq!(ctx.current_level(), level_before);
        assert_eq!(ctx.globals.len(), globals_before);
        let nat_sym = ctx.interner.get_or_intern("Nat");
        let z_sym = ctx.interner.get_or_intern("Z");
        assert!(ctx.sym_to_ind(nat_sym).is_none());
        assert!(ctx.sym_to_ind(z_sym).is_none());
    }

    #[test]
    fn calc_rel_handles_eq_subterms_constructor_preserving_and_unrelated() {
        use crate::elaborator::evaluation::eval::Elim;
        use crate::elaborator::recursion::arg_rel::ArgRel;

        let mut ctx = Ctx::default();
        ctx.load_str(
            "
            data Nat { Z, S(n: Nat) }
            data NPair { npair(a: Nat, b: Nat) }
            ",
        )
        .unwrap();

        let nat_sym = ctx.interner.get_or_intern("Nat");
        let s_sym = ctx.interner.get_or_intern("S");
        let npair_sym = ctx.interner.get_or_intern("npair");
        let nat = ctx.def(ctx.sym_to_ind(nat_sym).unwrap());
        let s = ctx.def(ctx.sym_to_ind(s_sym).unwrap());
        let npair = ctx.def(ctx.sym_to_ind(npair_sym).unwrap());

        let k = ctx.define_neut_fresh(nat.clone());
        let b = ctx.define_neut_fresh(nat);
        let sk = s.elim_app(vec![k.clone()]);
        let ssk = s.elim_app(vec![sk.clone()]);
        let pair_k_b = npair.elim_app(vec![k.clone(), b.clone()]);
        let pair_sk_b = npair.elim_app(vec![sk.clone(), b.clone()]);

        assert_eq!(ctx.calc_rel(&k, &k), ArgRel::Eq);
        assert_eq!(ctx.calc_rel(&k, &sk), ArgRel::Lt);
        assert_eq!(ctx.calc_rel(&k, &ssk), ArgRel::Lt);
        assert_eq!(ctx.calc_rel(&pair_k_b, &pair_sk_b), ArgRel::Lt);
        assert_eq!(ctx.calc_rel(&sk, &k), ArgRel::None);
        assert_eq!(ctx.calc_rel(&k, &b), ArgRel::None);
    }

    #[test]
    fn expr_uses_idx_ind() {
        assert!(expr_uses_idx(&Expr::Ind(0), 0));
        assert!(!expr_uses_idx(&Expr::Ind(1), 0));
    }

    #[test]
    fn expr_uses_idx_universe() {
        assert!(!expr_uses_idx(&Expr::Universe(UniId::ZERO), 0));
        assert!(!expr_uses_idx(&Expr::Universe(UniId::ONE), 0));
        assert!(!expr_uses_idx(&Expr::Universe(UniId::new(16)), 0));
    }

    fn new_type(e: Expr) -> Type<Expr> {
        Type::new(e, UniId::ZERO)
    }

    #[test]
    fn expr_uses_idx_pi_types() {
        let pi_domain = Expr::PiType {
            domain: Box::new(new_type(Expr::Ind(0))),
            range: Box::new(new_type(Expr::Ind(0))),
        };
        let pi_range_miss = Expr::PiType {
            domain: Box::new(new_type(Expr::Ind(2))),
            range: Box::new(new_type(Expr::Ind(0))),
        };
        let pi_range_hit = Expr::PiType {
            domain: Box::new(new_type(Expr::Ind(2))),
            range: Box::new(new_type(Expr::Ind(1))),
        };
        assert!(expr_uses_idx(&pi_domain, 0));
        assert!(!expr_uses_idx(&pi_range_miss, 0));
        assert!(expr_uses_idx(&pi_range_hit, 0));
    }

    #[test]
    fn expr_uses_idx_lambda() {
        let lam_1_miss = Expr::Lambda { num_args: 1, body: Box::new(Expr::Ind(0)) };
        let lam_1_hit = Expr::Lambda { num_args: 1, body: Box::new(Expr::Ind(1)) };
        let lam_2_miss = Expr::Lambda { num_args: 2, body: Box::new(Expr::Ind(1)) };
        let lam_2_hit = Expr::Lambda { num_args: 2, body: Box::new(Expr::Ind(2)) };
        assert!(!expr_uses_idx(&lam_1_miss, 0));
        assert!(expr_uses_idx(&lam_1_hit, 0));
        assert!(!expr_uses_idx(&lam_2_miss, 0));
        assert!(expr_uses_idx(&lam_2_hit, 0));

        let rec_typ_hit = Expr::RecLambda {
            num_args: 1,
            def_level: 0,
            typ: Box::new(Expr::Ind(0)),
            body: Box::new(Expr::Ind(0)),
        };
        let rec_body_miss = Expr::RecLambda {
            num_args: 1,
            def_level: 0,
            typ: Box::new(Expr::Ind(5)),
            body: Box::new(Expr::Ind(1)),
        };
        let rec_body_hit = Expr::RecLambda {
            num_args: 1,
            def_level: 0,
            typ: Box::new(Expr::Ind(5)),
            body: Box::new(Expr::Ind(2)),
        };
        assert!(expr_uses_idx(&rec_typ_hit, 0));
        assert!(!expr_uses_idx(&rec_body_miss, 0));
        assert!(expr_uses_idx(&rec_body_hit, 0));
    }

    #[test]
    fn expr_uses_idx_lets() {
        let let_bind_hit = Expr::Let { bind: Box::new(Expr::Ind(0)), body: Box::new(Expr::Ind(0)) };
        let let_body_miss = Expr::Let { bind: Box::new(Expr::Ind(2)), body: Box::new(Expr::Ind(0)) };
        let let_body_hit = Expr::Let { bind: Box::new(Expr::Ind(2)), body: Box::new(Expr::Ind(1)) };
        assert!(expr_uses_idx(&let_bind_hit, 0));
        assert!(!expr_uses_idx(&let_body_miss, 0));
        assert!(expr_uses_idx(&let_body_hit, 0));
    }

    use test_case::test_case;

    #[test_case(
        Expr::Ind(0), 
        Expr::Ind(5), 
        vec![],
        true
        ; "target_hit"
    )]
    #[test_case(
        Expr::Ind(5), 
        Expr::Ind(0), 
        vec![],
        true
        ; "type_hit"
    )]
    #[test_case(
        Expr::Ind(5), 
        Expr::Ind(5), 
        vec![Branch {
            constructor: 0,
            field_types: vec![new_type(Expr::Ind(5)), new_type(Expr::Ind(0))],
            body: None,
        }],
        false
        ; "never branch"
    )]
    #[test_case(
        Expr::Ind(5), 
        Expr::Ind(5), 
        vec![Branch {
            constructor: 0,
            field_types: vec![new_type(Expr::Ind(5)), new_type(Expr::Ind(1))],
            body: None,
        }],
        true
        ; "field type hit"
    )]
    #[test_case(
        Expr::Ind(5), 
        Expr::Ind(5), 
        vec![Branch {
            constructor: 0,
            field_types: vec![new_type(Expr::Ind(5)), new_type(Expr::Ind(5))],
            body: Some(Typed::with_type(Expr::Ind(1), new_type(Expr::Ind(0)))),
        }],
        false
        ; "body miss"
    )]
    #[test_case(
        Expr::Ind(5), 
        Expr::Ind(5), 
        vec![Branch {
            constructor: 0,
            field_types: vec![new_type(Expr::Ind(5)), new_type(Expr::Ind(5))],
            body: Some(Typed::with_type(Expr::Ind(2), new_type(Expr::Ind(0)))),
        }],
        true
        ; "body hit"
    )]
    #[test_case(
        Expr::Ind(5), 
        Expr::Ind(5), 
        vec![Branch {
            constructor: 0,
            field_types: vec![new_type(Expr::Ind(5)), new_type(Expr::Ind(5))],
            body: Some(Typed::with_type(Expr::Ind(0), new_type(Expr::Ind(2)))),
        }],
        true
        ; "body type hit"
    )]
    fn expr_uses_idx_match(target: Expr, match_typ: Expr, branches: Vec<Branch>, result: bool) {
        let mk_match = |target: Expr, match_typ: Expr, branches: Vec<Branch>| Expr::Match {
            target: Box::new(target),
            num_params: 0,
            typ: Box::new(new_type(match_typ)),
            branches,
        };

        assert_eq!(expr_uses_idx(&mk_match(target, match_typ, branches), 0), result)
    }
}