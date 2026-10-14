use chumsky::primitive::todo;

use crate::{elaborator::{context::Ctx, core_ast::CoreExpr, evaluation::value::{Neut, NeutKind, Val, ValKind}}};

pub trait ReadBackVal {
    fn read_back(&self, ctx: &Ctx, t: &Val) -> CoreExpr;
}

pub trait ReadBackNeut {
    fn read_back(&self, ctx: &Ctx) -> CoreExpr;
}

impl ReadBackNeut for Neut {
    fn read_back(&self, ctx: &Ctx) -> CoreExpr {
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
    fn read_back(&self, ctx: &Ctx, t: &Val) -> CoreExpr {
        match (&**self, &**t) {
            (ValKind::PiType { domain, range }, ValKind::Universe) => {
                let dom = domain.read_back(ctx, t); // we know that t is Universe
                
                todo!()
            },
            (ValKind::Lambda(closure), ValKind::PiType { domain, range }) => {
                todo!()
            },
            (ValKind::RecLambda(closure), ValKind::PiType { domain, range }) => {
                
                todo!()
            },
            (ValKind::Neut { typ: _, neut }, _) => neut.read_back(ctx),
            // controversial topic
            (ValKind::Universe, ValKind::Universe) => todo!(),
            _ => panic!("Value '{self}' can't be of type '{t}'")
        }
    }
}