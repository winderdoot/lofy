use test_case::test_case;
use lofyrs::elaborator::context::Ctx;

#[test_case(
    // Input
    "Fun(Type, Type, Type)",
    // Expected
    "Fun(@0: Type, Fun(@1: Type, Type)): Type(1)"
    // Test name
    ; "fun_type_type_type")]
#[test_case(
    "Fun(Type(1), Type(2), Type(3))", 
    "Fun(@0: Type(1), Fun(@1: Type(2), Type(3))): Type(4)"
    ; "fun_type1_type2_type3")]
#[test_case(
    "Fun(Type(1), Type(2), Type(3), Type(4), Type(5), Type(6), Type(7), Type(8))", 
    "Fun(@0: Type(1), Fun(@1: Type(2), Fun(@2: Type(3), Fun(@3: Type(4), Fun(@4: Type(5), Fun(@5: Type(6), Fun(@6: Type(7), Type(8)))))))): Type(9)"
    ; "very_nested_fun_types")]
#[test_case(
    "Fun(Type, Nat, Type)", 
    "Fun(@0: Type, Fun(@1: Nat, Type)): Type(1)"
    ; "fun_type_nat_type")]
#[test_case(
    "Fun(Nat, Nat, Nat, Nat, Nat, Nat, Nat, Nat)", 
    "Fun(@0: Nat, Fun(@1: Nat, Fun(@2: Nat, Fun(@3: Nat, Fun(@4: Nat, Fun(@5: Nat, Fun(@6: Nat, Nat))))))): Type"
    ; "very_nested_fun_nat")]
#[test_case(
    "|x: Type, y: Type| -> Type(1) { Type }", 
    "|@0, @1| { Type }: Fun(@0: Type, Fun(@1: Type, Type(1)))"
    ; "double_arg_type_lambda_return_type")]
#[test_case(
    "|x: Type, y: Type| -> Type { Nat }", 
    "|@0, @1| { Nat }: Fun(@0: Type, Fun(@1: Type, Type))"
    ; "double_arg_type_lambda_return_nat")]
#[test_case(
    "|x: Type, y: Nat| -> Type { Nat }", 
    "|@0, @1| { Nat }: Fun(@0: Type, Fun(@1: Nat, Type))"
    ; "lambda_with_nat_arg")]
#[test_case(
    "|x: Nat, y: Nat| -> Nat { 0 }", 
    "|@0, @1| { Z }: Fun(@0: Nat, Fun(@1: Nat, Nat))"
    ; "nat_lambda")]
//"Fun(Nat, Nat, Nat, Nat, Nat, Nat, Nat, Nat)", 
#[test_case(
    "|a: Nat, b: Nat, c: Nat, d: Nat, e: Nat, f: Nat, g: Nat| -> Nat { 0 }",
    "|@0, @1, @2, @3, @4, @5, @6| { Z }: Fun(@0: Nat, Fun(@1: Nat, Fun(@2: Nat, Fun(@3: Nat, Fun(@4: Nat, Fun(@5: Nat, Fun(@6: Nat, Nat))))))): Type"
    ; "multiple_nat_args_lambda"
)]    
pub fn test_program_should_succeed(prog: &str, expected: &str) {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/only_data.lofy").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0], expected);
}