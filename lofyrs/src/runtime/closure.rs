use std::rc::Rc;

use crate::{common::interner::Symbol, elaborator::core_ast::CoreExpr, runtime::{env::{Env, SymbolEnv}, errors::RuntimeErr, value::{Eval, Val}}};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Closure {
    env: Rc<Env>,
    vars: Vec<Symbol>,
    body: CoreExpr
}

impl Closure {
    pub fn apply(mut self, args: Vec<Val>) -> Result<Val, RuntimeErr> {
        if args.len() == 0 || args.len() > self.vars.len() {
            return Err(RuntimeErr::AppArgCount { max_args: self.vars.len(), provided: args.len() });
        }

        let vars_left = self.vars.len() - args.len();
        args
            .into_iter()
            .enumerate()
            .for_each(|(i, arg)| {
                self.env = self.env.define(self.vars[i], arg);
            });

        if vars_left > 0 {
            let from = self.vars.len() - vars_left;
            Ok(
                Val::Lambda(
                    Closure {
                        env: self.env.clone(),
                        vars: self.vars.drain(from..).collect(),
                        body: self.body
                    }
                )
            )
        }
        else {
            Ok(self.body.eval(self.env.clone()))
        }
    }
}