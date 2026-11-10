use lofyrs::elaborator::recursion::{arg_rel::ArgRel::{self, Le, Lt}, call_matrix::CallMtrx};
use ArgRel::None as rNone;
use test_case::test_case;

#[test_case(
    CallMtrx::from_vec(2, vec![Lt, Le, rNone, Le]),
    CallMtrx::from_vec(2, vec![Le, rNone, Lt, Le]),
    CallMtrx::from_vec(2, vec![Lt, Le, Lt, Le])
    ; "2x2 v1"
)]
#[test_case(
    CallMtrx::from_vec(2, vec![Le, rNone, rNone, Lt]),
    CallMtrx::from_vec(2, vec![Lt, rNone, rNone, rNone]),
    CallMtrx::from_vec(2, vec![Lt, rNone, rNone, rNone])
    ; "2x2 v2"
)]
fn call_matrix_compose_works(a: CallMtrx, b: CallMtrx, expected: CallMtrx) {
    let c = CallMtrx::compose(&a, &b);
    assert_eq!(c, expected);
}

#[test_case(
    CallMtrx::from_vec(2, vec![Le, rNone, rNone, Lt]),
    true
    ; "2x2 v1"
)]
#[test_case(
    CallMtrx::from_vec(2, vec![Lt, rNone, rNone, rNone]),
    true
    ; "2x2 v2"
)]
#[test_case(
    CallMtrx::from_vec(2, vec![Lt, Le, rNone, Le]),
    false
    ; "2x2 v3"
)]
fn call_matrix_is_idempotent(a: CallMtrx, expected: bool) {
    assert_eq!(a.is_idempotent(), expected)
}