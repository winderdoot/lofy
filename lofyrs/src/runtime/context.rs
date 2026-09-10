use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::common::interner::*;
use crate::runtime::value::*;

/// Structure that contains both type context information and a runtime environment symbol table.
#[derive(Default, Clone, PartialEq, Eq, Debug)]
pub struct Ctx {
    map: HashMap<Symbol, Typed>,
    parent: Option<Rc<Ctx>>
}

pub trait CtxExtension
where
    Self: Sized
{
    fn extend(self, name: Symbol, typ: Val, val: Val) -> Rc<Ctx> ;
}

impl CtxExtension for Rc<Ctx> {
    fn extend(self, name: Symbol, typ: Val, val: Val) -> Rc<Ctx> {
        match Rc::try_unwrap(self) {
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
}
