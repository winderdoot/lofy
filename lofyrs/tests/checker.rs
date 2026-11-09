use lofyrs::{
    common::universe_id::UniId, elaborator::{
        checker::{Type, TypeChecker, Typed}, context::Ctx, core_ast::Expr::{self, Universe}, data_types::{Constructor, Family}, evaluation::value::{Val, ValMaker},
    }, errors::{lofy::LofyError, r#type::TypeError}, parsing::ast::{DataDecl, DataMaker, LetDecl, RawExpr, with_empty_span},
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
    let x_sym = ctx.interner.get_or_intern("x");

    ctx.define(
        &with_empty_span(x_sym),
        Val::universe(UniId::ONE),
        Val::universe(UniId::new(2)),
    )
    .unwrap();

    for (annotation, succeeds) in [
        (None, true),
        (Some(UniId::ONE), true),
        (Some(UniId::new(2)), true),
        (Some(UniId::ZERO), false),
    ] {
        let bind = LetDecl {
            name: with_empty_span(x_sym),
            typ: annotation.map(|i| with_empty_span(RawExpr::Universe(i))),
            def: with_empty_span(RawExpr::Universe(UniId::ZERO)),
        };
        let raw = with_empty_span(RawExpr::Let {
            bind: Box::new(with_empty_span(bind)),
            exp: Box::new(with_empty_span(RawExpr::Ident(x_sym))),
        });

        let result = ctx.synth(&raw);
        if succeeds {
            assert_eq!(
                result.unwrap(),
                Typed::with_type(
                    Expr::Let {
                        bind: Box::new(Universe(UniId::ZERO)),
                        body: Box::new(Universe(UniId::ZERO))
                    },
                    Type::new(Expr::Universe(UniId::ONE), UniId::new(2)),
                )
            );
        } else {
            assert!(matches!(
                result,
                Err(LofyError::Type(TypeError::ExpectedExpr { .. }))
            ));
        }

        assert_eq!(ctx.current_level(), 1);
        assert_eq!(
            ctx.synth(&with_empty_span(RawExpr::Ident(x_sym))).unwrap(),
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
        .with_scope(|ctx| Family::from_decl(ctx, &decl))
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
