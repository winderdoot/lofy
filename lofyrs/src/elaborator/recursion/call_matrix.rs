use std::ops::{Index, IndexMut};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgRel {
    Le,
    Lt,
    None
}

impl ArgRel {
    pub fn compose(x: &Self, y: &Self) -> ArgRel {
        match (x, y) {
            (ArgRel::Le, ArgRel::Le) => ArgRel::Le,
            (_, ArgRel::None) => ArgRel::None,
            (ArgRel::None, _) => ArgRel::None,
            _ => ArgRel::Lt
        }
    }

    pub fn strongest(x: &Self, y: &Self) -> ArgRel {
        match (x, y) {
            (ArgRel::None, _) => *y,
            (_, ArgRel::None) => *x,
            (ArgRel::Lt, _) => *x,
            (_, ArgRel::Lt) => *y,
            (ArgRel::Le, ArgRel::Le) => *x,
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct CallMtrx {
    items: Vec<ArgRel>,
    order: usize
}

impl IndexMut<(usize, usize)> for CallMtrx {
    fn index_mut(&mut self, index: (usize, usize)) -> &mut Self::Output {
        &mut self.items[index.0 * self.order + index.1]
    }
}

impl Index<(usize, usize)> for CallMtrx {
    type Output = ArgRel;

    fn index(&self, index: (usize, usize)) -> &Self::Output {
        &self.items[index.0 * self.order + index.1]
    }
}

impl CallMtrx {
    pub fn from_vec(order: usize, values: Vec<ArgRel>) -> Self {
        let mut mtx = CallMtrx::new(order);
        for i in 0..order {
            for j in 0..order {
                mtx[(i, j)] = values[i * order + j];
            }
        }

        mtx
    }

    pub fn new(order: usize) -> Self {
        CallMtrx { items: vec![ArgRel::None; order * order], order }
    } 

    pub fn compose(a: &Self, b: &Self) -> CallMtrx {
        debug_assert_eq!(a.order, b.order);
        let n = a.order;
        let mut c = CallMtrx::new(n);

        for i in 0..n {
            for j in 0..n {
                for k in 0..n {
                    let composed = ArgRel::compose(&a[(i, k)], &b[(k, j)]);
                    let max = ArgRel::strongest(&c[(i, j)], &composed);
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

    pub fn has_decreasing_arg(&self) -> bool {
        let mut res = false;

        for i in 0..self.order {
            if self[(i, i)] == ArgRel::Lt {
                res = true;
                break;
            }
        }

        res
    }
}
