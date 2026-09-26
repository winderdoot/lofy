use crate::{elaborator::{context::Ctx, core_ast::CoreExpr}, runtime::value::{Neut, TypedVal, Val}};

pub trait ReadBackVal {
    fn read_back(&self, ctx: &Ctx, t: Val) -> CoreExpr;
}

pub trait ReadBackNeut {
    fn read_back(&self, ctx: &Ctx) -> CoreExpr;
}

impl ReadBackNeut for Neut {
    fn read_back(&self, ctx: &Ctx) -> CoreExpr {
        todo!()
    }
}

impl ReadBackVal for Val {
    fn read_back(&self, ctx: &Ctx, t: Val) -> CoreExpr {
        todo!()
    }
}