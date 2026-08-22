/*
CURRENT GRAMMAR:
Written in EBNF and regex (between '\' slashes)

ident       = \[a-zA-Z_][a-zA-Z_0-9]*\  .
expr        = item , { arg_list } | pi_type | sigma_type .
item        = ident | "(" , expr , ")" .
arg_list    = "(" , expr , { "," , expr } , ")" .

sigma_type  = "Pi" , "(" , sigma_args , ")" .
sigma_args  = [ ident , ":" , ] expr , "," , expr .

pi_type     = "Pi" , "(" , sigma_args , ")" .
pi_arg      = [ ident , ":" , ] expr .
pi_args     = pi_arg , "," , pi_arg , { "," , pi_arg }

DepType -> Fun(pi_arg_list) | Pair(sigma_arg_list) | Tuple(pi_arg_list)

arg_list -> expr [, arg_list]

pi_arg_list -> [ident :] expr, [ident :] expr [, pi_arg_list]

sigma_arg_list -> [ident :] expr, expr

full_arg_list -> ident : expr [, full_arg_list]

data_type_decl ->
data TypeName[(pi_arg_list)][\[pi_arg_list\]] {
    data_constructors
}

data_constructors -> nic | ident[(pi_arg_list)] -> expr [, data_constructors]
*/

use std::{num::NonZeroU32};
use chumsky::{Parser, error::Rich, extra::SimpleState, prelude::*};
use lasso::{Rodeo, Key};

/// Type used to represent an integer id for symbols (strings) in the program
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub struct Symbol(NonZeroU32);

unsafe impl Key for Symbol {
    fn into_usize(self) -> usize {
        (self.0.get() - 1) as usize
    }

    fn try_from_usize(int: usize) -> Option<Self> {
        u32::try_from(int)
            .ok()
            .and_then(|val| val.checked_add(1))
            .and_then(NonZeroU32::new)
            .map(Self)
    }
}

pub struct Interner(Rodeo<Symbol>);

impl Default for Interner {
    fn default() -> Self {
        Self(Rodeo::<Symbol>::new())
    }
}

impl Interner {
    pub fn get_or_intern(&mut self, val: &str) -> Symbol {
        self.0.get_or_intern(val)
    }

    pub fn resolve<'a>(&'a mut self, key: &Symbol) -> &'a str {
        self.0.resolve(key)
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
        assert_eq!(int, 20);
    }

    #[test_case(0, Some(Symbol(NonZeroU32::new(1).unwrap())) ; "0_returns_some1")]
    #[test_case(12, Some(Symbol(NonZeroU32::new(13).unwrap())) ; "12_returns_some13")]
    fn test_key_symbol_try_from_usize(int: usize, expected: Option<Symbol>) {
        let res = <Symbol as Key>::try_from_usize(int);
        assert_eq!(res, expected);
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct NamedArg {
    name: Option<Symbol>,
    typ: Expr
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Program {
    pub declarations: Vec<Decl>
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DataMaker {
    name: Symbol,
    args: Vec<NamedArg>,
    target: Expr
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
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

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Expr {
    Ident(Symbol),
    Application {
        exp: Box<Expr>,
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

type MyExtra<'a> = extra::Full<Rich<'a, char>, SimpleState<Interner>, ()>;

// Note that "Type" is allowed at the syntactic level, because 'Type' is a valid value-expression
// Remember to check for mistakes such as Type(arg1) during semantic pass
const FORBID_IDENT: [&str; 6] = ["let", "data", "fun", "Fun", "Pair", "match"];

fn ident<'src>() -> impl Parser<'src, &'src str, Expr, MyExtra<'src>> {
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
}

// To be used only on parsers that output Expr::Ident
fn to_symbol<'src, P>(parser: P) -> impl Parser<'src, &'src str, Symbol, MyExtra<'src>>
where
    P: Parser<'src, &'src str, Expr, MyExtra<'src>>,
{
    parser.try_map(|ident_expr, span| {
        match ident_expr {
            Expr::Ident(sym) => Ok(sym),
            other => Err(Rich::custom(span, format!("expected an identifier, found '{:?}'", other))),
        }
    })
}

// To be used only on parsers that output None/Some(Expr::Ident)
fn to_option_symbol<'src, P>(parser: P) -> impl Parser<'src, &'src str, Option<Symbol>, MyExtra<'src>>
where
    P: Parser<'src, &'src str, Option<Expr>, MyExtra<'src>>,
{
    parser.try_map(|ident_expr, span| {
        match ident_expr {
            Some(Expr::Ident(sym)) => Ok(Some(sym)),
            None => Ok(None),
            other => Err(Rich::custom(span, format!("expected an identifier, found '{:?}'", other))),
        }
    })
}

fn expr<'src>() -> impl Parser<'src, &'src str, Expr, MyExtra<'src>> {
    recursive(|e| {

        let args = arg_list(e.clone())
            .padded()
            .delimited_by(just('('), just(')'));

        let item = choice((
            ident(),
            e
                .clone()
                .padded()
                .delimited_by(just('('), just(')')),
        )).padded();

        let appl = item.foldl(
            args.repeated(),
            |exp, args| Expr::Application { exp: Box::new(exp), args }
        );

        appl.boxed()
    })
}

fn arg_list<'src, P>(exp: P) -> impl Parser<'src, &'src str, Vec<Expr>, MyExtra<'src>>
where
    P: Parser<'src, &'src str, Expr, MyExtra<'src>> + Clone
{
    exp
        .clone()
        .padded()
        .separated_by(just(','))
        .at_least(1)
        .collect()
}

fn sigma_arg_list<'src, P>(exp: P) -> impl Parser<'src, &'src str, Expr, MyExtra<'src>>
where
    P: Parser<'src, &'src str, Expr, MyExtra<'src>> + Clone
{
    let name = to_option_symbol(
        ident()
        .padded()
        .then_ignore(just(':').padded())
        .or_not()
    );

    name
        .then(expr())
        .then_ignore(just(',').padded())
        .then(expr())
        .map(|(first, target)| {
            Expr::SigmaType { 
                arg: Box::new(NamedArg { name: first.0, typ: first.1 }),
                target: Box::new(target)
            }
        })
}

#[cfg(test)]
mod test {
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
            _ => panic!("Expected identifier '{string}'")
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
        matches!(result.unwrap(), Expr::Ident(_));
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
        assert_eq!(result.unwrap(), Expr::Ident(state.get_or_intern(e)));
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

        match result.unwrap() {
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
    fn parse_nested_application_1() {
        let input = "(fun_name(arg1, arg2))(inner_fun (arg3,arg4,arg5))";
        let mut state = prepare_state();
        let result = expr().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        assert!(result.has_output());
        let output = result.unwrap();

        // (fun_name(arg1, arg2)) is the caller
        let Expr::Application { exp: outer_exp, args: outer_args } = output 
            else { panic!() };
        
        {
            // fun_name is the caller
            let Expr::Application { exp: left_exp, args: left_args } = *outer_exp 
                else { panic!() };
            assert_ident(&left_exp, "fun_name", &mut state);
            assert_ident(&left_args[0], "arg1", &mut state);
            assert_ident(&left_args[1], "arg2", &mut state);
            assert_eq!(left_args.len(), 2);
        }

        // inner_fun is the caller
        assert_eq!(outer_args.len(), 1);
        let Expr::Application { exp: right_exp, args: right_args } = &outer_args[0] 
            else { panic!() };
        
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
        let Expr::Application { exp: outer_exp, args: outer_args } = output 
            else { panic!() };
        
        {
            // fun_name is the caller
            let Expr::Application { exp: left_exp, args: left_args } = *outer_exp 
                else { panic!() };
            assert_ident(&left_exp, "fun_name", &mut state);
            assert_ident(&left_args[0], "arg1", &mut state);
            assert_ident(&left_args[1], "arg2", &mut state);
            assert_eq!(left_args.len(), 2);
        }

        // inner_fun is the caller
        assert_eq!(outer_args.len(), 1);
        let Expr::Application { exp: right_exp, args: right_args } = &outer_args[0] 
            else { panic!() };
        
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

        let Expr::Application { exp: outer_exp, args: outer_args } = output 
            else { panic!() };
        
        {
            let Expr::Application { exp: inner_exp, args: inner_args } = *outer_exp 
                else { panic!() };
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
        let input = "((fun_name(arg1, arg2)(arg2)))(arg5)(arg4)";
        let mut state = prepare_state();
        let result = expr().parse_with_state(input, &mut state);
        
        assert!(!result.has_errors());
        assert!(result.has_output());
        let output = result.unwrap();

        // apply (arg4)
        let Expr::Application { exp: exp4, args: args4 } = output 
            else { panic!() };
        assert_eq!(args4.len(), 1);
        assert_ident(&args4[0], "arg4", &mut state);

        // apply (arg5)
        let Expr::Application { exp: exp3, args: args3 } = *exp4 
            else { panic!() };
        assert_eq!(args3.len(), 1);
        assert_ident(&args3[0], "arg5", &mut state);

        // apply (arg2)
        let Expr::Application { exp: exp2, args: args2 } = *exp3 
            else { panic!() };
        assert_eq!(args2.len(), 1);
        assert_ident(&args2[0], "arg2", &mut state);

        // apply (arg1, arg2) to fun_name
        let Expr::Application { exp: exp1, args: args1 } = *exp2 
            else { panic!() };
        assert_ident(&exp1, "fun_name", &mut state);
        assert_ident(&args1[0], "arg1", &mut state);
        assert_ident(&args1[1], "arg2", &mut state);
        assert_eq!(args1.len(), 2);
    }

   
}