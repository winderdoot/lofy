use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::common::interner::*;
use crate::runtime::env::Env;
use crate::runtime::value::*;

/// Structure that contains both type context information and a runtime environment symbol table.
#[derive(Default, Clone, PartialEq, Eq, Debug)]
pub struct Ctx {
    map: HashMap<Symbol, Typed>,
    parent: Option<Rc<Ctx>>
}

pub trait SymbolCtx
where
    Self: Sized
{
    fn define(&self, name: Symbol, typ: Val, val: Val) -> Rc<Ctx>;
    fn extend(&self) -> Rc<Ctx>;
    fn get(&self, name: &Symbol) -> Option<&Typed>;
    fn as_env(&self) -> Rc<Env>;
}

impl SymbolCtx for Rc<Ctx> {
    fn define(&self, name: Symbol, typ: Val, val: Val) -> Rc<Ctx> {
        match Rc::try_unwrap(self.clone()) {
            Ok(mut ctx) => {
                ctx.map.insert(name, Typed::new(typ, val));
                Rc::new(ctx)
            },
            Err(rc) => {
                Rc::new(
                    Ctx {
                        map: HashMap::from([(name, Typed::new(typ, val))]),
                        parent: Some(rc),
                    }
                )
            },
        }
    }
    
    fn extend(&self) -> Rc<Ctx> {
        Rc::new(
            Ctx {
                map: HashMap::default(),
                parent: Some(Rc::clone(&self)),
            }
        )
    }
    
    fn get(&self, name: &Symbol) -> Option<&Typed> {
        if let Some(found) = self.map.get(&name) {
            Some(found)
        }
        else if let Some(parent) = &self.parent {
            parent.get(name)
        }
        else {
            None
        }
    }
    
    fn as_env(&self) -> Rc<Env> {
        Env::from_ctx(self)
    }
}