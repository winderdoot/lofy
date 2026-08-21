use anyhow::{Context, Result};
use clap::Parser;

mod parser;

/// Lofy language interpreter
#[derive(Parser, Debug)]
#[command(version, about)]
struct Args {
    // Source file path
    #[arg(help="Path to lofy source file")]
    file: String
}

fn main() -> Result<()> {
    let args = Args::parse();
    let src_code = std::fs::read_to_string(&args.file).context(format!("Failed to open '{}'", args.file))?;

    println!("{}:\n{}", &args.file, src_code);
    
    Ok(())
}
