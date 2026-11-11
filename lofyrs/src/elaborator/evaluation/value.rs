//! TODO: Consider implementation of value comparison (it's not trivial when it comes to lambdas)
//! Document it

use std::{rc::Rc};

use crate::{common::universe_id::UniId, elaborator::{checker::ExtractUni, evaluation::{closure::Closure, neut::Neut}}};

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
    /// Represents recursive lambdas. 
    /// The first bound level variable (before all arguments) refers to the lambda itself..
    /// To apply this lambda, you have to bind a copy of itself to the back of the closure's captured environment.
    /// This is done with [`Closure::bind_front`]
    /// It ensures that the self reference appears before regular arguments and are looked up properly during application.
    RecLambda(Closure),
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
    fn rec_lambda(closure: Closure) -> Val;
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

    fn rec_lambda(closure: Closure) -> Val {
        Rc::new(ValKind::RecLambda(closure))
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