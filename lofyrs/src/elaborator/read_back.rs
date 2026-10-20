use crate::{elaborator::{context::Ctx, core_ast::CoreExpr, evaluation::{closure::Closure, value::{Elim, Neut, NeutKind, Val, ValKind, ValMaker}}}};

pub trait ReadBackVal {
    fn read_back(&self, ctx: &mut Ctx, t: &Val) -> CoreExpr;
}

pub trait ReadBackNeut {
    fn read_back(&self, ctx: &mut Ctx) -> CoreExpr;
}

impl ReadBackNeut for Neut {
    fn read_back(&self, ctx: &mut Ctx) -> CoreExpr {
        match &**self {
            NeutKind::Global(v) => {
                let sym = ctx.globals.global_to_sym[*v];
                let Some(ind) = ctx.sym_to_ind(sym) else {
                    // TODO: should this crash?
                    panic!("Symbol that should be in context is not")
                };
                CoreExpr::Ind(ind) 
            },
            /* Translate the neutral value back into it's de brujin index.
             * Since the binder was introduced at depth i, it's current index should be:
             * context_depth - i - 1*/
            NeutKind::Level(i) => CoreExpr::Ind(ctx.current_level() - i - 1),
            NeutKind::App { fun, args } => {
                let func = Box::new(fun.read_back(ctx));
                let mut params = Vec::new();
                for arg in &**args {
                    params.push(arg.inner.read_back(ctx, &arg.typ));
                }
                CoreExpr::App { exp: func, args: params }
            },
        }
    }
}

impl ReadBackVal for Val {
    fn read_back(&self, ctx: &mut Ctx, t: &Val) -> CoreExpr {
        match (&**self, &**t) {
            (ValKind::PiType { domain, range }, ValKind::Universe) => {
                let dom = domain.read_back(ctx, t); // we know that t is Universe
                let range = ctx.with_scope(|ctx| {
                    let Ok(sym) = ctx.define_neut_fresh(domain.clone()) else {
                    todo!("No error handling in readback")
                    };
                    let y = ctx.def(ctx.sym_to_ind(sym.inner).unwrap());
                    let val = range.apply(&[y]);
                    Box::new(val.read_back(ctx, t))
                });
                CoreExpr::PiType { domain: Box::new(dom), range }
            },
            (ValKind::Lambda(closure), ValKind::PiType { domain, range }) => {
                let lam = Val::lambda(closure.clone()); // TODO: maybe mutable self?
                let body = lambda_val_readback(&lam, ctx, domain, range, closure.arg_num);
                CoreExpr::Lambda { num_args: closure.arg_num, body }
            },
            (ValKind::RecLambda(closure), ValKind::PiType { domain, range }) => {
                let lam = Val::rec_lambda(closure.clone()); // TODO: maybe mutable self?
                let body = lambda_val_readback(&lam, ctx, domain, range, closure.arg_num);
                CoreExpr::RecLambda { num_args: closure.arg_num, body }
            },
            (ValKind::Neut { typ: _, neut }, _) => neut.read_back(ctx),
            // Temporary: universe should not be of type universe
            (ValKind::Universe, ValKind::Universe) => CoreExpr::Universe,
            _ => panic!("Value '{self}' can't be of type '{t}'")
        }
    }
}

fn lambda_val_readback(lam: &Val, ctx: &mut Ctx, domain: &Val, range: &Closure, arg_num: usize) -> Box<CoreExpr> {
    ctx.with_scope(|ctx| {
        let mut args = Vec::new();
        for _ in 0..arg_num {
            let Ok(sym) = ctx.define_neut_fresh(domain.clone()) else {
                todo!("No error handling in readback")
            };
            args.push(ctx.def(ctx.sym_to_ind(sym.inner).unwrap()));
        }
        // TODO: can we do this without cloning?
        let val = lam.elim_app(args.clone());
        // this should always change in the for loop, however compiler demans for this to be initizalized
        let mut val_type= Val::universe();
        for arg in args {
            val_type = range.apply(&[arg]);
        }
        let body = Box::new(val.read_back(ctx, &val_type));
        body
    })
}