#[allow(dead_code)]
mod common;

use common::assert_error_variant;
use lofyrs::{elaborator::context::Ctx, errors::semantic::SemanticError};
use test_case::test_case;

#[test_case(
    "
    fun even(n: Nat) -> Bool {
        match n {
            Z => true,
            S(k) => odd(k)
        }
    }
    fun odd(n: Nat) -> Bool {
        match n {
            Z => false,
            S(k) => even(k)
        }
    }
    ",
    SemanticError::CyclicDependency { cycle: String::new(), spans: vec![] }
    ; "mutually_recursive_functions"
)]
#[test_case(
    "
    data A { mk_a(b: B) }
    data B { mk_b(a: A) }
    ",
    SemanticError::CyclicDependency { cycle: String::new(), spans: vec![] }
    ; "mutually_recursive_data_types"
)]
fn cyclic_dependency_fails(prog: &str, expected: SemanticError) {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    let err = ctx
        .load_str(prog)
        .expect_err("Expected cyclic dependency error");
    assert_error_variant(err, expected);
}
