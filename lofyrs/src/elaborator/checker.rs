use crate::{elaborator::{core_ast::CoreExpr, errors::TypeError}, parser::ast::Expr, runtime::value::Val};

pub fn check(e: Expr, t: Val) -> Result<(CoreExpr, CoreExpr), TypeError> {
    todo!()
}