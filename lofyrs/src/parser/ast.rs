use chumsky::{Parser, extra::{SimpleState}, input::MapExtra, prelude::*};

use crate::{common::interner::{Interner, Symbol}};

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Arg<N = Symbol, T = Expr> {
    pub name: N,
    pub typ: T,
}

impl<N, T> Arg<N, T> {
    fn new(name: N, typ: T) -> Self {
        Self { name, typ }
    }
}

pub type FullArg = Arg<Spanned<Symbol>, Spanned<Expr>>;

pub type AnonArg = Arg<Option<Spanned<Symbol>>, Spanned<Expr>>;

pub type UntypedArg = Arg<Spanned<Symbol>, Option<Spanned<Expr>>>;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DataMaker {
    pub name: Spanned<Symbol>,
    pub args: Vec<Spanned<AnonArg>>,
    pub target: Option<Spanned<Expr>>
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LetDecl {
    pub name: Spanned<Symbol>,
    pub typ: Option<Spanned<Expr>>,
    pub def: Spanned<Expr>
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DataDecl {
    pub name: Spanned<Symbol>,
    pub params: Vec<Spanned<FullArg>>,
    pub indices: Vec<Spanned<Expr>>,
    pub makers: Vec<Spanned<DataMaker>>
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FunDecl {
    pub name: Spanned<Symbol>,
    pub args: Vec<Spanned<FullArg>>,
    pub target: Spanned<Expr>,
    pub body: Spanned<Expr>
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct BracketExpr {
    pub binds: Vec<Spanned<LetDecl>>,
    pub val: Spanned<Expr>
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Decl {
    Data(DataDecl),
    Fun(FunDecl),
    Let(LetDecl),
    Expr(Expr)
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct MatchBranch {
    pub name: Spanned<Symbol>,
    pub args: Vec<Spanned<UntypedArg>>,
    pub body: Spanned<Expr>
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum BinOp {
    Add,
    Mul
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Expr {
    NumLit(u64),
    Ident(Symbol),
    Let {
        bind: Box<Spanned<LetDecl>>,
        exp: Box<Spanned<Expr>>
    },
    BinOp {
        operation: BinOp,
        left: Box<Spanned<Expr>>,
        right: Box<Spanned<Expr>>
    },
    Application {
        exp: Box<Spanned<Expr>>,
        args: Vec<Spanned<Expr>>
    },
    PiType {
        args: Vec<Spanned<AnonArg>>,
        target: Box<Spanned<Expr>>
    },
    SigmaType {
        arg: Box<Spanned<AnonArg>>,
        target: Box<Spanned<Expr>>
    },
    Match {
        target: Box<Spanned<Expr>>,
        branches: Vec<Spanned<MatchBranch>>
    },
    Lambda {
        args: Vec<Spanned<FullArg>>,
        target: Option<Box<Spanned<Expr>>>,
        body: Box<Spanned<Expr>>
    },
    Pair {
        fst: Box<Spanned<Expr>>,
        snd: Box<Spanned<Expr>>
    }
}

pub fn spanned<'src, 'b, E, T>(inner: T, extra: &mut MapExtra<'src, 'b, &'src str, E>) -> Spanned<T>
where
    E: chumsky::extra::ParserExtra<'src, &'src str>,
{
    Spanned {
        inner,
        span: extra.span()
    }
}

pub fn with_span<T>(inner: T, span: &SimpleSpan) -> Spanned<T> {
    Spanned {
        inner,
        span: span.clone()
    }
}

/* Main AST node. Can be parsed multiple times in an interactive environment. */
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Program {
    pub declarations: Vec<Spanned<Decl>>,
}

use crate::parser::main_program;

impl Program {
    pub fn from_source(input: &str, interner: Interner) -> Result<(Self, Interner), String> {
        let mut state = SimpleState::<Interner>::from(interner);

        let res = main_program()
            .parse_with_state(input, &mut state);

        let error = res
            .errors()
            .map(|err| {
                format!("Error at span {:?}: {}", err.span(), err.reason())
            })
            .collect::<Vec<String>>()
            .join("\n");

        match res.into_result() {
            Ok(ast) => Ok((ast.inner, state.0)),
            Err(_) => Err(error)
        }
    }
}