use std::ops::{Index, IndexMut};

use crate::elaborator::recursion::arg_rel::ArgRel;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CallMtrx {
    values: Vec<ArgRel>,
    order: usize
}

impl IndexMut<(usize, usize)> for CallMtrx {
    fn index_mut(&mut self, index: (usize, usize)) -> &mut Self::Output {
        &mut self.values[index.0 * self.order + index.1]
    }
}

impl Index<(usize, usize)> for CallMtrx {
    type Output = ArgRel;

    fn index(&self, index: (usize, usize)) -> &Self::Output {
        &self.values[index.0 * self.order + index.1]
    }
}

impl CallMtrx {
    pub fn from_vec(order: usize, values: Vec<ArgRel>) -> Self {
        debug_assert_eq!(order * order, values.len());
        CallMtrx { values, order }
    }

    pub fn new(order: usize) -> Self {
        CallMtrx { values: vec![ArgRel::None; order * order], order }
    } 

    pub fn compose(a: &Self, b: &Self) -> CallMtrx {
        debug_assert_eq!(a.order, b.order);
        let n = a.order;
        let mut c = CallMtrx::new(n);

        for i in 0..n {
            for j in 0..n {
                for k in 0..n {
                    let composed = ArgRel::compose(&a[(i, k)], &b[(k, j)]);
                    let max = ArgRel::stronger(&c[(i, j)], &composed);
                    c[(i, j)] = max;      
                }
            }
        }
        
        c
    }

    pub fn is_idempotent(&self) -> bool {
        let squared  = CallMtrx::compose(self, self);
        *self == squared
    }

    pub fn has_decreasing_on_diag(&self) -> bool {
        let mut res = false;
        
        for i in 0..self.order {
            if self[(i, i)] == ArgRel::Lt {
                res = true;
                break;
            }
        }

        res
    }

    pub fn get_order(&self) -> usize {
        self.order
    }
}
