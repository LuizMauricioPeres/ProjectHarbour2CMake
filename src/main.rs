use std::path::PathBuf;

use anyhow::Result;
use clap::Parser;

use cmaker::{generator, parser};

/// Convert Harbour MKP/MKC/MKS project files to CMakeLists.txt.
///
/// Reads a .mkp file, follows `inherit` chains into .mkc files,
/// expands .mks scattered-source lists, and emits a CMakeLists.txt
/// with custom Harbour→C compilation rules.
#[derive(Parser)]
#[command(author, version, about, long_about = None)]
struct Cli {
    /// Path to the root .mkp project file
    mkp: PathBuf,

    /// Output file path
    #[arg(short, long, default_value = "CMakeLists.txt")]
    output: PathBuf,

    /// Print the generated CMakeLists.txt to stdout (dry-run)
    #[arg(long)]
    print: bool,

    /// Override the Harbour compiler executable path
    #[arg(long, value_name = "PATH")]
    harbour_exe: Option<String>,
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    if !cli.mkp.exists() {
        anyhow::bail!("'{}' not found", cli.mkp.display());
    }

    let mut proj = parser::load_project(&cli.mkp)?;

    if let Some(exe) = cli.harbour_exe {
        proj.harbour_exe = exe;
    }

    let cmake_text = generator::generate(&proj);

    if cli.print {
        print!("{cmake_text}");
    } else {
        std::fs::write(&cli.output, &cmake_text)?;
        println!("Written: {}", cli.output.display());
    }

    Ok(())
}
