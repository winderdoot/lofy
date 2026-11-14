use chumsky::span::SimpleSpan;
use lofyrs::elaborator::recursion::{arg_rel::ArgRel::{self, Eq, Lt}, call_matrix::CallMtrx, collector::MatrixCollector, end_check::check_termination};
use ArgRel::None as rNone;
use test_case::test_case;

#[test_case(
    vec![
        CallMtrx::from_vec(2, vec![Lt, rNone, rNone, Eq]),
        CallMtrx::from_vec(2, vec![Lt, rNone, Lt, rNone]),
        CallMtrx::from_vec(2, vec![Lt, rNone, rNone, rNone]),
        CallMtrx::from_vec(2, vec![Lt, rNone, rNone, rNone])
    ],
    true
    ; "first_one_always_smaller"
)]
#[test_case(
    vec![
        CallMtrx::from_vec(2, vec![Lt, rNone, rNone, Eq]),
        CallMtrx::from_vec(2, vec![Eq, rNone, Lt, rNone]),
        CallMtrx::from_vec(2, vec![Lt, rNone, rNone, rNone]),
        CallMtrx::from_vec(2, vec![Eq, rNone, rNone, rNone])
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
        CallMtrx::from_vec(2, vec![Eq, rNone, rNone, Lt]),
        CallMtrx::from_vec(2, vec![Lt, rNone, rNone, rNone]),
        CallMtrx::from_vec(2, vec![Lt, rNone, rNone, rNone])
    ],
    true
    ; "ackermann"
)]
#[test_case(
    vec![
        CallMtrx::from_vec(2, vec![Eq, rNone, rNone, Lt]),
        CallMtrx::from_vec(2, vec![Lt, rNone, rNone, rNone]),
        CallMtrx::from_vec(2, vec![Lt, rNone, rNone, rNone]),
        CallMtrx::from_vec(2, vec![Eq, rNone, rNone, Eq])
    ],
    false
    ; "ackermann_but_with_failing_call"
)]
pub fn matrices_termination_check(matrices: Vec<CallMtrx>, expected: bool) {
    let mut col = MatrixCollector::new(0, vec![0; matrices[0].get_order()]);
    for mtrx in matrices {
        col.add_matrix(mtrx);
    }
    let terminates = match check_termination(&col, SimpleSpan { start: 0, end: 0, context: () }) {
        Ok(_) => true,
        Err(_) => false,
    };
    
    assert_eq!(terminates, expected)
}