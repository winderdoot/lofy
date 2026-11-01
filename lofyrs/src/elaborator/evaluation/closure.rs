use std::rc::Rc;

use crate::{common::universe_id::UniId, elaborator::{checker::Type, core_ast::Expr, evaluation::value::{Eval, Val, ValKind}}};

#[derive(Clone, PartialEq, Eq, Debug)]
/// Used to implement lambda expressions, functions and pi types
pub struct Closure {
    // Environment at the time of defining the closure. 
    // Does not include arguments of the closure
    env: Rc<[Val]>,
    // Used to enforce application rules
    pub arg_num: usize,
    // An elaborated expression where De Brujin Indices (starting at 0) link to the 
    // arguments of the closure
    body: Box<Expr>,
    /// If the body of the closure represents a type. This is
    /// the universe that it occupies
    body_uni: Option<UniId>
}

impl Closure {
    /// Wraps an elaborated [`Expr`] in an n-argument closure. This binds all inner Expr::Ind(x) expressions to the corresponding
    /// closure arguments.
    pub fn wrap_expr(env: &[Val], n: usize, body: Expr) -> Closure {
        Closure {
            env: Rc::from(env),
            arg_num: n,
            body: Box::new(body),
            body_uni: None
        }
    }

    /// Wraps an elaborated [`Type<Expr>`] in an n-argument closure. This binds all inner Expr::Ind(x) expressions to the corresponding
    /// closure arguments. Saves the universe level of [`body`]
    pub fn wrap_type_expr(env: &[Val], n: usize, body: Expr, body_uni: UniId) -> Closure {
        Closure {
            env: Rc::from(env),
            arg_num: n,
            body: Box::new(body),
            body_uni: Some(body_uni)
        }
    }

    /// Transform a closure value into a new value using a valid argument list.
    /// This function assumes that the callability has already been type checked.
    pub fn apply(&self, args: &[Val]) -> Val {
        if args.is_empty() {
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
                    body: self.body.clone(),
                    /* The universe level does not change */
                    body_uni: self.body_uni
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

#[cfg(test)]
mod tests {

}