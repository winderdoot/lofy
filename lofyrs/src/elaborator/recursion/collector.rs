use crate::elaborator::recursion::{call_matrix::CallMtrx};

pub struct Collector { 
    matrices: Vec<CallMtrx>,
    fun_lvl: usize,
    args_lvls: Vec<usize>
}

impl Collector {
    pub fn new(fun_lvl: usize, args_lvls: Vec<usize>) -> Self {
        Collector { matrices: Vec::new(), fun_lvl, args_lvls }
    }

    pub fn add_matrix(&mut self, mtrx: CallMtrx) {
        debug_assert_eq!(mtrx.get_order(), self.args_lvls.len());
        self.matrices.push(mtrx);
    }

    pub fn matrices(&self) -> &Vec<CallMtrx> {
        &self.matrices
    }

    pub fn fun_lvl(&self) -> usize {
        self.fun_lvl
    }

    pub fn args_lvls(&self) -> &Vec<usize> {
        &self.args_lvls
    }
}