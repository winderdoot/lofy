#![doc = include_str!("../docs/index.md")]

use std::io::{self, Write};

use anyhow::{Context, Result};
use ariadne::Source;
use clap::Parser;


use lofyrs::{
    elaborator::context::Ctx,
    error_reporting::ErrorReporter
};
use rustyline::{
    Cmd, Completer, Editor, EventHandler, Helper, Hinter, KeyCode, KeyEvent, Modifiers, Validator,
    error::ReadlineError, highlight::Highlighter, history::DefaultHistory,
};
use std::borrow::Cow::{self, Owned};

/// Colors the prompt. The ANSI codes are added by the highlighter rather than
/// being part of the prompt, so rustyline measures the prompt width correctly.
#[derive(Completer, Helper, Hinter, Validator)]
struct PromptHelper;

impl Highlighter for PromptHelper {
    fn highlight_prompt<'b, 's: 'b, 'p: 'b>(&'s self, prompt: &'p str, _default: bool) -> Cow<'b, str> {
        Owned(format!("\x1b[1;36m{prompt}\x1b[0m"))
    }
}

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

    println!("{}", lofy);
    print_prompt();
    
    let mut ctx = Ctx::default();
    let nat_prog = include_str!("../lofy_lib/only_data.lofy");
    eval_prog(nat_prog, &mut ctx, "lofy_lib/only_data.lofy");
    
    let mut rl = Editor::<PromptHelper, DefaultHistory>::new()?;
    rl.set_helper(Some(PromptHelper));
    rl.bind_sequence(
        KeyEvent(KeyCode::Enter, Modifiers::ALT),
        EventHandler::Simple(Cmd::Newline),
    );

    let file_name = "Lofy CLI";
    loop {
        let line = rl.readline(">> ");
        match line {
            Ok(line) => {
                if line == "exit" {
                    return Ok(());
                }     
                eval_prog(&line, &mut ctx, file_name);
                if let Err(err) = rl.add_history_entry(line) {
                    println!("{}", err);
                }
            },
            Err(ReadlineError::Interrupted) | Err(ReadlineError::Eof) => break,
            Err(err) => { println!("{}", err); break; }
        }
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

    match ctx.eval_str(prog) {
        Ok(lines) => if !lines.is_empty() { println!("{}", lines.join("\n")) },
        Err(err) => reporter.report_error(err, ctx)
    }
}
