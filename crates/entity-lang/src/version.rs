//! Schema versioning for EDL, ESL and EBL.

/// Current schema version shared by EDL, ESL and EBL.
///
/// Version `1` is the first stable contract. EDL requires an explicit
/// `<edl version="1">` header; ESL and EBL accept files without a header as
/// version 1 for backward compatibility. Unknown major versions are rejected
/// with a diagnostic.
pub const SCHEMA_VERSION: u32 = 1;
