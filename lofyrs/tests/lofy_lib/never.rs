use test_case::test_case;
use lofyrs::elaborator::context::Ctx;

fn eval_never(prog: &str) -> String {
    let mut ctx = Ctx::default();
    ctx.load_file("lofy_lib/std.lofy").unwrap();
    let outputs = ctx.eval_str(prog).unwrap();
    assert_eq!(outputs.len(), 1);
    outputs.into_iter().next().unwrap()
}

#[test_case("|e: Never| -> Nat { ind_never(Nat, e) }", "Nat" ; "to_nat")]
#[test_case("|e: Never| -> Bool { ind_never(Bool, e) }", "Bool" ; "to_bool")]
#[test_case("|e: Never| -> Vec(Nat, 3) { ind_never(Vec(Nat, 3), e) }", "Vec(Nat, 3)" ; "to_vec")]
fn test_ind_never(prog: &str, expected_ret: &str) {
    let out = eval_never(prog);
    assert!(out.ends_with(&format!(": Fun(Never, {expected_ret})")) || out.contains(expected_ret), "unexpected output: {out}");
}
