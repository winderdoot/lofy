use std::slice;

use crate::{
    elaborator::{
        checker::Typed,
        context::Ctx,
        data_types::{Constructor, Family, GlobalId},
        evaluation::{
            neut::{Neut, NeutKind},
            value::{RecFun, Val, ValKind},
        },
    },
    errors::{lofy::LofyError, r#type::TypeError},
    parsing::ast::DataDecl,
};

/// Whether all recursive occurrences of a family preserve its declared parameters unchanged.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ParamUniformity {
    Uniform,
    NonUniform,
}

struct PositivityCheck<'a> {
    target: GlobalId,
    declared_params: &'a [Val],
    param_uniformity: ParamUniformity,
    /// Active `(container_family, container_params)` instantiations currently being checked.
    ///
    /// Termination invariant: `symbol_order.rs` forbids mutual recursion between data families
    /// (so previously declared families form a DAG) and nested checking requires containers to be
    /// `ParamUniformity::Uniform`, guaranteeing any recursive occurrence inside a container reuses
    /// the exact incoming `param_vals` untouched.
    active_nested: Vec<(GlobalId, Vec<Val>)>,
}

/// Checks strict positivity of all constructor fields and return indices for a family.
/// Returns whether all recursive occurrences of the family keep its declared parameters unchanged.
pub fn check_family_positivity(
    ctx: &mut Ctx,
    family: &Family,
    constrs: &[Constructor],
    decl: &DataDecl,
) -> Result<ParamUniformity, LofyError> {
    let num_params = family.params.len();
    let mut uniformity = ParamUniformity::Uniform;
    let mut errors: Vec<LofyError> = Vec::new();

    for (ctr, maker) in constrs.iter().zip(&decl.makers) {
        let ctr_uniformity = ctx.with_scope(|ctx| {
            let mut typ = ctr.base.typ.clone();
            let mut declared_params = Vec::with_capacity(num_params);
            for _ in 0..num_params {
                let ValKind::PiType { domain, range, .. } = &*typ else {
                    unreachable!("constructor type must start with family parameters");
                };
                let param = ctx.define_neut_fresh(domain.clone());
                typ = range.apply(slice::from_ref(&param));
                declared_params.push(param);
            }

            let mut checker = PositivityCheck {
                target: family.base.global,
                declared_params: &declared_params,
                param_uniformity: ParamUniformity::Uniform,
                active_nested: Vec::new(),
            };

            for arg in &maker.args {
                let ValKind::PiType { domain, range, .. } = &*typ else {
                    unreachable!("constructor type must match declared fields");
                };
                if !checker.check_strictly_positive(ctx, domain) {
                    errors.push(
                        TypeError::non_strictly_positive(ctx, arg.typ.span, family.base.global)
                            .into(),
                    );
                }
                let field = ctx.define_neut_fresh(domain.clone());
                typ = range.apply(slice::from_ref(&field));
            }

            if !checker.conclusion_indices_clean(ctx, &typ, num_params) {
                let span = maker.range.as_ref().map(|r| r.span).unwrap_or(maker.span);
                errors.push(TypeError::non_strictly_positive(ctx, span, family.base.global).into());
            }

            checker.param_uniformity
        });

        if ctr_uniformity == ParamUniformity::NonUniform {
            uniformity = ParamUniformity::NonUniform;
        }
    }

    match errors.len() {
        0 => Ok(uniformity),
        1 => Err(errors.pop().unwrap()),
        _ => Err(LofyError::Many(errors)),
    }
}

impl<'a> PositivityCheck<'a> {
    fn check_strictly_positive(&mut self, ctx: &mut Ctx, val: &Val) -> bool {
        match val.as_ref() {
            ValKind::Universe(_) => true,
            ValKind::PiType { domain, range, .. } => {
                if contains_global_in_type(ctx, self.target, domain) {
                    return false;
                }
                ctx.with_scope(|ctx| {
                    let arg = ctx.define_neut_fresh(domain.clone());
                    let codomain = range.apply(slice::from_ref(&arg));
                    self.check_strictly_positive(ctx, &codomain)
                })
            }
            ValKind::Neut { neut, .. } => self.check_neut_strictly_positive(ctx, neut),
            ValKind::Lambda(_) | ValKind::RecLambda { .. } => {
                unreachable!("constructor field type must be a type")
            }
        }
    }

    fn check_neut_strictly_positive(&mut self, ctx: &mut Ctx, neut: &Neut) -> bool {
        match neut.as_ref() {
            NeutKind::Global(_) => true,
            NeutKind::App { fun, args } => match fun.as_ref() {
                NeutKind::Global(g) if *g == self.target => {
                    if self.has_occurrence_in_args(ctx, args) {
                        return false;
                    }
                    if !self.matches_declared_params(args) {
                        self.param_uniformity = ParamUniformity::NonUniform;
                    }
                    true
                }
                NeutKind::Global(g) if ctx.globals.families.contains_key(g) => {
                    self.check_nested_family(ctx, *g, args)
                }
                _ => {
                    !contains_global_in_neut(ctx, self.target, fun)
                        && !self.has_occurrence_in_args(ctx, args)
                }
            },
            NeutKind::Level(_) | NeutKind::RecFun(_) | NeutKind::Match { .. } => {
                !contains_global_in_neut(ctx, self.target, neut)
            }
        }
    }

    fn check_nested_family(
        &mut self,
        ctx: &mut Ctx,
        fam_id: GlobalId,
        args: &[Typed<Val>],
    ) -> bool {
        let (num_params, param_uniformity, constructors) = {
            let fam = &ctx.globals.families[&fam_id];
            (fam.params.len(), fam.param_uniformity, fam.constructors.clone())
        };
        debug_assert!(args.len() >= num_params);
        let (param_args, index_args) = args.split_at(num_params);

        if self.has_occurrence_in_args(ctx, index_args) {
            return false;
        }
        if !self.has_occurrence_in_args(ctx, param_args) {
            return true;
        }

        let param_vals: Vec<Val> = param_args.iter().map(|a| a.inner.clone()).collect();
        if self
            .active_nested
            .iter()
            .any(|(id, params)| *id == fam_id && *params == param_vals)
        {
            return true;
        }
        if param_uniformity != ParamUniformity::Uniform {
            return false;
        }

        self.active_nested.push((fam_id, param_vals.clone()));
        let ok = constructors.into_iter().all(|ctr_id| {
            let ctr_typ = ctx.globals.constructors[&ctr_id].base.typ.clone();
            self.check_nested_constructor(ctx, ctr_typ, &param_vals)
        });
        self.active_nested.pop();
        ok
    }

    fn check_nested_constructor(&mut self, ctx: &mut Ctx, mut typ: Val, params: &[Val]) -> bool {
        ctx.with_scope(|ctx| {
            for param in params {
                let ValKind::PiType { range, .. } = &*typ else {
                    unreachable!("constructor type must start with family parameters");
                };
                typ = range.apply(slice::from_ref(param));
            }
            while let ValKind::PiType { domain, range, .. } = &*typ {
                if !self.check_strictly_positive(ctx, domain) {
                    return false;
                }
                let field = ctx.define_neut_fresh(domain.clone());
                typ = range.apply(slice::from_ref(&field));
            }
            self.conclusion_indices_clean(ctx, &typ, params.len())
        })
    }

    fn conclusion_indices_clean(
        &self,
        ctx: &mut Ctx,
        conclusion: &Val,
        num_params: usize,
    ) -> bool {
        let ValKind::Neut { neut, .. } = conclusion.as_ref() else {
            unreachable!("constructor return type must be neutral");
        };
        match neut.as_ref() {
            NeutKind::Global(_) => true,
            NeutKind::App { args, .. } => !self.has_occurrence_in_args(ctx, &args[num_params..]),
            _ => unreachable!("constructor return type must apply the family"),
        }
    }

    fn has_occurrence_in_args(&self, ctx: &mut Ctx, args: &[Typed<Val>]) -> bool {
        args.iter()
            .any(|arg| contains_global_in_val(ctx, self.target, &arg.inner, Some(&arg.typ.inner)))
    }

    /// Raw `Val == Val` comparison does not handle eta-equivalence or closure equivalence,
    /// which is intentionally conservative here (e.g. treating an eta-expanded parameter as
    /// `NonUniform` is safe).
    fn matches_declared_params(&self, args: &[Typed<Val>]) -> bool {
        args.len() >= self.declared_params.len()
            && args
                .iter()
                .zip(self.declared_params)
                .all(|(arg, param)| arg.inner == *param)
    }
}

fn fresh_args_from_pi(ctx: &mut Ctx, typ: &Val, arg_num: usize) -> (Vec<Val>, Val) {
    let mut args = Vec::with_capacity(arg_num);
    let mut cur_typ = typ.clone();
    for _ in 0..arg_num {
        let ValKind::PiType { domain, range, .. } = &*cur_typ else {
            panic!("Expected PiType while unpacking {} arguments, found {:?}", arg_num, cur_typ);
        };
        let fresh = ctx.define_neut_fresh(domain.clone());
        cur_typ = range.apply(slice::from_ref(&fresh));
        args.push(fresh);
    }
    (args, cur_typ)
}

fn contains_global_in_type(ctx: &mut Ctx, target: GlobalId, val: &Val) -> bool {
    contains_global_in_val(ctx, target, val, None)
}

fn contains_global_in_val(
    ctx: &mut Ctx,
    target: GlobalId,
    val: &Val,
    typ: Option<&Val>,
) -> bool {
    match val.as_ref() {
        ValKind::Universe(_) => false,
        ValKind::Neut { neut, .. } => contains_global_in_neut(ctx, target, neut),
        ValKind::PiType { domain, range, .. } => {
            if contains_global_in_type(ctx, target, domain) {
                return true;
            }
            ctx.with_scope(|ctx| {
                let arg = ctx.define_neut_fresh(domain.clone());
                let codomain = range.apply(slice::from_ref(&arg));
                contains_global_in_type(ctx, target, &codomain)
            })
        }
        ValKind::Lambda(closure) => {
            let typ = typ.expect("Lambda value must have a PiType");
            ctx.with_scope(|ctx| {
                let (fresh_args, body_typ) = fresh_args_from_pi(ctx, typ, closure.arg_num);
                let body_val = closure.apply(&fresh_args);
                contains_global_in_val(ctx, target, &body_val, Some(&body_typ))
            })
        }
        ValKind::RecLambda { rec, args } => {
            let mut cur_typ = rec.typ.clone();
            for arg in args.iter() {
                let ValKind::PiType { domain, range, .. } = &*cur_typ else {
                    panic!("Expected PiType while checking RecLambda args, found {:?}", cur_typ);
                };
                if contains_global_in_val(ctx, target, arg, Some(domain)) {
                    return true;
                }
                cur_typ = range.apply(slice::from_ref(arg));
            }
            contains_global_in_rec_fun(ctx, target, rec)
        }
    }
}

fn contains_global_in_rec_fun(ctx: &mut Ctx, target: GlobalId, rec: &RecFun) -> bool {
    if contains_global_in_type(ctx, target, &rec.typ) {
        return true;
    }
    ctx.with_scope(|ctx| {
        let self_neut = ctx.define_neut_fresh(rec.typ.clone());
        let (fresh_args, body_typ) = fresh_args_from_pi(ctx, &rec.typ, rec.closure.arg_num);
        let body_val = rec.closure.bind_front(self_neut).apply(&fresh_args);
        contains_global_in_val(ctx, target, &body_val, Some(&body_typ))
    })
}

fn contains_global_in_neut(ctx: &mut Ctx, target: GlobalId, neut: &Neut) -> bool {
    match neut.as_ref() {
        NeutKind::Global(g) => *g == target,
        // No unification variables are solved during data-declaration elaboration.
        NeutKind::Level(_) => false,
        NeutKind::RecFun(rec) => contains_global_in_rec_fun(ctx, target, rec),
        NeutKind::App { fun, args } => {
            contains_global_in_neut(ctx, target, fun)
                || args
                    .iter()
                    .any(|arg| contains_global_in_val(ctx, target, &arg.inner, Some(&arg.typ.inner)))
        }
        NeutKind::Match {
            target: match_target,
            expected_type,
            branches,
            ..
        } => {
            if contains_global_in_neut(ctx, target, match_target)
                || contains_global_in_type(ctx, target, &expected_type.inner)
            {
                return true;
            }
            branches.iter().any(|branch| {
                ctx.with_scope(|ctx| {
                    let mut fields = Vec::with_capacity(branch.num_fields());
                    for i in 0..branch.num_fields() {
                        let field_typ = branch.eval_field_type_at(i, &fields);
                        if contains_global_in_type(ctx, target, &field_typ.inner) {
                            return true;
                        }
                        fields.push(ctx.define_neut_fresh(field_typ.inner));
                    }
                    match (branch.apply_body(&fields), branch.result_type(&fields)) {
                        (Some(body_val), Some(result_typ)) => {
                            contains_global_in_type(ctx, target, &result_typ.inner)
                                || contains_global_in_val(
                                    ctx,
                                    target,
                                    &body_val,
                                    Some(&result_typ.inner),
                                )
                        }
                        _ => false,
                    }
                })
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        common::universe_id::UniId,
        elaborator::evaluation::{eval::Elim, value::ValMaker},
    };

    #[test]
    fn family_param_uniformity_distinguishes_uniform_and_non_uniform() {
        let mut ctx = Ctx::default();
        ctx.load_str(
            "
            data Nat { Z, S(n: Nat) }
            data List(E: Type) { nil, cons(e: E, es: List(E)) }
            data Vec(E: Type)[Nat] {
                vnil -> Vec(E, Z),
                vcons(E, n: Nat, Vec(E, n)) -> Vec(E, S(n))
            }
            data Pair(A: Type, B: Type) { pair(a: A, b: B) }
            data Square(A: Type) {
                sq_z(a: A),
                sq_s(rest: Square(Pair(A, A)))
            }
            data NonUnif(A: Type) {
                nu_mk(xs: List(NonUnif(Nat)))
            }
            ",
        )
        .unwrap();

        let uniformity = |ctx: &mut Ctx, name: &str| {
            let sym = ctx.interner.get_or_intern(name);
            let gid = ctx.globals.sym_to_global[&sym];
            ctx.globals.families[&gid].param_uniformity
        };

        assert_eq!(uniformity(&mut ctx, "List"), ParamUniformity::Uniform);
        assert_eq!(uniformity(&mut ctx, "Vec"), ParamUniformity::Uniform);
        assert_eq!(uniformity(&mut ctx, "Square"), ParamUniformity::NonUniform);
        assert_eq!(uniformity(&mut ctx, "NonUnif"), ParamUniformity::NonUniform);
    }

    #[test]
    fn contains_global_in_val_and_neut_covers_all_value_kinds() {
        let mut ctx = Ctx::default();
        ctx.load_str(
            "
            data Target { t0 }
            data Nat { Z, S(n: Nat) }
            data Bool { true, false }
            let PiWithTarget = Fun(Target, Nat);
            let PiWithoutTarget = Fun(Nat, Nat);
            let LamWithTarget = |x: Nat| -> Type { Target };
            let LamWithoutTarget = |x: Nat| -> Type { Nat };
            fun rec_uses_target(n: Nat, t: Target) -> Nat {
                match n { Z => Z, S(k) => rec_uses_target(k, t) }
            }
            fun rec_no_target(n: Nat, m: Nat) -> Nat {
                match n { Z => m, S(k) => rec_no_target(k, m) }
            }
            fun select_type(b: Bool) -> Type {
                match b { true => Target, false => Nat }
            }
            ",
        )
        .unwrap();

        let target_sym = ctx.interner.get_or_intern("Target");
        let target_gid = ctx.globals.sym_to_global[&target_sym];
        let lookup = |ctx: &mut Ctx, name: &str| {
            let sym = ctx.interner.get_or_intern(name);
            let ind = ctx.sym_to_ind(sym).unwrap();
            (ctx.def(ind), ctx.typ(ind))
        };

        // Universe
        assert!(!contains_global_in_type(&mut ctx, target_gid, &Val::universe(UniId::ZERO)));

        // PiType
        let (pi_with, _) = lookup(&mut ctx, "PiWithTarget");
        let (pi_without, _) = lookup(&mut ctx, "PiWithoutTarget");
        assert!(contains_global_in_type(&mut ctx, target_gid, &pi_with));
        assert!(!contains_global_in_type(&mut ctx, target_gid, &pi_without));

        // Lambda
        let (lam_with, lam_with_ty) = lookup(&mut ctx, "LamWithTarget");
        let (lam_without, lam_without_ty) = lookup(&mut ctx, "LamWithoutTarget");
        assert!(contains_global_in_val(&mut ctx, target_gid, &lam_with, Some(&lam_with_ty)));
        assert!(!contains_global_in_val(&mut ctx, target_gid, &lam_without, Some(&lam_without_ty)));

        // RecLambda (via type/body)
        let (rec_with, rec_with_ty) = lookup(&mut ctx, "rec_uses_target");
        let (rec_without, rec_without_ty) = lookup(&mut ctx, "rec_no_target");
        assert!(contains_global_in_val(&mut ctx, target_gid, &rec_with, Some(&rec_with_ty)));
        assert!(!contains_global_in_val(&mut ctx, target_gid, &rec_without, Some(&rec_without_ty)));

        // NeutKind::Match containing Target in a branch body
        let (bool_ty, _) = lookup(&mut ctx, "Bool");
        let (select_fn, _) = lookup(&mut ctx, "select_type");
        let b_neut = ctx.define_neut_fresh(bool_ty);
        let stuck_match = select_fn.elim_app(vec![b_neut]);
        assert!(contains_global_in_type(&mut ctx, target_gid, &stuck_match));
    }
}
