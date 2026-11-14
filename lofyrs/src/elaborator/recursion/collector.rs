use crate::elaborator::recursion::{call_matrix::CallMtrx};

pub struct MatrixCollector { 
    matrices: Vec<CallMtrx>,
    fun_lvl: usize,
    args_lvls: Vec<usize>,
    inside_app: bool
}

impl MatrixCollector {
    pub fn new(fun_lvl: usize, args_lvls: Vec<usize>) -> Self {
        MatrixCollector { matrices: Vec::new(), fun_lvl, args_lvls, inside_app: false }
    }

    pub fn inside_app_start(&mut self) {
        self.inside_app = true;
    }

    pub fn inside_app_stop(&mut self) {
        self.inside_app = false;
    }

    pub fn is_inside_app(&self) -> bool {
        self.inside_app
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