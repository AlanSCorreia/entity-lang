//! Command-line autocomplete for `NAMESPACE::value` symbols and schema names.
//!
//! Usage:
//! `entity-lang-complete <file> <byte-offset> [--value NAMESPACE::value]... [--schema file.edl]`

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::process::ExitCode;

use entity_lang::{
    completions, esl_completions, parse_edl, schema_completions, Language, SchemaCatalog,
    SymbolCatalog,
};

const USAGE: &str = "uso: entity-lang-complete <arquivo> <byte-offset> [--value NAMESPACE::valor]... [--schema arquivo.edl]";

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
    let mut schema_path = None;
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--value" => {
                let Some(spec) = arguments.next() else {
                    return Err("--value exige NAMESPACE::valor".to_string());
                };
                add_value(&mut values, &spec)?;
            }
            "--schema" => {
                let Some(path) = arguments.next() else {
                    return Err("--schema exige um arquivo .edl".to_string());
                };
                if schema_path.replace(path).is_some() {
                    return Err("--schema duplicado".to_string());
                }
            }
            other => return Err(format!("argumento desconhecido: {other}\n{USAGE}")),
        }
    }

    let schema = match schema_path {
        Some(path) => {
            let source = fs::read_to_string(&path).map_err(|error| format!("{path}: {error}"))?;
            let document = parse_edl(&source).map_err(|error| format!("{path}: {error}"))?;
            Some(SchemaCatalog::from_edl(&document))
        }
        None => None,
    };

    let mut catalog = SymbolCatalog::new();
    for (namespace, values) in values {
        catalog.register_values(namespace, values);
    }

    let source = fs::read_to_string(&path).map_err(|error| format!("{path}: {error}"))?;
    let symbol_items = completions(&source, offset, &catalog);
    if !symbol_items.is_empty() {
        for completion in symbol_items {
            println!("{}", completion.label);
        }
        return Ok(ExitCode::SUCCESS);
    }

    if let Some(language) = Language::from_path(&path) {
        if language == Language::Esl {
            for completion in esl_completions(&source, offset, schema.as_ref()) {
                println!("{}", completion.label);
            }
            return Ok(ExitCode::SUCCESS);
        }
        if let Some(schema) = schema {
            for completion in schema_completions(&source, offset, &schema, language) {
                println!("{}", completion.label);
            }
        }
        return Ok(ExitCode::SUCCESS);
    }

    if schema.is_some() {
        return Err(format!(
            "{path}: extensão não suportada para completions de schema (use .edl, .esl ou .ebl)"
        ));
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
