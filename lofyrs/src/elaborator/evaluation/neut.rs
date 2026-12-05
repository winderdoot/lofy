use std::rc::Rc;
use crate::elaborator::{checker::type_checker::{Type, Typed}, data_types::GlobalId, evaluation::{branch_closure::BranchClosure, value::{RecFun, Val}}};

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
    /// Stuck neutral application of a neutral function. Used to make sure recursive calls in 
    /// stuck matches aren't infinitely evaluated .
    RecFun(RecFun),
    /// Used to implement beta-reduction of a function that happens to be a neutral.
    /// With a A->B function this lets us construct a value of type B 
    App {
        fun: Neut,
        args: Rc<[Typed<Val>]>
    },
    Match {
        target: Neut,
        /// Used to skip parameter arguments in the constructor to get fields
        num_params: usize,
        /// Expected return type of the match in the outer context
        expected_type: Type<Val>,
        branches: Rc<[BranchClosure]>,
    }
}

/// Primary type used to implement Lofy neutrals.
/// Wraps the underlying [NeutKind] enum in a [Rc].
/// This makes values cheap to copy at the cost of pointer jumping.
pub type Neut = Rc<NeutKind>;

/// Used to create neutrals more conveniently
pub trait NeutMaker {
    fn global(id: GlobalId) -> Neut;
    fn level(id: usize) -> Neut;
    fn rec_fun(rec: RecFun) -> Neut;
    fn app(fun: Neut, args: Rc<[Typed<Val>]>) -> Neut;
    fn match_neut(target: Neut, num_params: usize, ty: Type<Val>, branches: Rc<[BranchClosure]>) -> Neut;
    fn kind(kind: NeutKind) -> Neut;
}

impl NeutMaker for Neut {
    fn global(id: GlobalId) -> Neut {
        Rc::new(NeutKind::Global(id))
    }

    fn level(id: usize) -> Neut {
        Rc::new(NeutKind::Level(id))
    }

    fn rec_fun(rec: RecFun) -> Neut {
        Rc::new(NeutKind::RecFun(rec))
    }

    fn app(fun: Neut, args: Rc<[Typed<Val>]>) -> Neut {
        Rc::new(NeutKind::App { fun, args })
    }

    fn match_neut(target: Neut, num_params: usize, ty: Type<Val>, branches: Rc<[BranchClosure]>) -> Neut {
        Rc::new(NeutKind::Match { target, num_params, expected_type: ty, branches })
    }
    
    fn kind(kind: NeutKind) -> Neut {
        Rc::new(kind)
    }
}