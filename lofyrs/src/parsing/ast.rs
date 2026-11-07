use chumsky::{Parser, extra::{SimpleState}, input::MapExtra, prelude::*};

use crate::{common::{interner::{Interner, Symbol}, universe_id::UniId}, elaborator::{context::Ctx, errors::LofyError}};
use crate::parsing::parser::main_program;
use crate::parsing::errors::ParsingError;

pub const ZERO: &str = "Z";
pub const SUCC: &str = "S";
pub const ADD: &str = "add";
pub const MUL: &str = "mul";

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Arg<N = Symbol, T = RawExpr> {
    pub name: N,
    pub typ: T,
}

// impl<N, T> Arg<N, T> {
//     fn new(name: N, typ: T) -> Self {
//         Self { name, typ }
//     }
// }

pub type FullArg = Arg<Spanned<Symbol>, Spanned<RawExpr>>;

pub type AnonArg = Arg<Option<Spanned<Symbol>>, Spanned<RawExpr>>;

pub type UntypedArg = Arg<Spanned<Symbol>, Option<Spanned<RawExpr>>>;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DataMaker {
    pub name: Spanned<Symbol>,
    pub args: Vec<Spanned<AnonArg>>,
    pub range: Option<Spanned<RawExpr>>
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct LetDecl {
    pub name: Spanned<Symbol>,
    pub typ: Option<Spanned<RawExpr>>,
    pub def: Spanned<RawExpr>
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DataDecl {
    pub name: Spanned<Symbol>,
    pub params: Vec<Spanned<FullArg>>,
    pub indices: Vec<Spanned<RawExpr>>,
    pub makers: Vec<Spanned<DataMaker>>
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FunDecl {
    pub name: Spanned<Symbol>,
    pub args: Vec<Spanned<FullArg>>,
    pub range: Spanned<RawExpr>,
    pub body: Spanned<RawExpr>
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum RawItem {
    Data(DataDecl),
    Fun(FunDecl),
    Let(LetDecl),
    Expr(RawExpr)
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct MatchBranch {
    pub name: Spanned<Symbol>,
    pub args: Vec<Spanned<UntypedArg>>,
    pub body: Spanned<RawExpr>
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum BinOp {
    Add,
    Mul
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum RawExpr {
    Universe(UniId),
    Ident(Symbol),
    Let {
        bind: Box<Spanned<LetDecl>>,
        exp: Box<Spanned<RawExpr>>
    },
    Application {
        exp: Box<Spanned<RawExpr>>,
        args: Vec<Spanned<RawExpr>>
    },
    PiType {
        args: Vec<Spanned<AnonArg>>,
        range: Box<Spanned<RawExpr>>
    },
    /* For now, SigmaType syntax has been removed in favour
     * of defining the Pair type in lofy_lib/pair.lofy  */
    // SigmaType {
    //     arg: Box<Spanned<AnonArg>>,
    //     target: Box<Spanned<Expr>>
    // },
    Match {
        target: Box<Spanned<RawExpr>>,
        branches: Vec<Spanned<MatchBranch>>
    },
    Lambda {
        args: Vec<Spanned<FullArg>>,
        range: Option<Box<Spanned<RawExpr>>>,
        body: Box<Spanned<RawExpr>>
    },
    Pair {
        fst: Box<Spanned<RawExpr>>,
        snd: Box<Spanned<RawExpr>>
    }
}

impl RawExpr {
    pub fn num_lit(n: u64, span: SimpleSpan, state: &mut SimpleState<&mut Interner>) -> Spanned<RawExpr> {
        let mut res = with_span(RawExpr::Ident(state.get_or_intern(ZERO)), &span);

        for _ in 0..n {
            res = with_span(
                RawExpr::Application {
                    exp: Box::new(with_span(RawExpr::Ident(state.get_or_intern(SUCC)), &span)),
                    args: vec![res]
                },
                &span
            )
        }
        res
    }

    pub fn binop(op: &BinOp, left: Spanned<RawExpr>, right: Spanned<RawExpr>, span: SimpleSpan, state: &mut SimpleState<&mut Interner>) -> Spanned<RawExpr> {
        let op_name = match op {
            BinOp::Add => state.get_or_intern(ADD),
            BinOp::Mul => state.get_or_intern(MUL),
        };
        let op_expr = RawExpr::Application { 
            exp: Box::new(with_span(RawExpr::Ident(op_name), &span)),
            args: vec![left, right]
        };
        with_span(op_expr, &span)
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
        span: *span
    }
}

pub fn with_empty_span<T>(inner: T) -> Spanned<T> {
    Spanned {
        inner,
        span: SimpleSpan { start: 0, end: 0, context: () }
    }
}

/* Main AST node. Can be parsed multiple times in an interactive environment. */
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct RawAst {
    pub items: Vec<Spanned<RawItem>>,
}

impl RawAst {
    pub fn from_source(input: &str, ctx: &mut Ctx) -> Result<Self, LofyError> {
        let mut state = SimpleState::from(&mut ctx.interner);

        let res = main_program()
            .parse_with_state(input, &mut state);    

        match res.into_result() {
            Ok(ast) => Ok(ast.inner),
            Err(errs) => {
                let vec = errs
                    .into_iter()
                    .map(|e| ParsingError::Spanned {
                        span: *e.span(),
                        reason: e.reason().to_string() 
                    })
                    .map(LofyError::Parsing)
                    .collect::<Vec<_>>();

                Err(LofyError::Many(vec))
            }
        }
    }
}