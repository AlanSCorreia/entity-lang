//! Host boundary for the EBL runtime.
//!
//! The runtime never mutates game state directly. Reads go through
//! [`BehaviorHost`]; writes and actions are recorded as [`Command`] values and
//! applied by the game after the tick commits.

use std::fmt;

use crate::ebl::SenseDecl;

use super::value::{EntityId, Value};

/// One evaluated argument in a host call.
#[derive(Clone, Debug, PartialEq)]
pub struct CallArg {
    /// Optional named argument (`name: value`).
    pub name: Option<String>,
    /// Evaluated value.
    pub value: Value,
}

/// Target of a deferred host assignment.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandTarget {
    /// Root value of the member chain.
    pub root: Value,
    /// Member names applied to `root`, from left to right.
    pub members: Vec<String>,
}

/// Effect emitted by EBL and applied by the host after a successful tick.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Call an action such as `attack(target)`.
    Action {
        /// Action name.
        name: String,
        /// Evaluated arguments.
        args: Vec<CallArg>,
    },
    /// Assign a value to a host component/property.
    Set {
        /// Assignment target.
        target: CommandTarget,
        /// New value.
        value: Value,
    },
    /// Emit a host event.
    Emit {
        /// Event name.
        name: String,
        /// Evaluated arguments.
        args: Vec<CallArg>,
    },
}

/// Ordered buffer of commands emitted during one execution frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CommandBuffer {
    commands: Vec<Command>,
}

impl CommandBuffer {
    /// Creates an empty buffer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends an action command.
    pub fn action(&mut self, name: impl Into<String>, args: Vec<CallArg>) -> &mut Self {
        self.commands.push(Command::Action {
            name: name.into(),
            args,
        });
        self
    }

    /// Appends a host assignment command.
    pub fn set(&mut self, target: CommandTarget, value: Value) -> &mut Self {
        self.commands.push(Command::Set { target, value });
        self
    }

    /// Appends an event emission command.
    pub fn emit(&mut self, name: impl Into<String>, args: Vec<CallArg>) -> &mut Self {
        self.commands.push(Command::Emit {
            name: name.into(),
            args,
        });
        self
    }

    /// Appends a pre-built command.
    pub fn push(&mut self, command: Command) {
        self.commands.push(command);
    }

    /// Returns the commands in insertion order.
    pub fn commands(&self) -> &[Command] {
        &self.commands
    }

    /// Consumes the buffer and returns its commands.
    pub fn into_commands(self) -> Vec<Command> {
        self.commands
    }

    /// Returns whether no command was recorded.
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    /// Returns the number of recorded commands.
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    pub(crate) fn append(&mut self, commands: impl IntoIterator<Item = Command>) {
        self.commands.extend(commands);
    }
}

/// Error returned by a host read or call.
///
/// Inside a `transaction`, this error rolls back the transaction and runs its
/// `else` block when present. Outside a transaction it aborts the whole tick.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostError {
    /// Human-readable failure reason.
    pub message: String,
}

impl HostError {
    /// Creates a host error with a message.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for HostError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for HostError {}

/// Boundary between EBL and the host game.
///
/// Missing identifiers and members should return [`Value::Null`] rather than an
/// error so optional chains (`target?`) work as intended. Errors are reserved
/// for real host failures or denied actions.
pub trait BehaviorHost {
    /// Resolves a free identifier such as `player`, `target` or `spawn`.
    fn resolve(&mut self, _entity: EntityId, _name: &str) -> Result<Value, HostError> {
        Ok(Value::Null)
    }

    /// Reads a member from an evaluated receiver, such as `target.distance`.
    fn get_member(
        &mut self,
        _entity: EntityId,
        _receiver: &Value,
        _member: &str,
    ) -> Result<Value, HostError> {
        Ok(Value::Null)
    }

    /// Calls a free function such as `find()` or an action such as `attack(target)`.
    fn call_function(
        &mut self,
        _entity: EntityId,
        _name: &str,
        _args: &[CallArg],
        _commands: &mut CommandBuffer,
    ) -> Result<Value, HostError> {
        Ok(Value::Null)
    }

    /// Calls a method on an evaluated receiver, such as `actor.inventory.take(item)`.
    fn call_method(
        &mut self,
        _entity: EntityId,
        _receiver: &Value,
        _method: &str,
        _args: &[CallArg],
        _commands: &mut CommandBuffer,
    ) -> Result<Value, HostError> {
        Ok(Value::Null)
    }

    /// Calls a declared sense, such as `sight.sees(player)`.
    fn call_sense(
        &mut self,
        _entity: EntityId,
        _sense: &SenseDecl,
        _method: &str,
        _args: &[CallArg],
    ) -> Result<Value, HostError> {
        Ok(Value::Null)
    }
}
