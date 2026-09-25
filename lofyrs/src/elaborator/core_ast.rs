/* TODO:
Core (elaborated) expression tree produced during type checking.
This tree is then evaluated to produce a value.
*/

use crate::runtime::{closure::Closure, value::Val};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CoreExpr {
    /* De Brujin Index */
    Ind(usize),
    PiType(PiType),
    App {
        exp: Box<CoreExpr>,
        args: Vec<CoreExpr>
    },
    Lambda {
        num_args: usize,
        body: Box<CoreExpr>
    },
    RecLambda {
        num_args: usize,
        body: Box<CoreExpr>
    },
    SigType,
    Fst,
    Snd,
    Pair,
    Constr,
    TConstr,
    Let,
    Match,
    Universe
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PiType {
    domain: Val,
    range: Closure
}

/*


*/