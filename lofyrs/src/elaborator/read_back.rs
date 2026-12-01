use crate::{
    common::universe_id::UniId, elaborator::{
        checker::{ExtractUni, Type, Typed},
        context::Ctx, core_ast::{Branch, Expr},
        evaluation::{branch_closure::BranchClosure,
        closure::Closure,
        neut::{Neut, NeutKind},
        eval::Elim,
        value::{Val, ValKind, ValMaker}}
    }
};

pub trait ReadBackVal {
    /// Convert a value back into a an [`Expr`] in the current context. 
    fn read_back(&self, ctx: &mut Ctx, t: &Val) -> Expr;
}

pub trait ReadBackType {
    /// Read back a value that is a type. The level of the universe does not matter.
    fn read_back_type(&self, ctx: &mut Ctx) -> Type<Expr>;
    /// Read back a type in eta equivilance form. This means that lambdas are read back
    /// one argument at a time and are all converted into curried one argument lambdas.
    /// This is necessary for structural equality comparisons.
    fn read_back_type_eta(&self, ctx: &mut Ctx) -> Type<Expr>;
}

pub trait ReadBackNeut {
    fn read_back(&self, ctx: &mut Ctx) -> Expr;
}

impl ReadBackType for Type<Val> {
    fn read_back_type(&self, ctx: &mut Ctx) -> Type<Expr> {
        self.inner.read_back_type(ctx)
    }

    fn read_back_type_eta(&self, ctx: &mut Ctx) -> Type<Expr> {
        self.inner.read_back_type_eta(ctx)
    }
}

impl ReadBackType for Val {
    fn read_back_type(&self, ctx: &mut Ctx) -> Type<Expr> {
        read_back_type_inner(self, ctx, false)
    }

    fn read_back_type_eta(&self, ctx: &mut Ctx) -> Type<Expr> {
        read_back_type_inner(self, ctx, true)
    }
}

fn read_back_type_inner(val: &Val, ctx: &mut Ctx, eta: bool) -> Type<Expr> {
    match &**val {
        ValKind::PiType { domain, domain_uni: _, range } => {
            let dom = read_back_type_inner(domain, ctx, eta); // we know that t is Universe
            let range = ctx.with_scope(|ctx| {
                let y = ctx.define_neut_fresh(domain.clone());
                let val = range.apply(&[y]);
                read_back_type_inner(&val, ctx, eta)
            });
            let i = UniId::max(dom.uni, range.uni);
            let out = Expr::PiType {
                domain: Box::new(dom),
                range: Box::new(range),
            };
            Type::new(out, i)
        },
        ValKind::Neut { typ, neut } => {
            let out = read_back_neut_inner(neut, ctx, eta);
            Type::new(out, typ.extract_id())
        },
        ValKind::Universe(i) => Type::new(Expr::Universe(*i), *i + 1),
        _ => panic!("Value '{:#?}' is not a type!", val),
    }
}

impl ReadBackNeut for Neut {
    fn read_back(&self, ctx: &mut Ctx) -> Expr {
        read_back_neut_inner(self, ctx, false)
    }
}

fn read_back_neut_inner(neut: &Neut, ctx: &mut Ctx, eta: bool) -> Expr {
    match &**neut {
        NeutKind::Global(v) => {
            let Some(ind) = ctx.global_to_ind(*v) else {
                panic!("Global that should be in context is not")
            };
            Expr::Ind(ind)
        },
        /* Translate the neutral value back into its de brujin index.
            * Since the binder was introduced at depth i, it's current index should be:
            * context_depth - i - 1*/
        NeutKind::Level(i) => Expr::Ind(ctx.current_level() - i - 1),
        /* Translate stuck recursive function back into its defining de bruijn index. */
        NeutKind::RecFun(rec) => Expr::Ind(ctx.current_level() - rec.def_level - 1),
        NeutKind::App { fun, args } => {
            let func = Box::new(read_back_neut_inner(fun, ctx, eta));
            let mut params = Vec::new();
            for arg in &**args {
                params.push(read_back_inner(&arg.inner, ctx, &arg.typ.inner, eta));
            }
            Expr::App { exp: func, args: params }
        }
        NeutKind::Match { target, num_params, expected_type: ty, branches } => {
            let target_expr = read_back_neut_inner(target, ctx, eta);
            let branches_expr = read_back_branches(ctx, branches, eta);
            let outer_type = read_back_type_inner(&ty.inner, ctx, eta);
            Expr::Match {
                target: Box::new(target_expr),
                num_params: *num_params,
                typ: Box::new(outer_type),
                branches: branches_expr,
            }
        }
    }
}

impl ReadBackVal for Val {
    fn read_back(&self, ctx: &mut Ctx, t: &Val) -> Expr {
        read_back_inner(self, ctx, t, false)
    }
}


fn read_back_inner(val: &Val, ctx: &mut Ctx, t: &Val, eta: bool) -> Expr {
    match (&**val, &**t) {
        (kind, ValKind::Universe(_)) => {
            read_back_type_inner(&Val::kind(kind.clone()), ctx, eta).inner
        },
        (ValKind::Lambda(closure), ValKind::PiType { domain, domain_uni: _, range }) => {
            let arg_num = if eta { 1 } else { closure.arg_num };
            let body = lambda_val_readback(val, ctx, domain, range, arg_num, eta);
            Expr::Lambda { num_args: arg_num, body }
        },
        (ValKind::RecLambda { rec, args }, ValKind::PiType { domain, domain_uni: _, range }) => {
            if !args.is_empty() {
                let rem_args = if eta { 1 } else { rec.closure.arg_num - args.len() };
                let body = lambda_val_readback(val, ctx, domain, range, rem_args, eta);
                return Expr::Lambda { num_args: rem_args, body };
            }
            /* - Introduce a fresh neutral variable representing self
                * - Introduce fresh neutral variables for all args
                * - Evaluate closure body in the environment [captured..., self, args...]
                * - Read back the resulting value in that scope.
                * `self` is neutral, so recursive calls never unfold and this terminates. */
            let typ_expr = Box::new(read_back_type_inner(t, ctx, eta).inner);
            let body = ctx.with_scope(|ctx| {
                let self_neut = ctx.define_neut_fresh(t.clone());
                let mut arg_vals = vec![ctx.define_neut_fresh(domain.clone())];
                let mut range_val = range.apply(&[arg_vals[0].clone()]);
                for _ in 1..rec.closure.arg_num {
                    let ValKind::PiType { domain, domain_uni: _, range } = &*range_val else {
                        panic!("Value is not callable. Type checker failed.");
                    };
                    let arg_neut = ctx.define_neut_fresh(domain.clone());
                    arg_vals.push(arg_neut.clone());
                    range_val = range.apply(&[arg_neut]);
                }
                let body_val = rec.closure.bind_front(self_neut).apply(&arg_vals);
                Box::new(read_back_inner(&body_val, ctx, &range_val, eta))
            });
            Expr::RecLambda {
                num_args: rec.closure.arg_num,
                def_level: rec.def_level,
                typ: typ_expr,
                body,
            }
        },
        (ValKind::Neut { .. }, ValKind::PiType { domain, domain_uni: _, range }) if eta => {
            let body = lambda_val_readback(val, ctx, domain, range, 1, true);
            Expr::Lambda { num_args: 1, body }
        },
        (ValKind::Neut { typ: _, neut }, _) => read_back_neut_inner(neut, ctx, eta),
        _ => panic!("Value '{:#?}' can't be of type '{:#?}'", val, t),
    }
}

fn lambda_val_readback(lam: &Val, ctx: &mut Ctx, domain: &Val, range: &Closure, arg_num: usize, eta: bool) -> Box<Expr> {
    /* We have a lambda f : Fun(A, B).
     * We will introduce all it's arguments and turn it's body into
     * a neutral value f(a, b, ...).
     * A simple 'f(a)' needs to be turned into a Neut::application of type 'B'.
     * However a full aplication can have multiple arguments.
     * This means that we have to iterate over the arguments
     * and keep unpacking the range, expecting to find a nested 'Fun' each time.
     * At the end we can return a neutral 'f(a, b, ...)' that will be of some type 'Z'
     * that is the range the inner most nested 'Fun'. */
    
    let calc_range = |ctx: &mut Ctx, domain: &Val, range: &Closure, args: &mut Vec<Val>| {
        args.push(ctx.define_neut_fresh(domain.clone()));

        /* Return new range */
        range.apply(&[args.last().unwrap().clone()])
    };

    let unpack_range = |range: &Val| {
        let ValKind::PiType { domain, domain_uni: _, range } = range.as_ref() else {
            panic!("Value is not callable. Type checker failed.");
        };
        (domain.clone(), range.clone())
    };

    ctx.with_scope(|ctx| {
        /* Neutral values representing the arguments of the lambda */
        let mut args = Vec::with_capacity(arg_num + 1);

        /* Calculate outer most range (B) */
        let mut range_val = calc_range(ctx, domain, range, &mut args);
        
        for _ in 1..arg_num {
            let (dom, rng) = unpack_range(&range_val);
            range_val = calc_range(ctx, &dom, &rng, &mut args);
        }

        /* Get the neutral application */
        let val = lam.elim_app(args.clone());
        Box::new(read_back_inner(&val, ctx, &range_val, eta))
    })
}


/// Read back a slice of [`BranchClosure`] into their [`Branch`] representations.
fn read_back_branches(ctx: &mut Ctx, branches: &[BranchClosure], eta: bool) -> Vec<Branch> {
    branches.iter().map(|bc| {
        ctx.with_scope(|ctx| {
            let num_fields = bc.num_fields();
            let mut field_vals: Vec<Val> = Vec::with_capacity(num_fields);
            let mut field_type_exprs = Vec::with_capacity(num_fields);

            for i in 0..num_fields {
                let val = bc.eval_field_type_at(i, &field_vals);
                /* Save the read back type before introducing the neutral,
                * so De Bruijn indices inside the type are still valid. */
                field_type_exprs.push(read_back_type_inner(&val.inner, ctx, eta));
                let neutral = ctx.define_neut_fresh(val.inner);
                field_vals.push(neutral);
            }

            /* Evaluate and read back the body against the refined result type if reachable. */
            let body = match (bc.apply_body(&field_vals), bc.result_type(&field_vals)) {
                (Some(body_val), Some(result_typ)) => {
                    let typ_expr = read_back_type_inner(&result_typ.inner, ctx, eta);
                    let body_expr = read_back_inner(&body_val, ctx, &result_typ.inner, eta);
                    Some(Typed::with_type(body_expr, typ_expr))
                }
                _ => None,
            };

            Branch {
                constructor: bc.constructor(),
                field_types: field_type_exprs,
                body,
            }
        })
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        elaborator::evaluation::{
            neut::{Neut, NeutMaker},
            value::ValMaker,
        },
        errors::{lofy::LofyError, semantic::SemanticError},
        parsing::ast::with_empty_span,
    };

    #[test]
    fn define_neut_rejects_shadowing_global() {
        let mut ctx = Ctx::default();
        ctx.load_str("data Nat { Z, S(n: Nat) }").unwrap();

        let nat_sym = ctx.interner.get_or_intern("Nat");
        let nat_global = ctx.globals.sym_to_global[&nat_sym];
        let outer_global_ind = ctx.global_to_ind(nat_global).unwrap();

        ctx.with_scope(|ctx| {
            let err = ctx
                .define_neut(&with_empty_span(nat_sym), Val::universe(UniId::ZERO))
                .expect_err("shadowing global Nat should be disallowed");

            assert!(matches!(
                err,
                LofyError::Semantic(SemanticError::GlobalShadowing { ref symbol, .. }) if symbol == "Nat"
            ));

            let nat_val = Val::neut(Neut::global(nat_global), Val::universe(UniId::ZERO));
            let expr = nat_val.read_back_type(ctx).inner;
            assert_eq!(expr, Expr::Ind(outer_global_ind));
        });
    }

    #[test]
    fn lambda_param_shadowing_global_is_rejected() {
        let mut ctx = Ctx::default();
        let err = ctx
            .load_str(
                "
                data Nat { Z, S(n: Nat) }
                let f = |Nat: Type| { Z };
                ",
            )
            .expect_err("lambda parameter shadowing global Nat should be disallowed");

        assert!(matches!(
            err,
            LofyError::Many(ref errs)
                if matches!(errs.as_slice(), [LofyError::Semantic(SemanticError::GlobalShadowing { symbol, .. })] if symbol == "Nat")
        ));
    }

    #[test]
    fn read_back_neut_translates_level_global_and_rec_fun_at_nested_depths() {
        let mut ctx = Ctx::default();
        ctx.load_str(
            "
            data Nat { Z, S(n: Nat) }
            fun id_rec(n: Nat) -> Nat { match n { Z => Z, S(k) => S(id_rec(k)) } }
            ",
        )
        .unwrap();

        let nat_sym = ctx.interner.get_or_intern("Nat");
        let id_rec_sym = ctx.interner.get_or_intern("id_rec");
        let nat_glob = ctx.globals.sym_to_global[&nat_sym];
        let nat_val = ctx.def(ctx.sym_to_ind(nat_sym).unwrap());
        let id_rec_val = ctx.def(ctx.sym_to_ind(id_rec_sym).unwrap());
        let ValKind::RecLambda { rec, .. } = id_rec_val.as_ref() else {
            panic!("Expected RecLambda for id_rec");
        };

        let lvl = ctx.current_level();
        ctx.define_neut_fresh(nat_val.clone());

        assert_eq!(Neut::level(lvl).read_back(&mut ctx), Expr::Ind(0));
        assert_eq!(
            Neut::global(nat_glob).read_back(&mut ctx),
            Expr::Ind(ctx.global_to_ind(nat_glob).unwrap())
        );
        assert_eq!(
            Neut::rec_fun(rec.clone()).read_back(&mut ctx),
            Expr::Ind(ctx.current_level() - rec.def_level - 1)
        );

        ctx.with_scope(|ctx| {
            ctx.define_neut_fresh(nat_val.clone());
            // Outer level shifts by +1 in the nested scope
            assert_eq!(Neut::level(lvl).read_back(ctx), Expr::Ind(1));
            assert_eq!(
                Neut::rec_fun(rec.clone()).read_back(ctx),
                Expr::Ind(ctx.current_level() - rec.def_level - 1)
            );
        });
    }

    #[test]
    fn read_back_eta_curries_multi_arg_lambda_and_expands_neutral_fun() {
        let mut ctx = Ctx::default();
        ctx.load_str(
            "
            data Nat { Z, S(n: Nat) }
            let fst_nat = |x: Nat, y: Nat| -> Nat { x };
            ",
        )
        .unwrap();

        let fst_sym = ctx.interner.get_or_intern("fst_nat");
        let fst_ind = ctx.sym_to_ind(fst_sym).unwrap();
        let fst_val = ctx.def(fst_ind);
        let fst_typ = ctx.typ(fst_ind);

        // Non-eta preserves 2-arg Lambda
        let normal = read_back_inner(&fst_val, &mut ctx, &fst_typ, false);
        assert_eq!(
            normal,
            Expr::Lambda {
                num_args: 2,
                body: Box::new(Expr::Ind(1)),
            }
        );

        // Eta curries into nested 1-arg Lambdas
        let eta = read_back_inner(&fst_val, &mut ctx, &fst_typ, true);
        assert_eq!(
            eta,
            Expr::Lambda {
                num_args: 1,
                body: Box::new(Expr::Lambda {
                    num_args: 1,
                    body: Box::new(Expr::Ind(1)),
                }),
            }
        );

        // Neutral function `S : Fun(Nat, Nat)`: normal stays Ind, eta expands to |@0| { S(@0) }
        let s_sym = ctx.interner.get_or_intern("S");
        let s_ind = ctx.sym_to_ind(s_sym).unwrap();
        let s_val = ctx.def(s_ind);
        let s_typ = ctx.typ(s_ind);
        assert_eq!(read_back_inner(&s_val, &mut ctx, &s_typ, false), Expr::Ind(s_ind));
        assert_eq!(
            read_back_inner(&s_val, &mut ctx, &s_typ, true),
            Expr::Lambda {
                num_args: 1,
                body: Box::new(Expr::App {
                    exp: Box::new(Expr::Ind(s_ind + 1)),
                    args: vec![Expr::Ind(0)],
                }),
            }
        );
    }

    #[test]
    fn read_back_rec_lambda_unapplied_vs_partially_applied() {
        let mut ctx = Ctx::default();
        ctx.load_str(
            "
            data Nat { Z, S(n: Nat) }
            fun add(n: Nat, m: Nat) -> Nat {
                match n { Z => m, S(k) => S(add(k, m)) }
            }
            let add_one = add(S(Z));
            ",
        )
        .unwrap();

        let add_sym = ctx.interner.get_or_intern("add");
        let add_ind = ctx.sym_to_ind(add_sym).unwrap();
        let add_val = ctx.def(add_ind);
        let add_typ = ctx.typ(add_ind);
        let add_expr = add_val.read_back(&mut ctx, &add_typ);
        assert!(matches!(add_expr, Expr::RecLambda { num_args: 2, .. }));

        let add_one_sym = ctx.interner.get_or_intern("add_one");
        let add_one_ind = ctx.sym_to_ind(add_one_sym).unwrap();
        let add_one_val = ctx.def(add_one_ind);
        let add_one_typ = ctx.typ(add_one_ind);
        let add_one_expr = add_one_val.read_back(&mut ctx, &add_one_typ);
        assert!(matches!(add_one_expr, Expr::Lambda { num_args: 1, .. }));
    }

    #[test]
    fn read_back_branches_preserves_dependent_fields_and_never_branches() {
        let mut ctx = Ctx::default();
        ctx.load_str(
            "
            data Nat { Z, S(n: Nat) }
            data Vec(E: Type)[Nat] {
                vnil -> Vec(E, Z),
                vcons(E, n: Nat, Vec(E, n)) -> Vec(E, S(n))
            }
            fun vhead(E: Type, n: Nat, v: Vec(E, S(n))) -> E {
                match v {
                    vnil => never!,
                    vcons(e, k, vk) => e
                }
            }
            ",
        )
        .unwrap();

        let vh_sym = ctx.interner.get_or_intern("vhead");
        let vh_ind = ctx.sym_to_ind(vh_sym).unwrap();
        let vh_val = ctx.def(vh_ind);
        let vh_typ = ctx.typ(vh_ind);
        let vh_expr = vh_val.read_back(&mut ctx, &vh_typ);
        let Expr::Lambda { body, .. } = vh_expr else {
            panic!("Expected Lambda for vhead");
        };
        let Expr::Match { branches, .. } = *body else {
            panic!("Expected Match in vhead body");
        };
        assert_eq!(branches.len(), 2);
        assert!(branches[0].body.is_none());
        assert_eq!(branches[0].field_types.len(), 0);
        assert!(branches[1].body.is_some());
        assert_eq!(branches[1].field_types.len(), 3);
    }
}
