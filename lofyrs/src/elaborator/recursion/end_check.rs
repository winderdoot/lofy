use std::collections::{HashSet};

use itertools::Itertools;

use crate::{elaborator::recursion::call_matrix::CallMtrx};

const MAX_COMPOSITIONS: usize = 100;

pub fn gen_possible_compositions(mtrxs: Vec<CallMtrx>) -> Result<HashSet<CallMtrx>, ()> {
    let mut unique = mtrxs.iter().unique().map(|x| { x.clone() }).collect::<HashSet<CallMtrx>>();
    let mut to_check = mtrxs.clone();
    
    let counter = 0;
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

        to_check = new;
    }

    if counter >= MAX_COMPOSITIONS {
        return Err(())
    }

    Ok(unique)
}

pub fn check_termination(mtrxs: HashSet<CallMtrx>) -> bool {
    let mut res = true;
    for mtrx in mtrxs {
        if mtrx.is_idempotent() && !mtrx.has_decreasing_on_diag() {
            res = false;
        }
    } 

    res
}