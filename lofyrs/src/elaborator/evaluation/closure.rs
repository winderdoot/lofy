use std::rc::Rc;

use crate::{common::interner::Symbol, elaborator::{core_ast::CoreExpr, evaluation::{errors::RuntimeErr, value::{Eval, Val, ValKind}}}};

#[derive(Clone, PartialEq, Eq, Debug)]
/// Used to implement lambda expressions, functions and pi types
pub struct Closure {
    // Environment at the time of defining the closure. 
    // Does not include arguments of the closure
    env: Rc<[Val]>,
    // Used to enforce application rules
    arg_num: usize,
    // An elaborated expression where De Brujin Indices (starting at 0) link to the 
    // arguments of the closure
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
    pub fn apply(&self, args: &[Val]) -> Val {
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

            Rc::new(ValKind::Lambda(
                Closure {
                    env: Rc::from(env),
                    arg_num: self.arg_num - args.len(),
                    body: self.body.clone()
                }
            ))
        }
        /* Too many arguments - disallow application.
         * This is to enforce using regular nested application in a situation like this:
         * fun f(x: X, y: Y) -> Fun(Z, W) {
         *     |z: Z| { x + y + z }
         * }
         * // Correct usage
         * f(x1, y1)(z1)
         * f(x1)(y1)(z1)
         * // Incorrect usage
         * f(x1, y1, z1)
         */
        else {
            panic!("Tried to apply closure with too many arguments!")
        }
    }
}