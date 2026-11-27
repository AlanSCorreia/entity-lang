//! Runtime schema shared by EDL components and ESL validation.
//!
//! EDL v1 only declares component instances, so [`SchemaCatalog::from_edl`]
//! infers a best-effort schema from the attributes actually used. When the
//! explicit `<schema>` block lands in EDL v2, that block becomes the
//! authoritative source and this inference remains the v1 fallback.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::edl::EdlDocument;

/// Value type accepted by a component field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum FieldType {
    /// `true` or `false`.
    Bool,
    /// Signed integer without a fractional part.
    Integer,
    /// Finite floating-point number.
    Float,
    /// Hexadecimal color with 3, 4, 6 or 8 digits (case-insensitive).
    Color,
    /// One of the values declared by the field (`values="a,b,c"`).
    Enum,
    /// Any other textual value.
    String,
}

impl FieldType {
    /// Parses the canonical `type` attribute used by EDL `<field>` elements.
    ///
    /// Accepted names are `bool`, `int` (or `integer`), `float`, `color`,
    /// `enum` and `string`.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "bool" => Some(Self::Bool),
            "int" | "integer" => Some(Self::Integer),
            "float" => Some(Self::Float),
            "color" => Some(Self::Color),
            "enum" => Some(Self::Enum),
            "string" => Some(Self::String),
            _ => None,
        }
    }

    /// Returns the canonical name used in EDL.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::Integer => "int",
            Self::Float => "float",
            Self::Color => "color",
            Self::Enum => "enum",
            Self::String => "string",
        }
    }

    /// Returns `true` when `value` is a valid textual representation of this type.
    ///
    /// [`FieldType::Enum`] depends on the allowed values stored in the field;
    /// use [`FieldSchema::accepts_value`] when a schema is available.
    pub fn accepts(self, value: &str) -> bool {
        match self {
            Self::Bool => matches!(value, "true" | "false"),
            Self::Integer => value.parse::<i64>().is_ok(),
            Self::Float => value.parse::<f64>().is_ok_and(f64::is_finite),
            Self::Color => is_color(value),
            Self::Enum => false,
            Self::String => true,
        }
    }
}

/// Semantic scope attached to a field value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum FieldScope {
    /// The value is an entity id resolved against the document entities.
    Entity,
}

impl FieldScope {
    /// Parses the `scope` attribute used by EDL `<field>` elements.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "entity" => Some(Self::Entity),
            _ => None,
        }
    }

    /// Returns the canonical name used in EDL.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Entity => "entity",
        }
    }
}

/// Error returned when a raw value is rejected by a [`FieldSchema`].
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum FieldValueError {
    /// The value does not parse as the field type.
    InvalidType { expected: FieldType, value: String },
    /// The numeric value is below the field minimum.
    BelowMinimum { minimum: f64, value: f64 },
    /// The numeric value is above the field maximum.
    AboveMaximum { maximum: f64, value: f64 },
    /// The value is not one of the declared enum values.
    InvalidEnum { value: String, allowed: Vec<String> },
}

impl fmt::Display for FieldValueError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidType { expected, value } => write!(
                formatter,
                "tipo inválido: esperado {}, encontrado '{value}'",
                expected.name()
            ),
            Self::BelowMinimum { minimum, value } => {
                write!(formatter, "valor {value} abaixo do mínimo {minimum}")
            }
            Self::AboveMaximum { maximum, value } => {
                write!(formatter, "valor {value} acima do máximo {maximum}")
            }
            Self::InvalidEnum { value, allowed } => write!(
                formatter,
                "valor '{value}' fora do enum (aceitos: {})",
                allowed.join(", ")
            ),
        }
    }
}

impl std::error::Error for FieldValueError {}

/// Schema of one component field.
///
/// Numeric bounds are stored as `f64`, so integers above 2^53 lose precision.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct FieldSchema {
    /// Field name as written in the component attributes.
    pub name: String,
    /// Inferred or declared value type.
    pub ty: FieldType,
    /// Inclusive lower bound for numeric fields.
    ///
    /// Ignored for non-numeric types; the EDL parser rejects bounds there.
    pub min: Option<f64>,
    /// Inclusive upper bound for numeric fields.
    ///
    /// Ignored for non-numeric types; the EDL parser rejects bounds there.
    pub max: Option<f64>,
    /// Whether every component instance must provide the field.
    ///
    /// Takes precedence over [`Self::default`]: an instance missing a required
    /// field is still invalid.
    pub required: bool,
    /// Default value declared for the field.
    ///
    /// Validated against type and bounds, but not injected into instances.
    pub default: Option<String>,
    /// Expected unit for numeric values, such as `blocks` or `units/s`.
    pub unit: Option<String>,
    /// Allowed values for [`FieldType::Enum`]; empty for other types.
    pub values: Vec<String>,
    /// Optional semantic scope for the value.
    pub scope: Option<FieldScope>,
}

impl FieldSchema {
    /// Creates a schema for `name` with no bounds, not required and no default.
    pub fn new(name: impl Into<String>, ty: FieldType) -> Self {
        Self {
            name: name.into(),
            ty,
            min: None,
            max: None,
            required: false,
            default: None,
            unit: None,
            values: Vec::new(),
            scope: None,
        }
    }

    /// Sets the inclusive lower bound.
    pub fn with_min(mut self, min: f64) -> Self {
        self.min = Some(min);
        self
    }

    /// Sets the inclusive upper bound.
    pub fn with_max(mut self, max: f64) -> Self {
        self.max = Some(max);
        self
    }

    /// Sets whether the field is required.
    pub fn with_required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// Sets the declared default value.
    ///
    /// The value is validated against the field type and bounds, but is not
    /// injected into component instances.
    pub fn with_default(mut self, default: impl Into<String>) -> Self {
        self.default = Some(default.into());
        self
    }

    /// Sets the expected unit for numeric values.
    pub fn with_unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    /// Sets the allowed values for an [`FieldType::Enum`] field.
    ///
    /// Ignored by [`FieldSchema::accepts_value`] and [`FieldSchema::validate`]
    /// when `ty` is not [`FieldType::Enum`].
    pub fn with_values<I, S>(mut self, values: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.values = values.into_iter().map(Into::into).collect();
        self
    }

    /// Returns `true` when `value` is accepted by this field.
    ///
    /// Unlike [`FieldType::accepts`], this checks the allowed values for
    /// [`FieldType::Enum`].
    pub fn accepts_value(&self, value: &str) -> bool {
        match self.ty {
            FieldType::Enum => self.values.iter().any(|allowed| allowed == value),
            ty => ty.accepts(value),
        }
    }

    /// Sets the semantic scope of the value.
    ///
    /// [`FieldScope::Entity`] is only valid with [`FieldType::String`]; the
    /// EDL parser enforces this, and callers constructing schemas manually
    /// should do the same.
    pub fn with_scope(mut self, scope: FieldScope) -> Self {
        self.scope = Some(scope);
        self
    }

    /// Validates a raw attribute value against type and numeric bounds.
    ///
    /// `required` is checked at the component level, where presence is known.
    ///
    /// # Errors
    ///
    /// Returns [`FieldValueError::InvalidType`] when the value does not parse
    /// as [`Self::ty`], or a bound error when a numeric value falls outside
    /// [`Self::min`]/[`Self::max`].
    pub fn validate(&self, value: &str) -> Result<(), FieldValueError> {
        let number = match self.ty {
            FieldType::Bool => {
                return if matches!(value, "true" | "false") {
                    Ok(())
                } else {
                    Err(FieldValueError::InvalidType {
                        expected: self.ty,
                        value: value.to_string(),
                    })
                };
            }
            FieldType::Integer => {
                Some(
                    value
                        .parse::<i64>()
                        .map_err(|_| FieldValueError::InvalidType {
                            expected: self.ty,
                            value: value.to_string(),
                        })? as f64,
                )
            }
            FieldType::Float => Some(
                value
                    .parse::<f64>()
                    .ok()
                    .filter(|number| number.is_finite())
                    .ok_or(FieldValueError::InvalidType {
                        expected: self.ty,
                        value: value.to_string(),
                    })?,
            ),
            FieldType::Color => {
                return if is_color(value) {
                    Ok(())
                } else {
                    Err(FieldValueError::InvalidType {
                        expected: self.ty,
                        value: value.to_string(),
                    })
                };
            }
            FieldType::Enum => {
                return if self.accepts_value(value) {
                    Ok(())
                } else {
                    Err(FieldValueError::InvalidEnum {
                        value: value.to_string(),
                        allowed: self.values.clone(),
                    })
                };
            }
            FieldType::String => return Ok(()),
        };

        if let Some(number) = number {
            if let Some(minimum) = self.min {
                if number < minimum {
                    return Err(FieldValueError::BelowMinimum {
                        minimum,
                        value: number,
                    });
                }
            }
            if let Some(maximum) = self.max {
                if number > maximum {
                    return Err(FieldValueError::AboveMaximum {
                        maximum,
                        value: number,
                    });
                }
            }
        }
        Ok(())
    }
}

/// Schema of one component and its fields.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct ComponentSchema {
    /// Component name as written in `<component name="...">`.
    pub name: String,
    /// Fields keyed by name; iteration is sorted for determinism.
    pub fields: BTreeMap<String, FieldSchema>,
}

impl ComponentSchema {
    /// Creates an empty schema for `name`.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            fields: BTreeMap::new(),
        }
    }

    /// Returns the schema of `name`, when present.
    pub fn field(&self, name: &str) -> Option<&FieldSchema> {
        self.fields.get(name)
    }

    /// Inserts `field`, returning the previous schema with the same name.
    pub fn insert_field(&mut self, field: FieldSchema) -> Option<FieldSchema> {
        self.fields.insert(field.name.clone(), field)
    }
}

/// Collection of component schemas available to a document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SchemaCatalog {
    components: BTreeMap<String, ComponentSchema>,
}

impl SchemaCatalog {
    /// Creates an empty catalog.
    pub const fn new() -> Self {
        Self {
            components: BTreeMap::new(),
        }
    }

    /// Infers a catalog from the component instances of `document`.
    ///
    /// When the document declares an explicit `<schema>` block, that catalog is
    /// returned unchanged. Otherwise, components and fields are collected in
    /// sorted order. A field is `required` when every instance of its component
    /// provides it. Numeric bounds come from the observed values. Mixed numeric
    /// fields become [`FieldType::Float`]; any other type conflict falls back to
    /// [`FieldType::String`]. Enums are never inferred: they require an explicit
    /// `<schema>` with `values`. Defaults are never inferred.
    ///
    /// Bounds use `f64`, so integers above 2^53 lose precision; integers that
    /// do not fit `i64` are classified as [`FieldType::Float`].
    pub fn from_edl(document: &EdlDocument) -> Self {
        if let Some(schema) = &document.schema {
            return schema.clone();
        }

        let mut instances: BTreeMap<String, usize> = BTreeMap::new();
        let mut fields: BTreeMap<String, BTreeMap<String, FieldStats>> = BTreeMap::new();

        for entity in document.entities() {
            for component in &entity.components {
                *instances.entry(component.name.clone()).or_default() += 1;
                let component_fields = fields.entry(component.name.clone()).or_default();
                for (name, value) in &component.attributes {
                    component_fields
                        .entry(name.clone())
                        .or_default()
                        .observe(value);
                }
            }
        }

        let mut catalog = Self::new();
        for (component_name, component_fields) in fields {
            let instance_count = instances.get(&component_name).copied().unwrap_or_default();
            let mut schema = ComponentSchema::new(component_name);
            for (field_name, stats) in component_fields {
                schema.insert_field(stats.into_schema(field_name, instance_count));
            }
            catalog.insert_component(schema);
        }
        catalog
    }

    /// Returns the schema of `name`, when present.
    pub fn component(&self, name: &str) -> Option<&ComponentSchema> {
        self.components.get(name)
    }

    /// Iterates over component schemas in sorted order.
    pub fn components(&self) -> impl Iterator<Item = &ComponentSchema> {
        self.components.values()
    }

    /// Returns the number of registered components.
    pub fn len(&self) -> usize {
        self.components.len()
    }

    /// Returns `true` when no component is registered.
    pub fn is_empty(&self) -> bool {
        self.components.is_empty()
    }

    /// Inserts `component`, returning the previous schema with the same name.
    pub fn insert_component(&mut self, component: ComponentSchema) -> Option<ComponentSchema> {
        self.components.insert(component.name.clone(), component)
    }
}

#[derive(Clone, Debug, Default)]
struct FieldStats {
    occurrences: usize,
    types: BTreeSet<FieldType>,
    numeric_min: Option<f64>,
    numeric_max: Option<f64>,
}

impl FieldStats {
    fn observe(&mut self, value: &str) {
        self.occurrences += 1;
        self.types.insert(infer_type(value));
        if let Some(number) = parse_number(value) {
            self.numeric_min = Some(self.numeric_min.map_or(number, |min| min.min(number)));
            self.numeric_max = Some(self.numeric_max.map_or(number, |max| max.max(number)));
        }
    }

    fn into_schema(self, name: String, instance_count: usize) -> FieldSchema {
        let ty = merge_types(&self.types);
        let numeric = matches!(ty, FieldType::Integer | FieldType::Float);
        let mut schema =
            FieldSchema::new(name, ty).with_required(self.occurrences == instance_count);
        if numeric {
            schema.min = self.numeric_min;
            schema.max = self.numeric_max;
        }
        schema
    }
}

fn infer_type(value: &str) -> FieldType {
    if matches!(value, "true" | "false") {
        FieldType::Bool
    } else if value.parse::<i64>().is_ok() {
        FieldType::Integer
    } else if value.parse::<f64>().is_ok_and(f64::is_finite) {
        FieldType::Float
    } else if is_color(value) {
        FieldType::Color
    } else {
        FieldType::String
    }
}

fn parse_number(value: &str) -> Option<f64> {
    if matches!(infer_type(value), FieldType::Integer | FieldType::Float) {
        value.parse().ok()
    } else {
        None
    }
}

fn is_color(value: &str) -> bool {
    value.strip_prefix('#').is_some_and(|digits| {
        matches!(digits.len(), 3 | 4 | 6 | 8) && digits.bytes().all(|byte| byte.is_ascii_hexdigit())
    })
}

fn merge_types(types: &BTreeSet<FieldType>) -> FieldType {
    let mut seen = types.iter().copied();
    match (seen.next(), seen.next()) {
        (Some(only), None) => only,
        (None, _) => FieldType::String,
        _ if types
            .iter()
            .all(|ty| matches!(ty, FieldType::Integer | FieldType::Float)) =>
        {
            FieldType::Float
        }
        _ => FieldType::String,
    }
}
