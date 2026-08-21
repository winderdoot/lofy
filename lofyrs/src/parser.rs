/*
CURRENT GRAMMAR:

expr -> ident | callable(arg_list) | DepType

DepType -> Fun(pi_arg_list) | Pair(sigma_arg_list) | Tuple(pi_arg_list)

arg_list -> expr [, arg_list]

pi_arg_list -> [ident :] expr, [ident :] expr [, type_arg_list]

sigma_args -> [ident :] expr, expr

full_arg_list -> ident : expr [, full_arg_list]

data_type_decl ->
data TypeName[(pi_arg_list)][\[pi_arg_list\]] {
    data_constructors
}

data_constructors -> nic | ident[(dep_arg_list)] -> expr [, data_constructors]
*/

use std::num::NonZeroU32;

use chumsky::prelude::*;
use lasso::{Rodeo, Key};

/// Type used to represent an integer id for symbols (strings) in the program
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub struct Symbol(NonZeroU32);

unsafe impl Key for Symbol {
    fn into_usize(self) -> usize {
        self.0.get() as usize
    }

    fn try_from_usize(int: usize) -> Option<Self> {
        NonZeroU32::new(int as u32).map(Self)
    }
}

#[cfg(test)]
mod tests {
    use test_case::test_case;
    use super::*;

    #[test]
    fn test_key_symbol_into_usize() {
        let orig_int = 21;
        let symbol = Symbol(NonZeroU32::new(orig_int).unwrap());
        let int = symbol.into_usize();
        assert_eq!(int, 21);
    }

    #[test_case(0, None ; "0_returns_none")]
    #[test_case(12, Some(Symbol(NonZeroU32::new(12).unwrap())) ; "12_returns_some")]
    fn test_key_symbol_try_from_usize(int: usize, expected: Option<Symbol>) {
        let res = <Symbol as Key>::try_from_usize(int);
        assert_eq!(res, expected);
    }
}

pub struct NamedArg {
    name: Option<Symbol>,
    typ: Expr
}

pub struct Program {
    pub declarations: Vec<Decl>
}

pub struct DataMaker {
    name: Symbol,
    args: Vec<NamedArg>,
    target: Expr
}

pub enum Decl {
    DataDecl {
        name: Symbol,
        params: Vec<NamedArg>,
        indices: Vec<NamedArg>,
        makers: Vec<DataMaker>
    },
    FuncDecl,
    LetDecl
}

pub enum Expr {
    Ident(Symbol),
    Callable {
        name: Symbol,
        args: Vec<Expr>
    },
    PiType {
        args: Vec<NamedArg>,
        target: Box<Expr>
    },
    SigmaType {
        arg: Box<NamedArg>,
        target: Box<Expr>
    }
}
