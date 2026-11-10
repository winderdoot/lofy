use lofyrs::elaborator::recursion::{arg_rel::ArgRel::{self, Le, Lt}, call_matrix::CallMtrx, end_check::{check_termination, gen_possible_compositions}};
use ArgRel::None as rNone;
use test_case::test_case;

#[test_case(
    vec![
        CallMtrx::from_vec(2, vec![Lt, rNone, rNone, Le]),
        CallMtrx::from_vec(2, vec![Lt, rNone, Lt, rNone]),
        CallMtrx::from_vec(2, vec![Lt, rNone, rNone, rNone]),
        CallMtrx::from_vec(2, vec![Lt, rNone, rNone, rNone])
    ],
    true
    ; "first_one_always_smaller"
)]
#[test_case(
    vec![
        CallMtrx::from_vec(2, vec![Lt, rNone, rNone, Le]),
        CallMtrx::from_vec(2, vec![Le, rNone, Lt, rNone]),
        CallMtrx::from_vec(2, vec![Lt, rNone, rNone, rNone]),
        CallMtrx::from_vec(2, vec![Le, rNone, rNone, rNone])
    ],
    false
    ; "first_one_always_not_bigger"
)]
#[test_case(
    vec![
        CallMtrx::from_vec(2, vec![rNone, rNone, rNone, rNone])
    ],
    false
    ; "direct_call_no_changes"
)]
#[test_case(
    vec![
        CallMtrx::from_vec(2, vec![Le, rNone, rNone, Lt]),
        CallMtrx::from_vec(2, vec![Lt, rNone, rNone, rNone]),
        CallMtrx::from_vec(2, vec![Lt, rNone, rNone, rNone])
    ],
    true
    ; "ackermann"
)]
#[test_case(
    vec![
        CallMtrx::from_vec(2, vec![Le, rNone, rNone, Lt]),
        CallMtrx::from_vec(2, vec![Lt, rNone, rNone, rNone]),
        CallMtrx::from_vec(2, vec![Lt, rNone, rNone, rNone]),
        CallMtrx::from_vec(2, vec![Le, rNone, rNone, Le])
    ],
    false
    ; "ackermann_but_with_failing_call"
)]
pub fn matrcies_termination_check(matrices: Vec<CallMtrx>, expected: bool) {
    let comps = gen_possible_compositions(matrices).unwrap();
    let terminates = check_termination(comps);
    assert_eq!(terminates, expected)
}