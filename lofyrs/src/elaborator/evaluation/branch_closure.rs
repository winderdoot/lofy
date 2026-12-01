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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        common::universe_id::UniId,
        elaborator::{core_ast::Expr, evaluation::value::ValMaker},
    };

    #[test]
    fn branch_closure_dependent_field_types_and_apply() {
        // Branch with 2 fields:
        //   field 0: Type (UniId::ONE)
        //   field 1: Ind(0) (refers to field 0)
        //   body: Ind(0) (returns field 1), result type: Ind(1) (field 0)
        let branch = Branch::new(
            7,
            vec![
                Type::new(Expr::Universe(UniId::ZERO), UniId::ONE),
                Type::new(Expr::Ind(0), UniId::ZERO),
            ],
            Typed::with_type(Expr::Ind(0), Type::new(Expr::Ind(1), UniId::ZERO)),
        );
        let bc = BranchClosure::new(Rc::from([]), Rc::new(branch));

        assert_eq!(bc.constructor(), 7);
        assert_eq!(bc.num_fields(), 2);
        assert!(!bc.is_never());

        let f0_typ = bc.eval_field_type_at(0, &[]);
        assert_eq!(f0_typ, Type::new(Val::universe(UniId::ZERO), UniId::ONE));

        let f0_val = Val::universe(UniId::ONE);
        let f1_typ = bc.eval_field_type_at(1, &[f0_val.clone()]);
        assert_eq!(f1_typ, Type::new(f0_val.clone(), UniId::ZERO));

        let f1_val = Val::universe(UniId::ZERO);
        let fields = [f0_val.clone(), f1_val.clone()];
        assert_eq!(bc.apply_body(&fields), Some(f1_val.clone()));
        assert_eq!(
            bc.result_type(&fields),
            Some(Type::new(f0_val.clone(), UniId::ZERO))
        );
        assert_eq!(
            bc.apply_typed(&fields),
            Some(Typed::with_type(f1_val, Type::new(f0_val, UniId::ZERO)))
        );
    }

    #[test]
    fn branch_closure_never_branch_returns_none() {
        let branch = Branch::never(3, vec![]);
        let bc = BranchClosure::new(Rc::from([]), Rc::new(branch));

        assert!(bc.is_never());
        assert!(bc.apply_body(&[]).is_none());
        assert!(bc.result_type(&[]).is_none());
        assert!(bc.apply_typed(&[]).is_none());
    }
}
