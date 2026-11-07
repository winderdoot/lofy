use std::rc::Rc;

use crate::{
    common::universe_id::UniId,
    elaborator::{
        checker::{Type, Typed},
        core_ast::Branch,
        data_types::GlobalId,
        evaluation::{value::{Val, ValMaker}, eval::Eval}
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

    /// Evaluate the field types of this branch in sequence.
    ///
    /// Each `Type<Expr>` in `self.branch.field_types` is evaluated in the context
    /// `[self.env, field_0, ..., field_{i-1}]`. The environment is built incrementally.
    /// incrementally using the caller-supplied `field_vals` prefix.
    ///
    /// Typically called with an empty `field_vals` to get the type of the *first*
    /// field, then extended one field at a time (the caller defines fresh neutrals
    /// for each field and passes them in).
    ///
    /// Returns an iterator of evaluated field types in declaration order.
    pub fn eval_field_types<'a>(
        &'a self,
        field_vals: &'a [Val],
    ) -> impl Iterator<Item = Type<Val>> + 'a {
        let mut env: Vec<Val> = Vec::with_capacity(self.env.len() + field_vals.len());
        env.extend_from_slice(&self.env);
        env.extend_from_slice(field_vals);

        self.branch.field_types.iter().map(move |ft| {
            let val = ft.inner.eval(&env);
            let typ = Type::new(val, ft.uni);
            // Extend env with a placeholder so each subsequent field type sees
            // the previous ones. The caller must replace this with the actual
            // neutral when it uses the type; here we push a dummy so the
            // De Bruijn indexing stays consistent when iterating *without* a ctx.
            // For progressive evaluation with real neutrals, see `eval_field_type_at`.
            env.push(Val::universe(UniId::ZERO)); // placeholder, overwritten by caller
            typ
        })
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

    /// Evaluate the branch body applied to `fields`.
    /// 
    /// This is called iota-reduction. 
    /// Fields are the arguments from constructor application
    /// that come after the family parameters. Evaluate body of the branch in the
    /// environment `[self.env.., fields..]`.
    pub fn apply_body(&self, fields: &[Val]) -> Val {
        debug_assert_eq!(fields.len(), self.branch.field_types.len());
        let mut env: Vec<Val> = Vec::with_capacity(self.env.len() + fields.len());
        env.extend_from_slice(&self.env);
        env.extend_from_slice(fields);
        self.branch.body.eval(&env)
    }

    /// Evaluate the refined result type of the branch body.
    ///
    /// `self.branch.typ` is an elaborated `Type<Expr>` in the context
    /// `[self.env.., fields..]`. Pass the same `fields` used for
    /// `apply_body`.
    pub fn result_type(&self, fields: &[Val]) -> Type<Val> {
        debug_assert_eq!(fields.len(), self.branch.field_types.len());
        let mut env: Vec<Val> = Vec::with_capacity(self.env.len() + fields.len());
        env.extend_from_slice(&self.env);
        env.extend_from_slice(fields);
        let val = self.branch.typ.inner.eval(&env);
        Type::new(val, self.branch.typ.uni)
    }

    /// Evaluate the result type of the branch with no field arguments.
    pub fn result_type_bare(&self) -> Type<Val> {
        self.result_type(&[])
    }

    /// Produce a `Typed<Val>` for the branch body applied to `fields`.
    pub fn apply_typed(&self, fields: &[Val]) -> Typed<Val> {
        let body_val = self.apply_body(fields);
        let result_typ = self.result_type(fields);
        Typed::with_type(body_val, result_typ)
    }
}
