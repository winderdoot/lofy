//! TODO: Consider implementation of value comparison (it's not trivial when it comes to lambdas)
//! Document it

use std::{rc::Rc};

use crate::{common::universe_id::UniId, elaborator::{checker::type_checker::ExtractUni, evaluation::{closure::Closure, neut::Neut}}};

#[derive(Clone, Debug)]
/// Recursive function definition used by both [`ValKind::RecLambda`]
/// and stuck recursive application [`NeutKind::RecFun`].
/// Top-level functions are identified by their `def_level`.
pub struct RecFun {
    pub def_level: usize,
    pub closure: Closure,
    /// Used for readback of [`NeutKind::RecFun`]
    pub typ: Val
}

/// TODO: If levels different we could compare definitions
impl PartialEq for RecFun {
    fn eq(&self, other: &Self) -> bool {
        self.def_level == other.def_level
    }
}

impl Eq for RecFun {}

#[derive(Clone, PartialEq, Eq, Debug)]
/// Represents all forms of values present in the runtime.
pub enum ValKind {
    PiType {
        /// Type of the argument 
        domain: Val,
        /// Universe the domain type occupies. 
        /// This is only needed for eliminating neutral applications,
        /// where we need to calculate types with no context information.
        domain_uni: UniId,
        /// Closure that computes a type when a value of type domain is applied to it.
        range: Closure
    },
    /// The value introduced by a lambda expression data constructor
    Lambda(Closure),
    /// Represents recursive lambdas, possibly partially applied.
    /// The first bound level variable (before all arguments) refers to the unapplied lambda itself.
    /// To apply this lambda, bind `Val::rec_lambda(rec)` to the front of `rec.closure`'s environment
    /// and pass all accumulated + newly provided arguments once `rec.closure.arg_num` is reached.
    RecLambda {
        rec: RecFun,
        /// Already applied args
        args: Rc<[Val]>,
    },
    /// Neutral value is something that can't be computed yet.
    /// Used to represent the value of introduced local binders such as function/lambda/PiType arguments
    Neut {
        neut: Neut,
        typ: Val
    },
    /// The value describing type universes. The smallest universe is 'Type(0)' also known as 'Type'.
    /// Lofy implements a hierarchy of universes meaning that 'Type(i) : Type(i+1)'.
    Universe(UniId)
}

/// Primary type used to implement Lofy values.
/// Wraps the underlying [ValKind] enum in a [Rc].
/// This makes values cheap to copy at the cost of pointer jumping.
pub type Val = Rc<ValKind>;

/// Used to create values more conveniently
pub trait ValMaker {
    fn pi_type(domain: Val, domain_uni: UniId, range: Closure) -> Val;
    fn lambda(closure: Closure) -> Val;
    fn rec_lambda(rec: RecFun) -> Val;
    fn rec_lambda_partial(rec: RecFun, args: Rc<[Val]>) -> Val;
    fn neut(neut: Neut, typ: Val) -> Val;
    fn universe(id: UniId) -> Val;
    fn kind(kind: ValKind) -> Val;
    fn expect_neut(&self) -> Neut;
}

impl ValMaker for Val {
    fn pi_type(domain: Val, domain_uni: UniId, range: Closure) -> Val {
        Rc::new(ValKind::PiType { domain, domain_uni, range })
    }

    fn lambda(closure: Closure) -> Val {
        Rc::new(ValKind::Lambda(closure))
    }

    fn rec_lambda(rec: RecFun) -> Val {
        Rc::new(ValKind::RecLambda { rec, args: Rc::from([]) })
    }

    fn rec_lambda_partial(rec: RecFun, args: Rc<[Val]>) -> Val {
        Rc::new(ValKind::RecLambda { rec, args })
    }

    fn neut(neut: Neut, typ: Val) -> Val {
        Rc::new(ValKind::Neut { typ, neut })
    }

    fn universe(id: UniId) -> Val {
        Rc::new(ValKind::Universe(id))
    }
    
    fn kind(kind: ValKind) -> Val {
        Rc::new(kind)
    }

    fn expect_neut(&self) -> Neut {
        match self.as_ref() {
            ValKind::Neut { neut, .. } => neut.clone(),
            _ => panic!("Expected a neutral")
        }
    }
}

impl ExtractUni for Val {
    fn extract_id(&self) -> UniId {
        let ValKind::Universe(i) = &**self else {
            panic!("Should never fail");
        };
        *i
    }
}