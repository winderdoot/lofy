use std::io::{self, Write};

use anyhow::{Context, Result};
use clap::Parser;

mod parser;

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
        None => run_interactive(),
    }
    
    Ok(())
}

fn run_interactive() {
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

    println!("{}", lofy);
    let mut input = String::new();
    let mut len = 1;
    while len != 0 {
         // this sets color of '>>' to cyan and then resets the color to make user input default color
        print!("\x1b[1;36m>> \x1b[0m");
        io::stdout().flush().unwrap();
        match io::stdin().read_line(&mut input) {
            Ok(l) => {
                len = l;
                if &input[0 .. 2] == ":?" {
                    let mut end = false;
                    while !end {
                        if let Err(err) = io::stdin().read_line(&mut input) {
                            println!("{}", err);
                            break;
                        }
                        let len = input.len();
                        if &input[len - 3 .. len] == ":?\n" {
                            end = true;
                        }
                    }
                }
                let prog = input
                    .chars()
                    .take(input.len() - 3)
                    .skip(2)
                    .collect::<String>();
                execute_prog(prog.trim());
                input.clear();
            },
            Err(err) => {
                println!("{err}"); 
                break; 
            },
        }
    }
}

fn run_file(file: &str) -> Result<()> {
    let src_code = std::fs::read_to_string(file)
        .context(format!("Failed to open '{}'", file))?;
    execute_prog(&src_code);
    Ok(())
}

fn execute_prog(prog: &str) {
    println!("Your program: \n{}", prog);
}