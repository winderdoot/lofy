//! TODO: Consider implementation of value comparison (it's not trivial when it comes to lambdas)
//! Document it

use std::{rc::Rc, slice};

use crate::{common::universe_id::UniId, elaborator::{checker::{ExtractUni, Type, Typed}, context::{Env}, core_ast::Expr, evaluation::closure::Closure, data_types::GlobalId}};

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
    /// The last bound Ind (after all arguments) refers to the lambda itself.
    RecLambda(Closure),
    /// Neutral value is something that can't be computed yet.
    /// Used to represent the value of introduced local binders such as function/lambda/PiType arguments
    Neut {
        typ: Val,
        neut: Neut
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
    fn neut(typ: Val, neut: Neut) -> Val;
    fn universe(id: UniId) -> Val;
    fn kind(kind: ValKind) -> Val;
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

    fn neut(typ: Val, neut: Neut) -> Val {
        Rc::new(ValKind::Neut { typ, neut })
    }

    fn universe(id: UniId) -> Val {
        Rc::new(ValKind::Universe(id))
    }
    
    fn kind(kind: ValKind) -> Val {
        Rc::new(kind)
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

#[derive(Clone, PartialEq, Eq, Debug)]
/// Represents all forms of neutrals.
pub enum NeutKind {
    /// Global neutral such as a user defined type. 
    /// This kind must be distinct from De Brujin Indices, because
    /// no further backing value/type can be stored for this neutral.
    Global(GlobalId),
    /// Local binder introduced by a function declaration/lambda/pi type
    /// It isn't backed up by a value in the environment yet.
    /// We can't store it as a debrujin index, because the db index changes for each
    /// symbol as the stack grows. We store it as the depth of the stack at the
    /// time of introducing this value
    Level(usize),
    /// Used to implement beta-reduction of a function that happens to be a neutral.
    /// With a A->B function this lets us construct a value of type B 
    App {
        fun: Neut,
        args: Rc<[Typed<Val>]>
    },
}

/// Primary type used to implement Lofy neutrals.
/// Wraps the underlying [NeutKind] enum in a [Rc].
/// This makes values cheap to copy at the cost of pointer jumping.
pub type Neut = Rc<NeutKind>;

/// Used to create neutrals more conveniently
pub trait NeutMaker {
    fn global(id: GlobalId) -> Neut;
    fn level(id: usize) -> Neut;
    fn app(fun: Neut, args: Rc<[Typed<Val>]>) -> Neut;
}

impl NeutMaker for Neut {
    fn global(id: GlobalId) -> Neut {
        Rc::new(NeutKind::Global(id))
    }

    fn level(id: usize) -> Neut {
        Rc::new(NeutKind::Level(id))
    }

    fn app(fun: Neut, args: Rc<[Typed<Val>]>) -> Neut {
        Rc::new(NeutKind::App { fun, args })
    }
}

pub trait Eval<T> {
    fn eval(&self, env: &[Val]) -> T;
}

impl Eval<Val> for Expr {
    /* Fill out a branch once we decided what the CoreExpression variant looks like.
     * Type checking/elaboration goes first.  */
    fn eval(&self, env: &[Val]) -> Val {
        match self {
            Expr::Ind(i) => env.lookup(*i),
            Expr::PiType { domain, range } => {
                let dom = domain.inner.eval(env);
                let i = UniId::max(domain.uni, range.uni);
                let clos = Closure::wrap_type_expr(env, 1, range.inner.clone(), i);
                Val::pi_type(dom, domain.uni, clos)
            },
            Expr::App { exp, args } => {
                let exp_val = exp.eval(env);
                let arg_vals = args
                    .iter()
                    .map(|a| a.eval(env))
                    .collect::<Vec<_>>();

                exp_val.elim_app(arg_vals)
            }
            Expr::Lambda { num_args, body } => {
                let closure = Closure::wrap_expr(env, *num_args, *body.clone());
                Val::lambda(closure)
            },
            Expr::RecLambda { num_args, body } => {
                let closure = Closure::wrap_expr(env, *num_args, *body.clone());
                Val::rec_lambda(closure)
            },
            Expr::Match => todo!(),
            Expr::Universe(id) => Val::universe(*id),
            Expr::Let { bind, body } => {
                let mut env_extenend = env.to_vec();
                env_extenend.push(bind.eval(env));
                body.eval(&env_extenend)
            },
        }
    }
}

impl Eval<Val> for Type<Expr> {
    fn eval(&self, env: &[Val]) -> Val {
        self.inner.eval(env)
    }
}

/// Used to group all elimination related operations together
pub trait Elim
    where Self: Sized
{
    fn elim_app(&self, args: Vec<Self>) -> Self;
}

/* TODO: Rethink this. Closures shouldn't have to store an entire copy of the context just to evaluate. */
impl Elim for Val {
    fn elim_app(&self, args: Vec<Val>) -> Val {
        match self.as_ref() {
            ValKind::Lambda(closure) => closure.apply(&args),
            ValKind::RecLambda(closure) => {
                let bound = closure.bind_front(self.clone());
                bound.apply(&args)
            },
            ValKind::Neut { typ, neut: fun } => {
                /* We have a neutral f : Fun(A, B).
                 * A single application 'f(a)' needs to be turned into a Neut::application of type 'B'.
                 * However the aplication can have multiple arguments.
                 * This means that we have to iterate over the arguments
                 * and keep unpacking the range, expecting to find a nested 'Fun' each time.
                 * At the end we can return a 'f(a, b, ...)' that will be of some type 'Z'
                 * that is the range the inner most nested 'Fun'. */

                let ValKind::PiType { domain, domain_uni, range } = &**typ else {
                    panic!("Value is not callable. Type checker failed.");
                };

                /* Outer most range (B) */
                let mut range_val = range.apply(&[args[0].clone()]);
                /* Arguments must have type information */
                let typed_domain = Type::new(domain.clone(), *domain_uni);
                let mut arg_vals = vec![Typed::with_type(args[0].clone(), typed_domain)];

                for arg in args.into_iter().skip(1) {
                    /* B is a 'Fun(C, D)' */
                    let ValKind::PiType { ref domain, ref domain_uni, ref range } = *range_val.clone() else {
                        panic!("Value is not callable. Type checker failed.");
                    };
                    /* Extract 'D' */
                    range_val = range.apply(slice::from_ref(&arg));
                    /* Save arg as a 'C' */
                    let typed_domain = Type::new(domain.clone(), *domain_uni);
                    arg_vals.push(Typed::with_type(arg, typed_domain));
                }

                Val::neut(range_val, Neut::app(fun.clone(), Rc::from(arg_vals)))
            },
            _ => panic!("Value is not callable. Type checker failed."),
        }
    }
}