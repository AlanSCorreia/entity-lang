//! Entity Language: parsers, ASTs and validators for EDL, ESL and EBL.
//!
//! The crate is independent of any ECS or game engine. Bevy integration lives in
//! the companion crate `entity-lang-bevy`.
//!
//! - **EDL** (`.edl`): entity/component definitions.
//! - **ESL** (`.esl`): selector cascade with `stats` and `visual` domains.
//! - **EBL** (`.ebl`): behavior modules with states, events, timers and transactions.

pub mod catalog;
pub mod completion;
pub mod ebl;
pub mod edl;
pub mod error;
pub mod esl;
pub mod esl_eval;
pub mod format;
pub mod interner;
pub mod runtime;
pub mod schema;
pub mod span;
pub mod version;

pub use catalog::SymbolCatalog;
pub use completion::{
    completions, esl_completions, schema_completions, symbol_context, Completion, SchemaCompletion,
    SymbolContext,
};
pub use ebl::{parse_ebl, validate_ebl, EblModule};
pub use edl::{
    parse_edl, parse_edl_unresolved, parse_edl_with_includes, validate_edl, EdlDocument, EdlEntity,
    EdlInclude, IncludeError, IncludeResolver,
};
pub use error::{Diagnostic, Diagnostics, ErrorKind};
pub use esl::{
    parse_esl, validate_esl, validate_esl_against, validate_esl_against_context, EslBinaryOp,
    EslCascadePolicy, EslCombinator, EslCompound, EslContext, EslDomain, EslExpression, EslPseudo,
    EslSelector, EslStylesheet, EslSubject, EslUnaryOp, EslValue,
};
pub use esl_eval::{EslEvalError, EslEvaluator, EslOperation, ESL_DEFAULT_MAX_DEPTH};
pub use format::{format_ebl, format_edl, format_esl, format_source, Language};
pub use interner::{SymbolId, SymbolInterner};
pub use runtime::{
    BehaviorHost, Command, CommandBuffer, CostProfile, EntityId, Event, HandlerCost, HandlerReport,
    Instance, Runtime, TickConfig, TickReport, TimerKind, TraceEvent, Transition, TransitionReason,
    Value,
};
pub use schema::{
    ComponentSchema, FieldSchema, FieldScope, FieldType, FieldValueError, SchemaCatalog,
};
pub use span::Span;
pub use version::{
    is_supported_schema_version, MAX_SCHEMA_VERSION, MIN_SCHEMA_VERSION, SCHEMA_VERSION,
    SUPPORTED_SCHEMA_VERSIONS,
};
