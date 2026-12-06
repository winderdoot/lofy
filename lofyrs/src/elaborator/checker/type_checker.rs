use std::slice;

use chumsky::span::Spanned;

use crate::{common::universe_id::UniId, elaborator::{context::Ctx, core_ast::Expr, evaluation::{eval::Eval, value::{Val, ValKind}}, read_back::{ReadBackType, ReadBackVal}}, errors::{lofy::LofyError, semantic::SemanticError, r#type::TypeError, value::ValueError}, parsing::ast::RawExpr};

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
                            let elab_arg = self.check(arg, &domain)?;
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
            RawExpr::Do { .. } => return self.check_do(e, t),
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
