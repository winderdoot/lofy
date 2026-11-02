#![doc = include_str!("../docs/index.md")]

use std::io::{self, Write};

use anyhow::{Context, Result};
use ariadne::Source;
use clap::Parser;

use lofyrs::{
    elaborator::context::Ctx,
    error_reporting::ErrorReporter,
    parsing::ast::RawAst,
};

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
            file_mode(&file)?;
        },
        None => interactive_mode()?
    }
    
    Ok(())
}

fn print_prompt() {
    print!("\x1b[1;36m>> \x1b[0m");
    io::stdout().flush().unwrap();
}

fn interactive_mode() -> Result<()> {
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
    let nat_prog = include_str!("../lofy_lib/only_data.lofy");
    eval_prog(nat_prog, &mut ctx, "lofy_lib/only_data.lofy");

    for res in std::io::stdin().lines() {
        let line = res?;
        if line == "exit" {
            return Ok(());
        }

        // Shown in error reports
        let file_name = "Lofy CLI";
        match (multi_line, line.as_str()) {
            (true, ":?") => {
                multi_line = false;
                eval_prog(&buffer, &mut ctx, file_name);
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
                eval_prog(str, &mut ctx, file_name);
            }
        }
        print_prompt();
    }
    
    Ok(())
}

fn file_mode(file: &str) -> Result<()> {
    let src_code = std::fs::read_to_string(file)
        .context(format!("Failed to open '{}'", file))?;

    let mut ctx = Ctx::default();
    eval_prog(&src_code, &mut ctx, file);

    Ok(())
}

fn eval_prog(prog: &str, ctx: &mut Ctx, file_name: &str) {
    let reporter = ErrorReporter::new(file_name, Source::from(prog));

    match ctx.eval_str(file_name) {
        Ok(lines) => println!("{}", lines.join("\n")),
        Err(err) => reporter.report_error(err, ctx)
    }
}