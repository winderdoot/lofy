use std::io::{self, Write};

use anyhow::{Context, Result};
use clap::Parser;

use crate::{common::interner::Interner, parser::ast::Program};

mod parser;
mod common;
mod elaborator;
mod runtime;
mod error_reporting;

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
    
    for res in std::io::stdin().lines() {
        let line = res?;
        if line == "exit" {
            return Ok(());
        }

        match (multi_line, line.as_str()) {
            (true, ":?") => {
                multi_line = false;
                execute_prog(&buffer)?;
                buffer.clear();
            },
            (true, str) => {
                buffer.push_str(&str);
                buffer.push('\n');
            },
            (false, ":?") => {
                multi_line = true;
            },
            (false, str) => {
                execute_prog(str)?;
            }
        }
        print_prompt();
    }
    
    Ok(())
}

fn run_file(file: &str) -> Result<()> {
    let src_code = std::fs::read_to_string(file)
        .context(format!("Failed to open '{}'", file))?;
    execute_prog(&src_code)
}

fn execute_prog(prog: &str) -> Result<()>{
    println!("{}\n", prog);

    let interner = Interner::default();
    let res = Program::from_source(prog, interner);

    match res {
        Ok((ast, interner)) => println!("{:#?}", ast),
        Err(err) => println!("\x1b[1;31m{}\x1b[0m", err),
    }

    Ok(())
}