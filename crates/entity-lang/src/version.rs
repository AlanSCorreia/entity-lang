//! Schema versioning for EDL, ESL and EBL.

use std::fmt;
use std::ops::RangeInclusive;

/// Lowest schema version accepted by this build.
pub const MIN_SCHEMA_VERSION: u32 = 1;

/// Highest schema version accepted by this build.
pub const MAX_SCHEMA_VERSION: u32 = 1;

/// Current schema version shared by EDL, ESL and EBL.
///
/// Version `1` is the first stable contract. EDL requires an explicit
/// `<edl version="1">` header; ESL and EBL accept files without a header as
/// version `SCHEMA_VERSION` for backward compatibility. Documents outside
/// [`SUPPORTED_SCHEMA_VERSIONS`] are rejected with a diagnostic.
pub const SCHEMA_VERSION: u32 = MAX_SCHEMA_VERSION;

/// Inclusive range of schema versions accepted by this build.
pub const SUPPORTED_SCHEMA_VERSIONS: RangeInclusive<u32> = MIN_SCHEMA_VERSION..=MAX_SCHEMA_VERSION;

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
