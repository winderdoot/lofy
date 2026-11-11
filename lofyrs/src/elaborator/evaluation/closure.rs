use std::rc::Rc;

use crate::{common::universe_id::UniId, elaborator::{core_ast::Expr, evaluation::{eval::StuckFlag, value::{Val, ValKind}}}};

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
    pub body: Box<Expr>,
    /// If the body of the closure represents a type. This is
    /// the universe that it occupies
    body_uni: Option<UniId>
}

impl Closure {
    /// Wraps an elaborated [`Expr`] in an n-argument closure. This binds all inner Expr::Ind(x) expressions to the corresponding
    /// closure arguments.
    pub fn wrap_expr(env: &[Val], n: usize, body: Expr) -> Self {
        Self {
            env: Rc::from(env),
            arg_num: n,
            body: Box::new(body),
            body_uni: None
        }
    }

    /// Binds a value to the front (before arguments) in a copy of the closure's environment.
    /// Used by [`Expr::RecLambda`] to bind `self` into the environment before applying arguments.
    pub fn bind_front(&self, val: Val) -> Self {
        let mut env = Vec::with_capacity(self.env.len() + 1);
        env.extend_from_slice(&self.env);
        env.push(val);
        Self {
            env: Rc::from(env),
            arg_num: self.arg_num,
            body: self.body.clone(),
            body_uni: self.body_uni
        }
    }

    /// Wraps an elaborated [`Type<Expr>`] in an n-argument closure. This binds all inner Expr::Ind(x) expressions to the corresponding
    /// closure arguments. Saves the universe level of [`body`]
    pub fn wrap_type_expr(env: &[Val], n: usize, body: Expr, body_uni: UniId) -> Self {
        Self {
            env: Rc::from(env),
            arg_num: n,
            body: Box::new(body),
            body_uni: Some(body_uni)
        }
    }

    /// Transform a closure value into a new value using a valid argument list.
    /// This function assumes that the callability has already been type checked.
    pub fn apply(&self, args: &[Val]) -> Val {
        self.apply_tracked(args, &StuckFlag::new(false))
    }

    /// Same as [`Self::apply`], but sets `stuck` when full application hits a stuck `match`.
    pub fn apply_tracked(&self, args: &[Val], stuck: &StuckFlag) -> Val {
        if args.is_empty() {
            panic!("Missing call argument. Type checker should prevent this");
        }

        /* Full application  */
        if args.len() == self.arg_num {
            let mut env = self.env.to_vec();
            env.extend_from_slice(args);
            self.body.eval_tracked(env.as_slice(), stuck)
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
        else {
            panic!("Tried to apply closure with too many arguments!")
        }
    }
}