use std::rc::Rc;

use crate::{
    elaborator::{
        checker::{Type, Typed},
        core_ast::Branch,
        data_types::GlobalId,
        evaluation::{eval::{Eval, StuckFlag}, value::Val}
    },
};

/// Captures the environment at the point of entering a `match` expression.
/// Stores everything needed to:
/// - check/read back field types in sequence starting from a clean scope
/// - iota-reduce (apply the branch body to concrete field values).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BranchClosure {
    /// The environment captured when the `match` expression was entered.
    env: Rc<[Val]>,
    /// The elaborated branch shared among field-type queries and body application.
    branch: Rc<Branch>,
}

impl BranchClosure {
    /// Construct a new `BranchClosure` from a captured environment and an
    /// elaborated branch.
    pub fn new(env: Rc<[Val]>, branch: Rc<Branch>) -> Self {
        Self { env, branch }
    }

    /// The global id of the constructor this branch .
    pub fn constructor(&self) -> GlobalId {
        self.branch.constructor
    }

    /// How many non-parameter fields this branch introduces.
    pub fn num_fields(&self) -> usize {
        self.branch.field_types.len()
    }

    /// Evaluate the type of a single field at position `index`, given
    /// the values of all *preceding* fields in `prev_fields`.
    pub fn eval_field_type_at(&self, index: usize, prev_fields: &[Val]) -> Type<Val> {
        debug_assert_eq!(prev_fields.len(), index);
        let ft = &self.branch.field_types[index];
        let mut env: Vec<Val> = Vec::with_capacity(self.env.len() + prev_fields.len());
        env.extend_from_slice(&self.env);
        env.extend_from_slice(prev_fields);
        let val = ft.inner.eval(&env);
        Type::new(val, ft.uni)
    }

    /// Returns true if this branch is impossible (`never!`) and has no body.
    pub fn is_never(&self) -> bool {
        self.branch.body.is_none()
    }

    /// Evaluate the branch body applied to `fields`, if reachable.
    /// 
    /// This is called iota-reduction. 
    /// Fields are the arguments from constructor application
    /// that come after the family parameters. Evaluate body of the branch in the
    /// environment `[self.env.., fields..]`.
    pub fn apply_body(&self, fields: &[Val]) -> Option<Val> {
        self.apply_body_tracked(fields, &StuckFlag::new(false))
    }

    /// Same as [`Self::apply_body`], but sets `stuck` when evaluating the branch body hits a stuck `match`.
    pub fn apply_body_tracked(&self, fields: &[Val], stuck: &StuckFlag) -> Option<Val> {
        debug_assert_eq!(fields.len(), self.branch.field_types.len());
        let typed_body = self.branch.body.as_ref()?;
        let mut env: Vec<Val> = Vec::with_capacity(self.env.len() + fields.len());
        env.extend_from_slice(&self.env);
        env.extend_from_slice(fields);
        Some(typed_body.inner.eval_tracked(&env, stuck))
    }

    /// Evaluate the refined result type of the branch body, if it's reachable.
    ///
    /// `self.branch.body.as_ref().unwrap().typ` is an elaborated `Type<Expr>` in the context
    /// `[self.env.., fields..]`. Pass the same `fields` used for
    /// `apply_body`.
    pub fn result_type(&self, fields: &[Val]) -> Option<Type<Val>> {
        debug_assert_eq!(fields.len(), self.branch.field_types.len());
        let typed_body = self.branch.body.as_ref()?;
        let mut env: Vec<Val> = Vec::with_capacity(self.env.len() + fields.len());
        env.extend_from_slice(&self.env);
        env.extend_from_slice(fields);
        let val = typed_body.typ.inner.eval(&env);
        Some(Type::new(val, typed_body.typ.uni))
    }

    /// Produce a `Typed<Val>` for the branch body applied to `fields`, if it's reachable.
    pub fn apply_typed(&self, fields: &[Val]) -> Option<Typed<Val>> {
        let body_val = self.apply_body(fields)?;
        let result_typ = self.result_type(fields)?;
        Some(Typed::with_type(body_val, result_typ))
    }
}
