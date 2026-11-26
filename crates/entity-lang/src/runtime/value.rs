//! Runtime values and identifiers.

use std::fmt;

use crate::ebl::SymbolRef;

/// Stable entity identifier chosen by the host game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EntityId(pub u64);

impl fmt::Display for EntityId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "entity:{}", self.0)
    }
}

/// A value produced by EBL evaluation.
///
/// Numeric units are parse-time metadata; the runtime evaluates numbers as
/// `f32` and does not perform dimensional analysis yet.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Absent value (`null`/`none`).
    Null,
    /// Boolean value.
    Bool(bool),
    /// Numeric value.
    Number(f32),
    /// UTF-8 string value.
    String(String),
    /// Symbol such as `SKILL::woodcutting`.
    Symbol(SymbolRef),
    /// Reference to a host entity.
    Entity(EntityId),
    /// Ordered list of values.
    List(Vec<Value>),
}

impl Value {
    /// Returns whether this is [`Value::Null`].
    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    /// Returns whether this value is present (not [`Value::Null`]).
    pub fn is_present(&self) -> bool {
        !self.is_null()
    }

    /// Returns the truthiness used by `if`, `not`, `and` and `or`.
    pub fn truthy(&self) -> bool {
        match self {
            Self::Null => false,
            Self::Bool(value) => *value,
            Self::Number(value) => *value != 0.0,
            Self::String(value) => !value.is_empty(),
            Self::Symbol(_) | Self::Entity(_) => true,
            Self::List(values) => !values.is_empty(),
        }
    }

    /// Returns the numeric payload, when this is a number.
    pub fn as_number(&self) -> Option<f32> {
        match self {
            Self::Number(value) => Some(*value),
            _ => None,
        }
    }

    /// Returns the boolean payload, when this is a boolean.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// Returns the string payload, when this is a string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            _ => None,
        }
    }

    /// Returns the entity payload, when this is an entity reference.
    pub fn as_entity(&self) -> Option<EntityId> {
        match self {
            Self::Entity(value) => Some(*value),
            _ => None,
        }
    }

    /// Returns the list payload, when this is a list.
    pub fn as_list(&self) -> Option<&[Value]> {
        match self {
            Self::List(values) => Some(values),
            _ => None,
        }
    }

    /// Returns a stable name for diagnostics.
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Bool(_) => "bool",
            Self::Number(_) => "number",
            Self::String(_) => "string",
            Self::Symbol(_) => "symbol",
            Self::Entity(_) => "entity",
            Self::List(_) => "list",
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Null => formatter.write_str("null"),
            Self::Bool(value) => write!(formatter, "{value}"),
            Self::Number(value) => write!(formatter, "{value}"),
            Self::String(value) => write!(formatter, "{value:?}"),
            Self::Symbol(symbol) => {
                write!(formatter, "{}::{}", symbol.namespace, symbol.name)?;
                if let Some(custom) = &symbol.custom {
                    write!(formatter, "custom({custom:?})")?;
                }
                Ok(())
            }
            Self::Entity(entity) => write!(formatter, "{entity}"),
            Self::List(values) => {
                formatter.write_str("[")?;
                for (index, value) in values.iter().enumerate() {
                    if index > 0 {
                        formatter.write_str(", ")?;
                    }
                    write!(formatter, "{value}")?;
                }
                formatter.write_str("]")
            }
        }
    }
}

impl From<f32> for Value {
    fn from(value: f32) -> Self {
        Self::Number(value)
    }
}

impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<String> for Value {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Self::String(value.to_string())
    }
}

impl From<EntityId> for Value {
    fn from(value: EntityId) -> Self {
        Self::Entity(value)
    }
}

impl From<SymbolRef> for Value {
    fn from(value: SymbolRef) -> Self {
        Self::Symbol(value)
    }
}

impl From<Vec<Value>> for Value {
    fn from(value: Vec<Value>) -> Self {
        Self::List(value)
    }
}
