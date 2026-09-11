/* TODO:
Core (elaborated) expression tree produced during type checking.
This tree is then evaluated to produce a value.
*/

use crate::common::interner::Symbol;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CoreExpr {
    Ident(Symbol),
    // PiType {
    //     args:
    // }
    /*
    App,
    Lambda
    SigType,
    Fst,
    Snd,
    Pair,
    Constr,
    TConstr,
    Let,
    Match,
    Universe
    */
}