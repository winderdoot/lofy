mod common;

use common::{assert_error_variant, empty_span};
use test_case::test_case;
use lofyrs::{elaborator::context::Ctx, errors::r#type::TypeError};

#[test_case(
    "Vec",
    "Vec: Fun(@0: Type, @1: Nat, Type)"
    ; "vec is fun"
)]
#[test_case(
    "vnil",
    "vnil: Fun(@0: Type, Vec(@0, 0))"
    ; "vnil_is_fun"
)]
#[test_case(
    "vcons",
    "vcons: Fun(@0: Type, @1: @0, @2: Nat, @3: Vec(@0, @2), Vec(@0, S(@2)))"
    ; "vcons_is_fun"
)]
#[test_case(
    "vnil(Nat)",
    "vnil(Nat): Vec(Nat, 0)"
    ; "empty_nat_vec"
)]
#[test_case(
    "vcons(Nat, 4, 2, vcons(Nat, 2, 1, vcons(Nat, 3, 0, (vnil(Nat)))))",
    "vcons(Nat, 4, 2, vcons(Nat, 2, 1, vcons(Nat, 3, 0, vnil(Nat)))): Vec(Nat, 3)"
    ; "vec_len_3"
)]
pub fn program_output_matches(prog: &str, expected: &str) {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0], expected);
}


#[test_case(
    "vcons(Nat, 2, 1, vnil(Nat))",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "vec len in vcons too big"
)]
#[test_case(
    "vcons(Nat, 2, 1, vcons(Nat, 4, 2, vcons(Nat, 2, 1, vcons(Nat, 3, 0, (vnil(Nat))))))",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "vec len in vcons too small"
)]
#[test_case(
    "vcons(Bool, true, 1, vcons(Nat, 2, 0, vnil(Nat)))",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "vcons types missmatch"
)]
#[test_case(
    "vcons(Nat, true, 0, vnil(Nat))",
    TypeError::ExpectedExpr { span: empty_span(), expected: String::new(), got: String::new() }
    ; "vec items type and added value type missmatch" 
)]
pub fn program_fails(prog: &str, expected: TypeError) {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    let err = ctx
        .eval_str(prog)
        .expect_err("Expected program to fail");
    assert_error_variant(err, expected);
}
