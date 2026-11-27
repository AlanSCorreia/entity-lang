//! Deterministic evaluator for ESL v2 expressions.
//!
//! [`EslEvaluator`] resolves `calc()`, `clamp()`, unary signs and `var(--x)`
//! over a `BTreeMap` of custom properties. It never touches the filesystem or
//! any unordered collection, so the same expression and map always produce the
//! same value.
//!
//! Custom property cascade (choosing which declaration wins for a subject) is a
//! separate stage; callers build the variable map and pass it here.

use std::collections::BTreeMap;
use std::fmt;

use crate::esl::{EslBinaryOp, EslExpression, EslUnaryOp, EslValue};

/// Default maximum evaluation depth (nodes on the current expression path).
pub const ESL_DEFAULT_MAX_DEPTH: usize = 64;

/// Operation reported by [`EslEvalError`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EslOperation {
    Add,
    Subtract,
    Multiply,
    Divide,
    UnaryPlus,
    Negate,
    Calc,
    Clamp,
}

impl EslOperation {
    /// Stable, user-facing name for diagnostics.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Add => "soma",
            Self::Subtract => "subtração",
            Self::Multiply => "multiplicação",
            Self::Divide => "divisão",
            Self::UnaryPlus => "sinal unário",
            Self::Negate => "negação",
            Self::Calc => "calc",
            Self::Clamp => "clamp",
        }
    }
}

/// Error returned by [`EslEvaluator`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EslEvalError {
    /// A `var(--name)` reference is not present in the variable map.
    VariableNotFound { name: String },
    /// A custom property holds a `+`/`*` modifier, which is not a value.
    InvalidVariable { name: String },
    /// Custom properties reference each other in a cycle.
    Cycle { chain: Vec<String> },
    /// The expression path exceeded the configured maximum depth.
    DepthExceeded { limit: usize },
    /// Arithmetic divided by zero.
    DivisionByZero,
    /// Arithmetic produced an infinite or NaN result.
    NonFinite,
    /// An operand is not numeric for the requested operation.
    NotNumeric {
        operation: EslOperation,
        found: String,
    },
    /// Both operands are numeric but their kinds or units do not match.
    IncompatibleOperands {
        operation: EslOperation,
        left: String,
        right: String,
    },
    /// `clamp()` arguments are numeric but do not share one kind/unit.
    IncompatibleClamp {
        min: String,
        value: String,
        max: String,
    },
    /// `@cascade strict` found two matching declarations at the same priority.
    AmbiguousCascade {
        property: String,
        layer: Option<String>,
        specificity: u32,
    },
}

impl fmt::Display for EslEvalError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::VariableNotFound { name } => {
                write!(formatter, "custom property não encontrada: '{name}'")
            }
            Self::InvalidVariable { name } => write!(
                formatter,
                "custom property '{name}' usa modificador +/* e não pode ser avaliada"
            ),
            Self::Cycle { chain } => {
                write!(
                    formatter,
                    "ciclo de custom properties: {}",
                    chain.join(" -> ")
                )
            }
            Self::DepthExceeded { limit } => write!(
                formatter,
                "profundidade máxima de avaliação excedida: {limit}"
            ),
            Self::DivisionByZero => write!(formatter, "divisão por zero em expressão ESL"),
            Self::NonFinite => write!(formatter, "resultado numérico não finito em expressão ESL"),
            Self::NotNumeric { operation, found } => {
                write!(
                    formatter,
                    "operando não numérico em {}: {found}",
                    operation.as_str()
                )
            }
            Self::IncompatibleOperands {
                operation,
                left,
                right,
            } => write!(
                formatter,
                "operandos incompatíveis em {}: {left} e {right}",
                operation.as_str()
            ),
            Self::IncompatibleClamp { min, value, max } => write!(
                formatter,
                "argumentos incompatíveis em clamp: {min}, {value} e {max}"
            ),
            Self::AmbiguousCascade {
                property,
                layer,
                specificity,
            } => {
                let layer = layer.as_deref().unwrap_or("<sem layer>");
                write!(
                    formatter,
                    "cascata ambígua em modo strict para '{property}' (layer {layer}, especificidade {specificity})"
                )
            }
        }
    }
}

impl std::error::Error for EslEvalError {}

/// Evaluates ESL v2 expressions deterministically.
///
/// Variables are a `BTreeMap` from custom property name (`--x`) to value.
/// Values may be plain [`EslValue`]s or expressions, which allows `var()` chains
/// while still detecting cycles. Evaluation visits nodes in source order and
/// limits the current path to [`EslEvaluator::max_depth`].
pub struct EslEvaluator<'a> {
    variables: &'a BTreeMap<String, EslValue>,
    max_depth: usize,
}

impl<'a> EslEvaluator<'a> {
    /// Creates an evaluator over `variables` with [`ESL_DEFAULT_MAX_DEPTH`].
    pub const fn new(variables: &'a BTreeMap<String, EslValue>) -> Self {
        Self {
            variables,
            max_depth: ESL_DEFAULT_MAX_DEPTH,
        }
    }

    /// Overrides the maximum evaluation depth.
    ///
    /// The limit must be greater than zero; a depth of `0` makes every
    /// expression fail with [`EslEvalError::DepthExceeded`]. Use a finite value
    /// (the default is [`ESL_DEFAULT_MAX_DEPTH`]) to protect the call stack from
    /// deeply nested host-built ASTs.
    #[must_use]
    pub const fn with_max_depth(mut self, max_depth: usize) -> Self {
        self.max_depth = max_depth;
        self
    }

    /// Returns the configured maximum depth.
    pub const fn max_depth(&self) -> usize {
        self.max_depth
    }

    /// Evaluates `expression` into a concrete [`EslValue`].
    ///
    /// # Errors
    ///
    /// Returns [`EslEvalError`] for missing or invalid custom properties,
    /// cycles, depth exhaustion, division by zero, non-finite results and
    /// incompatible numeric kinds/units.
    pub fn evaluate(&self, expression: &EslExpression) -> Result<EslValue, EslEvalError> {
        let mut stack = Vec::new();
        self.eval_expression(expression, 1, &mut stack)
    }

    fn eval_expression(
        &self,
        expression: &EslExpression,
        depth: usize,
        stack: &mut Vec<String>,
    ) -> Result<EslValue, EslEvalError> {
        if depth > self.max_depth {
            return Err(EslEvalError::DepthExceeded {
                limit: self.max_depth,
            });
        }

        match expression {
            EslExpression::Number(value) => finite(*value).map(EslValue::Number),
            EslExpression::Percentage(value) => finite(*value).map(EslValue::Percentage),
            EslExpression::Unit { value, unit } => finite(*value).map(|value| EslValue::Unit {
                value,
                unit: unit.clone(),
            }),
            EslExpression::Var(name) => self.eval_variable(name, depth, stack),
            EslExpression::Calc(inner) => {
                let value = self.eval_expression(inner, depth + 1, stack)?;
                if is_numeric(&value) {
                    Ok(value)
                } else {
                    Err(EslEvalError::NotNumeric {
                        operation: EslOperation::Calc,
                        found: describe(&value),
                    })
                }
            }
            EslExpression::Clamp { min, value, max } => {
                let min = self.eval_expression(min, depth + 1, stack)?;
                let value = self.eval_expression(value, depth + 1, stack)?;
                let max = self.eval_expression(max, depth + 1, stack)?;
                clamp_values(min, value, max)
            }
            EslExpression::Binary { op, left, right } => {
                let left = self.eval_expression(left, depth + 1, stack)?;
                let right = self.eval_expression(right, depth + 1, stack)?;
                apply_binary(*op, left, right)
            }
            EslExpression::Unary { op, operand } => {
                let operand = self.eval_expression(operand, depth + 1, stack)?;
                apply_unary(*op, operand)
            }
        }
    }

    fn eval_variable(
        &self,
        name: &str,
        depth: usize,
        stack: &mut Vec<String>,
    ) -> Result<EslValue, EslEvalError> {
        if let Some(index) = stack.iter().position(|entry| entry == name) {
            let mut chain = stack[index..].to_vec();
            chain.push(name.to_string());
            return Err(EslEvalError::Cycle { chain });
        }

        let Some(value) = self.variables.get(name) else {
            return Err(EslEvalError::VariableNotFound {
                name: name.to_string(),
            });
        };
        match value {
            EslValue::Expression(expression) => {
                stack.push(name.to_string());
                let result = self.eval_expression(expression, depth + 1, stack);
                stack.pop();
                result
            }
            EslValue::Add(_) | EslValue::Multiply(_) => Err(EslEvalError::InvalidVariable {
                name: name.to_string(),
            }),
            value => Ok(value.clone()),
        }
    }
}

fn finite(value: f32) -> Result<f32, EslEvalError> {
    if !value.is_finite() {
        Err(EslEvalError::NonFinite)
    } else if value == 0.0 {
        Ok(0.0)
    } else {
        Ok(value)
    }
}

fn apply_unary(op: EslUnaryOp, value: EslValue) -> Result<EslValue, EslEvalError> {
    let operation = match op {
        EslUnaryOp::Plus => EslOperation::UnaryPlus,
        EslUnaryOp::Negate => EslOperation::Negate,
    };
    match (op, value) {
        (
            EslUnaryOp::Plus,
            value @ (EslValue::Number(_) | EslValue::Percentage(_) | EslValue::Unit { .. }),
        ) => Ok(value),
        (EslUnaryOp::Negate, EslValue::Number(value)) => finite(-value).map(EslValue::Number),
        (EslUnaryOp::Negate, EslValue::Percentage(value)) => {
            finite(-value).map(EslValue::Percentage)
        }
        (EslUnaryOp::Negate, EslValue::Unit { value, unit }) => {
            finite(-value).map(|value| EslValue::Unit { value, unit })
        }
        (_, value) => Err(EslEvalError::NotNumeric {
            operation,
            found: describe(&value),
        }),
    }
}

fn apply_binary(
    op: EslBinaryOp,
    left: EslValue,
    right: EslValue,
) -> Result<EslValue, EslEvalError> {
    match op {
        EslBinaryOp::Add | EslBinaryOp::Subtract => add_subtract(op, left, right),
        EslBinaryOp::Multiply => multiply(left, right),
        EslBinaryOp::Divide => divide(left, right),
    }
}

fn add_subtract(
    op: EslBinaryOp,
    left: EslValue,
    right: EslValue,
) -> Result<EslValue, EslEvalError> {
    let operation = if op == EslBinaryOp::Add {
        EslOperation::Add
    } else {
        EslOperation::Subtract
    };
    let value = match (left, right) {
        (EslValue::Number(left), EslValue::Number(right)) => {
            EslValue::Number(operate(op, left, right))
        }
        (EslValue::Percentage(left), EslValue::Percentage(right)) => {
            EslValue::Percentage(operate(op, left, right))
        }
        (
            EslValue::Unit {
                value: left,
                unit: left_unit,
            },
            EslValue::Unit {
                value: right,
                unit: right_unit,
            },
        ) if left_unit == right_unit => EslValue::Unit {
            value: operate(op, left, right),
            unit: left_unit,
        },
        (left, right) => return Err(binary_operand_error(operation, &left, &right)),
    };
    finite_value(value)
}

fn operate(op: EslBinaryOp, left: f32, right: f32) -> f32 {
    if op == EslBinaryOp::Add {
        left + right
    } else {
        left - right
    }
}

fn multiply(left: EslValue, right: EslValue) -> Result<EslValue, EslEvalError> {
    let value = match (left, right) {
        (EslValue::Number(left), EslValue::Number(right)) => EslValue::Number(left * right),
        (EslValue::Number(left), EslValue::Percentage(right))
        | (EslValue::Percentage(right), EslValue::Number(left)) => {
            EslValue::Percentage(left * right)
        }
        (EslValue::Number(left), EslValue::Unit { value: right, unit })
        | (EslValue::Unit { value: right, unit }, EslValue::Number(left)) => EslValue::Unit {
            value: left * right,
            unit,
        },
        (left, right) => {
            return Err(binary_operand_error(EslOperation::Multiply, &left, &right));
        }
    };
    finite_value(value)
}

fn divide(left: EslValue, right: EslValue) -> Result<EslValue, EslEvalError> {
    let value = match (left, right) {
        (EslValue::Number(left), EslValue::Number(right)) => {
            EslValue::Number(divide_numbers(left, right)?)
        }
        (EslValue::Percentage(left), EslValue::Number(right)) => {
            EslValue::Percentage(divide_numbers(left, right)?)
        }
        (EslValue::Unit { value: left, unit }, EslValue::Number(right)) => EslValue::Unit {
            value: divide_numbers(left, right)?,
            unit,
        },
        (
            EslValue::Unit {
                value: left,
                unit: left_unit,
            },
            EslValue::Unit {
                value: right,
                unit: right_unit,
            },
        ) if left_unit == right_unit => EslValue::Number(divide_numbers(left, right)?),
        (left, right) => {
            return Err(binary_operand_error(EslOperation::Divide, &left, &right));
        }
    };
    finite_value(value)
}

fn divide_numbers(left: f32, right: f32) -> Result<f32, EslEvalError> {
    if right == 0.0 {
        return Err(EslEvalError::DivisionByZero);
    }
    finite(left / right)
}

fn clamp_values(min: EslValue, value: EslValue, max: EslValue) -> Result<EslValue, EslEvalError> {
    if !is_numeric(&min) || !is_numeric(&value) || !is_numeric(&max) {
        let found = [&min, &value, &max]
            .into_iter()
            .find(|candidate| !is_numeric(candidate))
            .map(describe)
            .unwrap_or_else(|| "valor".to_string());
        return Err(EslEvalError::NotNumeric {
            operation: EslOperation::Clamp,
            found,
        });
    }

    let result = match (&min, &value, &max) {
        (EslValue::Number(min), EslValue::Number(value), EslValue::Number(max)) => {
            EslValue::Number(clamp_scalar(*min, *value, *max))
        }
        (EslValue::Percentage(min), EslValue::Percentage(value), EslValue::Percentage(max)) => {
            EslValue::Percentage(clamp_scalar(*min, *value, *max))
        }
        (
            EslValue::Unit {
                value: min,
                unit: min_unit,
            },
            EslValue::Unit {
                value,
                unit: value_unit,
            },
            EslValue::Unit {
                value: max,
                unit: max_unit,
            },
        ) if min_unit == value_unit && value_unit == max_unit => EslValue::Unit {
            value: clamp_scalar(*min, *value, *max),
            unit: min_unit.clone(),
        },
        _ => {
            return Err(EslEvalError::IncompatibleClamp {
                min: describe(&min),
                value: describe(&value),
                max: describe(&max),
            });
        }
    };
    finite_value(result)
}

/// CSS semantics: `max(min, min(value, max))`. When `min > max`, `min` wins,
/// and `-0.0` is normalised to `0.0` so the result is platform-stable.
fn clamp_scalar(min: f32, value: f32, max: f32) -> f32 {
    let upper = if value > max { max } else { value };
    let clamped = if upper < min { min } else { upper };
    if clamped == 0.0 {
        0.0
    } else {
        clamped
    }
}

fn is_numeric(value: &EslValue) -> bool {
    matches!(
        value,
        EslValue::Number(_) | EslValue::Percentage(_) | EslValue::Unit { .. }
    )
}

fn binary_operand_error(
    operation: EslOperation,
    left: &EslValue,
    right: &EslValue,
) -> EslEvalError {
    if !is_numeric(left) || !is_numeric(right) {
        let found = if is_numeric(left) {
            describe(right)
        } else {
            describe(left)
        };
        EslEvalError::NotNumeric { operation, found }
    } else {
        EslEvalError::IncompatibleOperands {
            operation,
            left: describe(left),
            right: describe(right),
        }
    }
}

fn finite_value(value: EslValue) -> Result<EslValue, EslEvalError> {
    match value {
        EslValue::Number(number) => finite(number).map(EslValue::Number),
        EslValue::Percentage(number) => finite(number).map(EslValue::Percentage),
        EslValue::Unit {
            value: number,
            unit,
        } => finite(number).map(|value| EslValue::Unit { value, unit }),
        other => Ok(other),
    }
}

fn describe(value: &EslValue) -> String {
    match value {
        EslValue::Number(_) => "número".to_string(),
        EslValue::Percentage(_) => "porcentagem".to_string(),
        EslValue::Unit { unit, .. } => format!("unidade '{unit}'"),
        EslValue::Bool(_) => "booleano".to_string(),
        EslValue::String(_) => "string".to_string(),
        EslValue::Symbol(_) => "símbolo".to_string(),
        EslValue::Add(_) | EslValue::Multiply(_) => "modificador numérico".to_string(),
        EslValue::Expression(_) => "expressão".to_string(),
    }
}
