use crate::elaborator::recursion::{call_matrix::CallMtrx};

/// Holds collection of CallMtrx when examining recursive functions.
pub struct MatrixCollector { 
    matrices: Vec<CallMtrx>,
    fun_lvl: usize,
    args_lvls: Vec<usize>,
    inside_app: bool
}

impl MatrixCollector {
    /// Creates new instance of MatrixCollector. 
    /// 'fun_lvl' describes stack position of recursive function identifier,
    /// 'args_lvls' describe stack positions of recursive function arguments.
    pub fn new(fun_lvl: usize, args_lvls: Vec<usize>) -> Self {
        MatrixCollector { matrices: Vec::new(), fun_lvl, args_lvls, inside_app: false }
    }

    /// Sets 'inside_app' to 'true', so its possible to allow self reference of functions
    /// in recursive application.
    pub fn inside_app_start(&mut self) {
        self.inside_app = true;
    }

    /// Sets 'inside_app' to 'false'.
    pub fn inside_app_stop(&mut self) {
        self.inside_app = false;
    }

    /// Gets values of 'inside_app'.
    pub fn is_inside_app(&self) -> bool {
        self.inside_app
    }

    /// Adds new matrix to collection.
    pub fn add_matrix(&mut self, mtrx: CallMtrx) {
        debug_assert_eq!(mtrx.get_order(), self.args_lvls.len());
        self.matrices.push(mtrx);
    }

    //// Get collection of stored matrices.
    pub fn matrices(&self) -> &Vec<CallMtrx> {
        &self.matrices
    }

    /// Get 'fun_lvl'
    pub fn fun_lvl(&self) -> usize {
        self.fun_lvl
    }

    /// Get 'args_lvls'
    pub fn args_lvls(&self) -> &Vec<usize> {
        &self.args_lvls
    }
}