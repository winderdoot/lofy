/*  
- Ctx/Env is a struct containing names, types and values of local symbols.
    - We could also split it into two structures: Env (names + values) and Ctx (names + types + values).
    - Symbols that represent variable bindings have the value Val::Neut(Neut).

- Closure struct (used to implement a few things) will have a vector of argument types (CoreExpr) and their names (Symbol).
    - It will hold an Rc to Ctx that represents the scope of names local to the closure.
    - Closure::apply will go through a vector of arguments (RawExpr), evaluate each one and append it to it's context and return a Val.
    - This way the types of the following arguments can depend on the previous ones.
    - If not all arguments are supplied, then it returns a new closure (wrapped in a Val::Lambda)
    - Closures will be used to implement Pi/Sigma types. However I am not sure if the multi argument closure fits the use case.
        - Pi types for example require that we keep type checking every following bind and add it's resulting core expr type to the context.
          At the end it needs to output the elaborated types.
        - We might have to make a new method - Closure::check that will do the latter operation.

*/

use std::{fmt::Display, rc::Rc};

use crate::{elaborator::core_ast::CoreExpr, runtime::{closure::Closure}};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Val {
    /*
    PiType,
    Lambda,
    SigType,
    Pair,
    Constr,
    TConstr,
    Neut,
    Universe,
    */
    Lambda(Closure),
    Universe
}

impl Display for Val {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
/// A wrapper around a neutral expression that makes it act as a value.
pub enum Neut {
    /*
    Ident(NeutIdent),
    App(NeutApp),
    Fst(NeutFst),
    Snd(NeutSnd),
    */
}

#[derive(Clone, PartialEq, Eq, Debug)]
/// Used to wrap a neutral 'value' in type information so that
/// a neutral expression can be reconstructed from the neutral 'value'.
pub struct Typed {
    pub typ: Val,
    pub val: Val
}

// #[derive(Clone, PartialEq, Eq, Hash, Debug)]
// /// Used to wrap a neutral 'value' in type information so that
// /// a neutral expression can be reconstructed from the neutral 'value'.
// pub struct Typed {
//     typ: Val,
//     val: Val   
// }


impl Typed {
    pub fn new(typ: Val, val: Val) -> Self {
        Self {
            typ,
            val,
        }
    }
}

pub trait Eval {
    fn eval(self, env: &Vec<Val>) -> Val;
}

impl Eval for CoreExpr {
    fn eval(self, env: &Vec<Val>) -> Val {
        todo!()
    }
}