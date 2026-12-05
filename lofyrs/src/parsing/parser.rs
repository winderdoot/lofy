/*
CURRENT GRAMMAR:
Written in EBNF and regex (between '\' slashes)

num_lit       = \0 | [1-9]+[0-9]*\
nat_lit       = num_lit

// various keywords are disallowed as an ident
ident         = \[a-zA-Z_][a-zA-Z_0-9]*\  .

vec_lit       = "vec!" , "[" , expr_list , "]" .
list_lit      = "list!" , "[" , expr_list , "]" .
pair_lit      = "(" , expr , "," , expr , ")" .

item          = ident | "(" , expr , ")" | match_expr | lambda_expr | nat_lit .
factor        = item , { "(" , arg_list , ")" } | pi_type | universe | vec_lit | list_lit | pair_lit | do_expr | print_lit .
term          = factor { , "*" , factor } .
expr          = term { , "+" , term } .
expr_list     = expr , { "," , expr } .

universe      = "Type" [ , "(" , num_lit , ")" ]

pi_type       = "Fun" , "(" , anon_args , ")" .
anon_arg      = [ ident , ":" , ] expr .
anon_args     = anon_arg , "," , anon_arg , { "," , anon_arg } .

data_decl     = "data" , ident , params , indices , "{" , data_makers , "}" .
params        = [ "(" , [ full_args ] , ")" ] .
full_args     = ident , ":" , expr { , "," ident , ":" , expr } .
indices       = [ "[" , [ expr_list ] , "]" ] .
data_makers   = "" | data_maker , { "," , data_maker } .
maker_args    = [ anon_arg ] { , "," , anon_arg } .
data_maker    = ident , maker_args [, "->" , expr ] .

bind_ident    = ident .

// let_bind is used to parse both "Let declarations" and "Let expressions"
let_bind      = "let" , bind_ident [ , ":" , expr ] , "=" , expr , ";" .

fun_ident     = ident .
fun_decl      = "fun" , fun_ident , "(" , full_args , ")" , "->" , expr , let_expr .

let_expr      = "{" , { let_bind } , expr , "}"

match_expr    = "match" , expr , "{ " [ , match_branch { , "," , match_branch } , ] "}" .
untyped_args  = [ ident [ , ":" , expr ] ] { , "," , ident [ , ":" , expr ] } .
match_branch  = ident , [ "(" , untyped_args , ")" ] , "=>" , branch_val .
branch_val    = expr | let_expr | never
never         = "never!"

lambda_expr   = "|" , full_args , "|" , [ "->" , expr , ] , let_expr .

do_expr       = "do" , "{" , { do_stmt } , [ expr ] , "}" .
do_stmt       = do_bind | let_bind | ( expr , ";" ) .
do_bind       = "let" , bind_ident , [ ":" , expr ] , "<-" , expr , ";" .
print_lit     = "print!" , "(" , expr , ")" .

import_decl   = "import" , "\"" , path , "\"" , ";" .

decl          = import_decl | let_bind | data_decl | fun_decl | expr .
program       = { decl } .

TODO:
Add negative tests.
*/

use chumsky::{Parser, error::Rich, extra::SimpleState, prelude::*, span::{Span}};

use crate::{common::{interner::{Interner, Symbol}, universe_id::UniId}, parsing::ast};
use ast::*;

type MyExtra<'a, 'b> = extra::Full<Rich<'a, char>, SimpleState<&'b mut Interner>, ()>;

#[allow(dead_code)]
/// Type alias for `.boxed()` parsers
pub type MyBoxed<'src, 'b, O> =
    Boxed<'src, 'b, &'src str, O, MyExtra<'src, 'b>>;

#[allow(dead_code)]
/// Type alias for `recursive(|exp: MyRecursive<...>| ...)`
pub type MyRecursive<'src, 'b, O> = Recursive<
    dyn Parser<'src, &'src str, O, MyExtra<'src, 'b>> + 'b,
>;

#[allow(dead_code)]
pub type BoxedExpr<'src, 'b> = MyBoxed<'src, 'b, Spanned<RawExpr>>;
#[allow(dead_code)]
pub type RecursiveExpr<'src, 'b> = MyRecursive<'src, 'b, Spanned<RawExpr>>;

fn filler<'src, 'b>() -> impl Parser<'src, &'src str, (), MyExtra<'src, 'b>> + Clone {
    let line_comment = just("//")
        .then(none_of("\n").repeated())
        .ignored();

    choice((
        text::whitespace().at_least(1).ignored(),
        line_comment,
    ))
    .repeated()
    .ignored()
}

const KEYWORDS: [&str; 7] = ["let", "data", "fun", "Fun", "match", "import", "do"];

/* Regular keywords in place of an identifier cause a parser error.
 * 'Type' does not cause an error but instead rejects the 'indet()' pattern and redirects to 'universe()'.
 * 'never!' and simmilar keywords do not need to be filtered because they contain '!' which is illegal anyway */
fn ident<'src, 'b>() -> impl Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>> {
    let letter = any().filter(|c: &char| c.is_ascii_alphabetic() || *c == '_');
    let digit = any().filter(|c: &char| c.is_ascii_digit());

    letter
        .then(letter.or(digit).repeated())
        .to_slice()
        .and_is(universe().not())
        .then_ignore(just('!').not())
        .try_map(|s: &str, span| {
            if KEYWORDS.contains(&s) {
                Err(Rich::custom(span, format!("'{}' is reserved and can't be used as an identifier", s)))
            }
            else {
                Ok(s)
            }
        })
        .try_map_with(|s: &'src str, e| {
            let interner: &mut SimpleState<&mut Interner> = e.state();
            let sym = interner.get_or_intern(s);
            Ok(RawExpr::Ident(sym))
        })
        .map_with(spanned)
}

// To be used only on parsers that output Expr::Ident
fn to_symbol<'src, 'b, P>(parser: P) -> impl Parser<'src, &'src str, Spanned<Symbol>, MyExtra<'src, 'b>>
where
    P: Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>>,
{
    parser.try_map_with(|ident_expr, e| {
        match ident_expr.inner {
            RawExpr::Ident(sym) => Ok(spanned(sym, e)),
            other => Err(Rich::custom(e.span(), format!("expected an identifier, found '{:?}'", other))),
        }
    })
}

// To be used only on parsers that output None/Some(Expr::Ident)
fn to_option_symbol<'src, 'b, P>(parser: P) -> impl Parser<'src, &'src str, Option<Spanned<Symbol>>, MyExtra<'src, 'b>>
where
    P: Parser<'src, &'src str, Option<Spanned<RawExpr>>, MyExtra<'src, 'b>>,
{
    parser.try_map_with(|ident_expr, e| {
        match ident_expr {
            Some(Spanned { inner: RawExpr::Ident(sym), span: _ }) => Ok(Some(spanned(sym, e))),
            None => Ok(None),
            other => Err(Rich::custom(e.span(), format!("expected an identifier, found '{:?}'", other))),
        }
    })
}

/// Parses a number literal and turns it into a peano Nat expression
fn nat_lit<'src, 'b>() -> impl Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>>
{
    let non_zero = 
        any()
        .filter(|c: &char| {
            c.to_digit(10).is_some_and(|d| d > 0)
        });
    let digit = 
        any()
        .filter(|c: &char| c.is_ascii_digit());

    choice((
        just("0")
            .map_with(|_, e| {
                RawExpr::num_lit(0, e.span(), e.state())
            }),
        non_zero
            .then(digit.repeated().collect::<String>())
            .try_map_with(|(a, b), extra| {
                let full_str = format!("{}{}", a, b);
                match full_str.parse::<u64>() {
                    Ok(val) => Ok(RawExpr::num_lit(val, extra.span(), extra.state())),
                    Err(_) => Err(Rich::custom(
                        extra.span(), 
                        format!("Number literals can't exceed {}, found '{}'", u64::MAX, full_str)
                    ))
                }
            })
    ))
}

/// Parses a number literal into a usize
fn num_lit<'src, 'b>() -> impl Parser<'src, &'src str, usize, MyExtra<'src, 'b>> {
    let non_zero = 
        any()
        .filter(|c: &char| {
            c.to_digit(10).is_some_and(|d| d > 0)
        });
    let digit = 
        any()
        .filter(|c: &char| c.is_ascii_digit());

    choice((
        just('0')
            .to_slice()
            .map(str::to_string),
        non_zero
            .then(digit.repeated().collect::<String>())
            .map(|(first_digit, rest)| format!("{first_digit}{rest}"))
    ))
    .try_map_with(|str, extra| {
        match str.parse::<usize>() {
            Ok(val) => Ok(val),
            Err(_) => Err(Rich::custom(
                extra.span(), 
                format!("Number literals can't exceed {}, found '{}'", usize::MAX, str)
            ))
        }
    })
}

fn vec_lit<'src, 'b, P>(exp: P) -> impl Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>> 
where
    P: Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>> + Clone
{
    just("vec!")
        .ignore_then(
            expr_list(exp, 1)
                .padded_by(filler())
                .delimited_by(just("["), just("]"))
        )
        .map(|items| RawExpr::Vec { items })
        .map_with(spanned)
}

fn list_lit<'src, 'b, P>(exp: P) -> impl Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>> 
where
    P: Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>> + Clone
{
    just("list!")
        .ignore_then(
            expr_list(exp, 1)
                .padded_by(filler())
                .delimited_by(just("["), just("]"))
        )
        .map(|items| RawExpr::List { items })
        .map_with(spanned)
}

fn universe<'src, 'b>() -> impl Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>> {
    just("Type")
        .ignore_then(
            num_lit()
                .padded_by(filler())
                .delimited_by(just("("), just(")"))
                .or_not()
        )
        .map(|ind| {
            RawExpr::Universe(UniId::new(ind.unwrap_or(0)))          
        })
        .map_with(spanned)
}

fn expr<'src: 'b, 'b>() -> impl Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>> + 'b + Clone {
    recursive(|exp| {

        /* Application */
        let appl_args = expr_list(exp.clone(), 1)
            .padded_by(filler())
            .delimited_by(just('('), just(')'));

        let item = choice((
            ident(),
            exp
                .clone()
                .padded_by(filler())
                .delimited_by(just('('), just(')')),
            match_expr(exp.clone()),
            lambda_expr(exp.clone()),
            nat_lit()
        ));

        let appl = item.foldl(
            appl_args.repeated(),
            |exp, args| {
                let span = exp.span.union(
                    args.last().expect("There must be at least 1").span
                );
                Spanned { inner: RawExpr::Application { exp: Box::new(exp), args }, span }
            }
        );

        /* Dependent type expressions */

        let pi = just("Fun")
            .ignore_then(
                anon_arg_list(exp.clone(), 2)
                .padded_by(filler())
                .delimited_by(just("("), just(")"))
                .map(|mut vec| {
                    let target = vec.pop().unwrap();
                    RawExpr::PiType { 
                        args: vec,
                        range: Box::new(
                            Spanned {
                                /* Hold your breath...  */
                                inner: target.inner.typ.inner,
                                span: target.inner.typ.span
                            }
                        )
                    }
                })
                .map_with(spanned)
            );

        let factor = choice((
            appl,
            pi,
            universe(),
            pair_expr(exp.clone()),
            vec_lit(exp.clone()),
            list_lit(exp.clone()),
            print_lit(exp.clone()),
            do_expr(exp.clone()),
        ))
        .boxed();

        /* Multiplication */

        let mul_op = just('*').to(BinOp::Mul);
        
        let term = factor.clone().foldl_with(
            mul_op.padded_by(filler()).then(factor).repeated(),
            |left, (operation, right), extra| {
                let span = left.span.union(right.span);
                RawExpr::binop(&operation, left, right, span, extra.state())
            }
        );

        /* Addition */
        let add_op = just('+').to(BinOp::Add);
        
        term.clone().foldl_with(
            add_op.padded_by(filler()).then(term).repeated(),
            |left, (operation, right), extra| {
                let span = left.span.union(right.span);
                RawExpr::binop(&operation, left, right, span, extra.state())
            }
        )
    })
}

fn pair_expr<'src, 'b, P>(exp: P) -> impl Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>>
where
    P: Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>> + Clone
{
    exp
        .clone()
        .then_ignore(just(",").padded_by(filler()))
        .then(exp.clone())
        .padded_by(filler())
        .delimited_by(just("("), just(")"))
        .map(|(fst, snd)| RawExpr::Pair { fst: Box::new(fst), snd: Box::new(snd) })
        .map_with(spanned)
}

fn expr_list<'src, 'b, P>(exp: P, min_size: usize) -> impl Parser<'src, &'src str, Vec<Spanned<RawExpr>>, MyExtra<'src, 'b>>
where
    P: Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>> + Clone
{
    exp
        .clone()
        .separated_by(just(',').padded_by(filler()))
        .at_least(min_size)
        .collect()
}

fn full_arg_list<'src, 'b, P>(exp: P, min_size: usize) -> impl Parser<'src, &'src str, Vec<Spanned<FullArg>>, MyExtra<'src, 'b>>
where
    P: Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>> + Clone
{
    let arg = 
        to_symbol(
            ident()
                .then_ignore(just(':').padded_by(filler()))
        )
        .then(exp.clone())
        .map(|(name, typ)| {
            FullArg { name, typ }
        })
        .map_with(spanned);
        
    arg
        .separated_by(just(",").padded_by(filler()))
        .at_least(min_size)
        .collect::<Vec<_>>()
}

fn anon_arg_list<'src, 'b, P>(exp: P, min_size: usize) -> impl Parser<'src, &'src str, Vec<Spanned<AnonArg>>, MyExtra<'src, 'b>>
where
    P: Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>> + Clone
{
    let arg = 
        to_option_symbol(
            ident()
                .then_ignore(just(':').padded_by(filler()))
                .or_not()
        )
        .then(exp.clone())
        .map(|(name, typ)| {
            AnonArg { name, typ }
        })
        .map_with(spanned);
        
    arg
        .separated_by(just(",").padded_by(filler()))
        .at_least(min_size)
        .collect::<Vec<_>>()
}

fn data_decl<'src: 'b, 'b>() -> impl Parser<'src, &'src str, Spanned<RawItem>, MyExtra<'src, 'b>> + 'b
{
    let exp = expr().boxed();

    let params = 
        full_arg_list(exp.clone(), 0)
        .padded_by(filler())
        .delimited_by(just("("), just(")"))
        .boxed();

    let indices = 
        expr_list(exp.clone(), 0)
        .padded_by(filler())
        .delimited_by(just("["), just("]"));

    let data_maker =
        to_symbol(ident())
        .then(
            anon_arg_list(exp.clone(), 0)
                .padded_by(filler())
                .delimited_by(just("("), just(")"))
                .or_not()
        )
        .then(
            just("->")
                .padded_by(filler())
                .ignore_then(exp.clone())
                .or_not()
        )
        .map_with(spanned);

    let branches = 
        data_maker
        .separated_by(just(",").padded_by(filler()))
        .collect::<Vec<_>>();

    just("data")
        .ignore_then(to_symbol(ident().padded_by(filler())))
        .then(params.or_not())
        .then(indices.or_not())
        .then_ignore(filler())
        .then(
            branches
                .or_not()
                .padded_by(filler())
                .delimited_by(just("{"), just("}"))
        )
        .map(|(((name, params), indices), branches)| {
            let makers = branches
                .unwrap_or(vec![])
                .into_iter()
                .map(|s| {
                    let ((name, args), target) = s.inner;
                    Spanned {
                        inner: DataMaker { 
                            name, 
                            args: args.unwrap_or(vec![]),
                            range: target
                        },
                        span: s.span
                    }
                })
                .collect::<Vec<_>>();

            RawItem::Data(
                DataDecl {
                    name, 
                    params: params.unwrap_or(vec![]),
                    indices: indices.unwrap_or(vec![]),
                    makers
                }
            )
        })
        .map_with(spanned)
}

fn let_bind<'src, 'b, P>(exp: P) -> impl Parser<'src, &'src str, Spanned<LetDecl>, MyExtra<'src, 'b>>
where
    P: Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>> + Clone
{
    let bind_ident = to_symbol(ident());

    just("let")
        .ignore_then(bind_ident.padded_by(filler()))
        .then(
            just(":")
            .padded_by(filler())
            .ignore_then(exp.clone())
            .or_not()
        )
        .then_ignore(just("=").padded_by(filler()))
        .then(exp.clone().padded_by(filler()))
        .then_ignore(just(";"))
        .map(|((name, typ), def)| {
            LetDecl { name, typ, def }
        })
        .map_with(spanned)
}

/* A bracket expression exists only in the grammar. It parses into a chain of Expr::Let variants  */
fn let_expr<'src, 'b, P>(exp: P) -> impl Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>>
where
    P: Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>> + Clone
{
    let_bind(exp.clone())
        .separated_by(filler())
        .collect::<Vec<_>>()
        .then(exp.clone().padded_by(filler()))
        .padded_by(filler())
        .delimited_by(just("{"), just("}"))
        .map(|(binds, body)| {
            binds
                .into_iter()
                .rev()
                .map(Box::new)
                .fold(body, |acc, bind| {
                    let span = &acc.span.union(bind.span);
                    with_span(
                        RawExpr::Let { bind, exp: Box::new(acc) },
                        span
                    )
                })
        })
}

fn fun_decl<'src: 'b, 'b>() -> impl Parser<'src, &'src str, Spanned<RawItem>, MyExtra<'src, 'b>> + 'b {
    let exp = expr().boxed();
    let fun_ident = to_symbol(ident());

    just("fun")
        .ignore_then(fun_ident.padded_by(filler()))
        .then(
            full_arg_list(exp.clone(), 1)
                .padded_by(filler())
                .delimited_by(just("("), just(")"))
        )
        .then_ignore(just("->").padded_by(filler()))
        .then(exp.clone().padded_by(filler()))
        .then(let_expr(exp.clone()))
        .map(|(((name, args), target), def)| {
            RawItem::Fun(FunDecl { name, args, range: target, body: def })
        })
        .map_with(spanned)
}

fn untyped_arg_list<'src, 'b, P>(exp: P, min_size: usize) -> impl Parser<'src, &'src str, Vec<Spanned<UntypedArg>>, MyExtra<'src, 'b>>
where
    P: Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>> + Clone
{
    let arg = 
        to_symbol(ident())
        .then(
            just(':')
                .padded_by(filler())
                .ignore_then(exp.clone())
                .or_not()
        )
        .map(|(name, typ)| {
            UntypedArg { name, typ }
        })
        .map_with(spanned);
        
    arg
        .separated_by(just(",").padded_by(filler()))
        .at_least(min_size)
        .collect::<Vec<_>>()
}

fn match_expr<'src, 'b, P>(exp: P) -> impl Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>>
where
    P: Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>> + Clone
{
    let branch_body = choice((exp.clone(), let_expr(exp.clone())))
        .map(|e| Some(e.inner))
        .map_with(spanned);

    let never = just("never!")
        .to(None)
        .map_with(spanned);

    let branch_val = choice((never, branch_body));

    let branch =
        to_symbol(ident())
        .then(
            untyped_arg_list(exp.clone(), 0)
            .delimited_by(
                just("(").padded_by(filler()), 
                just(")").padded_by(filler())
            )
            .or_not()
        )
        .then_ignore(just("=>").padded_by(filler()))
        .then(branch_val)
        .map(|((name, args), val)| {
            let transpose = val.inner.map(|inner| with_span(inner, &val.span));

            MatchBranch {
                name,
                args: args.unwrap_or(vec![]),
                body: transpose
            }
        })
        .map_with(spanned);

    just("match")
        .ignore_then(exp.clone().padded_by(filler()))
        .then(
            branch
            .separated_by(just(",").padded_by(filler()))
            .collect::<Vec<_>>()
            /* In case the list is empty */
            .padded_by(filler())
            .delimited_by(just("{"), just("}"))
        )
        .map(|(target, branches)| {
            RawExpr::Match {
                target: Box::new(target),
                branches
            }
        })
        .map_with(spanned)
}

fn lambda_expr<'src, 'b, P>(exp: P) -> impl Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>>
where
    P: Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>> + Clone
{
    full_arg_list(exp.clone(), 1)
        .padded_by(filler())
        .delimited_by(just("|"), just("|"))
        .then_ignore(filler())
        .then(
            just("->")
            .padded_by(filler())
            .ignore_then(
                exp.clone().padded_by(filler())
            ).or_not()
        )
        .then(let_expr(exp.clone()))
        .map(|((args, target), body)| {
            RawExpr::Lambda { args, range: target.map(Box::new), body: Box::new(body) }
        })
        .map_with(spanned)
}

fn print_lit<'src, 'b, P>(exp: P) -> impl Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>>
where
    P: Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>> + Clone
{
    just("print!")
        .ignore_then(
            exp.padded_by(filler())
                .delimited_by(just("("), just(")"))
        )
        .map(|e| RawExpr::Print(Box::new(e)))
        .map_with(spanned)
}

fn do_expr<'src, 'b, P>(exp: P) -> impl Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>>
where
    P: Parser<'src, &'src str, Spanned<RawExpr>, MyExtra<'src, 'b>> + Clone
{
    let do_bind = just("let")
        .ignore_then(to_symbol(ident()).padded_by(filler()))
        .then(
            just(":")
                .padded_by(filler())
                .ignore_then(exp.clone().padded_by(filler()))
                .or_not()
        )
        .then_ignore(just("<-").padded_by(filler()))
        .then(exp.clone().padded_by(filler()))
        .then_ignore(just(";"))
        .map(|((name, typ), expr)| DoStmt::Bind { name, typ, expr })
        .map_with(spanned);

    let do_let = let_bind(exp.clone())
        .map(|decl| Spanned { inner: DoStmt::Let(decl.inner), span: decl.span });

    let do_action = exp
        .clone()
        .padded_by(filler())
        .then_ignore(just(";"))
        .map(DoStmt::Action)
        .map_with(spanned);

    let do_stmt = choice((do_bind, do_let, do_action));

    just("do")
        .ignore_then(filler())
        .ignore_then(
            do_stmt
                .padded_by(filler())
                .repeated()
                .collect::<Vec<_>>()
                .then(exp.padded_by(filler()).or_not())
                .padded_by(filler())
                .delimited_by(just("{"), just("}"))
        )
        .map(|(stmts, ret)| RawExpr::Do {
            stmts,
            ret: ret.map(Box::new),
        })
        .map_with(spanned)
}

fn import_decl<'src, 'b>() -> impl Parser<'src, &'src str, Spanned<RawItem>, MyExtra<'src, 'b>> {
    let path_str = none_of("\"\n\r")
        .repeated()
        .at_least(1)
        .collect::<String>()
        .delimited_by(just('"'), just('"'))
        .map_with(spanned);

    just("import")
        .ignore_then(filler())
        .ignore_then(path_str)
        .then_ignore(filler())
        .then_ignore(just(';'))
        .map(RawItem::Import)
        .map_with(spanned)
}

pub fn decl<'src: 'b, 'b>() -> impl Parser<'src, &'src str, Spanned<RawItem>, MyExtra<'src, 'b>> + 'b {
    let exp = expr().boxed();

    choice((
        import_decl(),
        let_bind(exp.clone())
            .map(|bind| Spanned { inner: RawItem::Let(bind.inner), span: bind.span }),
        data_decl(),
        fun_decl(),
        exp.map(|e| Spanned { inner: RawItem::Expr(e.inner), span: e.span })
    ))
}

pub fn main_program<'src: 'b, 'b>() -> impl Parser<'src, &'src str, Spanned<RawAst>, MyExtra<'src, 'b>> + 'b {
    decl()
        .padded_by(filler())
        .repeated()
        .collect::<Vec<_>>()
        .map(|declarations| {
            RawAst { items: declarations }
        })
        .map_with(spanned)
}

#[cfg(test)]
#[path = "./tests.rs"]
mod tests;