use test_case::test_case;
use lofyrs::elaborator::context::Ctx;

fn eval_peano(prog: &str) -> String {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/peano.lofy").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs.len(), 1);
    outputs.into_iter().next().unwrap()
}

#[test_case("add(0, 0)", "0: Nat" ; "zero_plus_zero")]
#[test_case("add(0, 5)", "5: Nat" ; "zero_plus_five")]
#[test_case("add(5, 0)", "5: Nat" ; "five_plus_zero")]
#[test_case("add(2, 3)", "5: Nat" ; "two_plus_three")]
fn test_add(prog: &str, expected: &str) {
    assert_eq!(eval_peano(prog), expected);
}

#[test_case("mul(0, 5)", "0: Nat" ; "zero_times_five")]
#[test_case("mul(5, 0)", "0: Nat" ; "five_times_zero")]
#[test_case("mul(1, 7)", "7: Nat" ; "one_times_seven")]
#[test_case("mul(3, 4)", "12: Nat" ; "three_times_four")]
fn test_mul(prog: &str, expected: &str) {
    assert_eq!(eval_peano(prog), expected);
}

#[test_case("pred(0)", "0: Nat" ; "pred_zero")]
#[test_case("pred(1)", "0: Nat" ; "pred_one")]
#[test_case("pred(5)", "4: Nat" ; "pred_five")]
fn test_pred(prog: &str, expected: &str) {
    assert_eq!(eval_peano(prog), expected);
}

#[test_case("sub(5, 0)", "5: Nat" ; "five_minus_zero")]
#[test_case("sub(5, 2)", "3: Nat" ; "five_minus_two")]
#[test_case("sub(2, 5)", "0: Nat" ; "saturating_underflow")]
#[test_case("sub(0, 0)", "0: Nat" ; "zero_minus_zero")]
fn test_sub(prog: &str, expected: &str) {
    assert_eq!(eval_peano(prog), expected);
}

#[test_case("eq_nat(0, 0)", "true: Bool" ; "zero_eq_zero")]
#[test_case("eq_nat(4, 4)", "true: Bool" ; "four_eq_four")]
#[test_case("eq_nat(0, 3)", "false: Bool" ; "zero_eq_three")]
#[test_case("eq_nat(3, 2)", "false: Bool" ; "three_eq_two")]
fn test_eq_nat(prog: &str, expected: &str) {
    assert_eq!(eval_peano(prog), expected);
}
