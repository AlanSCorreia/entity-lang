//! Schema versioning for EDL, ESL and EBL.

use std::fmt;
use std::ops::RangeInclusive;

/// Lowest schema version accepted by this build.
pub const MIN_SCHEMA_VERSION: u32 = 1;

/// Highest schema version accepted by this build.
pub const MAX_SCHEMA_VERSION: u32 = 2;

/// Default schema version assumed when a document omits its header.
///
/// Version `2` is the stable contract: EDL gains the `<schema>` block and ESL
/// gains expressions, layers and strict cascade. Explicit `@version 1;` (or
/// `version 1;` in EBL) keeps the legacy grammar for existing content.
pub const SCHEMA_VERSION: u32 = 2;

/// Inclusive range of schema versions accepted by this build.
pub const SUPPORTED_SCHEMA_VERSIONS: RangeInclusive<u32> = MIN_SCHEMA_VERSION..=MAX_SCHEMA_VERSION;

/// Schema version that introduced the EDL `<schema>` block.
pub const EDL_SCHEMA_BLOCK_VERSION: u32 = 2;

/// ESL version that introduced `calc()`, `clamp()` and `var(--x)` expressions.
pub const ESL_EXPRESSION_VERSION: u32 = 2;

/// ESL version that introduced `@layer` and `@cascade strict`.
pub const ESL_LAYER_VERSION: u32 = 2;

/// Returns `true` when `version` is accepted by this build.
pub const fn is_supported_schema_version(version: u32) -> bool {
    version >= MIN_SCHEMA_VERSION && version <= MAX_SCHEMA_VERSION
}

/// Returns a human-readable label for the supported range.
///
/// A single supported version renders as `"1"`; a range renders as `"1..=2"`.
pub fn supported_versions_label() -> String {
    if MIN_SCHEMA_VERSION == MAX_SCHEMA_VERSION {
        MIN_SCHEMA_VERSION.to_string()
    } else {
        format!("{MIN_SCHEMA_VERSION}..={MAX_SCHEMA_VERSION}")
    }
}

/// Builds the standard message for a schema version outside the supported range.
///
/// `language` names the format (`"EDL"`, `"ESL"` or `"EBL"`) and `version` is
/// the parsed value; non-integer input is reported using that value.
pub fn unsupported_version_message(language: &str, version: impl fmt::Display) -> String {
    format!(
        "versão {language} não suportada: {version} (suportado: {})",
        supported_versions_label()
    )
}
