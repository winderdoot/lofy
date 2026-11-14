use std::collections::{HashSet};

use chumsky::span::SimpleSpan;
use itertools::Itertools;

use crate::{elaborator::recursion::{call_matrix::CallMtrx, collector::MatrixCollector}, errors::{lofy::LofyError, recursion::RecursionError}};

const MAX_COMPOSITIONS: usize = 100;

fn gen_possible_compositions(mtrxs: &Vec<CallMtrx>) -> Option<HashSet<CallMtrx>> {
    let mut unique = mtrxs.iter().unique().cloned().collect::<HashSet<CallMtrx>>();
    let mut to_check = mtrxs.clone();
    
    let mut counter = 0;
    while !to_check.is_empty() && counter < MAX_COMPOSITIONS {
        let mut new = Vec::new();
        for m in &to_check {
            for n in mtrxs {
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