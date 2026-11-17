use test_case::test_case;
use lofyrs::elaborator::context::Ctx;

fn eval_bool(prog: &str) -> String {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/bool.lofy").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs.len(), 1);
    outputs.into_iter().next().unwrap()
}

#[test_case("not(true)", "false: Bool" ; "not_true")]
#[test_case("not(false)", "true: Bool" ; "not_false")]
fn test_not(prog: &str, expected: &str) {
    assert_eq!(eval_bool(prog), expected);
}

#[test_case("and(true, true)", "true: Bool" ; "true_and_true")]
#[test_case("and(true, false)", "false: Bool" ; "true_and_false")]
#[test_case("and(false, true)", "false: Bool" ; "false_and_true")]
#[test_case("and(false, false)", "false: Bool" ; "false_and_false")]
fn test_and(prog: &str, expected: &str) {
    assert_eq!(eval_bool(prog), expected);
}

#[test_case("or(true, true)", "true: Bool" ; "true_or_true")]
#[test_case("or(true, false)", "true: Bool" ; "true_or_false")]
#[test_case("or(false, true)", "true: Bool" ; "false_or_true")]
#[test_case("or(false, false)", "false: Bool" ; "false_or_false")]
fn test_or(prog: &str, expected: &str) {
    assert_eq!(eval_bool(prog), expected);
}

#[test_case("if_then_range(true, Nat, Bool)", "Nat: Type" ; "true_branch_type")]
#[test_case("if_then_range(false, Nat, Bool)", "Bool: Type" ; "false_branch_type")]
fn test_if_then_range(prog: &str, expected: &str) {
    assert_eq!(eval_bool(prog), expected);
}

#[test_case("if_then(true, Nat, Bool, 5, false)", "5: Nat" ; "true_branch_val")]
#[test_case("if_then(false, Nat, Bool, 5, false)", "false: Bool" ; "false_branch_val")]
fn test_if_then(prog: &str, expected: &str) {
    assert_eq!(eval_bool(prog), expected);
}
