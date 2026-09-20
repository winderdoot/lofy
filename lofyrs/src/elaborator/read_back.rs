use crate::{elaborator::{context::Ctx, core_ast::CoreExpr}, runtime::value::{Neut, Val}};

pub trait ReadBack {
    fn read_back(self, ctx: &Ctx) -> CoreExpr;
}

impl ReadBack for Neut {
    fn read_back(self, ctx: &Ctx) -> CoreExpr {
        todo!()
    }
}

impl ReadBack for Val {
    fn read_back(self, ctx: &Ctx) -> CoreExpr {
        todo!()
    }
}