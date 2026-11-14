#![doc = include_str!("../docs/index.md")]

use anyhow::Result;
use clap::Parser;

use lofyrs::{
    elaborator::context::Ctx, errors::reporter::ErrorReporter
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
    
    let mut ctx = Ctx::default();
    load_prog(&mut ctx, "lofy_lib/std.lofy")?;
    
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

                eval_prog(&mut ctx, &line, file_name);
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

fn file_mode(path: &str) -> Result<()> {
    let mut ctx = Ctx::default();

    match ctx.eval_file(path) {
        Ok(lines) => if !lines.is_empty() { println!("{}", lines.join("\n")) },
        Err(err) => {
            let reporter = ErrorReporter::from_sources(ctx.module_loader.sources());
            reporter.report_error(err, path);
        }
    }

    Ok(())
}

fn load_prog(ctx: &mut Ctx, path: &str) -> Result<()> {
    match ctx.load_file(path) {
        Ok(_) => {},
        Err(err) => {
            let reporter = ErrorReporter::from_sources(ctx.module_loader.sources());
            reporter.report_error(err, path);
        }
    }

    Ok(())
}

fn eval_prog(ctx: &mut Ctx, src: &str, path: &str) {
    let reporter = ErrorReporter::from_single(path, src);

    match ctx.eval_str(src) {
        Ok(lines) => if !lines.is_empty() { println!("{}", lines.join("\n")) },
        Err(err) => reporter.report_error(err, path)
    }
}
