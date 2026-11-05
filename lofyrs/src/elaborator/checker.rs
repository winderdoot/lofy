use std::rc::Rc;
use std::slice;

use chumsky::span::{SimpleSpan, Spanned};

use crate::common::universe_id::UniId;
use crate::elaborator::context::LofyBuiltin;
use crate::common::interner::Symbol;
use crate::elaborator::evaluation::value::ValKind;
use crate::elaborator::read_back::ReadBackType;
use crate::parsing::ast::{AnonArg, RawExpr, FullArg, LetDecl};
use crate::elaborator::evaluation::{value::{Eval, Neut, NeutMaker, Val, ValMaker}, closure::Closure};
use crate::elaborator::{context::Ctx, core_ast::Expr, errors::*, read_back::{ReadBackVal}};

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
                    return Err(SemanticError::UndefinedSymbol { symbol: *symbol, use_at: Some(e.span) }.into())
                };
                let typ_val = self.typ(ind);
                let typ_out = typ_val.read_back_type(self);
                let expr_out = self.def(ind).read_back(self, &typ_val);
                Ok(Typed::with_type(expr_out, typ_out))
            },
            RawExpr::Let { bind, exp } => {
                let Typed { typ: typ_out, inner: def_out  } = self.synth_let(&bind.inner, e.span)?;
                let bind_val = def_out.eval(self.as_env());
                let bind_typ = typ_out.eval(self.as_env());

                self.with_scope(|ctx| {
                    ctx.define(&bind.name, bind_val, bind_typ)?;
                    let expr_out = ctx.synth(exp)?;
                    Ok(expr_out)
                })
            },
            RawExpr::PiType { args, range } => {
                self.synth_pi_type(args, range)
            },
            RawExpr::Lambda { args, range, body  } => {
                Ok(self.synth_lam(args, range.as_deref(), body)?)
            },
            RawExpr::Application { exp, args } => {
                let rator: Typed<Expr> = self.synth(exp)?;
                let mut rator_type = rator.typ.inner.eval(self.as_env());
                let mut elab_args = Vec::with_capacity(args.len());

                self.check_lam_app_arg_num(&rator, exp.span, args.len())?;

                for arg in args.iter() {
                    match rator_type.as_ref() {
                        ValKind::PiType { domain, domain_uni: _ , range } => {
                            let elab_arg = self.check(arg, domain)?;
                            elab_args.push(elab_arg.clone());
                            let eval_arg = elab_arg.eval(self.as_env());
                            rator_type = range.apply(&[eval_arg]);
                        }
                        _ => return Err(ValueError::ExpectedFun { 
                            span: exp.span,
                            found_typ: rator_type,
                            names: self.get_names() 
                        }.into())
                    }
                }

                let final_type = rator_type.read_back_type(self);

                let inner = Expr::App { exp: Box::new(rator.inner), args: elab_args };
                Ok(Typed::with_type(inner, final_type))
            },
            RawExpr::Pair { fst, snd } => self.synth_pair_constr(fst, snd),
            RawExpr::Match { range: _, branches: _ } => todo!()
        }
    }

    fn is_subtype(&mut self, t1: &Val, t2: &Val) -> bool {
        match (t1.as_ref(), t2.as_ref()) {
            /* Universe cumulativity */
            (ValKind::Universe(i), ValKind::Universe(j)) => *i <= *j,
            (ValKind::PiType { domain: d1, domain_uni: _, range: r1 }, ValKind::PiType { domain: d2, domain_uni: _, range: r2 }) => {
                /* Check that domains are the same */
                if *d1 != *d2 {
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
            /* In all other cases, normal forms need to be the same */
            (t1, t2) => *t1 == *t2
        }
    }

    fn check(&mut self, e: &Spanned<RawExpr>, t: &Val) -> Result<Expr, LofyError> {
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
            Err(TypeError::ExpectedExpr { 
                span: e.span, 
                expected: t.read_back_type(self), 
                got: typ_val.read_back_type(self) ,
                names: self.get_names()
            }.into())
        }
    }

    fn check_type(&mut self, e: &Spanned<RawExpr>) -> Result<Type<Expr>, LofyError> {
        let synthed = self.synth(e)?;

        let typ_val = synthed.typ.eval(self.as_env());
        let ValKind::Universe(i) = typ_val.as_ref() else {
            return Err(TypeError::ExpectedType { span: e.span, names: self.get_names() }.into())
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
    /// Synthesize a non dependent pair type out of a (x: X, y: Y)
    fn synth_pair_constr(&mut self, fst: &Spanned<RawExpr>, snd: &Spanned<RawExpr>) -> Result<Typed<Expr>, LofyError> {
        let Typed { typ: fst_typ, inner: fst_out } = self.synth(fst)?;
        let Typed { typ: snd_typ, inner: snd_out } = self.synth(snd)?;

        let fst_typ_val = fst_typ.eval(self.as_env());
        let fst_val = fst_out.eval(self.as_env());
        let snd_typ_val = snd_typ.eval(self.as_env());
        let snd_val = snd_out.eval(self.as_env());

        let dctr_sym = self.builtin_to_sym(&LofyBuiltin::PairDCtr);
        let dcts_glob = self.globals.sym_to_global[&dctr_sym];

        let tctr_sym = self.builtin_to_sym(&LofyBuiltin::PairTCtr);
        let tctr_glob = self.globals.sym_to_global[&tctr_sym];

        /* Construct the non dependent pair type */

        /* Fun(X, Type(snd_typ.uni)) as a val. */
        let f_typ = self.calc_fun_type( 
            &[Type::new(fst_typ_val.clone(), fst_typ.uni)], 
            &Type::new(Expr::Universe(snd_typ.uni), snd_typ.uni + 1)
        );
        /* f as |x: X| -> Type(...) { Y } */
        let f_val = Val::lambda(Closure::wrap_type_expr(&self.rc_env(), 1, snd_typ_val.read_back_type(self).inner, snd_typ.uni));
        /* X : Type(i) */
        let i = fst_typ.uni;
        let fst_typ = Typed::with_type(fst_typ_val.clone(), Type::new(Val::universe(i), i + 1));
        let args = [
            fst_typ.clone(),
            Typed::with_type(f_val, Type::new(f_typ.clone(), self.expect_uni(&f_typ)))
        ];
        /* Pair(X, f) : Type(0) */
        let typ_val = Val::neut(Val::universe(UniId::ZERO), Neut::app(Neut::global(tctr_glob), Rc::new(args.clone())));

        /* Construct the value of the pair */
        /* pair(X, f, x, y) */
        let args = [
            args[0].clone(),
            args[1].clone(),
            Typed::with_type(fst_val, Type::new(fst_typ_val, i)),
            Typed::with_type(snd_val, Type::new(snd_typ_val, snd_typ.uni))
        ];
        let val = Val::neut(typ_val.clone(), Neut::app(Neut::global(dcts_glob), Rc::new(args)));
        
        let typ = typ_val.read_back_type(self);
        let pair = val.read_back(self, &typ_val);

        Ok(Typed::with_type(pair, typ))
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

            // TODO: maybe we should "undefine" args here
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
    pub fn synth_let(&mut self, decl: &LetDecl, _span: SimpleSpan) -> Result<Typed<Expr>, LofyError> {
        let LetDecl { name: _, typ: typ_hint, def } = decl;
        let Typed { typ: out_typ, inner: out_exp } = self.synth(def)?;
        if let Some(typ_hint) = typ_hint {
            let out_hint = self.check_type(typ_hint)?;
            let got = out_typ.inner.eval(self.as_env());
            let expected = out_hint.inner.eval(self.as_env());
            if !self.is_subtype(&got, &expected) {
                return Err(TypeError::ExpectedExpr {
                    span: def.span, 
                    expected: out_hint, 
                    got: out_typ,
                    names: self.get_names() 
                }.into())
            }
        }
        
        Ok(Typed::with_type(out_exp, out_typ))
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

    pub fn synth_rec_lam() -> Result<Typed<Expr>, LofyError> {
        todo!()
    }

    // pub fn synth_fun(
    //     &mut self,
    //     name: Option<&Spanned<Symbol>>,
    //     args: &Vec<Spanned<FullArg>>,
    //     range: Option<&Spanned<RawExpr>>,
    //     body: &Spanned<RawExpr>,
    //     is_recursive: bool
    // ) -> Result<Typed<Expr>, LofyError> {
    //     /* Begin new scope and introduce all function arguments, checking their types */
    //     let (lambda_expr, fun_type_val) = self.with_scope(|ctx| -> Result<(Expr, Val), LofyError> {
    //         let mut arg_types = vec![];
    //         let mut arg_names = vec![];
    //         for spanned_arg in args {
    //             let Spanned { inner: arg, span: _ } = spanned_arg;
    //             let FullArg { name: arg_name, typ: arg_type } = arg;
    //             let out_type = ctx.check_type(arg_type)?;

    //             /* Neutral binder values contain the de Brujin index. 
    //             * After introducing a new binder to the context, it's de brujin index is always 0. */
    //             let typ_val = out_type.eval(ctx.as_env());
    //             //ctx.define_neut(arg_name, typ_val.clone())?;
    //             arg_names.push(arg_name);
    //             arg_types.push(Type::new(typ_val, out_type.uni));
    //         }

    //         /* If function provides a return type hint, check that it's a 'Type'. */
    //         let out_range = range
    //             .map(|t| ctx.check_type(t))
    //             .transpose()?;
            
    //         /* If return type is available, then calculate function type as a nested Val::PiType */
    //         let fun_type = out_range.as_ref().map(|t| ctx.calc_fun_type(&arg_types, t));
            
    //         for (name, typ) in arg_names.iter().zip(arg_types.iter()) {
    //             ctx.define_neut(name, typ.inner.clone())?;
    //         }

    //         /* If function is recursive then we need to introduce it's symbol as a neutral Ind.
    //         * We do so after the last argument, so that we can evaluate the type of the recusrive function.
    //         * This way a recursive lambda can look up the Ind representing itself. */
    //         if is_recursive {        
    //             let name = name.expect("recursive functions must have a name");
    //             let typ = fun_type.as_ref().expect("recursive functions must have a type");
    //             ctx.define_neut(name, typ.clone())?;
    //         }
            
    //         /* If there is a type hint we type check the body against it,
    //         * if not, we have to synthesize the type of the body */
    //         let Typed { typ: out_body_typ, inner: out_body } = out_range
    //             .map(|out_t| {
    //                 let typ_val = out_t.eval(ctx.as_env());
    //                 ctx
    //                     .check(body, &typ_val)
    //                     .map(|body| {
    //                         let out_range = typ_val.read_back_type(ctx);
    //                         Typed::with_type(body, out_range)
    //                     })
    //             })
    //             .unwrap_or(ctx.synth(body))?;

    //         /* Recursive lambda expressions evaluate to Val::RecLam closure.
    //         * Such closures remember that they have one additional argument and when applied, need one additional argument,
    //         * that is a copy themselves. */
    //         let lambda_expr = 
    //         if is_recursive {
    //             Expr::RecLambda { num_args: args.len() + 1, body: Box::new(out_body) }
    //         } else {
    //             Expr::Lambda { num_args: args.len(), body: Box::new(out_body) }
    //         };

    //         /* If PiType not yet calculated, get it out of the function body */
    //         let fun_type_val = fun_type.unwrap_or(ctx.calc_fun_type(&arg_types, &out_body_typ));

    //         /* Here we exit the function declaration scope.
    //         * fun_type_val still uses indices that belong to this scope, but it's built up by
    //         * nesting closures that bind to those indices, so the resulting values are meaningful. */
            
    //         Ok((lambda_expr, fun_type_val))
    //     })?;
        
    //     /* This read_back needs to be outside of the function declaration scope.
    //      * This is because reading back the type assumes nothing and introduces 
    //      * fresh binders on the fly. */
    //     Ok(Typed::with_type(lambda_expr, fun_type_val.read_back_type(self)))
    // }

    fn check_lam_app_arg_num(
        &self, 
        rator: &Typed<Expr>, 
        span: SimpleSpan,
        applied_args_num: usize
    ) -> Result<(), LofyError> {
        let args_num = match rator.inner {
            Expr::Lambda { num_args, body: _ } => num_args,
            Expr::RecLambda { num_args, body: _ } => num_args - 1,
            _ => return Ok(())
        };

        if applied_args_num > args_num {
            return Err(TypeError::TooManyArguments { 
                span, 
                expected: args_num 
            }.into());
        } 
        
        Ok(())
    }
}
