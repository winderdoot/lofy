#[cfg(test)]
mod tests {
    use crate::{
        common::universe_id::UniId, elaborator::{
            checker::{io::expr_uses_idx, type_checker::{Type, TypeChecker, Typed}}, context::Ctx, core_ast::{Branch, Expr::{self, Universe}}, data_types::{Constructor, Family}, evaluation::value::{Val, ValMaker},
        }, errors::{lofy::LofyError, semantic::SemanticError, r#type::TypeError}, parsing::ast::{DataDecl, DataMaker, RawAst, RawExpr, RawItem, with_empty_span},
    };

    #[test]
    fn synth_universe_preserves_universe_levels() {
        let mut ctx = Ctx::default();

        for (input, expected) in [
            (
                UniId::ZERO,
                Typed::new(
                    Expr::Universe(UniId::ZERO),
                    Expr::Universe(UniId::ONE),
                    UniId::new(2),
                ),
            ),
            (
                UniId::new(2),
                Typed::new(
                    Expr::Universe(UniId::new(2)),
                    Expr::Universe(UniId::new(3)),
                    UniId::new(4),
                ),
            ),
        ] {
            let raw = with_empty_span(RawExpr::Universe(input));
            assert_eq!(ctx.synth(&raw).unwrap(), expected);
        }
    }

    #[test]
    fn check_universe_respects_cumulativity() {
        let mut ctx = Ctx::default();
        let raw = with_empty_span(RawExpr::Universe(UniId::ZERO));

        for expected in [UniId::ONE, UniId::new(2)] {
            assert_eq!(
                ctx.check(&raw, &Val::universe(expected)).unwrap(),
                Expr::Universe(UniId::ZERO)
            );
        }

        assert!(matches!(
            ctx.check(&raw, &Val::universe(UniId::ZERO)),
            Err(LofyError::Type(TypeError::ExpectedExpr { .. }))
        ));
    }

    #[test]
    fn let_annotation_respects_cumulativity_and_restores_scope() {
        let mut ctx = Ctx::default();
        ctx.load_str("let x = Type(1);").unwrap();

        for (annotation, succeeds, expected_uni) in [
            ("", true, UniId::ONE),
            (": Type(1)", true, UniId::ONE),
            (": Type(2)", true, UniId::new(2)),
            (": Type(0)", false, UniId::ZERO),
        ] {
            let prog = format!("|dummy: Nat| {{ let x {annotation} = Type; x }}");
            let ast = RawAst::from_source(&prog, &mut ctx).unwrap();
            let RawItem::Expr(RawExpr::Lambda { body, .. }) = &ast.items[0].inner else {
                panic!("Expected lambda expression");
            };

            let result = ctx.synth(body);
            if succeeds {
                assert_eq!(
                    result.unwrap(),
                    Typed::with_type(
                        Expr::Let {
                            bind: Box::new(Universe(UniId::ZERO)),
                            body: Box::new(Universe(UniId::ZERO))
                        },
                        Type::new(Expr::Universe(expected_uni), expected_uni + 1),
                    )
                );
            } else {
                assert!(matches!(
                    result,
                    Err(LofyError::Type(TypeError::ExpectedExpr { .. }))
                ));
            }

            assert_eq!(ctx.current_level(), 1);
            let x_expr = RawAst::from_source("x", &mut ctx).unwrap();
            let RawItem::Expr(raw_x) = &x_expr.items[0].inner else {
                panic!("Expected expression");
            };
            assert_eq!(
                ctx.synth(&with_empty_span(raw_x.clone())).unwrap(),
                Typed::with_type(
                    Expr::Universe(UniId::ONE),
                    Type::new(Expr::Universe(UniId::new(2)), UniId::new(3)),
                )
            );
        }
    }

    #[test]
    fn user_data_type_distinguishes_type_from_constructor() {
        let mut ctx = Ctx::default();
        let unit_sym = ctx.interner.get_or_intern("Unit");
        let unit_ctor_sym = ctx.interner.get_or_intern("unit");

        let decl = DataDecl {
            name: with_empty_span(unit_sym),
            params: vec![],
            indices: vec![],
            makers: vec![with_empty_span(DataMaker {
                name: with_empty_span(unit_ctor_sym),
                args: vec![],
                range: None,
            })],
        };

        let tc = Family::from_decl(&mut ctx, &decl, UniId::ZERO).unwrap();
        ctx.define(&tc.base.name, tc.base.def.clone(), tc.base.typ.clone())
            .unwrap();

        let dc = Constructor::from_decl(&mut ctx, &tc, &decl.makers[0]).unwrap();
        ctx.define(&dc.base.name, dc.base.def, dc.base.typ).unwrap();

        let unit_ty = with_empty_span(RawExpr::Ident(unit_sym));
        let unit_val = with_empty_span(RawExpr::Ident(unit_ctor_sym));

        assert_eq!(
            ctx.synth(&unit_ty).unwrap(),
            Typed::with_type(
                Expr::Ind(1),
                Type::new(Expr::Universe(UniId::ZERO), UniId::ONE),
            )
        );
        assert_eq!(
            ctx.synth(&unit_val).unwrap(),
            Typed::with_type(Expr::Ind(0), Type::new(Expr::Ind(1), UniId::ZERO))
        );
        assert_eq!(
            ctx.check_type(&unit_ty).unwrap(),
            Type::new(Expr::Ind(1), UniId::ZERO)
        );
        assert!(matches!(
            ctx.check_type(&unit_val),
            Err(LofyError::Type(TypeError::ExpectedType { .. }))
        ));
    }

    #[test]
    fn data_decl_constructor_collision_is_atomic() {
        let mut ctx = Ctx::default();
        ctx.load_str("let S = Type;").unwrap();
        let level_before = ctx.current_level();
        let globals_before = ctx.globals.len();

        let err = ctx
            .load_str("data Nat { Z, S(n: Nat) }")
            .expect_err("constructor S should collide with existing global S");
        assert!(matches!(
            err,
            LofyError::Many(ref errs)
                if matches!(errs.as_slice(), [LofyError::Semantic(SemanticError::NameCollision { .. })])
        ));

        assert_eq!(ctx.current_level(), level_before);
        assert_eq!(ctx.globals.len(), globals_before);
        let nat_sym = ctx.interner.get_or_intern("Nat");
        let z_sym = ctx.interner.get_or_intern("Z");
        assert!(ctx.sym_to_ind(nat_sym).is_none());
        assert!(ctx.sym_to_ind(z_sym).is_none());
    }

    #[test]
    fn calc_rel_handles_eq_subterms_constructor_preserving_and_unrelated() {
        use crate::elaborator::evaluation::eval::Elim;
        use crate::elaborator::recursion::arg_rel::ArgRel;

        let mut ctx = Ctx::default();
        ctx.load_str(
            "
            data Nat { Z, S(n: Nat) }
            data NPair { npair(a: Nat, b: Nat) }
            ",
        )
        .unwrap();

        let nat_sym = ctx.interner.get_or_intern("Nat");
        let s_sym = ctx.interner.get_or_intern("S");
        let npair_sym = ctx.interner.get_or_intern("npair");
        let nat = ctx.def(ctx.sym_to_ind(nat_sym).unwrap());
        let s = ctx.def(ctx.sym_to_ind(s_sym).unwrap());
        let npair = ctx.def(ctx.sym_to_ind(npair_sym).unwrap());

        let k = ctx.define_neut_fresh(nat.clone());
        let b = ctx.define_neut_fresh(nat);
        let sk = s.elim_app(vec![k.clone()]);
        let ssk = s.elim_app(vec![sk.clone()]);
        let pair_k_b = npair.elim_app(vec![k.clone(), b.clone()]);
        let pair_sk_b = npair.elim_app(vec![sk.clone(), b.clone()]);

        assert_eq!(ctx.calc_rel(&k, &k), ArgRel::Eq);
        assert_eq!(ctx.calc_rel(&k, &sk), ArgRel::Lt);
        assert_eq!(ctx.calc_rel(&k, &ssk), ArgRel::Lt);
        assert_eq!(ctx.calc_rel(&pair_k_b, &pair_sk_b), ArgRel::Lt);
        assert_eq!(ctx.calc_rel(&sk, &k), ArgRel::None);
        assert_eq!(ctx.calc_rel(&k, &b), ArgRel::None);
    }

    #[test]
    fn expr_uses_idx_ind() {
        assert!(expr_uses_idx(&Expr::Ind(0), 0));
        assert!(!expr_uses_idx(&Expr::Ind(1), 0));
    }

    #[test]
    fn expr_uses_idx_universe() {
        assert!(!expr_uses_idx(&Expr::Universe(UniId::ZERO), 0));
        assert!(!expr_uses_idx(&Expr::Universe(UniId::ONE), 0));
        assert!(!expr_uses_idx(&Expr::Universe(UniId::new(16)), 0));
    }

    fn new_type(e: Expr) -> Type<Expr> {
        Type::new(e, UniId::ZERO)
    }

    #[test]
    fn expr_uses_idx_pi_types() {
        let pi_domain = Expr::PiType {
            domain: Box::new(new_type(Expr::Ind(0))),
            range: Box::new(new_type(Expr::Ind(0))),
        };
        let pi_range_miss = Expr::PiType {
            domain: Box::new(new_type(Expr::Ind(2))),
            range: Box::new(new_type(Expr::Ind(0))),
        };
        let pi_range_hit = Expr::PiType {
            domain: Box::new(new_type(Expr::Ind(2))),
            range: Box::new(new_type(Expr::Ind(1))),
        };
        assert!(expr_uses_idx(&pi_domain, 0));
        assert!(!expr_uses_idx(&pi_range_miss, 0));
        assert!(expr_uses_idx(&pi_range_hit, 0));
    }

    #[test]
    fn expr_uses_idx_lambda() {
        let lam_1_miss = Expr::Lambda { num_args: 1, body: Box::new(Expr::Ind(0)) };
        let lam_1_hit = Expr::Lambda { num_args: 1, body: Box::new(Expr::Ind(1)) };
        let lam_2_miss = Expr::Lambda { num_args: 2, body: Box::new(Expr::Ind(1)) };
        let lam_2_hit = Expr::Lambda { num_args: 2, body: Box::new(Expr::Ind(2)) };
        assert!(!expr_uses_idx(&lam_1_miss, 0));
        assert!(expr_uses_idx(&lam_1_hit, 0));
        assert!(!expr_uses_idx(&lam_2_miss, 0));
        assert!(expr_uses_idx(&lam_2_hit, 0));

        let rec_typ_hit = Expr::RecLambda {
            num_args: 1,
            def_level: 0,
            typ: Box::new(Expr::Ind(0)),
            body: Box::new(Expr::Ind(0)),
        };
        let rec_body_miss = Expr::RecLambda {
            num_args: 1,
            def_level: 0,
            typ: Box::new(Expr::Ind(5)),
            body: Box::new(Expr::Ind(1)),
        };
        let rec_body_hit = Expr::RecLambda {
            num_args: 1,
            def_level: 0,
            typ: Box::new(Expr::Ind(5)),
            body: Box::new(Expr::Ind(2)),
        };
        assert!(expr_uses_idx(&rec_typ_hit, 0));
        assert!(!expr_uses_idx(&rec_body_miss, 0));
        assert!(expr_uses_idx(&rec_body_hit, 0));
    }

    #[test]
    fn expr_uses_idx_lets() {
        let let_bind_hit = Expr::Let { bind: Box::new(Expr::Ind(0)), body: Box::new(Expr::Ind(0)) };
        let let_body_miss = Expr::Let { bind: Box::new(Expr::Ind(2)), body: Box::new(Expr::Ind(0)) };
        let let_body_hit = Expr::Let { bind: Box::new(Expr::Ind(2)), body: Box::new(Expr::Ind(1)) };
        assert!(expr_uses_idx(&let_bind_hit, 0));
        assert!(!expr_uses_idx(&let_body_miss, 0));
        assert!(expr_uses_idx(&let_body_hit, 0));
    }

    use test_case::test_case;

    #[test_case(
        Expr::Ind(0), 
        Expr::Ind(5), 
        vec![],
        true
        ; "target_hit"
    )]
    #[test_case(
        Expr::Ind(5), 
        Expr::Ind(0), 
        vec![],
        true
        ; "type_hit"
    )]
    #[test_case(
        Expr::Ind(5), 
        Expr::Ind(5), 
        vec![Branch {
            constructor: 0,
            field_types: vec![new_type(Expr::Ind(5)), new_type(Expr::Ind(0))],
            body: None,
        }],
        false
        ; "never branch"
    )]
    #[test_case(
        Expr::Ind(5), 
        Expr::Ind(5), 
        vec![Branch {
            constructor: 0,
            field_types: vec![new_type(Expr::Ind(5)), new_type(Expr::Ind(1))],
            body: None,
        }],
        true
        ; "field type hit"
    )]
    #[test_case(
        Expr::Ind(5), 
        Expr::Ind(5), 
        vec![Branch {
            constructor: 0,
            field_types: vec![new_type(Expr::Ind(5)), new_type(Expr::Ind(5))],
            body: Some(Typed::with_type(Expr::Ind(1), new_type(Expr::Ind(0)))),
        }],
        false
        ; "body miss"
    )]
    #[test_case(
        Expr::Ind(5), 
        Expr::Ind(5), 
        vec![Branch {
            constructor: 0,
            field_types: vec![new_type(Expr::Ind(5)), new_type(Expr::Ind(5))],
            body: Some(Typed::with_type(Expr::Ind(2), new_type(Expr::Ind(0)))),
        }],
        true
        ; "body hit"
    )]
    #[test_case(
        Expr::Ind(5), 
        Expr::Ind(5), 
        vec![Branch {
            constructor: 0,
            field_types: vec![new_type(Expr::Ind(5)), new_type(Expr::Ind(5))],
            body: Some(Typed::with_type(Expr::Ind(0), new_type(Expr::Ind(2)))),
        }],
        true
        ; "body type hit"
    )]
    fn expr_uses_idx_match(target: Expr, match_typ: Expr, branches: Vec<Branch>, result: bool) {
        let mk_match = |target: Expr, match_typ: Expr, branches: Vec<Branch>| Expr::Match {
            target: Box::new(target),
            num_params: 0,
            typ: Box::new(new_type(match_typ)),
            branches,
        };

        assert_eq!(expr_uses_idx(&mk_match(target, match_typ, branches), 0), result)
    }
}