#![doc = include_str!("../docs/index.md")]

use std::io::{self, Write};

use anyhow::{Context, Result};
use ariadne::Source;
use clap::Parser;

use crate::{elaborator::context::Ctx, error_reporting::ErrorReporter, parsing::ast::RawAst};

mod parsing;
mod common;
mod elaborator;
mod error_reporting;
mod lib_loading;

/// Lofy language interpreter
#[derive(Parser, Debug)]
#[command(version, about)]
struct Args {
    // Source file path
    #[arg(help="Path to lofy source file")]
    file: Option<String>
}

fn main() -> Result<()> {
    let args = Args::parse();
    match args.file {
        Some(file) => {
            run_file(&file)?;
        },
        None => run_interactive()?
    }
    
    Ok(())
}

fn print_prompt() {
    print!("\x1b[1;36m>> \x1b[0m");
    io::stdout().flush().unwrap();
}

fn run_interactive() -> Result<()> {
    let lofy = "\x1b[1;36m
—————————————————————————
  _            __       
 │ │          ╱ _│      
 │ │     ___ │ │_ _   _ 
 │ │    ╱ _ ╲│  _│ │ │ │
 │ │___│ (_) │ │ │ │_│ │
 │______╲___╱│_│  ╲__, │
                   __╱ │
                  │___╱ 
—————————————————————————";

    // this sets color of '>>' to cyan and then resets the color to make user input default color
    println!("{}", lofy);
    print_prompt();
    let mut buffer = String::new();
    let mut multi_line = false;

    let mut ctx = Ctx::default();
    let reporter = ErrorReporter::new("lofy_lib/only_data.lofy", Source::from(include_str!("../lofy_lib/only_data.lofy")));
    if let Err(err) = ctx.load_lofy_file("lofy_lib/only_data.lofy") {
        reporter.report_error(err, &mut ctx);
    }

    for res in std::io::stdin().lines() {
        let line = res?;
        if line == "exit" {
            return Ok(());
        }

        // shown later as program source file name when printing errors
        let error_report_title = "Lofy CLI";
        match (multi_line, line.as_str()) {
            (true, ":?") => {
                multi_line = false;
                execute_prog(&buffer, &mut ctx, error_report_title)?;
                buffer.clear();
            },
            (true, str) => {
                buffer.push_str(str);
                buffer.push('\n');
            },
            (false, ":?") => {
                multi_line = true;
            },
            (false, str) => {
                execute_prog(str, &mut ctx, error_report_title)?;
            }
        }
        print_prompt();
    }
    
    Ok(())
}

fn run_file(file: &str) -> Result<()> {
    let src_code = std::fs::read_to_string(file)
        .context(format!("Failed to open '{}'", file))?;
    let mut ctx = Ctx::default();
    execute_prog(&src_code, &mut ctx, file)
}

fn execute_prog(prog: &str, ctx: &mut Ctx, file_name: &str) -> Result<()>{
    let reporter = ErrorReporter::new(file_name, Source::from(prog));

    let res = RawAst::from_source(prog, ctx);
    let ast = match res {
        Ok(res) => res,
        Err(err) => {
            println!("\x1b[1;31m{}\x1b[0m", err);
            return Ok(());
        }
    };

    if let Err(err) = ctx.run_program(ast) {
        reporter.report_error(err, ctx);
    }

    Ok(())
}

#[cfg(test)]
mod test_whole {
    use chumsky::span::Spanned;
    use test_case::test_case;
use crate::{elaborator::{checker::{TypeChecker, Typed}, context::Ctx, core_ast::ExprToString, evaluation::value::Eval, read_back::{ReadBackType, ReadBackVal}, symbol_order::SymbolTable}, parsing::ast::RawAst};
    
    #[test_case(
        "Fun(Type, Type, Type)", // input
        "Fun(@0: Type, Fun(@1: Type, Type)): Type(1)" // expected
        ; "fun_type_type_type")] // test name
    #[test_case(
        "Fun(Type(1), Type(2), Type(3))", 
        "Fun(@0: Type(1), Fun(@1: Type(2), Type(3))): Type(4)"
        ; "fun_type1_type2_type3")]
    #[test_case(
        "Fun(Type(1), Type(2), Type(3), Type(4), Type(5), Type(6), Type(7), Type(8))", 
        "Fun(@0: Type(1), Fun(@1: Type(2), Fun(@2: Type(3), Fun(@3: Type(4), Fun(@4: Type(5), Fun(@5: Type(6), Fun(@6: Type(7), Type(8)))))))): Type(9)"
        ; "very_nested_fun_types")]
    #[test_case(
        "Fun(Type, Nat, Type)", 
        "Fun(@0: Type, Fun(@1: Nat, Type)): Type(1)"
        ; "fun_type_nat_type")]
    #[test_case(
        "Fun(Nat, Nat, Nat, Nat, Nat, Nat, Nat, Nat)", 
        "Fun(@0: Nat, Fun(@1: Nat, Fun(@2: Nat, Fun(@3: Nat, Fun(@4: Nat, Fun(@5: Nat, Fun(@6: Nat, Nat))))))): Type"
        ; "very_nested_fun_nat")]
    #[test_case(
        "|x: Type, y: Type| -> Type(1) { Type }", 
        "|@0, @1| { Type }: Fun(@0: Type, Fun(@1: Type, Type(1)))"
        ; "double_arg_type_lambda_return_type")]
    #[test_case(
        "|x: Type, y: Type| -> Type { Nat }", 
        "|@0, @1| { Nat }: Fun(@0: Type, Fun(@1: Type, Type))"
        ; "double_arg_type_lambda_return_nat")]
    #[test_case(
        "|x: Type, y: Nat| -> Type { Nat }", 
        "|@0, @1| { Nat }: Fun(@0: Type, Fun(@1: Nat, Type))"
        ; "lambda_with_nat_arg")]
    #[test_case(
        "|x: Nat, y: Nat| -> Nat { 0 }", 
        "|@0, @1| { Z }: Fun(@0: Nat, Fun(@1: Nat, Nat))"
        ; "nat_lambda")]
    pub fn test_program_should_success(prog: &str, expected: &str) {
        let mut ctx = Ctx::default();
        ctx.load_lofy_file("lofy_lib/only_data.lofy").unwrap();
        let ast = RawAst::from_source(prog, &mut ctx).expect("Parsing ast failed");
        let symbols = SymbolTable::from_program(&ast).expect("Symbol table creation failed");
        ctx.parse_definitions(&symbols).expect("Parsing definitions failes");
        for e in symbols.expressions {
            let cloned = Spanned { inner: e.inner.clone(), span: e.span };
                match ctx.synth(&cloned) {
                    Ok(Typed { typ, inner: exp }) => {

                        let typ_val = typ.eval(ctx.as_env());
                        let typ_out = typ_val.read_back_type(&mut ctx);
                        let exp_out = exp.eval(ctx.as_env()).read_back(&mut ctx, &typ_val);
                        let out = format!("{}: {}", exp_out.to_string(&ctx.get_names()), typ_out.to_string(&ctx.get_names()));
                        assert_eq!(out, expected)
                    },
                    Err(err) => panic!("{}", err.to_string()),
                }
        }
    }
}