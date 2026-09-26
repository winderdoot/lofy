/* TODO:
Core (elaborated) expression tree produced during type checking.
This tree is then evaluated to produce a value.
*/

use crate::runtime::{closure::Closure, value::ValKind};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CoreExpr {
    /* De Brujin Index that is backed up by a value in the environment.
     * Represents both global and local bindings. */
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
    /* Number of arguments includes the
     * recursive reference to itself */
    RecLambda {
        num_args: usize,
        body: Box<CoreExpr>
    },
    SigType,
    Fst(Box<CoreExpr>),
    Snd(Box<CoreExpr>),
    Pair {
        fst: Box<CoreExpr>,
        snd: Box<CoreExpr>
    },
    Let,
    Match,
    Universe
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PiType {
    domain: ValKind,
    range: Closure
}