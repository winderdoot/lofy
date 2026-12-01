mod common;

use common::{assert_error_variant, empty_span};
use lofyrs::{
    elaborator::context::Ctx,
    errors::{lofy::LofyError, r#type::TypeError, value::ValueError},
};
use test_case::test_case;

#[test_case(
    "
    data Fin[Nat] {
        fz(n: Nat) -> Fin(S(n)),
        fs(n: Nat, f: Fin(n)) -> Fin(S(n))
    }
    fs(1, fz(0))
    ",
    "fs(1, fz(0)): Fin(2)"
    ; "indexed_fin"
)]
#[test_case(
    "
    data Le[Nat, Nat] {
        le_refl(n: Nat) -> Le(n, n),
        le_step(n: Nat, m: Nat, Le(n, m)) -> Le(n, S(m))
    }
    le_step(0, 1, le_step(0, 0, le_refl(0)))
    ",
    "le_step(0, 1, le_step(0, 0, le_refl(0))): Le(0, 2)"
    ; "indexed_le"
)]
#[test_case(
    "
    data DepIdx(A: Type)[Fun(A, Type)] {
        mk(P: Fun(A, Type), a: A, p: P(a)) -> DepIdx(A, P)
    }
    mk(Nat, |n: Nat| { Vec(Nat, n) }, 1, vec![7])
    ",
    "mk(Nat, |@0| { Vec(Nat, @0) }, 1, vcons(Nat, 7, 0, vnil(Nat))): DepIdx(Nat, |@0| { Vec(Nat, @0) })"
    ; "index_type_depending_on_param"
)]
fn data_decl_accepts(prog: &str, expected: &str) {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs, vec![expected]);
}

#[test_case(
    "data BadVec(E: Type)[Nat] { bnil }",
    TypeError::data_constructor_return_type_missing(empty_span())
    ; "missing_return_type_with_params_and_indices"
)]
#[test_case(
    "data BadIdx[Nat] { bi }",
    TypeError::data_constructor_return_type_missing(empty_span())
    ; "missing_return_type_with_indices_only"
)]
#[test_case(
    "data Foo { mk -> Type }",
    ValueError::ExpectedStr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "return_type_is_universe"
)]
#[test_case(
    "data Foo { mk -> Fun(Nat, Nat) }",
    ValueError::ExpectedStr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "return_type_is_pi_type"
)]
#[test_case(
    "data Foo { mk -> Nat }",
    ValueError::ExpectedStr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "return_type_is_other_bare_family"
)]
#[test_case(
    "data Foo(A: Type) { mk(a: A) -> List(A) }",
    ValueError::ExpectedStr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "return_type_is_other_applied_family"
)]
#[test_case(
    "data Foo(A: Type) { mk(a: A) -> A }",
    ValueError::ExpectedStr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "return_type_is_param_variable"
)]
#[test_case(
    "data Box(A: Type) { mk(a: A) -> Box(Nat) }",
    ValueError::ExpectedStr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "return_type_changes_uniform_param"
)]
#[test_case(
    "data Swap(A: Type, B: Type) { mk(a: A, b: B) -> Swap(B, A) }",
    ValueError::ExpectedStr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "return_type_swaps_uniform_params"
)]
#[test_case(
    "data BadVec(E: Type)[Nat] { bnil -> BadVec(E) }",
    TypeError::expected_type(empty_span())
    ; "return_type_partially_applied_family"
)]
#[test_case(
    "data BadVec(E: Type)[Nat] { bnil -> BadVec(E, true) }",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "return_type_wrong_index_type"
)]
fn data_decl_fails(prog: &str, expected: impl Into<LofyError>) {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    let err = ctx
        .load_str(prog)
        .expect_err("Expected data declaration to fail");
    assert_error_variant(err, expected);
}
