use crate::{
    common::universe_id::UniId, elaborator::{
        checker::{ExtractUni, Type}, context::Ctx, core_ast::Expr, evaluation::{closure::Closure, value::{Elim, Neut, NeutKind, Val, ValKind, ValMaker}}
    }
};

pub trait ReadBackVal {
    fn read_back(&self, ctx: &mut Ctx, t: &Val) -> Expr;
}

pub trait ReadBackType {
    /// Read back a value that is a type. The level of the universe does not matter.
    fn read_back_type(&self, ctx: &mut Ctx) -> Type<Expr>;
}

pub trait ReadBackNeut {
    fn read_back(&self, ctx: &mut Ctx) -> Expr;
}

impl ReadBackType for Type<Val> {
    fn read_back_type(&self, ctx: &mut Ctx) -> Type<Expr> {
        self.inner.read_back_type(ctx)
    }
}

impl ReadBackType for Val {
    fn read_back_type(&self, ctx: &mut Ctx) -> Type<Expr> {
        match &**self {
            ValKind::PiType { domain, domain_uni: _, range } => {
                let dom = domain.read_back_type(ctx); // we know that t is Universe
                let range = ctx.with_scope(|ctx| {
                    let y = ctx.define_neut_fresh(domain.clone());
                    let val = range.apply(&[y]);
                    val.read_back_type(ctx)
                });
                let i = UniId::max(dom.uni, range.uni);
                let out = Expr::PiType { 
                    domain: Box::new(dom),
                    range: Box::new(range) 
                };
                Type::new(out, i)
            },
            ValKind::Neut { typ, neut } => {
                let out = neut.read_back(ctx);
                Type::new(out, typ.extract_id())
            },
            ValKind::Universe(i) => Type::new(Expr::Universe(*i), *i + 1),
            _ => panic!("Value '{:#?}' is not a type!", self)
        }
    }
}

impl ReadBackNeut for Neut {
    fn read_back(&self, ctx: &mut Ctx) -> Expr {
        match &**self {
            NeutKind::Global(v) => {
                let sym = ctx.globals.global_to_sym[*v];
                let Some(ind) = ctx.sym_to_ind(sym) else {
                    // TODO: should this crash?
                    panic!("Symbol that should be in context is not")
                };
                Expr::Ind(ind) 
            },
            /* Translate the neutral value back into it's de brujin index.
             * Since the binder was introduced at depth i, it's current index should be:
             * context_depth - i - 1*/
            NeutKind::Level(i) => Expr::Ind(ctx.current_level() - i - 1),
            NeutKind::App { fun, args } => {
                let func = Box::new(fun.read_back(ctx));
                let mut params = Vec::new();
                for arg in &**args {
                    params.push(arg.inner.read_back(ctx, &arg.typ.inner));
                }
                Expr::App { exp: func, args: params }
            }
        }
    }
}

impl ReadBackVal for Val {
    fn read_back(&self, ctx: &mut Ctx, t: &Val) -> Expr {
        match (&**self, &**t) {
            (kind, ValKind::Universe(_)) => {
                Val::kind(kind.clone()).read_back_type(ctx).inner
            },
            (ValKind::Lambda(closure), ValKind::PiType { domain, domain_uni: _, range }) => {
                let lam = Val::lambda(closure.clone()); // TODO: maybe mutable self?
                let body = lambda_val_readback(&lam, ctx, domain, range, closure.arg_num);
                Expr::Lambda { num_args: closure.arg_num, body }
            },
            (ValKind::RecLambda(closure), ValKind::PiType { domain, domain_uni: _, range }) => {
                let lam = Val::rec_lambda(closure.clone()); // TODO: maybe mutable self?
                let body = lambda_val_readback(&lam, ctx, domain, range, closure.arg_num);
                Expr::RecLambda { num_args: closure.arg_num, body }
            },
            (ValKind::Neut { typ: _, neut }, _) => neut.read_back(ctx),
            _ => panic!("Value '{:#?}' can't be of type '{:#?}'", self, t)
        }
    }
}

fn lambda_val_readback(lam: &Val, ctx: &mut Ctx, domain: &Val, range: &Closure, mut arg_num: usize) -> Box<Expr> {
    /* We have a lambda f : Fun(A, B).
     * We will introduce all it's arguments and turn it's body into
     * a neutral value f(a, b, ...).
     * A simple 'f(a)' needs to be turned into a Neut::application of type 'B'.
     * However a full aplication can have multiple arguments.
     * This means that we have to iterate over the arguments
     * and keep unpacking the range, expecting to find a nested 'Fun' each time.
     * At the end we can return a neutral 'f(a, b, ...)' that will be of some type 'Z'
     * that is the range the inner most nested 'Fun'. */

    /* If lambda is recursive then we want to avoid treating the recursive
     * argument as a normal one. Instead we will pus to to the arg list at the end. */
    let recursive = matches!(**lam, ValKind::RecLambda(_));
    if recursive {
        arg_num -= 1;
    }
    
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
        Box::new(val.read_back(ctx, &range_val))
    })
}
    