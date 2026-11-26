//! Command-line formatter for EDL, ESL and EBL.
//!
//! Usage:
//! `entity-lang-fmt [--check] <file.edl|file.esl|file.ebl>...`

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use entity_lang::{format_source, Language};

const USAGE: &str = "uso: entity-lang-fmt [--check] <arquivo.edl|arquivo.esl|arquivo.ebl>...";

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<ExitCode, String> {
    let mut check = false;
    let mut paths = Vec::new();

    for argument in env::args().skip(1) {
        match argument.as_str() {
            "--check" => check = true,
            "--help" | "-h" => {
                print_help();
                return Ok(ExitCode::SUCCESS);
            }
            value if value.starts_with('-') => {
                return Err(format!("argumento desconhecido: {value}\n{USAGE}"));
            }
            _ => paths.push(PathBuf::from(argument)),
        }
    }

    if paths.is_empty() {
        return Err(USAGE.to_string());
    }

    let mut dirty = false;
    for path in paths {
        let Some(language) = Language::from_path(&path) else {
            return Err(format!(
                "{}: extensão não suportada (use .edl, .esl ou .ebl)",
                path.display()
            ));
        };
        let source =
            fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let formatted = format_source(language, &source)
            .map_err(|error| format!("{}: {error}", path.display()))?;

        if formatted == source {
            continue;
        }
        dirty = true;
        if check {
            println!("{}: precisa de formatação", path.display());
        } else {
            fs::write(&path, formatted).map_err(|error| format!("{}: {error}", path.display()))?;
            println!("{}: formatado", path.display());
        }
    }

    if check && dirty {
        Ok(ExitCode::from(1))
    } else {
        Ok(ExitCode::SUCCESS)
    }
}

fn print_help() {
    println!("{USAGE}");
    println!();
    println!("--check  não escreve; falha se algum arquivo precisar de formatação");
}
