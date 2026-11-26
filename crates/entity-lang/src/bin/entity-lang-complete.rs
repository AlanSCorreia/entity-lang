//! Command-line autocomplete for `NAMESPACE::value` symbols.
//!
//! Usage:
//! `entity-lang-complete <file> <byte-offset> [--value NAMESPACE::value]...`

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::process::ExitCode;

use entity_lang::{completions, SymbolCatalog};

const USAGE: &str =
    "uso: entity-lang-complete <arquivo> <byte-offset> [--value NAMESPACE::valor]...";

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
    let mut arguments = env::args().skip(1);
    let Some(path) = arguments.next() else {
        return Err(USAGE.to_string());
    };
    let Some(offset) = arguments.next() else {
        return Err(USAGE.to_string());
    };
    let offset: usize = offset
        .parse()
        .map_err(|_| format!("offset inválido: {offset}"))?;

    let mut values: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--value" => {
                let Some(spec) = arguments.next() else {
                    return Err("--value exige NAMESPACE::valor".to_string());
                };
                add_value(&mut values, &spec)?;
            }
            other => return Err(format!("argumento desconhecido: {other}\n{USAGE}")),
        }
    }

    let mut catalog = SymbolCatalog::new();
    for (namespace, values) in values {
        catalog.register_values(namespace, values);
    }

    let source = fs::read_to_string(&path).map_err(|error| format!("{path}: {error}"))?;
    for completion in completions(&source, offset, &catalog) {
        println!("{}", completion.label);
    }
    Ok(ExitCode::SUCCESS)
}

fn add_value(values: &mut BTreeMap<String, BTreeSet<String>>, spec: &str) -> Result<(), String> {
    let Some((namespace, value)) = spec.split_once("::") else {
        return Err(format!("símbolo inválido (use NAMESPACE::valor): {spec}"));
    };
    if namespace.is_empty() || value.is_empty() {
        return Err(format!("símbolo inválido (use NAMESPACE::valor): {spec}"));
    }
    values
        .entry(namespace.to_string())
        .or_default()
        .insert(value.to_string());
    Ok(())
}
