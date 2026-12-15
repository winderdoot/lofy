use std::collections::{HashSet};

use chumsky::span::SimpleSpan;
use itertools::Itertools;

use crate::{elaborator::recursion::{call_matrix::CallMtrx, collector::MatrixCollector}, errors::{lofy::LofyError, recursion::RecursionError}};

const MAX_COMPOSITIONS: usize = 100;

/// Generates all possible unique combinations that can be achieved by composing any matrices from
/// 'mtrxs' with repeats of any matrix.
fn gen_possible_compositions(mtrxs: &[CallMtrx]) -> Option<HashSet<CallMtrx>> {
    let mtrxs = mtrxs.iter().unique().cloned().collect::<Vec<CallMtrx>>();
    let mut to_check = mtrxs.clone();
    let mut unique = mtrxs.iter().cloned().collect::<HashSet<CallMtrx>>();
    
    let mut counter = 0;
    while !to_check.is_empty() && counter < MAX_COMPOSITIONS {
        let mut new = Vec::new();
        for m in &to_check {
            for n in &mtrxs {
                let composed = CallMtrx::compose(m, n);
                if unique.contains(&composed) {
                    continue;
                }
                new.push(composed.clone());
                unique.insert(composed);
            }
        }

        counter += 1;
        to_check = new;
    }

    match counter >= MAX_COMPOSITIONS {
        true => None,
        false => Some(unique),
    }
}

/// Checks if matrices inside 'collector' guarantee termination of a recursive function according
/// to size-change termination pricniple.
pub fn check_termination(collector: &MatrixCollector, span: SimpleSpan) -> Result<(), LofyError> {
    let mtrxs = match gen_possible_compositions(collector.matrices()) {
        Some(some) => some,
        None => return Err(RecursionError::iteration_limit(span).into()),
    };

    for mtrx in mtrxs {
        if mtrx.is_idempotent() && !mtrx.has_decreasing_on_diag() {
            return Err(RecursionError::verification_fail(span).into());
        }
    } 

    Ok(())
}

#[cfg(test)]
mod tests {
    use chumsky::span::SimpleSpan;
    use crate::elaborator::recursion::{arg_rel::ArgRel::{self, Eq, Lt}, call_matrix::CallMtrx, collector::MatrixCollector, end_check::check_termination};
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

    #[test]
    fn empty_matrix_set_terminates() {
        let col = MatrixCollector::new(0, vec![1, 2]);
        assert!(check_termination(&col, SimpleSpan::from(0..0)).is_ok());
    }

    #[test]
    fn swap_with_decrease_terminates_and_pure_swap_fails() {
        use crate::errors::{lofy::LofyError, recursion::RecursionError};

        let mut col_ok = MatrixCollector::new(0, vec![1, 2]);
        col_ok.add_matrix(CallMtrx::from_vec(2, vec![rNone, Lt, Eq, rNone]));
        assert!(check_termination(&col_ok, SimpleSpan::from(0..0)).is_ok());

        let mut col_bad = MatrixCollector::new(0, vec![1, 2]);
        col_bad.add_matrix(CallMtrx::from_vec(2, vec![rNone, Eq, Eq, rNone]));
        let err = check_termination(&col_bad, SimpleSpan::from(0..0)).unwrap_err();
        assert!(matches!(
            err,
            LofyError::Recursion(RecursionError::VerificationFail { .. })
        ));
    }

    #[test]
    fn lexicographic_3_arg_descent_terminates() {
        let mut col = MatrixCollector::new(0, vec![1, 2, 3]);
        // (a, b, c) -> (a', *, *) with a' < a
        col.add_matrix(CallMtrx::from_vec(
            3,
            vec![
                Lt, rNone, rNone,
                rNone, rNone, rNone,
                rNone, rNone, rNone,
            ],
        ));
        // (a, b, c) -> (a, b', *) with b' < b
        col.add_matrix(CallMtrx::from_vec(
            3,
            vec![
                Eq, rNone, rNone,
                rNone, Lt, rNone,
                rNone, rNone, rNone,
            ],
        ));
        // (a, b, c) -> (a, b, c') with c' < c
        col.add_matrix(CallMtrx::from_vec(
            3,
            vec![
                Eq, rNone, rNone,
                rNone, Eq, rNone,
                rNone, rNone, Lt,
            ],
        ));
        assert!(check_termination(&col, SimpleSpan::from(0..0)).is_ok());
    }

    #[test]
    fn iteration_limit_is_reported() {
        use crate::errors::{lofy::LofyError, recursion::RecursionError};

        // Disjoint cycles of lengths 3, 5, 7 have lcm = 105 > MAX_COMPOSITIONS (100)
        // in only a 15x15 matrix.
        let cycles = [3usize, 5, 7];
        let order: usize = cycles.iter().sum();
        let mut m = CallMtrx::new(order);
        let mut offset = 0;
        for len in cycles {
            for i in 0..len {
                m[(offset + i, offset + (i + 1) % len)] = Eq;
            }
            offset += len;
        }
        let mut col = MatrixCollector::new(0, vec![0; order]);
        col.add_matrix(m);

        let err = check_termination(&col, SimpleSpan::from(0..0)).unwrap_err();
        assert!(matches!(
            err,
            LofyError::Recursion(RecursionError::IterationLimit { .. })
        ));
    }
}