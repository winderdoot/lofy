use lofyrs::{
    common::universe_id::UniId,
    elaborator::{checker::TypeChecker, context::Ctx},
    parsing::ast::{with_empty_span, RawAst, RawItem},
};

fn load_ctx(source: &str) -> Ctx {
    let mut ctx = Ctx::default();
    ctx.load_str(source)
        .unwrap_or_else(|error| panic!("failed to load source:\n{source}\n{error}"));
    ctx
}

fn assert_family_universe(ctx: &mut Ctx, name: &str, expected: UniId) {
    let symbol = ctx.interner.get_or_intern(name);
    let global = ctx
        .globals
        .sym_to_global
        .get(&symbol)
        .unwrap_or_else(|| panic!("no global found for family {name}"));
    let family = ctx
        .globals
        .families
        .get(global)
        .unwrap_or_else(|| panic!("no family registered for {name}"));

    assert_eq!(family.uni, expected, "unexpected universe for {name}");
}

fn checked_type_universe(ctx: &mut Ctx, source: &str) -> UniId {
    let ast = RawAst::from_source(source, ctx)
        .unwrap_or_else(|error| panic!("failed to parse type `{source}`: {error}"));
    let [item] = ast.items.as_slice() else {
        panic!("expected one expression while parsing type `{source}`");
    };
    let RawItem::Expr(raw) = &item.inner else {
        panic!("expected an expression while parsing type `{source}`");
    };

    ctx.check_type(&with_empty_span(raw.clone()))
        .unwrap_or_else(|error| panic!("failed to check type `{source}`: {error}"))
        .uni
}

fn synthesized_type_universe(ctx: &mut Ctx, source: &str) -> UniId {
    let ast = RawAst::from_source(source, ctx)
        .unwrap_or_else(|error| panic!("failed to parse expression `{source}`: {error}"));
    let [item] = ast.items.as_slice() else {
        panic!("expected one expression while parsing `{source}`");
    };
    let RawItem::Expr(raw) = &item.inner else {
        panic!("expected an expression while parsing `{source}`");
    };

    ctx.synth(&with_empty_span(raw.clone()))
        .unwrap_or_else(|error| panic!("failed to synthesize `{source}`: {error}"))
        .typ
        .uni
}

fn assert_constructor_type(ctx: &mut Ctx, constructor: &str, family_type: &str) {
    let ast = RawAst::from_source(constructor, ctx)
        .unwrap_or_else(|error| panic!("failed to parse constructor `{constructor}`: {error}"));
    let [item] = ast.items.as_slice() else {
        panic!("expected one expression while parsing `{constructor}`");
    };
    let RawItem::Expr(raw) = &item.inner else {
        panic!("expected an expression while parsing `{constructor}`");
    };
    let constructor_type = ctx
        .synth(&with_empty_span(raw.clone()))
        .unwrap_or_else(|error| panic!("failed to synthesize `{constructor}`: {error}"))
        .typ;
    let expected_type = checked_type(ctx, family_type);

    assert_eq!(constructor_type, expected_type, "type of `{constructor}`");
}

fn checked_type(
    ctx: &mut Ctx,
    source: &str,
) -> lofyrs::elaborator::checker::Type<lofyrs::elaborator::core_ast::Expr> {
    let ast = RawAst::from_source(source, ctx)
        .unwrap_or_else(|error| panic!("failed to parse type `{source}`: {error}"));
    let [item] = ast.items.as_slice() else {
        panic!("expected one expression while parsing type `{source}`");
    };
    let RawItem::Expr(raw) = &item.inner else {
        panic!("expected an expression while parsing type `{source}`");
    };

    ctx.check_type(&with_empty_span(raw.clone()))
        .unwrap_or_else(|error| panic!("failed to check type `{source}`: {error}"))
}

#[test]
fn data_family_universe_uses_maximum_field_universe() {
    for (source, family, expected) in [
        ("data Empty {}", "Empty", UniId::ZERO),
        ("data Unit { unit }", "Unit", UniId::ZERO),
        ("data Small { small(A: Type) }", "Small", UniId::ONE),
        (
            "data Holder { holder(A: Type(2)) }",
            "Holder",
            UniId::new(3),
        ),
        (
            "data Anonymous { anonymous(Type(2)) }",
            "Anonymous",
            UniId::new(3),
        ),
        (
            "data Mixed { mixed(A: Type, B: Type(2)) }",
            "Mixed",
            UniId::new(3),
        ),
        (
            "data Mixed { mixed(B: Type(2), A: Type) }",
            "Mixed",
            UniId::new(3),
        ),
        (
            "data Choice { low(A: Type), high(B: Type(2)) }",
            "Choice",
            UniId::new(3),
        ),
        (
            "data Choice { high(B: Type(2)), low(A: Type) }",
            "Choice",
            UniId::new(3),
        ),
    ] {
        let mut ctx = load_ctx(source);
        assert_family_universe(&mut ctx, family, expected);
    }
}

#[test]
fn data_family_parameters_only_contribute_through_field_types() {
    for (source, family, expected) in [
        (
            "data Phantom(A: Type(2)) { phantom }",
            "Phantom",
            UniId::ZERO,
        ),
        (
            "data Box(A: Type(2)) { box(value: A) }",
            "Box",
            UniId::new(2),
        ),
        (
            "data Packed { packed(A: Type(2), value: A) }",
            "Packed",
            UniId::new(3),
        ),
        (
            "data Dep(A: Type, F: Fun(A, Type)) { dep(a: A, F(a)) }",
            "Dep",
            UniId::ZERO,
        ),
    ] {
        let mut ctx = load_ctx(source);
        assert_family_universe(&mut ctx, family, expected);
    }
}

#[test]
fn function_field_universes_include_domain_and_range() {
    for (source, family) in [
        (
            "data FunctionDomain { function_domain(f: Fun(Type(2), Type)) }",
            "FunctionDomain",
        ),
        (
            "data FunctionRange { function_range(f: Fun(Type, Type(2))) }",
            "FunctionRange",
        ),
    ] {
        let mut ctx = load_ctx(source);
        assert_family_universe(&mut ctx, family, UniId::new(3));
    }

    let mut ctx =
        load_ctx("data DepFunction(A: Type, F: Fun(A, Type)) { dep_function(f: Fun(x: A, F(x))) }");
    assert_family_universe(&mut ctx, "DepFunction", UniId::ZERO);
}

#[test]
fn indices_and_constructor_returns_do_not_raise_family_universe() {
    let mut ctx = load_ctx(
        "data Indexed[Type(2)] { indexed -> Indexed(Type(1)) }\
         data Equal(A: Type)[A, A] { equal(a: A) -> Equal(A, a, a) }\
         data Explicit { explicit -> Explicit }",
    );
    assert_family_universe(&mut ctx, "Indexed", UniId::ZERO);
    assert_family_universe(&mut ctx, "Equal", UniId::ZERO);
    assert_family_universe(&mut ctx, "Explicit", UniId::ZERO);

    let mut ctx = load_ctx(
        "data ExplicitHigh { explicit_high(A: Type(2)) -> ExplicitHigh }\
         data ImplicitHigh { implicit_high(A: Type(2)) }",
    );
    assert_family_universe(&mut ctx, "ExplicitHigh", UniId::new(3));
    assert_family_universe(&mut ctx, "ImplicitHigh", UniId::new(3));
}

#[test]
fn direct_recursive_fields_do_not_raise_family_universe() {
    for (source, family, expected) in [
        (
            "data Chain { end, link(rest: Chain) }",
            "Chain",
            UniId::ZERO,
        ),
        (
            "data LargeChain { large_end, large_link(A: Type(2), rest: LargeChain) }",
            "LargeChain",
            UniId::new(3),
        ),
        (
            "data LargeChain { large_end, large_link(rest: LargeChain, A: Type(2)) }",
            "LargeChain",
            UniId::new(3),
        ),
        (
            "data Seq(A: Type(2)) { seq_nil, seq_cons(a: A, rest: Seq(A)) }",
            "Seq",
            UniId::new(2),
        ),
    ] {
        let mut ctx = load_ctx(source);
        assert_family_universe(&mut ctx, family, expected);
    }

    let mut ctx = load_ctx(
        "data Nat { Z, S(n: Nat) }\
         data Vec(E: Type(2))[Nat] {\
             vnil -> Vec(E, Z),\
             vcons(E, n: Nat, Vec(E, n)) -> Vec(E, S(n))\
         }",
    );
    assert_family_universe(&mut ctx, "Nat", UniId::ZERO);
    assert_family_universe(&mut ctx, "Vec", UniId::new(2));
}

#[test]
fn acyclic_family_dependencies_propagate_field_universes() {
    let mut ctx = load_ctx(
        "data Inner { inner(A: Type(2)) }\
         data Outer { outer(value: Inner) }",
    );
    assert_family_universe(&mut ctx, "Inner", UniId::new(3));
    assert_family_universe(&mut ctx, "Outer", UniId::new(3));
}

#[test]
fn normalized_aliases_and_applications_determine_field_universe() {
    let mut ctx = load_ctx(
        "let U = Type(2);\
         data ViaAlias { via_alias(A: U) }",
    );
    assert_family_universe(&mut ctx, "ViaAlias", UniId::new(3));

    let mut ctx = load_ctx(
        "let Id = |A: Type(2)| { A };\
         data ViaApplication { via_application(A: Id(Type(1))) }",
    );
    assert_family_universe(&mut ctx, "ViaApplication", UniId::new(2));

    let mut ctx = load_ctx(
        "let Id = |A: Type| { A };\
         data WrappedRec { wrapped_rec(rest: Id(WrappedRec)) }",
    );
    assert_family_universe(&mut ctx, "WrappedRec", UniId::ZERO);
}

#[test]
fn finalized_family_and_constructor_types_use_inferred_universe() {
    let mut ctx = load_ctx(
        "data Holder { holder(A: Type(2)) }\
         data Phantom(A: Type(2)) { phantom }\
         data Box(A: Type(2)) { box(value: A) }\
         data Indexed[Type(2)] { indexed -> Indexed(Type(1)) }\
         data Seq(A: Type(2)) { seq_nil, seq_cons(a: A, rest: Seq(A)) }\
         data LargeChain { large_end, large_link(A: Type(2), rest: LargeChain) }",
    );

    assert_eq!(checked_type_universe(&mut ctx, "Holder"), UniId::new(3));
    assert_eq!(
        synthesized_type_universe(&mut ctx, "Phantom"),
        UniId::new(3)
    );
    assert_eq!(
        checked_type_universe(&mut ctx, "Phantom(Type(1))"),
        UniId::ZERO
    );
    assert_eq!(
        checked_type_universe(&mut ctx, "Box(Type(1))"),
        UniId::new(2)
    );
    assert_eq!(
        checked_type_universe(&mut ctx, "Indexed(Type(1))"),
        UniId::ZERO
    );
    assert_eq!(synthesized_type_universe(&mut ctx, "Seq"), UniId::new(3));
    assert_eq!(
        checked_type_universe(&mut ctx, "Seq(Type(1))"),
        UniId::new(2)
    );

    assert_constructor_type(&mut ctx, "holder(Type(1))", "Holder");
    assert_constructor_type(&mut ctx, "box(Type(1), Type)", "Box(Type(1))");
    assert_constructor_type(&mut ctx, "large_link(Type(1), large_end)", "LargeChain");
}

#[test]
fn stuck_match_field_type_has_small_universe() {
    let mut ctx = load_ctx(
        "data Bool { yes, no }\
         data Nat { Z, S(n: Nat) }\
         let Select = |b: Bool| -> Type {\
             match b { yes => Nat, no => Fun(Nat, Nat) }\
         };",
    );
    assert_eq!(
        synthesized_type_universe(&mut ctx, "Select(yes)"),
        UniId::ONE
    );
    assert_eq!(
        synthesized_type_universe(&mut ctx, "Select(no)"),
        UniId::ONE
    );

    ctx.load_str("data Selected { selected(b: Bool, value: Select(b)) }")
        .unwrap_or_else(|error| panic!("failed to load Selected: {error}"));

    assert_family_universe(&mut ctx, "Selected", UniId::ZERO);
    assert_eq!(checked_type_universe(&mut ctx, "Selected"), UniId::ZERO);
    assert_constructor_type(&mut ctx, "selected(yes, Z)", "Selected");
    assert_constructor_type(&mut ctx, "selected(no, |n: Nat| { n })", "Selected");
}

#[test]
fn stuck_match_field_type_preserves_higher_universe() {
    let mut ctx = load_ctx(
        "data Bool { yes, no }\
         let Select = |b: Bool| -> Type(2) {\
             match b { yes => Type, no => Type(1) }\
         };",
    );
    assert_eq!(
        synthesized_type_universe(&mut ctx, "Select(yes)"),
        UniId::new(3)
    );
    assert_eq!(
        synthesized_type_universe(&mut ctx, "Select(no)"),
        UniId::new(3)
    );

    ctx.load_str("data SelectedHigh { selected_high(b: Bool, value: Select(b)) }")
        .unwrap_or_else(|error| panic!("failed to load SelectedHigh: {error}"));

    assert_family_universe(&mut ctx, "SelectedHigh", UniId::new(2));
    assert_eq!(
        checked_type_universe(&mut ctx, "SelectedHigh"),
        UniId::new(2)
    );
}

#[test]
fn function_field_with_stuck_match_range_is_supported() {
    let mut ctx = load_ctx(
        "data Bool { yes, no }\
         data Nat { Z, S(n: Nat) }\
         let Select = |b: Bool| -> Type {\
             match b { yes => Nat, no => Fun(Nat, Nat) }\
         };",
    );
    assert_eq!(
        synthesized_type_universe(&mut ctx, "Select(yes)"),
        UniId::ONE
    );
    assert_eq!(
        synthesized_type_universe(&mut ctx, "Select(no)"),
        UniId::ONE
    );

    ctx.load_str(
        "data SelectedFunction {\
             selected_function(b: Bool, f: Fun(Nat, Select(b)))\
         }",
    )
    .unwrap_or_else(|error| panic!("failed to load SelectedFunction: {error}"));

    assert_family_universe(&mut ctx, "SelectedFunction", UniId::ZERO);
    assert_eq!(
        checked_type_universe(&mut ctx, "SelectedFunction"),
        UniId::ZERO
    );
}

#[test]
fn recursive_function_argument_in_field_type_is_supported() {
    let mut ctx = load_ctx(
        "data Nat { Z, S(n: Nat) }\
         fun copy(n: Nat) -> Nat {\
             match n { Z => Z, S(k) => S(copy(k)) }\
         }\
         let NatFamily = |g: Fun(Nat, Nat)| { Nat };",
    );
    assert_constructor_type(&mut ctx, "copy(Z)", "Nat");

    ctx.load_str(
        "data UsesFunction(F: Fun(Fun(Nat, Nat), Type)) {\
             uses_function(value: F(copy))\
         }",
    )
    .unwrap_or_else(|error| panic!("failed to load UsesFunction: {error}"));

    assert_family_universe(&mut ctx, "UsesFunction", UniId::ZERO);
    assert_eq!(
        checked_type_universe(&mut ctx, "UsesFunction(NatFamily)"),
        UniId::ZERO
    );
}
