/*
CURRENT GRAMMAR:
Written in EBNF and regex (between '\' slashes)

num_lit       = \0 | [1-9]+[0-9]*\
ident         = \[a-zA-Z_][a-zA-Z_0-9]*\  .
factor        = item , { appl_args } | pi_type | sigma_type .
term          = factor { , "*" , factor } .
expr          = term { , "+" , term } .
item          = ident | "(" , expr , ")" | pair | match_expr | lambda_expr | num_lit.
pair          = "(" , expr , "," , expr , ")"
appl_args     = "(" , arg_list , ")" .
expr_list     = expr , { "," , expr } .

sigma_type    = "Pair" , "(" , sigma_args , ")" .
sigma_args    = [ ident , ":" , ] expr , "," , expr .

pi_type       = "Pi" , "(" , anon_args , ")" .
anon_arg      = [ ident , ":" , ] expr .
anon_args     = pi_arg , "," , pi_arg , { "," , pi_arg } .

data_decl     = "data" , ident , params , indices , "{" , data_makers , "}" .
params        = [ "(" , [ full_args ] , ")" ] .
full_args     = ident , ":" , expr { , "," ident , ":" , expr } .
indices       = [ "[" , [ expr_list ] , "]" ] .
data_makers   = "" | data_maker , { "," , data_maker } .
maker_args    = [ anon_arg ] { , "," , anon_arg } .
data_maker    = ident , maker_args [, "->" , expr ] .

bind_ident    = ident .
/* let_bind is used to parse both "Let declarations" and "Let expressions"  */
let_bind      = "let" , bind_ident [ , ":" , expr ] , "=" , expr , ";" .

fun_ident     = ident .
fun_decl      = "fun" , fun_ident , "(" , full_args , ")" , "->" , expr , "{" , bracket_expr , "}" .

/* bracket_expr in the grammar parses into an Expr::Let which is different from LetDecl */
bracket_expr  = { let_bind } , expr

match_expr    = "match" , expr , "{ " [ , match_branch { , "," , match_branch } , ] "}" .
untyped_args  = [ ident [ , ":" , expr ] ] { , "," , ident [ , ":" , expr ] } .
match_branch  = ident , [ "(" , untyped_args , ")" ] , "=>" , match_val .
match_val     = expr | "{" , bracket_expr , "}"

lambda_expr  = "|" , full_args , "|" , [ "->" , expr , ] "{" , bracket_expr , "}" .

decl         = let_bind | data_decl | fun_decl | expr .
program      = { decl } .

TODO:
Add negative tests.
*/

pub mod errors;
pub mod ast;

use chumsky::{Parser, error::Rich, extra::{SimpleState}, prelude::*, span::Span};

use ast::*;
use crate::common::interner::{Interner, Symbol};

type MyExtra<'a> = extra::Full<Rich<'a, char>, SimpleState<Interner>, ()>;

// Note that "Type" is allowed at the syntactic level, because 'Type' is a valid value-expression
// Remember to check for mistakes such as Type(arg1) during semantic pass
const FORBID_IDENT: [&str; 6] = ["let", "data", "fun", "Fun", "Pair", "match"];

fn ident<'src>() -> impl Parser<'src, &'src str, Spanned<Expr>, MyExtra<'src>> {
    let letter = any().filter(|c: &char| c.is_ascii_alphabetic() || *c == '_');
    let digit = any().filter(|c: &char| c.is_ascii_digit());

    letter
        .then(letter.or(digit).repeated())
        .to_slice()
        .try_map(|s: &str, span| {
            if FORBID_IDENT.contains(&s) {
                Err(Rich::custom(span, format!("'{}' is reserved and can't be used as an identifier", s)))
            }
            else {
                Ok(s)
            }
        })
        .try_map_with(|s: &'src str, e| {
            let interner: &mut SimpleState<Interner> = e.state();
            let sym = interner.get_or_intern(s);
            Ok(Expr::Ident(sym))
        })
        .map_with(spanned)
}

// To be used only on parsers that output Expr::Ident
fn to_symbol<'src, P>(parser: P) -> impl Parser<'src, &'src str, Spanned<Symbol>, MyExtra<'src>>
where
    P: Parser<'src, &'src str, Spanned<Expr>, MyExtra<'src>>,
{
    parser.try_map_with(|ident_expr, e| {
        match ident_expr.inner {
            Expr::Ident(sym) => Ok(spanned(sym, e)),
            other => Err(Rich::custom(e.span(), format!("expected an identifier, found '{:?}'", other))),
        }
    })
}

// To be used only on parsers that output None/Some(Expr::Ident)
fn to_option_symbol<'src, P>(parser: P) -> impl Parser<'src, &'src str, Option<Spanned<Symbol>>, MyExtra<'src>>
where
    P: Parser<'src, &'src str, Option<Spanned<Expr>>, MyExtra<'src>>,
{
    parser.try_map_with(|ident_expr, e| {
        match ident_expr {
            Some(Spanned { inner: Expr::Ident(sym), span: _ }) => Ok(Some(spanned(sym, e))),
            None => Ok(None),
            other => Err(Rich::custom(e.span(), format!("expected an identifier, found '{:?}'", other))),
        }
    })
}

fn num_lit<'src>() -> impl Parser<'src, &'src str, Spanned<Expr>, MyExtra<'src>>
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
            .to(Expr::NumLit(0)),
        non_zero
            .then(digit.repeated().collect::<String>())
            .try_map(|(a, b), span| {
                let full_str = format!("{}{}", a, b);
                match full_str.parse::<u64>() {
                    Ok(val) => Ok(Expr::NumLit(val)),
                    Err(_) => Err(Rich::custom(
                        span, 
                        format!("Number literals can't exceed {}, found '{}'", u64::MAX, full_str)
                    ))
                }
            })
    ))
    .map_with(spanned)
}

fn expr<'src>() -> impl Parser<'src, &'src str, Spanned<Expr>, MyExtra<'src>> {
    recursive(|exp| {

        /* Number literal */
        let num = num_lit();

        /* Application */
        let appl_args = expr_list(exp.clone(), 1)
            .padded()
            .delimited_by(just('('), just(')'))
            .padded();

        let item = choice((
            ident(),
            exp
                .clone()
                .padded()
                .delimited_by(just('('), just(')')),
            pair_expr(exp.clone()),
            match_expr(exp.clone()),
            lambda_expr(exp.clone()),
            num
        ))
        .padded();

        let appl = item.foldl(
            appl_args.repeated(),
            |exp, args| {
                let span = exp.span.union(
                    args.last().expect("There must be at least 1").span
                );
                Spanned { inner: Expr::Application { exp: Box::new(exp), args }, span }
            }
        );

        /* Dependent type expressions */
        let sigma = just("Pair")
            .padded()
            .ignore_then(
                sigma_arg_list(exp.clone())
                .delimited_by(just("("), just(")"))
            );

        let pi = just("Fun")
            .padded()
            .ignore_then(
                anon_arg_list(exp.clone(), 2)
                .delimited_by(just("("), just(")"))
                .map(|mut vec| {
                    let target = vec.pop().unwrap();
                    Expr::PiType { 
                        args: vec,
                        target: Box::new(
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
                sigma, 
                pi
            ))
            .boxed();

        /* Multiplication */

        let mul_op = just('*').to(BinOp::Mul);
        
        let term = factor.clone().foldl(
            mul_op.padded().then(factor).repeated(),
            |left, (operation, right)| {
                let span = left.span.union(right.span);
                Spanned {
                    inner: Expr::BinOp {
                        operation,
                        left: Box::new(left),
                        right: Box::new(right),
                    },
                    span
                }
            }
        );

        /* Addition */
        let add_op = just('+').to(BinOp::Add);
        
        let sum = term.clone().foldl(
            add_op.padded().then(term).repeated(),
            |left, (operation, right)| {
                let span = left.span.union(right.span);
                Spanned {
                    inner: Expr::BinOp {
                        operation,
                        left: Box::new(left),
                        right: Box::new(right),
                    },
                    span
                }
            }
        );

        sum.boxed()
    })
}

fn pair_expr<'src, P>(exp: P) -> impl Parser<'src, &'src str, Spanned<Expr>, MyExtra<'src>>
where
    P: Parser<'src, &'src str, Spanned<Expr>, MyExtra<'src>> + Clone
{
    exp
        .clone()
        .then_ignore(just(",").padded())
        .then(exp.clone())
        .padded()
        .delimited_by(just("("), just(")"))
        .map(|(fst, snd)| Expr::Pair { fst: Box::new(fst), snd: Box::new(snd) })
        .map_with(spanned)
}

fn expr_list<'src, P>(exp: P, min_size: usize) -> impl Parser<'src, &'src str, Vec<Spanned<Expr>>, MyExtra<'src>>
where
    P: Parser<'src, &'src str, Spanned<Expr>, MyExtra<'src>> + Clone
{
    exp
        .clone()
        .padded()
        .separated_by(just(','))
        .at_least(min_size)
        .collect()
}

fn sigma_arg_list<'src, P>(exp: P) -> impl Parser<'src, &'src str, Spanned<Expr>, MyExtra<'src>>
where
    P: Parser<'src, &'src str, Spanned<Expr>, MyExtra<'src>> + Clone
{
    let name = 
        to_option_symbol(
            ident()
            .padded()
            .then_ignore(just(':').padded())
            .or_not()
        );
    
    let arg = name
        .then(exp.clone())
        .map(|(name, typ)| AnonArg { name, typ })
        .map_with(spanned);

    arg
        .then_ignore(just(',').padded())
        .then(exp.clone())
        .map(|(arg, target)| {
            Expr::SigmaType { arg: Box::new(arg), target: Box::new(target) }
        })
        .map_with(spanned)
}

fn full_arg_list<'src, P>(exp: P, min_size: usize) -> impl Parser<'src, &'src str, Vec<Spanned<FullArg>>, MyExtra<'src>>
where
    P: Parser<'src, &'src str, Spanned<Expr>, MyExtra<'src>> + Clone
{
    let arg = 
        to_symbol(
            ident()
            .padded()
            .then_ignore(just(':').padded())
        )
        .then(exp.clone())
        .map(|(name, typ)| {
            FullArg { name, typ }
        })
        .map_with(spanned);
        
    arg
        .separated_by(just(","))
        .at_least(min_size)
        .collect::<Vec<_>>()
}

fn anon_arg_list<'src, P>(exp: P, min_size: usize) -> impl Parser<'src, &'src str, Vec<Spanned<AnonArg>>, MyExtra<'src>>
where
    P: Parser<'src, &'src str, Spanned<Expr>, MyExtra<'src>> + Clone
{
    let arg = 
        to_option_symbol(
            ident()
            .padded()
            .then_ignore(just(':').padded())
            .or_not()
        )
        .then(exp.clone())
        .map(|(name, typ)| {
            AnonArg { name, typ }
        })
        .map_with(spanned);
        
    arg
        .separated_by(just(","))
        .at_least(min_size)
        .collect::<Vec<_>>()
}

fn data_decl<'src>() -> impl Parser<'src, &'src str, Spanned<Decl>, MyExtra<'src>>
{
    let exp = expr().boxed();

    let params = 
        full_arg_list(exp.clone(), 0)
        .delimited_by(just("("), just(")"))
        .padded()
        .boxed();

    let indices = 
        expr_list(exp.clone(), 0)
        .delimited_by(just("["), just("]"))
        .padded();

    let data_maker =
        to_symbol(ident().padded())
        .then(
            anon_arg_list(exp.clone(), 0)
            .delimited_by(just("("), just(")"))
            .padded()
            .or_not()
        )
        .then(
            just("->")
            .padded()
            .ignore_then(exp.clone())
            .or_not()
        )
        .map_with(spanned);

    let branches = 
        data_maker
        .separated_by(just(",").padded())
        .collect::<Vec<_>>();

    just("data")
        .ignore_then(to_symbol(ident().padded()))
        .then(params.or_not())
        .then(indices.or_not())
        .then(
            branches
            .or_not()
            .padded()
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
                            target
                        },
                        span: s.span
                    }
                })
                .collect::<Vec<_>>();

            Decl::Data(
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

fn let_bind<'src, P>(exp: P) -> impl Parser<'src, &'src str, Spanned<LetDecl>, MyExtra<'src>>
where
    P: Parser<'src, &'src str, Spanned<Expr>, MyExtra<'src>> + Clone
{
    let bind_ident = to_symbol(ident());

    just("let")
        .ignore_then(bind_ident.padded())
        .then(
            just(":")
            .padded()
            .ignore_then(exp.clone())
            .or_not()
        )
        .then_ignore(just("=").padded())
        .then(exp.clone())
        .then_ignore(just(";").padded())
        .map(|((name, typ), def)| {
            LetDecl { name, typ, def }
        })
        .map_with(spanned)
}

/* A bracket expression exists only in the grammar. It parses into a chain of Expr::Let variants  */
fn bracket_expr<'src, P>(exp: P) -> impl Parser<'src, &'src str, Spanned<Expr>, MyExtra<'src>>
where
    P: Parser<'src, &'src str, Spanned<Expr>, MyExtra<'src>> + Clone
{
    let_bind(exp.clone())
        .padded()
        .repeated()
        .collect::<Vec<_>>()
        .then(exp.clone().padded())
        .delimited_by(just("{"), just("}"))
        .padded()
        .map(|(binds, body)| {
            binds
                .into_iter()
                .rev()
                .map(Box::new)
                .fold(body, |acc, bind| {
                    let span = &acc.span.union(bind.span);
                    with_span(
                        Expr::Let { bind, exp: Box::new(acc) },
                        span
                    )
                })
        })
}

fn fun_decl<'src>() -> impl Parser<'src, &'src str, Spanned<Decl>, MyExtra<'src>> {
    let exp = expr().boxed();
    let fun_ident = to_symbol(ident());

    just("fun")
        .ignore_then(fun_ident.padded())
        .then(
            full_arg_list(exp.clone(), 1)
            .delimited_by(just("("), just(")"))
            .padded()
        )
        .then_ignore(just("->").padded())
        .then(exp.clone())
        .then(bracket_expr(exp.clone()))
        .map(|(((name, args), target), def)| {
            Decl::Fun(FunDecl { name, args, target, body: def })
        })
        .map_with(spanned)
}

fn untyped_arg_list<'src, P>(exp: P, min_size: usize) -> impl Parser<'src, &'src str, Vec<Spanned<UntypedArg>>, MyExtra<'src>>
where
    P: Parser<'src, &'src str, Spanned<Expr>, MyExtra<'src>> + Clone
{
    let arg = 
        to_symbol(ident())
        .padded()
        .then(
            just(':')
            .padded()
            .ignore_then(exp.clone())
            .or_not()
        )
        .map(|(name, typ)| {
            UntypedArg { name, typ }
        })
        .map_with(spanned);
        
    arg
        .separated_by(just(","))
        .at_least(min_size)
        .collect::<Vec<_>>()
}

fn match_expr<'src, P>(exp: P) -> impl Parser<'src, &'src str, Spanned<Expr>, MyExtra<'src>>
where
    P: Parser<'src, &'src str, Spanned<Expr>, MyExtra<'src>> + Clone
{
    let match_val = choice((
            exp
                .clone()
                .padded(),
            bracket_expr(exp.clone())
        ));

    let branch =
        to_symbol(ident())
        .padded()
        .then(
            untyped_arg_list(exp.clone(), 0)
            .delimited_by(just("("), just(")"))
            .padded()
            .or_not()
        )
        .then_ignore(just("=>").padded())
        .then(match_val)
        .map(|((name, args), val)| {
            MatchBranch {
                name,
                args: args.unwrap_or(vec![]),
                body: val
            }
        })
        .map_with(spanned);

    just("match")
        .ignore_then(exp.clone().padded())
        .then(
            branch
            .padded()
            .separated_by(just(","))
            .collect::<Vec<_>>()
            .delimited_by(just("{"), just("}"))
        )
        .map(|(target, branches)| {
            Expr::Match {
                target: Box::new(target),
                branches: branches
            }
        })
        .map_with(spanned)
}

fn lambda_expr<'src, P>(exp: P) -> impl Parser<'src, &'src str, Spanned<Expr>, MyExtra<'src>>
where
    P: Parser<'src, &'src str, Spanned<Expr>, MyExtra<'src>> + Clone
{
    full_arg_list(exp.clone(), 1)
        .delimited_by(just("|"), just("|"))
        .then(
            just("->")
            .padded()
            .ignore_then(
                exp.clone().padded()
            ).or_not()
        )
        .then(bracket_expr(exp.clone()))
        .map(|((args, target), body)| {
            Expr::Lambda { args, target: target.map(Box::new), body: Box::new(body) }
        })
        .map_with(spanned)
}

fn main_program<'src>() -> impl Parser<'src, &'src str, Spanned<Program>, MyExtra<'src>> {
    let exp = expr().boxed();

    let decl = choice((
        let_bind(exp.clone())
            .map(|bind| Spanned { inner: Decl::Let(bind.inner), span: bind.span }),
        data_decl(),
        fun_decl(),
        exp.map(|e| Spanned { inner: Decl::Expr(e.inner), span: e.span })
    )).boxed();

    decl
        .padded()
        .repeated()
        .collect::<Vec<_>>()
        .map(|declarations| {
            Program { declarations }
        })
        .map_with(spanned)
}

#[cfg(test)]
mod test {
    use std::assert_matches;
    use super::*;
    use test_case::test_case;

    fn prepare_state() -> SimpleState<Interner> {
        let interner = Interner::default();
        SimpleState::<Interner>::from(interner)
    }

    fn assert_ident(exp: &Expr, string: &str, state: &mut SimpleState<Interner>) {
        match exp {
            Expr::Ident(symbol) => {
                assert_eq!(state.resolve(&symbol), string, "Expected identifier '{}'", string)
            },
            _ => panic!("Expected identifier '{string}', got {:?}", exp)
        }
    }

    fn assert_num(exp: &Expr, expected: u64) {
        match exp {
            Expr::NumLit(val) => {
                assert_eq!(*val, expected, "Expected number {}", expected)
            },
            _ => panic!("Expected number '{expected}', got {:?}", exp)
        }
    }

    #[test_case("abc123")]
    #[test_case("snake_case")]
    #[test_case("_underscore_start")]
    fn parse_ident_returns_ok(input: &str) {
        let mut state = prepare_state();
        let result = ident().parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());
        assert_matches!(*result.unwrap(), Expr::Ident(_));
    }

    #[test_case("  abc123")]
    #[test_case("-snake_case")]
    #[test_case("_under scor e_start")]
    fn parse_ident_has_errors(input: &str) {
        let mut state = prepare_state();
        let result = ident().parse_with_state(input, &mut state);

        assert!(result.has_errors());
        assert!(!result.has_output());
    }

    #[test]
    fn parse_expr_returns_ident() {
        let mut state = prepare_state();
        let e = "some_ident";
        let result = expr().parse_with_state(e, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());
        assert_eq!(*result.unwrap(), Expr::Ident(state.get_or_intern(e)));
    }

    #[test_case("fun_name()"   ; "v1")]
    #[test_case("fun_name()()" ; "v2")]
    #[test_case("(fun_name)()" ; "v3")]
    fn parse_expr_application_0_arg_fails(e: &str) {
        let mut state = prepare_state();
        let result = expr().parse_with_state(e, &mut state);

        assert!(result.has_errors());
        assert!(!result.has_output());
    }

    #[test_case("fun_name(arg1,arg2,arg3)"          ; "ver1")]
    #[test_case("fun_name  (arg1   , arg2  ,arg3  )"; "ver2")]
    #[test_case("fun_name  (  arg1  ,arg2 , arg3)"  ; "ver3")]
    #[test_case("fun_name  (  arg1,arg2,arg3  )"    ; "ver4")]
    #[test_case("fun_name  (  arg1  , arg2 ,arg3 )" ; "ver5")]
    #[test_case("fun_name  (  arg1  , arg2, arg3)"  ; "ver6")]
    fn parse_expr_returns_ident_application(e: &str) {
        let mut state = prepare_state();
        let result = expr().parse_with_state(e, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());

        match result.unwrap().inner {
            Expr::Application { exp, args } => {
                assert_ident(&exp, "fun_name", &mut state);
                
                for i in 1..=3 {
                    let arg_name = format!("arg{i}");
                    assert_ident(&args[i-1], &arg_name, &mut state);
                }
            }
            _ => panic!("Expected application expression")
        };
    }

    #[test]
    fn parse_pair_with_application_v1() {
        let e = "fun_name  ((arg1, arg2) , arg3)";

        let mut state = prepare_state();
        let result = expr().parse_with_state(e, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());

        let Expr::Application { exp, args } = result.unwrap().inner else {
            panic!();
        };
        assert_ident(&exp.inner, "fun_name", &mut state);
        assert_eq!(args.len(), 2);
        let Expr::Pair { fst, snd } = &args[0].inner else {
            panic!();
        };
        assert_ident(fst.as_ref(), "arg1", &mut state);
        assert_ident(snd.as_ref(), "arg2", &mut state);
        assert_ident(&args[1].inner, "arg3", &mut state);
    }

    #[test]
    fn parse_pair_with_application_v2() {
        let e = "fun_name  ((arg1, arg2))";

        let mut state = prepare_state();
        let result = expr().parse_with_state(e, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());

        let Expr::Application { exp, args } = result.unwrap().inner else {
            panic!();
        };
        assert_ident(&exp.inner, "fun_name", &mut state);
        assert_eq!(args.len(), 1);
        let Expr::Pair { fst, snd } = &args[0].inner else {
            panic!();
        };
        assert_ident(fst.as_ref(), "arg1", &mut state);
        assert_ident(snd.as_ref(), "arg2", &mut state);
    }

    #[test]
    fn parse_pair_with_application_v3() {
        let e = "(a, b)  (c, d)";

        let mut state = prepare_state();
        let result = expr().parse_with_state(e, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());

        let Expr::Application { exp, args } = result.unwrap().inner else {
            panic!();
        };
        {
            let Expr::Pair { fst, snd } = exp.inner else {
                panic!();
            };
            assert_ident(&fst.inner, "a", &mut state);
            assert_ident(&snd.inner, "b", &mut state);
        }
        assert_eq!(args.len(), 2);
        assert_ident(&args[0].inner, "c", &mut state);
        assert_ident(&args[1].inner, "d", &mut state);
    }

    #[test]
    fn parse_pair_with_application_v4_should_fail() {
        let e = "(a, b, c)(a)";

        let mut state = prepare_state();
        let result = expr().parse_with_state(e, &mut state);

        assert!(result.has_errors());
        assert!(!result.has_output());
    }

    #[test]
    fn parse_pair_with_application_v5() {
        let e = "(a, b)(c, d)(e, f, g)";

        let mut state = prepare_state();
        let result = expr().parse_with_state(e, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());

        let Expr::Application { exp, args } = result.unwrap().inner else {
            panic!();
        };
        {
            let Expr::Application { exp, args } = exp.inner else {
                panic!();
            };
            let Expr::Pair { fst, snd } = exp.inner else {
                panic!();
            };
            assert_ident(&fst.inner, "a", &mut state);
            assert_ident(&snd.inner, "b", &mut state);

            assert_eq!(args.len(), 2);
            assert_ident(&args[0].inner, "c", &mut state);
            assert_ident(&args[1].inner, "d", &mut state);
        }
        assert_eq!(args.len(), 3);
        assert_ident(&args[0].inner, "e", &mut state);
        assert_ident(&args[1].inner, "f", &mut state);
        assert_ident(&args[2].inner, "g", &mut state);
    }

    #[test]
    fn parse_pair_with_application_v6() {
        let e = "(a, b)((c, d)(e, f))";

        let mut state = prepare_state();
        let result = expr().parse_with_state(e, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());

        let Expr::Application { exp, args } = result.unwrap().inner else {
            panic!();
        };
        {
            assert_eq!(args.len(), 1);
            let Expr::Application { exp, args } = &args[0].inner else {
                panic!();
            };
            let Expr::Pair { fst, snd } = &exp.inner else {
                panic!();
            };
            assert_ident(&fst.inner, "c", &mut state);
            assert_ident(&snd.inner, "d", &mut state);

            assert_eq!(args.len(), 2);
            assert_ident(&args[0].inner, "e", &mut state);
            assert_ident(&args[1].inner, "f", &mut state);
        }
        let Expr::Pair { fst, snd } = &exp.inner else {
            panic!();
        };
        assert_ident(&fst.inner, "a", &mut state);
        assert_ident(&snd.inner, "b", &mut state);
    }

    #[test]
    fn parse_nested_application_1() {
        let input = "(fun_name(arg1, arg2))(inner_fun (arg3,arg4,arg5))";
        let mut state = prepare_state();
        let result = expr().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        assert!(result.has_output());
        let output = result.unwrap();

        // (fun_name(arg1, arg2)) is the caller
        let Expr::Application { exp: outer_exp, args: outer_args } = output.inner else { 
            panic!();
        };
        
        {
            // fun_name is the caller
            let Expr::Application { exp: left_exp, args: left_args } = outer_exp.inner else { 
                panic!();
            };
            assert_ident(&left_exp, "fun_name", &mut state);
            assert_ident(&left_args[0], "arg1", &mut state);
            assert_ident(&left_args[1], "arg2", &mut state);
            assert_eq!(left_args.len(), 2);
        }

        // inner_fun is the caller
        assert_eq!(outer_args.len(), 1);
        let Expr::Application { exp: right_exp, args: right_args } = &outer_args[0].inner else { 
            panic!();
        };
        
        assert_ident(&right_exp, "inner_fun", &mut state);
        assert_ident(&right_args[0], "arg3", &mut state);
        assert_ident(&right_args[1], "arg4", &mut state);
        assert_ident(&right_args[2], "arg5", &mut state);
        assert_eq!(right_args.len(), 3);
    }

    #[test]
    fn parse_nested_application_2() {
        let input = "fun_name(arg1, arg2)(inner_fun (arg3,arg4,arg5))";
        let mut state = prepare_state();
        let result = expr().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        assert!(result.has_output());
        let output = result.unwrap();

        // fun_name(arg1, arg2) is the caller
        let Expr::Application { exp: outer_exp, args: outer_args } = output.inner else { 
            panic!();
        };
        
        {
            // fun_name is the caller
            let Expr::Application { exp: left_exp, args: left_args } = outer_exp.inner else { 
                panic!();
            };
            assert_ident(&left_exp, "fun_name", &mut state);
            assert_ident(&left_args[0], "arg1", &mut state);
            assert_ident(&left_args[1], "arg2", &mut state);
            assert_eq!(left_args.len(), 2);
        }

        // inner_fun is the caller
        assert_eq!(outer_args.len(), 1);
        let Expr::Application { exp: right_exp, args: right_args } = &outer_args[0].inner else { 
            panic!();
        };
        
        assert_ident(&right_exp, "inner_fun", &mut state);
        assert_ident(&right_args[0], "arg3", &mut state);
        assert_ident(&right_args[1], "arg4", &mut state);
        assert_ident(&right_args[2], "arg5", &mut state);
        assert_eq!(right_args.len(), 3);
    }

    #[test]
    fn parse_left_assoc_application() {
        let input = "fun_name(arg1, arg2)(arg3)";
        let mut state = prepare_state();
        let result = expr().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        assert!(result.has_output());
        let output = result.unwrap();

        let Expr::Application { exp: outer_exp, args: outer_args } = output.inner else { 
            panic!();
        };
        
        {
            let Expr::Application { exp: inner_exp, args: inner_args } = outer_exp.inner else { 
                panic!();
            };
            assert_ident(&inner_exp, "fun_name", &mut state);
            assert_ident(&inner_args[0], "arg1", &mut state);
            assert_ident(&inner_args[1], "arg2", &mut state);
            assert_eq!(inner_args.len(), 2);
        }

        assert_eq!(outer_args.len(), 1);
        assert_ident(&outer_args[0], "arg3", &mut state);
    }

    #[test]
    fn parse_nested_left_assoc_application() {
        let input = "((fun_name(arg1, arg2)(arg2)))(arg5)  (arg4)";
        let mut state = prepare_state();
        let result = expr().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        assert!(result.has_output());
        let output = result.unwrap();

        // apply (arg4)
        let Expr::Application { exp: exp4, args: args4 } = output.inner else { 
            panic!();
        };
        assert_eq!(args4.len(), 1);
        assert_ident(&args4[0], "arg4", &mut state);

        // apply (arg5)
        let Expr::Application { exp: exp3, args: args3 } = exp4.inner else { 
            panic!();
        };
        assert_eq!(args3.len(), 1);
        assert_ident(&args3[0], "arg5", &mut state);

        // apply (arg2)
        let Expr::Application { exp: exp2, args: args2 } = exp3.inner else { 
            panic!();
        };
        assert_eq!(args2.len(), 1);
        assert_ident(&args2[0], "arg2", &mut state);

        // apply (arg1, arg2) to fun_name
        let Expr::Application { exp: exp1, args: args1 } = exp2.inner else { 
            panic!();
        };
        assert_ident(&exp1, "fun_name", &mut state);
        assert_ident(&args1[0], "arg1", &mut state);
        assert_ident(&args1[1], "arg2", &mut state);
        assert_eq!(args1.len(), 2);
    }

    #[test_case("Pair(n: Nat, Vec(Bool, n))"    ; "v1")]
    #[test_case("Pair( n : Nat, Vec(Bool, n))"  ; "v2")]
    #[test_case("Pair(n  :Nat,Vec  ( Bool,n) )" ; "v3")]
    fn parse_expr_sigma_type_should_return_ok(input: &str) {
        let mut state = prepare_state();
        let result = expr().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        assert!(result.has_output());
        let output = result.unwrap();

        let Expr::SigmaType { arg, target } = output.inner else {
            panic!("Expected SigmaType");
        };

        let AnonArg { name, typ } = arg.inner;
        assert_eq!(state.resolve(&name.unwrap()), "n");
        let Expr::Ident(arg_type) = typ.inner else {
            panic!("Expected ident");
        };
        assert_eq!(state.resolve(&arg_type), "Nat");

        let Expr::Application { exp, args } = target.inner else {
            panic!("Expected application");
        };
        let Expr::Ident(vec) = exp.inner else {
            panic!("Expected ident");
        };
        let Expr::Ident(bol) = args[0].inner else {
            panic!("Expected ident");
        };
        let Expr::Ident(n) = args[1].inner else {
            panic!("Expected ident");
        };
        assert_eq!(state.resolve(&vec), "Vec");
        assert_eq!(state.resolve(&bol), "Bool");
        assert_eq!(state.resolve(&n), "n");
    }

    #[test_case("Fun(E: Type, n: Nat, Vec(E, n))"      ; "v1")]
    #[test_case("Fun( E:Type,n : Nat, Vec(E, n))"      ; "v2")]
    #[test_case("Fun( E :Type  ,n  :Nat,Vec  ( E,n) )" ; "v3")]
    #[test_case("Fun ( E :  Type  ,  n  :  Nat ,  Vec  ( E , n ) )" ; "v4")]
    fn parse_expr_pi_type_should_return_ok(input: &str) {
        let mut state = prepare_state();
        let result = expr().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        assert!(result.has_output());
        let output = result.unwrap();

        let Expr::PiType { args, target } = output.inner else {
            panic!("Expected PiType");
        };

        assert_eq!(args.len(), 2);
        let named_args = vec![("E", "Type"), ("n", "Nat")];
        for i in 0..=1 {
            let AnonArg { name, typ } = &args[i].inner;

            assert_eq!(state.resolve(&name.unwrap()), named_args[i].0);
            let Expr::Ident(arg_type) = typ.inner else {
                panic!("Expected ident");
            };
            assert_eq!(state.resolve(&arg_type), named_args[i].1);
        }

        let Expr::Application { exp, args } = target.inner else {
            panic!("Expected application");
        };
        let Expr::Ident(vec) = exp.inner else {
            panic!("Expected ident");
        };
        let Expr::Ident(bol) = args[0].inner else {
            panic!("Expected ident");
        };
        let Expr::Ident(n) = args[1].inner else {
            panic!("Expected ident");
        };
        assert_eq!(state.resolve(&vec), "Vec");
        assert_eq!(state.resolve(&bol), "E");
        assert_eq!(state.resolve(&n), "n");
    }

    #[test]
    fn parse_data_decl_vec() {
        let inputs = vec![
            "data Vec(E:Type)[Nat] {
                vnil->Vec(E,zero),
                vcons(n:Nat,E,Vec(E,n))->Vec(E,S(n))
            }",
            "data Vec  (  E : Type ) [ Nat ] {
                vnil -> Vec ( E, zero ),
                vcons ( n : Nat , E , Vec( E , n ) ) -> Vec ( E , S ( n ) )
            }"
        ];
        let mut state = prepare_state();

        inputs
            .iter()
            .for_each(|i| {
                let result = data_decl().parse_with_state(i, &mut state);

                println!("\n{}\n", &i[87..90]);
                println!("{:?}", result);

                assert!(!result.has_errors());
                assert!(result.has_output());

                let Decl::Data(DataDecl { name, params, indices, makers }) = &result.unwrap().inner else {
                    panic!("Expected DataDecl");
                };
                assert_eq!(state.resolve(&name), "Vec");
                assert_eq!(params.len(), 1);
                {
                    let FullArg { name, typ } = &params[0].inner;
                    assert_eq!(state.resolve(&name), "E");
                    assert_ident(typ, "Type", &mut state);
                }
                assert_eq!(indices.len(), 1);
                {
                    assert_ident(&indices[0], "Nat", &mut state);
                }
                assert_eq!(makers.len(), 2);
                {
                    let DataMaker { name, args, target } = &makers[0].inner;
                    assert_eq!(state.resolve(&name), "vnil");
                    assert_eq!(args.len(), 0);
                    let Expr:: Application { exp, args } = target.clone().unwrap().inner else {
                        panic!("Expected application");
                    };
                    assert_ident(&exp.inner, "Vec", &mut state);
                    assert_eq!(args.len(), 2);
                    assert_ident(&args[0], "E", &mut state);
                    assert_ident(&args[1], "zero", &mut state);
                }
                {
                    let DataMaker { name, args, target } = &makers[1].inner;
                    assert_eq!(state.resolve(&name), "vcons");
                    assert_eq!(args.len(), 3);
                    {
                        let AnonArg { name, typ } = &args[0].inner;
                        assert_eq!(state.resolve(&name.unwrap()), "n");
                        assert_ident(&typ, "Nat", &mut state);
                    }
                    {
                        let AnonArg { name, typ } = &args[1].inner;
                        assert_matches!(name, None);
                        assert_ident(&typ, "E", &mut state);
                    }
                    {
                        let AnonArg { name, typ } = &args[2].inner;
                        assert_matches!(name, None);

                        let Expr::Application { exp, args } = &typ.inner else {
                            panic!("Expected application");
                        };
                        assert_ident(&exp, "Vec", &mut state);
                        assert_eq!(args.len(), 2);
                        assert_ident(&args[0], "E", &mut state);
                        assert_ident(&args[1], "n", &mut state);
                    }

                    let Expr:: Application { exp, args } = target.clone().unwrap().inner else {
                        panic!("Expected application");
                    };
                    assert_ident(&exp.inner, "Vec", &mut state);
                    assert_eq!(args.len(), 2);
                    assert_ident(&args[0], "E", &mut state);
                    {
                        let Expr::Application { exp, args } = &args[1].inner else {
                            panic!("Expected application");
                        };
                        assert_ident(&exp, "S", &mut state);
                        assert_eq!(args.len(), 1);
                        assert_ident(&args[0], "n", &mut state);
                    }
                }
            });
    }

    #[test_case("data Empty{}"    ; "v1")]
    #[test_case("data Empty  {}"  ; "v2")]
    #[test_case("data Empty  {  }"; "v3")]
    fn parse_data_empty_type(input: &str) {
        let mut state = prepare_state();
        let result = data_decl().parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());
        let Decl::Data(DataDecl { name, params, indices, makers }) = result.unwrap().inner else {
            panic!();
        };
        assert_eq!(state.resolve(&name), "Empty");
        assert_eq!(params.len(), 0);
        assert_eq!(params.len(), 0);
        assert_eq!(indices.len(), 0);
        assert_eq!(makers.len(), 0);
    }

    #[test]
    fn parse_data_bool_type() {
        /* The returned type from a data maker (Bool) is inferred iff there are no
           indices. If there are only parameters, they can be inferred, but don't have to be.
           (Example - List(E) it's convenient to see the returned type)
         */
        let input = "data Bool { true , false }";
        let mut state = prepare_state();
        let result = data_decl().parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());
        let Decl::Data(DataDecl { name, params, indices, makers }) = result.unwrap().inner else {
            panic!();
        };
        assert_eq!(state.resolve(&name), "Bool");
        assert_eq!(params.len(), 0);
        assert_eq!(indices.len(), 0);
        assert_eq!(makers.len(), 2);

        {
            let DataMaker { name, args, target } = &makers[0].inner;
            assert_eq!(args.len(), 0);
            assert_eq!(state.resolve(name), "true");
            assert_matches!(target, None);
        }

        {
            let DataMaker { name, args, target } = &makers[1].inner;
            assert_eq!(state.resolve(name), "false");
            assert_eq!(args.len(), 0);
            assert_matches!(target, None);
        }
    }

    #[test_case("let x:Nat=zero;"      ; "v1")]
    #[test_case("let x : Nat = zero ;" ; "v2")]
    #[test_case("let x: Nat=  zero ;"  ; "v3")]
    fn parse_let_bind_simple(input: &str) {
        let mut state = prepare_state();
        let result = let_bind(expr().boxed()).parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());

        let LetDecl { name, typ, def } = result.unwrap().inner;
        assert_eq!(state.resolve(&name), "x");
        assert_ident(&typ.unwrap(), "Nat", &mut state);
        assert_ident(&def, "zero", &mut state);
    }

    #[test]
    fn parse_let_bind_with_expressions() {
        let input = "let ident_name: Fun(Nat, String) = fun_name;";
        let mut state = prepare_state();
        let result = let_bind(expr().boxed()).parse_with_state(input, &mut state);

        assert!(!result.has_errors());
        assert!(result.has_output());

        let LetDecl { name, typ, def } = result.unwrap().inner;
        assert_eq!(state.resolve(&name), "ident_name");

        let Expr::PiType { args, target } = typ.clone().unwrap().inner else {
            panic!("Expected PiType");
        };
        assert_eq!(args.len(), 1);
        let AnonArg { name, typ } = &args[0].inner;
        assert_matches!(name, None);
        assert_ident(typ, "Nat", &mut state);
        assert_ident(&target, "String", &mut state);

        assert_ident(&def, "fun_name", &mut state);
    }

    #[test]
    fn parse_fun_decl_with_bindings() {
        let inputs = vec![
            "fun add(n:Nat,m:Nat)->Nat{let a=n;let b=m;add(a,b)}",
            "fun add ( n : Nat , m : Nat ) -> Nat { let a = n ; let b = m ; add ( a , b ) }",
            "fun add(n: Nat, m: Nat) -> Nat {
                let a=n;
                let b=m;
                add(a,b)
            }"
        ];

        for i in inputs {
            let mut state = prepare_state();
            let result = fun_decl().parse_with_state(i, &mut state);
    
            assert!(!result.has_errors());
            assert!(result.has_output());

            let Decl::Fun(FunDecl { name, args, target, body: def }) = result.unwrap().inner else {
                panic!("Expected Fun");
            };

            assert_eq!(state.resolve(&name), "add");
            assert_eq!(args.len(), 2);
            for (a, n) in args.iter().zip(["n", "m"]) {
                assert_eq!(state.resolve(&a.name), n);
                assert_ident(&a.typ, "Nat", &mut state);
            }

            assert_ident(&target, "Nat", &mut state);

            let Expr::Let { bind, exp } = def.inner else {
                panic!();
            };

            {
                let LetDecl { name, typ, def } = bind.inner;
                assert_eq!(state.resolve(&name), "a");
                assert_ident(&def, "n", &mut state);
                assert_matches!(typ, None);
            }

            let Expr::Let { bind, exp } = &**exp else {
                panic!();
            };
            {
                let LetDecl { name, typ, def } = &bind.inner;
                assert_eq!(state.resolve(&name), "b");
                assert_ident(&def, "m", &mut state);
                assert_matches!(typ, None);
            }

            let Expr::Application { exp, args } = &exp.inner else {
                panic!("Expected appl");
            };
            assert_ident(&exp, "add", &mut state);
            assert_eq!(args.len(), 2);

            for (a, id) in args.iter().zip(["a", "b"]) {
                assert_ident(&a, id, &mut state);
            }
        }
    }

    /*
    data Vec ( E : Type ) [ Nat ] {
        vnil -> Vec ( E, zero ),
        vcons ( n : Nat , E , Vec( E , n ) ) -> Vec ( E , S ( n ) )
    }
    */

    #[test]
    fn parse_match_vec_untyped() {
         let inputs = vec![
            "match vec{vnil=>zero,vcons(n,e,es)=>add(e,sum(n,es))}",
            "match vec {
                vnil() => zero,
                vcons(n, e, es) => add(e,sum(n,es))
            }",
            "match vec {
                vnil () => { zero },
                vcons(n, e, es) => { add(e, sum(n, es)) }
            }",
        ];

        for i in inputs {
            let mut state = prepare_state();
            let result = match_expr(expr().boxed()).parse_with_state(i, &mut state);
    
            assert!(!result.has_errors());
            assert!(result.has_output());

            let Expr::Match { target, branches } = result.unwrap().inner else {
                panic!();
            };
            assert_ident(&target, "vec", &mut state);
            assert_eq!(branches.len(), 2);

            {
                let MatchBranch { name, args, body: val } = &branches[0].inner;
                assert_eq!(state.resolve(&name), "vnil");
                assert_eq!(args.len(), 0);
                assert_ident(&val, "zero", &mut state);
            }

            {
                let MatchBranch { name, args, body: val } = &branches[1].inner;
                assert_eq!(state.resolve(&name), "vcons");
                assert_eq!(args.len(), 3);
                for (a, n) in args.iter().zip(["n", "e", "es"]) {
                    assert_matches!(a.typ, None); 
                    assert_eq!(state.resolve(&a.name), n);
                }

                let Expr::Application { exp, args } = &val.inner else {
                    panic!();
                };
                assert_ident(&exp, "add", &mut state);
                assert_eq!(args.len(), 2);

                assert_ident(&args[0], "e", &mut state);

                let Expr::Application { exp, args } = &args[1].inner else {
                    panic!();
                };
                assert_ident(&exp, "sum", &mut state);
                assert_eq!(args.len(), 2);
                assert_ident(&args[0], "n", &mut state);
                assert_ident(&args[1], "es", &mut state);
            }
        }
    }

    #[test]
    fn parse_match_vec_typed() {
        let inputs = vec![
            "match vec{vnil=>zero,vcons(n:Nat,e:E,es:Vec(E,n))=>add(e,sum(n,es))}",
            "match vec {
                vnil => zero,
                vcons(n: Nat, e: E, es : Vec(E, n)) => add(e,sum(n,es))
            }",
            "match vec {
                vnil => { zero },
                vcons(n: Nat, e: E, es : Vec(E, n)) => { add(e, sum(n, es)) }
            }",
        ];

        for i in inputs {
            let mut state = prepare_state();
            let result = match_expr(expr().boxed()).parse_with_state(i, &mut state);
    
            assert!(!result.has_errors());
            assert!(result.has_output());

            let Expr::Match { target, branches } = result.unwrap().inner else {
                panic!();
            };
            assert_ident(&target, "vec", &mut state);
            assert_eq!(branches.len(), 2);

            {
                let MatchBranch { name, args, body: val } = &branches[0].inner;
                assert_eq!(state.resolve(&name), "vnil");
                assert_eq!(args.len(), 0);
                assert_ident(&val, "zero", &mut state);
            }

            {
                let MatchBranch { name, args, body: val } = &branches[1].inner;
                assert_eq!(state.resolve(&name), "vcons");
                assert_eq!(args.len(), 3);

                let Some(typ) = &args[0].typ else {
                    panic!();
                };
                assert_ident(typ, "Nat", &mut state);
                assert_eq!(state.resolve(&args[0].name), "n");

                let Some(typ) = &args[1].typ else {
                    panic!();
                };
                assert_ident(typ, "E", &mut state);
                assert_eq!(state.resolve(&args[1].name), "e");

                let Some(typ) = &args[2].typ else {
                    panic!();
                };
                assert_eq!(state.resolve(&args[2].name), "es");
                let Expr::Application { exp, args } = &typ.inner else {
                    panic!();
                };
                assert_ident(&exp, "Vec", &mut state);
                assert_eq!(args.len(), 2);
                assert_ident(&args[0], "E", &mut state);
                assert_ident(&args[1], "n", &mut state);

                let Expr::Application { exp, args } = &val.inner else {
                    panic!();
                };
                assert_ident(&exp, "add", &mut state);
                assert_eq!(args.len(), 2);

                assert_ident(&args[0], "e", &mut state);

                let Expr::Application { exp, args } = &args[1].inner else {
                    panic!();
                };
                assert_ident(&exp, "sum", &mut state);
                assert_eq!(args.len(), 2);
                assert_ident(&args[0], "n", &mut state);
                assert_ident(&args[1], "es", &mut state);
            }
        }
    }

    #[test]
    fn parse_lambda_expr() {
        let inputs = vec![
            "|x:Nat,y:Nat|->Nat{add(x,y)}",
            "| x : Nat , y : Nat | -> Nat { add ( x , y ) }",
            "|x: Nat, y: Nat| -> Nat { add(x, y) }",
        ];

        for i in inputs {
            let mut state = prepare_state();
            let result = lambda_expr(expr().boxed()).parse_with_state(i, &mut state);

            let Expr::Lambda { args, target, body } = result.unwrap().inner else {
                panic!();
            };
            assert_eq!(args.len(), 2);
            for (a, n) in args.iter().zip(["x", "y"]) {
                assert_eq!(state.resolve(&a.name), n);
                assert_ident(&a.typ, "Nat", &mut state);
            }
            let Some(target) = target else {
                panic!();
            };
            assert_ident(&target, "Nat", &mut state);
            let Expr::Application { exp, args } = &body.inner else {
                panic!();
            };
            assert_ident(&exp, "add", &mut state);
            assert_ident(&args[0], "x", &mut state);
            assert_ident(&args[1], "y", &mut state);
        } 
    }

    #[test]
    fn parse_simple_addition() {
        let input = "val + 42";
        let mut state = prepare_state();
        let result = expr().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        let output = result.unwrap();

        let Expr::BinOp { operation, left, right } = output.inner else {
            panic!();
        };
        
        assert_eq!(operation, BinOp::Add);
        assert_ident(&left, "val", &mut state);
        assert_num(&right, 42);
    }

    #[test]
    fn parse_operator_precedence() {
        let input = "a + b * 3";
        let mut state = prepare_state();
        let result = expr().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        let output = result.unwrap();

        let Expr::BinOp { operation, left, right } = output.inner else {
            panic!("Expected binary expression");
        };
        
        assert_eq!(operation, BinOp::Add);
        assert_ident(&left, "a", &mut state);

        let Expr::BinOp { operation, left, right } = right.inner else {
            panic!("Expected right side to be a binary expression");
        };
        
        assert_eq!(operation, BinOp::Mul);
        assert_ident(&left, "b", &mut state);
        assert_num(&right, 3);
    }

    #[test]
    fn parse_parentheses_override_precedence() {
        let input = "(a + b) * 3";
        let mut state = prepare_state();
        let result = expr().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        let output = result.unwrap();

        // Root node must be Multiplication
        let Expr::BinOp { operation, left, right } = output.inner else {
            panic!();
        };
        
        assert_eq!(operation, BinOp::Mul);
        assert_num(&right, 3);

        // Left side must be Addition (from inside the parentheses)
        let Expr::BinOp { operation, left, right } = left.inner else {
            panic!();
        };
        
        assert_eq!(operation, BinOp::Add);
        assert_ident(&left, "a", &mut state);
        assert_ident(&right, "b", &mut state);
    }

    #[test]
    fn parse_left_associativity() {
        let input = "1 + 2 + a";
        let mut state = prepare_state();
        let result = expr().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        let output = result.unwrap();

        // Root node applies the second '+'
        let Expr::BinOp { operation, left, right } = output.inner else {
            panic!();
        };
        
        assert_eq!(operation, BinOp::Add);
        assert_ident(&right, "a", &mut state);

        // Left side applies the first '+'
        let Expr::BinOp { operation, left, right } = left.inner else {
            panic!();
        };
        
        assert_eq!(operation, BinOp::Add);
        assert_num(&left, 1);
        assert_num(&right, 2);
    }

    #[test]
    fn parse_main_program() {
        let input = "
        let x = 1;
        fun zero(n: Nat) -> Nat { 0 }
        zero(x)
        ";
        let mut state = prepare_state();
        let result = main_program().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        let output = result.unwrap();

        let Program { declarations } = output.inner;
        assert_eq!(declarations.len(), 3);

        let Decl::Let(bind) = &declarations[0].inner else {
            panic!();
        };
        assert_eq!(state.resolve(&bind.name), "x");
        assert_matches!(bind.typ, None);
        assert_matches!(bind.def.inner, Expr::NumLit(1));

        let Decl::Fun(FunDecl { name, args, target, body }) = &declarations[1].inner else {
            panic!();
        };
        assert_eq!(state.resolve(&name), "zero");
        assert_eq!(args.len(), 1);
        assert_eq!(state.resolve(&args[0].name), "n");
        assert_ident(&args[0].typ, "Nat", &mut state);
        assert_ident(target, "Nat", &mut state);
        assert_matches!(body.inner, Expr::NumLit(0));

        let Decl::Expr(e) = &declarations[2].inner else {
            panic!();
        };
        let Expr::Application { exp, args } = e else {
            panic!();
        };
        assert_ident(&exp, "zero", &mut state);
        assert_eq!(args.len(), 1);
        assert_ident(&args[0], "x", &mut state);
    }
}