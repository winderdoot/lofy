use std::ops::{Index, IndexMut};

use crate::elaborator::recursion::arg_rel::ArgRel;


/// Square matrix of ArgRel of size order x order.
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

    /// Compose two matrices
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

    /// Checks if matrix M, composed with itselfd is equal to M
    pub fn is_idempotent(&self) -> bool {
        let squared  = CallMtrx::compose(self, self);
        *self == squared
    }

    /// Check if matrix has Lt relation on diagonal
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

    /// Get matrix order
    pub fn get_order(&self) -> usize {
        self.order
    }
}

#[cfg(test)]
mod test {
    use crate::elaborator::recursion::{arg_rel::ArgRel::{self, Eq, Lt}, call_matrix::CallMtrx};
    use ArgRel::None as rNone;
    use test_case::test_case;

    #[test_case(
        CallMtrx::from_vec(2, vec![Lt, Eq, rNone, Eq]),
        CallMtrx::from_vec(2, vec![Eq, rNone, Lt, Eq]),
        CallMtrx::from_vec(2, vec![Lt, Eq, Lt, Eq])
        ; "2x2 v1"
    )]
    #[test_case(
        CallMtrx::from_vec(2, vec![Eq, rNone, rNone, Lt]),
        CallMtrx::from_vec(2, vec![Lt, rNone, rNone, rNone]),
        CallMtrx::from_vec(2, vec![Lt, rNone, rNone, rNone])
        ; "2x2 v2"
    )]
    fn call_matrix_compose_works(a: CallMtrx, b: CallMtrx, expected: CallMtrx) {
        let c = CallMtrx::compose(&a, &b);
        assert_eq!(c, expected);
    }

    #[test_case(
        CallMtrx::from_vec(2, vec![Eq, rNone, rNone, Lt]),
        true
        ; "2x2 v1"
    )]
    #[test_case(
        CallMtrx::from_vec(2, vec![Lt, rNone, rNone, rNone]),
        true
        ; "2x2 v2"
    )]
    #[test_case(
        CallMtrx::from_vec(2, vec![Lt, Eq, rNone, Eq]),
        false
        ; "2x2 v3"
    )]
    fn call_matrix_is_idempotent(a: CallMtrx, expected: bool) {
        assert_eq!(a.is_idempotent(), expected)
    }

    #[test_case(
        CallMtrx::from_vec(2, vec![rNone, rNone, rNone, rNone]),
        false
        ; "all_none"
    )]
    #[test_case(
        CallMtrx::from_vec(2, vec![Eq, rNone, rNone, Eq]),
        false
        ; "eq_on_diag_only"
    )]
    #[test_case(
        CallMtrx::from_vec(2, vec![Eq, Lt, Lt, Eq]),
        false
        ; "lt_off_diag_only"
    )]
    #[test_case(
        CallMtrx::from_vec(2, vec![rNone, rNone, rNone, Lt]),
        true
        ; "lt_on_second_diag"
    )]
    #[test_case(
        CallMtrx::from_vec(1, vec![Lt]),
        true
        ; "1x1_lt"
    )]
    fn call_matrix_has_decreasing_on_diag(a: CallMtrx, expected: bool) {
        assert_eq!(a.has_decreasing_on_diag(), expected);
    }

    #[test]
    fn call_matrix_3x3_compose_is_associative() {
        let a = CallMtrx::from_vec(
            3,
            vec![
                Eq, rNone, rNone,
                rNone, Lt, Eq,
                rNone, rNone, Eq,
            ],
        );
        let b = CallMtrx::from_vec(
            3,
            vec![
                rNone, Eq, rNone,
                Lt, rNone, rNone,
                rNone, rNone, Lt,
            ],
        );
        let c = CallMtrx::from_vec(
            3,
            vec![
                Lt, rNone, Eq,
                rNone, Eq, rNone,
                Eq, rNone, rNone,
            ],
        );

        let ab_c = CallMtrx::compose(&CallMtrx::compose(&a, &b), &c);
        let a_bc = CallMtrx::compose(&a, &CallMtrx::compose(&b, &c));
        assert_eq!(ab_c, a_bc);
    }
}