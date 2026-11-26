//! Entity Language: parsers, ASTs and validators for EDL, ESL and EBL.
//!
//! The crate is independent of any ECS or game engine. Bevy integration lives in
//! the companion crate `entity-lang-bevy`.
//!
//! - **EDL** (`.edl`): entity/component definitions.
//! - **ESL** (`.esl`): selector cascade with `stats` and `visual` domains.
//! - **EBL** (`.ebl`): behavior modules with states, events, timers and transactions.

pub mod catalog;
pub mod ebl;
pub mod edl;
pub mod error;
pub mod esl;
pub mod interner;
pub mod span;

pub use catalog::SymbolCatalog;
pub use ebl::{parse_ebl, validate_ebl, EblModule};
pub use edl::{parse_edl, EdlDocument};
pub use error::{Diagnostic, ErrorKind};
pub use esl::{parse_esl, EslContext, EslDomain, EslStylesheet, EslValue};
pub use interner::{SymbolId, SymbolInterner};
pub use span::Span;
