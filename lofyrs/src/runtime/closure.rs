use std::rc::Rc;

use crate::{common::interner::Symbol, elaborator::core_ast::CoreExpr, runtime::{errors::RuntimeErr, value::{Eval, Val}}};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Closure {
    env: Vec<Val>,
    body: Box<CoreExpr>
}

impl Closure {
    pub fn apply(mut self, args: Vec<Val>) -> Val {
        if args.len() == 0 {
            panic!("Missing call argument. Type checker failed");
        }

        todo!()

        // let vars_left = self.vars.len() - args.len();
        // args
        //     .into_iter()
        //     .enumerate()
        //     .for_each(|(i, arg)| {
        //         self.env = self.env.define(self.vars[i], arg);
        //     });

        // if vars_left > 0 {
        //     let from = self.vars.len() - vars_left;
        //     Ok(
        //         Val::Lambda(
        //             Closure {
        //                 env: self.env.clone(),
        //                 vars: self.vars.drain(from..).collect(),
        //                 body: self.body
        //             }
        //         )
        //     )
        // }
        // else {
        //     Ok(self.body.eval(self.env.clone()))
        // }
    }
}