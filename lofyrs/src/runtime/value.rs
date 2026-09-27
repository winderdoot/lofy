use std::{fmt::Display, rc::Rc};

use crate::{elaborator::{checker::Typed, context::Env, core_ast::CoreExpr, globals::GlobalId}, runtime::closure::Closure};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ValKind {
    PiType {
        domain: Val,
        range: Closure
    },
    Lambda(Closure),
    /* For this closure, the last bound Ind is the recursive call  */
    RecLambda(Closure),
    SigType {
        fst_typ: Val,
        snd_typ: Closure
    },
    Pair {
        fst: Val,
        snd: Val
    },
    Neut {
        typ: Val,
        neut: Neut
    },
    Universe,
}

pub type Val = Rc<ValKind>;

pub trait ValMaker {
    fn pi_type(domain: Val, range: Closure) -> Val;
    fn lambda(closure: Closure) -> Val;
    fn rec_lambda(closure: Closure) -> Val;
    fn sig_type(fst_typ: Val, snd_typ: Closure) -> Val;
    fn pair(fst: Val, snd: Val) -> Val;
    fn neut(typ: Val, neut: Neut) -> Val;
    fn universe() -> Val;
}

impl ValMaker for Val {
    fn pi_type(domain: Val, range: Closure) -> Val {
        Rc::new(ValKind::PiType { domain, range })
    }

    fn lambda(closure: Closure) -> Val {
        Rc::new(ValKind::Lambda(closure))
    }

    fn rec_lambda(closure: Closure) -> Val {
        Rc::new(ValKind::RecLambda(closure))
    }

    fn sig_type(fst_typ: Val, snd_typ: Closure) -> Val {
        Rc::new(ValKind::SigType { fst_typ, snd_typ })
    }

    fn pair(fst: Val, snd: Val) -> Val {
        Rc::new(ValKind::Pair { fst, snd })
    }

    fn neut(typ: Val, neut: Neut) -> Val {
        Rc::new(ValKind::Neut { typ, neut })
    }

    fn universe() -> Val {
        Rc::new(ValKind::Universe)
    }
}

impl Display for ValKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
/// A wrapper around a neutral expression that makes it act as a value.
pub enum NeutKind {
    /* Global neutral such as a user defined type. 
     * This kind must be distinct from De Brujin Indices, because
     * no further backing value/type can be stored for this neutral. */
    Global(GlobalId),
    /* Local binder with a De Brujin Index that
     * isn't backed up by a value in the environment yet */
    Ind(usize),
    App {
        fun: Neut,
        args: Rc<[TypedVal]>
    },
    Fst {
        pair: Neut
    },
    Snd {
        pair: Neut
    }
}

pub type Neut = Rc<NeutKind>;

pub trait NeutMaker {
    fn global(id: usize) -> Neut;
    fn ind(id: usize) -> Neut;
    fn app(fun: Neut, args: Rc<[TypedVal]>) -> Neut;
    fn fst(pair: Neut) -> Neut;
    fn snd(pair: Neut) -> Neut;
}

impl NeutMaker for Neut {
    fn global(id: usize) -> Neut {
        Rc::new(NeutKind::Global(id))
    }

    fn ind(id: usize) -> Neut {
        Rc::new(NeutKind::Ind(id))
    }

    fn app(fun: Neut, args: Rc<[TypedVal]>) -> Neut {
        Rc::new(NeutKind::App { fun, args })
    }

    fn fst(pair: Neut) -> Neut {
        Rc::new(NeutKind::Fst { pair })
    }

    fn snd(pair: Neut) -> Neut {
        Rc::new(NeutKind::Snd { pair })
    }
}

pub type TypedVal = Typed<Val>;

pub trait Eval {
    fn eval(&self, env: &[Val]) -> Val;
}

impl Eval for CoreExpr {
    /* Fill out a branch once we decided what the CoreExpression variant looks like.
     * Type checking/elaboration goes first.  */
    fn eval(&self, env: &[Val]) -> Val {
        match self {
            CoreExpr::Ind(i) => env.lookup(*i),
            CoreExpr::PiType { domain, range } => todo!(),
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

pub trait Elim
    where Self: Sized
{
    fn elim_app(&self, args: Vec<Self>) -> Self;
    fn elim_fst(&self) -> Self;
    fn elim_snd(&self) -> Self;
}

impl Elim for Val {
    fn elim_app(&self, mut args: Vec<Val>) -> Val {
        match self.as_ref() {  
            ValKind::Lambda(closure) => closure.apply(&args),
            ValKind::RecLambda(closure) => {
                args.push(Val::rec_lambda(closure.clone()));
                closure.apply(&args)
            },
            ValKind::Neut { typ, neut } => todo!(),
            _ => panic!("Value is not callable. Type checker failed."),
        }
    }

    fn elim_fst(&self) -> Rc<ValKind> {
        match self.as_ref() {
            ValKind::Pair { fst, snd } => todo!(),
            ValKind::Neut { typ, neut } => todo!(),
            _ => panic!("Value is not a pair. Type checker failed."),
        }
    }

    fn elim_snd(&self) -> Rc<ValKind> {
        match self.as_ref() {
            ValKind::Pair { fst, snd } => todo!(),
            ValKind::Neut { typ, neut } => todo!(),
            _ => panic!("Value is not a pair. Type checker failed."),
        }
    }
}