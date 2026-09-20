use std::rc::Rc;

use crate::{common::interner::Symbol, elaborator::core_ast::CoreExpr, runtime::{errors::RuntimeErr, value::{Eval, Val}}};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Closure {
    env: Rc<[Val]>,
    arg_num: usize,
    body: Box<CoreExpr>
}

impl Closure {
    /// Wraps an elaborated CoreExpr in an n-argument closure. This binds all inner Expr::Ind(x) expressions to the corresponding
    /// closure arguments.
    pub fn wrap_expr(env: &[Val], n: usize, body: CoreExpr) -> Closure {
        Closure {
            env: Rc::from(env),
            arg_num: n,
            body: Box::new(body)
        }
    }

    /// Transform a closure value into a new value using a valid argument list.
    /// This function assumes that the callability has already been type checked.
    pub fn apply(mut self, args: &[Val]) -> Val {
        if args.len() == 0 {
            panic!("Missing call argument. Type checker should prevent this");
        }

        /* Full application  */
        if args.len() == self.arg_num {
            let mut env = self.env.to_vec();
            env.extend_from_slice(args);
            self.body.eval(env.as_slice())
        }
        /* Partial application - return Val::Lambda */
        else if args.len() < self.arg_num {
            let mut env = self.env.to_vec();
            env.extend_from_slice(args);

            Val::Lambda(
                Closure {
                    env: Rc::from(env),
                    arg_num: self.arg_num - args.len(),
                    body: self.body
                }
            )
        }
        /* Too many arguments - assert that applying `arg_num` arguments
         * returns a Val::Lambda and apply the rest to it. */
        else {
            let mut env = self.env.to_vec();
            env.extend_from_slice(&args[..self.arg_num]);

            let partial = self.body.eval(env.as_slice());
            let Val::Lambda(inner_clos) = partial else {
                panic!("Expression is not callable. Type checker should prevent this")
            };
            inner_clos.apply(&args[self.arg_num..])
        }
    }
}