use test_case::test_case;
use lofyrs::elaborator::context::Ctx;

#[test_case(
    // Input
    "Fun(Type, Type, Type)",
    // Expected
    "Fun(@0: Type, @1: Type, Type): Type(1)"
    // Test name
    ; "fun_type_type_type")]
#[test_case(
    "Fun(Type(1), Type(2), Type(3))", 
    "Fun(@0: Type(1), @1: Type(2), Type(3)): Type(4)"
    ; "fun_type1_type2_type3")]
#[test_case(
    "Fun(Type(1), Type(2), Type(3), Type(4), Type(5), Type(6), Type(7), Type(8))", 
    "Fun(@0: Type(1), @1: Type(2), @2: Type(3), @3: Type(4), @4: Type(5), @5: Type(6), @6: Type(7), Type(8)): Type(9)"
    ; "very_nested_fun_types")]
#[test_case(
    "Fun(Type, Nat, Type)", 
    "Fun(@0: Type, @1: Nat, Type): Type(1)"
    ; "fun_type_nat_type")]
#[test_case(
    "Fun(Nat, Nat, Nat, Nat, Nat, Nat, Nat, Nat)", 
    "Fun(@0: Nat, @1: Nat, @2: Nat, @3: Nat, @4: Nat, @5: Nat, @6: Nat, Nat): Type"
    ; "very_nested_fun_nat")]
#[test_case(
    "|x: Type, y: Type| -> Type(1) { Type }", 
    "|@0, @1| { Type }: Fun(@0: Type, @1: Type, Type(1))"
    ; "double_arg_type_lambda_return_type")]
#[test_case(
    "|x: Type, y: Type| -> Type { Nat }", 
    "|@0, @1| { Nat }: Fun(@0: Type, @1: Type, Type)"
    ; "double_arg_type_lambda_return_nat")]
#[test_case(
    "|x: Type, y: Nat| -> Type { Nat }", 
    "|@0, @1| { Nat }: Fun(@0: Type, @1: Nat, Type)"
    ; "lambda_with_nat_arg")]
#[test_case(
    "|x: Nat, y: Nat| -> Nat { 0 }", 
    "|@0, @1| { 0 }: Fun(@0: Nat, @1: Nat, Nat)"
    ; "nat_lambda")]
#[test_case(
    "Fun(Fun(Nat, Nat, Nat), Nat, Nat)",
    "Fun(@0: Fun(@0: Nat, @1: Nat, Nat), @1: Nat, Nat): Type"
    ; "fun_with_fun_argument")]
#[test_case(
    "|a: Nat, b: Nat, c: Nat, d: Nat, e: Nat, f: Nat, g: Nat| -> Nat { 0 }",
    "|@0, @1, @2, @3, @4, @5, @6| { 0 }: Fun(@0: Nat, @1: Nat, @2: Nat, @3: Nat, @4: Nat, @5: Nat, @6: Nat, Nat)"
    ; "multiple_nat_args_lambda"
)]    
pub fn program_output_matches(prog: &str, expected: &str) {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0], expected);
}

#[test]
fn rec_fun_typechecks() {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    ctx.load_str("fun f(n: Nat) -> Nat { match n { Z => Z, S(k) => f(k) } }").unwrap();
}

#[test]
fn rec_fun_partial_application() {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    ctx.load_str("fun f(x: Nat, y: Nat) -> Nat { match x { Z => Z, S(k) => f(k, y) }  }").unwrap();
    ctx.load_str("let g = f(Z);").unwrap();
}

#[test]
fn rec_fun_dependent_arg_order() {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    ctx.load_str("fun f(n: Nat, v: Vec(Nat, n)) -> Nat { match v { vnil => Z, vcons(x, k, vk) => f(k, vk) } }").unwrap();
}

#[test]
fn rec_fun_display() {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    ctx.load_str("fun f(n: Nat) -> Nat { match n { Z => Z, S(k) => f(k) } }").unwrap();
    let outputs = ctx.eval_str("f").unwrap();
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0], "|@0| { match @0 { Z => 0, S(@1) => self(@1)} }: Fun(@0: Nat, Nat)");
}

#[test]
fn fun_with_succ() {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    ctx.load_str("fun f(x: Nat) -> Nat { S(x) }").unwrap();
    let outputs = ctx.eval_str("f").unwrap();
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0], "|@0| { S(@0) }: Fun(@0: Nat, Nat)");
}

#[test]
fn eta_equivalence_neutral_and_lambda() {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    ctx.load_file("lofy_lib/eq.lofy").unwrap();

    // Neutral global `S` is eta-equivalent to `|x: Nat| -> Nat { S(x) }`
    ctx.load_str("let eta_s: Eq(Fun(Nat, Nat), S, |x: Nat| -> Nat { S(x) }) = same(Fun(Nat, Nat), S);").unwrap();

    // Neutral parameter `f` is eta-equivalent to `|x: Nat| -> Nat { f(x) }`
    ctx.load_str("fun eta_param(f: Fun(Nat, Nat)) -> Eq(Fun(Nat, Nat), f, |x: Nat| -> Nat { f(x) }) { same(Fun(Nat, Nat), f) }").unwrap();

    // Multi-arg lambda is eta-equivalent to nested single-arg lambdas
    ctx.load_str("fun eta_curry(f: Fun(Nat, Nat, Nat)) -> Eq(Fun(Nat, Nat, Nat), |x: Nat, y: Nat| -> Nat { f(x, y) }, |x: Nat| -> Fun(Nat, Nat) { |y: Nat| -> Nat { f(x, y) } }) { same(Fun(Nat, Nat, Nat), f) }").unwrap();
}

#[test]
fn rec_fun_returning_fun_curried_eval() {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/data.lofy").unwrap();
    ctx.load_str("
        fun f_inner(n: Nat) -> Fun(Nat, Nat) {
            match n {
                Z => |x: Nat| -> Nat { x },
                S(k) => {
                    let prev = f_inner(k);
                    |x: Nat| -> Nat { prev(S(x)) }
                }
            }
        }
        fun f(n: Nat, x: Nat) -> Nat {
            f_inner(n)(x)
        }
    ").unwrap();

    let outputs = ctx.eval_str("f").unwrap();
    assert_eq!(outputs.len(), 1);
    let inner_applied = ctx.eval_str("f_inner(S(Z))").unwrap();
    assert_eq!(inner_applied.len(), 1);
    let applied = ctx.eval_str("f(S(S(Z)), Z)").unwrap();
    assert_eq!(applied, vec!["2: Nat"]);
}