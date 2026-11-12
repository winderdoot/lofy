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

/* Public traits that define a distinct api for eta readback and regular readback */

pub trait ReadBackVal {
    /// Convert a value back into a an [`Expr`] in the current context. 
    fn read_back(&self, ctx: &mut Ctx, t: &Val) -> Expr;
    /// Read back a value in eta equivilance form. This means that lambdas are read back
    /// one argument at a time and are all converted into curried one argument lambdas.
    /// This is necessary for structural equality comparisons.
    fn read_back_eta(&self, ctx: &mut Ctx, t: &Val) -> Expr;
}

pub trait ReadBackType {
    /// Read back a value that is a type. The level of the universe does not matter.
    fn read_back_type(&self, ctx: &mut Ctx) -> Type<Expr>;
    /// Read back a type in eta equivalence form for conversion checking.
    fn read_back_type_eta(&self, ctx: &mut Ctx) -> Type<Expr>;
}

pub trait ReadBackNeut {
    fn read_back(&self, ctx: &mut Ctx) -> Expr;
}

/* Private traits with the eta flag used to share implementation across the public ones */

trait ReadBackValInner {
    fn read_back_inner(&self, ctx: &mut Ctx, t: &Val, eta: bool) -> Expr;
}

trait ReadBackTypeInner {
    fn read_back_type_inner(&self, ctx: &mut Ctx, eta: bool) -> Type<Expr>;
}

trait ReadBackNeutInner {
    fn read_back_neut_inner(&self, ctx: &mut Ctx, eta: bool) -> Expr;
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
        self.read_back_type_inner(ctx, false)
    }

    fn read_back_type_eta(&self, ctx: &mut Ctx) -> Type<Expr> {
        self.read_back_type_inner(ctx, true)
    }
}

impl ReadBackTypeInner for Val {
    fn read_back_type_inner(&self, ctx: &mut Ctx, eta: bool) -> Type<Expr> {
        match &**self {
            ValKind::PiType { domain, domain_uni: _, range } => {
                let dom = domain.read_back_type_inner(ctx, eta); // we know that t is Universe
                let range = ctx.with_scope(|ctx| {
                    let y = ctx.define_neut_fresh(domain.clone());
                    let val = range.apply(&[y]);
                    val.read_back_type_inner(ctx, eta)
                });
                let i = UniId::max(dom.uni, range.uni);
                let out = Expr::PiType {
                    domain: Box::new(dom),
                    range: Box::new(range),
                };
                Type::new(out, i)
            },
            ValKind::Neut { typ, neut } => {
                let out = neut.read_back_neut_inner(ctx, eta);
                Type::new(out, typ.extract_id())
            },
            ValKind::Universe(i) => Type::new(Expr::Universe(*i), *i + 1),
            _ => panic!("Value '{:#?}' is not a type!", self),
        }
    }
}

impl ReadBackNeut for Neut {
    fn read_back(&self, ctx: &mut Ctx) -> Expr {
        self.read_back_neut_inner(ctx, false)
    }
}

impl ReadBackNeutInner for Neut {
    fn read_back_neut_inner(&self, ctx: &mut Ctx, eta: bool) -> Expr {
        match &**self {
            NeutKind::Global(v) => {
                let sym = ctx.globals.global_to_sym[*v];
                let Some(ind) = ctx.sym_to_ind(sym) else {
                    // TODO: should this crash?
                    panic!("Symbol that should be in context is not")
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
                let func = Box::new(fun.read_back_neut_inner(ctx, eta));
                let mut params = Vec::new();
                for arg in &**args {
                    params.push(arg.inner.read_back_inner(ctx, &arg.typ.inner, eta));
                }
                Expr::App { exp: func, args: params }
            }
            NeutKind::Match { target, num_params, expected_type: ty, branches } => {
                let target_expr = target.read_back_neut_inner(ctx, eta);
                let branches_expr = read_back_branches(ctx, branches, eta);
                let outer_type = ty.inner.read_back_type_inner(ctx, eta);
                Expr::Match {
                    target: Box::new(target_expr),
                    num_params: *num_params,
                    typ: Box::new(outer_type),
                    branches: branches_expr,
                }
            }
        }
    }
}

impl ReadBackVal for Val {
    fn read_back(&self, ctx: &mut Ctx, t: &Val) -> Expr {
        self.read_back_inner(ctx, t, false)
    }

    fn read_back_eta(&self, ctx: &mut Ctx, t: &Val) -> Expr {
        self.read_back_inner(ctx, t, true)
    }
}

impl ReadBackValInner for Val {
    fn read_back_inner(&self, ctx: &mut Ctx, t: &Val, eta: bool) -> Expr {
        match (&**self, &**t) {
            (kind, ValKind::Universe(_)) => {
                Val::kind(kind.clone()).read_back_type_inner(ctx, eta).inner
            },
            (ValKind::Lambda(closure), ValKind::PiType { domain, domain_uni: _, range }) => {
                let arg_num = if eta { 1 } else { closure.arg_num };
                let body = lambda_val_readback(self, ctx, domain, range, arg_num, eta);
                Expr::Lambda { num_args: arg_num, body }
            },
            (ValKind::RecLambda { rec, args }, ValKind::PiType { domain, domain_uni: _, range }) => {
                if !args.is_empty() {
                    let rem_args = if eta { 1 } else { rec.closure.arg_num - args.len() };
                    let body = lambda_val_readback(self, ctx, domain, range, rem_args, eta);
                    return Expr::Lambda { num_args: rem_args, body };
                }
                /* - Introduce a fresh neutral variable representing self
                 * - Introduce fresh neutral variables for all args
                 * - Evaluate closure body in the environment [captured..., self, args...]
                 * - Read back the resulting value in that scope.
                 * `self` is neutral, so recursive calls never unfold and this terminates. */
                let typ_expr = Box::new(t.read_back_type_inner(ctx, eta).inner);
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
                    Box::new(body_val.read_back_inner(ctx, &range_val, eta))
                });
                Expr::RecLambda {
                    num_args: rec.closure.arg_num,
                    def_level: rec.def_level,
                    typ: typ_expr,
                    body,
                }
            },
            (ValKind::Neut { .. }, ValKind::PiType { domain, domain_uni: _, range }) if eta => {
                let body = lambda_val_readback(self, ctx, domain, range, 1, true);
                Expr::Lambda { num_args: 1, body }
            },
            (ValKind::Neut { typ: _, neut }, _) => neut.read_back_neut_inner(ctx, eta),
            _ => panic!("Value '{:#?}' can't be of type '{:#?}'", self, t),
        }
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
        Box::new(val.read_back_inner(ctx, &range_val, eta))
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
                field_type_exprs.push(val.inner.read_back_type_inner(ctx, eta));
                let neutral = ctx.define_neut_fresh(val.inner);
                field_vals.push(neutral);
            }

            /* Evaluate and read back the body against the refined result type if reachable. */
            let body = match (bc.apply_body(&field_vals), bc.result_type(&field_vals)) {
                (Some(body_val), Some(result_typ)) => {
                    let typ_expr = result_typ.inner.read_back_type_inner(ctx, eta);
                    let body_expr = body_val.read_back_inner(ctx, &result_typ.inner, eta);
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
