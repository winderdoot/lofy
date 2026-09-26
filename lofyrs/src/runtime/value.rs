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

use crate::{elaborator::{checker::Typed, context::Env, core_ast::CoreExpr}, runtime::closure::Closure};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Val {
    PiType {
        domain: Rc<Val>,
        range: Closure
    },
    Lambda(Closure),
    /* For this closure, the last bound Ind is the recursive call  */
    RecLambda(Closure),
    SigType {
        fst_typ: Rc<Val>,
        snd_typ: Closure
    },
    Pair {
        fst: Rc<Val>,
        snd: Rc<Val>
    },
    Neut {
        typ: Rc<Val>,
        neut: Neut
    },
    Universe,
}

impl Display for Val {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
/// A wrapper around a neutral expression that makes it act as a value.
pub enum Neut {
    /* Global neutral such as a user defined type */
    Global(usize),
    /* Local binder with a De Brujin Index that
     * isn't backed up by a value in the environment yet */
    Ind(usize),
    App {
        fun: Rc<Neut>,
        args: Rc<[TypedVal]>
    },
    Fst {
        pair: Rc<Neut>
    },
    Snd {
        pair: Rc<Neut>
    }
}

pub type TypedVal = Typed<Val>;

pub trait Eval {
    fn eval(self, env: &[Val]) -> Val;
}

impl Eval for CoreExpr {
    /* Fill out a branch once we decided what the CoreExpression variant looks like.
     * Type checking/elaboration goes first.  */
    fn eval(self, env: &[Val]) -> Val {
        match self {
            CoreExpr::Ind(i) => env.lookup(i),
            CoreExpr::Global { id, typ } => Val::Neut { typ: Rc::from(typ.eval(env)), neut: Neut::Global(id) },
            CoreExpr::PiType(pi_type) => todo!(),
            CoreExpr::App { exp, args } => {
                let exp_val = exp.eval(env);
                let arg_vals = args
                    .into_iter()
                    .map(|a| a.eval(env))
                    .collect::<Vec<_>>();

                exp_val.elim_app(arg_vals)
            }
            CoreExpr::Lambda { num_args, body } => todo!(),
            CoreExpr::RecLambda { num_args, body } => todo!(),
            CoreExpr::SigType => todo!(),
            CoreExpr::Pair { fst, snd } => todo!(),
            CoreExpr::Fst(core_expr) => todo!(),
            CoreExpr::Snd(core_expr) => todo!(),
            CoreExpr::Let => todo!(),
            CoreExpr::Match => todo!(),
            CoreExpr::Universe => todo!(),
        }
    }
}

impl Val {
    pub fn elim_app(self, mut args: Vec<Val>) -> Val {
        match self {
            Val::Lambda(closure) => closure.apply(&args),
            Val::RecLambda(closure) => {
                args.push(Val::RecLambda(closure.clone()));
                closure.apply(&args)
            },
            Val::Neut { typ, neut } => todo!(),
            _ => panic!("Value is not callable. Type checker failed."),
        }
    }

    pub fn elim_fst(self) -> Rc<Val> {
        match self {
            Val::Pair { fst, snd } => fst,
            Val::Neut { typ, neut } => todo!(),
            _ => panic!("Value is not a pair. Type checker failed."),
        }
    }

    pub fn elim_snd(self) -> Rc<Val> {
        match self {
            Val::Pair { fst, snd } => todo!(),
            Val::Neut { typ, neut } => todo!(),
            _ => panic!("Value is not a pair. Type checker failed."),
        }
    }
}