use std::collections::HashMap;
use std::rc::Rc;

use crate::common::interner::*;
use crate::elaborator::context::{Ctx, SymbolCtx};
use crate::runtime::value::*;

#[derive(Clone, PartialEq, Eq, Debug)]
enum EnvParent {
    Env(Rc<Env>),
    Ctx(Rc<Ctx>)
}

/// Striped down context that only contains values and can link up to either a context or another env.
/// TODO: Implement De Brujin Indices (https://en.wikipedia.org/wiki/De_Bruijn_index) to get rid of both of these maps.
#[derive(Default, Clone, PartialEq, Eq, Debug)]
pub struct Env {
    map: HashMap<Symbol, Val>,
    parent: Option<EnvParent>
}

impl Env {
    pub fn from_ctx(ctx: &Rc<Ctx>) -> Rc<Env> {
        Rc::new(
            Env {
                map: HashMap::default(),
                parent: Some(EnvParent::Ctx(ctx.clone())),
            }
        )
    }
}

pub trait SymbolEnv
where
    Self: Sized
{
    fn define(&self, name: Symbol, val: Val) -> Rc<Env>;
    fn extend(&self) -> Rc<Env>;
    fn get(&self, name: &Symbol) -> Option<&Val>;
    
}

impl SymbolEnv for Rc<Env> {
    fn define(&self, name: Symbol, val: Val) -> Rc<Env> {
        match Rc::try_unwrap(self.clone()) {
            Ok(mut ctx) => {
                ctx.map.insert(name, val);
                Rc::new(ctx)
            },
            Err(rc) => {
                Rc::new(
                    Env {
                        map: HashMap::from([(name, val)]),
                        parent: Some(EnvParent::Env(rc)),
                    }
                )
            },
        }
    }
    
    fn extend(&self) -> Rc<Env> {
        Rc::new(
            Env {
                map: HashMap::default(),
                parent: Some(EnvParent::Env(Rc::clone(&self))),
            }
        )
    }
    
    fn get(&self, name: &Symbol) -> Option<&Val> {
        if let Some(found) = self.map.get(&name) {
            Some(found)
        }
        else if let Some(parent) = &self.parent {
            match parent {
                EnvParent::Env(env) => env.get(name),
                EnvParent::Ctx(ctx) => ctx.get(name).map(|typed| &typed.val),
            }
        }
        else {
            None
        }
    }
}