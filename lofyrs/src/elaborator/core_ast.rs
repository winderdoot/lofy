//! The core expression tree that is produced by elaboration.
//! It is type checked and all parser symbols are replaced by De Brujin indices

use crate::elaborator::evaluation::{closure::Closure, value::ValKind};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CoreExpr {
    /// De Brujin Index that is backed up by a value in the environment.
    /// Represents both global and local bindings.
    Ind(usize),
    PiType {
        domain: Box<CoreExpr>,
        range: Box<CoreExpr>
    },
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
    Let,
    Match,
    Universe
}