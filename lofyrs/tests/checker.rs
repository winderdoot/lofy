use lofyrs::{
    common::universe_id::UniId, elaborator::{
        checker::{Type, TypeChecker, Typed}, context::Ctx, core_ast::Expr::{self, Universe}, data_types::{Constructor, Family}, evaluation::value::{Val, ValMaker},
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

    let tc = ctx
        .with_scope(|ctx| Family::from_decl(ctx, &decl, UniId::ZERO))
        .unwrap();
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

    let err = ctx
        .load_str("data Nat { Z, S(n: Nat) }")
        .expect_err("constructor S should collide with existing global S");
    assert!(matches!(
        err,
        LofyError::Many(ref errs)
            if matches!(errs.as_slice(), [LofyError::Semantic(SemanticError::NameCollision { .. })])
    ));

    assert_eq!(ctx.current_level(), level_before);
    let nat_sym = ctx.interner.get_or_intern("Nat");
    let z_sym = ctx.interner.get_or_intern("Z");
    assert!(ctx.sym_to_ind(nat_sym).is_none());
    assert!(ctx.sym_to_ind(z_sym).is_none());
}