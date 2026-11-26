//! EBL — Entity Behavior Language.

mod ast;
mod lexer;
mod parser;
mod validate;

pub use ast::*;
pub use parser::parse_ebl as parse_ebl_unvalidated;
pub use validate::validate_ebl;

use crate::catalog::SymbolCatalog;
use crate::error::Diagnostic;

/// Parses and validates an EBL module.
pub fn parse_ebl(source: &str) -> Result<EblModule, Diagnostic> {
    let module = parse_ebl_unvalidated(source)?;
    validate_ebl(&module, &SymbolCatalog::new())?;
    Ok(module)
}
