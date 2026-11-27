//! ESL — Entity Style Language.
//!
//! A CSS-like cascade with explicit domains:
//!
//! ```text
//! @domain stats;
//! entity.actor { health: 100; speed: 4.5 units/s; }
//! entity.actor:burning { health: *0.9; }
//!
//! @domain visual;
//! #player { tint: "#ffcc00"; }
//! ```

use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

use crate::error::Diagnostic;
use crate::esl_eval::{EslEvalError, EslEvaluator};
use crate::schema::{FieldSchema, FieldScope, FieldType, SchemaCatalog};
use crate::span::{SourceMap, Span};

static EMPTY_CLASSES: LazyLock<HashSet<String>> = LazyLock::new(HashSet::new);
static EMPTY_ATTRIBUTES: LazyLock<BTreeMap<String, String>> = LazyLock::new(BTreeMap::new);

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum EslCascadePolicy {
    /// Last declaration wins on equal layer/specificity priority.
    LastWins,
    /// Equal-priority declarations for the same property are ambiguous.
    #[default]
    Strict,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum EslDomain {
    Stats,
    Visual,
}

impl EslDomain {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "stats" => Some(Self::Stats),
            "visual" => Some(Self::Visual),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Stats => "stats",
            Self::Visual => "visual",
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EslAttributeOp {
    Exists,
    Eq,
    NotEq,
    Ge,
    Le,
    Gt,
    Lt,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EslAttribute {
    pub key: String,
    pub op: EslAttributeOp,
    pub value: String,
}

/// Combinator between two compound selectors.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EslCombinator {
    /// Whitespace: the left side matches any ancestor.
    Descendant,
    /// `>`: the left side matches the direct parent.
    Child,
}

/// `:not(...)` / `:is(...)` pseudo-class.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EslPseudo {
    /// None of the selectors may match.
    Not(Vec<EslSelector>),
    /// At least one of the selectors must match.
    Is(Vec<EslSelector>),
}

/// One compound selector such as `entity.actor:burning[level>=2]:not(.dead)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EslCompound {
    pub tag: Option<String>,
    pub id: Option<String>,
    pub classes: Vec<String>,
    pub states: Vec<String>,
    pub attributes: Vec<EslAttribute>,
    pub pseudos: Vec<EslPseudo>,
}

impl EslCompound {
    fn matches(&self, context: &EslContext<'_>) -> bool {
        if !context.subject.bound {
            return false;
        }
        let subject = &context.subject;
        if let Some(target) = &self.tag {
            if target != subject.tag {
                return false;
            }
        }
        if let Some(target) = &self.id {
            if normalize_selector_id(target) != normalize_selector_id(subject.id) {
                return false;
            }
        }
        if !self
            .classes
            .iter()
            .all(|class| subject.classes.contains(class))
        {
            return false;
        }
        if !self
            .states
            .iter()
            .all(|state| subject.states.contains(state))
        {
            return false;
        }
        if !self
            .attributes
            .iter()
            .all(|test| attribute_matches(test, subject.attributes))
        {
            return false;
        }
        self.pseudos.iter().all(|pseudo| match pseudo {
            EslPseudo::Not(selectors) => {
                !selectors.iter().any(|selector| selector.matches(context))
            }
            EslPseudo::Is(selectors) => selectors.iter().any(|selector| selector.matches(context)),
        })
    }

    fn specificity(&self) -> u32 {
        let mut specificity = 0u32;
        if self.tag.is_some() {
            specificity += 1;
        }
        if self.id.is_some() {
            specificity += 100;
        }
        specificity += 10 * (self.classes.len() + self.states.len() + self.attributes.len()) as u32;
        for pseudo in &self.pseudos {
            let selectors = match pseudo {
                EslPseudo::Not(selectors) | EslPseudo::Is(selectors) => selectors,
            };
            specificity += selectors
                .iter()
                .map(|selector| selector.specificity)
                .max()
                .unwrap_or(0);
        }
        specificity
    }
}

/// Complex selector: compounds from the leftmost ancestor to the subject.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EslSelector {
    pub compounds: Vec<EslCompound>,
    /// One combinator between each adjacent pair of `compounds`.
    pub combinators: Vec<EslCombinator>,
    pub specificity: u32,
}

impl EslSelector {
    /// Matches this selector against `context`.
    ///
    /// `context.ancestors` is ordered nearest parent first.
    pub fn matches(&self, context: &EslContext<'_>) -> bool {
        if self.compounds.is_empty() || self.combinators.len() + 1 != self.compounds.len() {
            return false;
        }
        let Some(subject) = self.compounds.last() else {
            return false;
        };
        if !subject.matches(context) {
            return false;
        }
        if self.compounds.len() == 1 {
            return true;
        }

        // Memoise (compound index, first allowed ancestor). A descendant step
        // needs backtracking because a later `>` may only match a farther
        // ancestor.
        let mut memo = vec![vec![None; context.ancestors.len() + 1]; self.compounds.len() - 1];
        self.matches_ancestors(self.compounds.len() - 2, 0, context, &mut memo)
    }

    fn matches_ancestors(
        &self,
        index: usize,
        start: usize,
        context: &EslContext<'_>,
        memo: &mut [Vec<Option<bool>>],
    ) -> bool {
        if let Some(result) = memo[index][start] {
            return result;
        }
        let result = match self.combinators[index] {
            EslCombinator::Child => {
                start < context.ancestors.len()
                    && self.compounds[index].matches(&ancestor_context(context, start))
                    && index
                        .checked_sub(1)
                        .is_none_or(|next| self.matches_ancestors(next, start + 1, context, memo))
            }
            EslCombinator::Descendant => {
                let mut matched = false;
                for candidate in start..context.ancestors.len() {
                    if self.compounds[index].matches(&ancestor_context(context, candidate))
                        && index.checked_sub(1).is_none_or(|next| {
                            self.matches_ancestors(next, candidate + 1, context, memo)
                        })
                    {
                        matched = true;
                        break;
                    }
                }
                matched
            }
        };
        memo[index][start] = Some(result);
        result
    }
}

fn ancestor_context<'a>(context: &'a EslContext<'a>, index: usize) -> EslContext<'a> {
    EslContext {
        subject: context.ancestors[index],
        ancestors: &context.ancestors[index + 1..],
    }
}

fn normalize_selector_id(value: &str) -> String {
    value.replace("::", ":")
}

fn attribute_matches(test: &EslAttribute, attributes: &BTreeMap<String, String>) -> bool {
    let Some(value) = attributes.get(&test.key) else {
        return test.op == EslAttributeOp::NotEq;
    };
    match test.op {
        EslAttributeOp::Exists => true,
        EslAttributeOp::Eq => value == &test.value,
        EslAttributeOp::NotEq => value != &test.value,
        EslAttributeOp::Ge | EslAttributeOp::Le | EslAttributeOp::Gt | EslAttributeOp::Lt => {
            let (Ok(left), Ok(right)) = (value.parse::<f32>(), test.value.parse::<f32>()) else {
                return false;
            };
            match test.op {
                EslAttributeOp::Ge => left >= right,
                EslAttributeOp::Le => left <= right,
                EslAttributeOp::Gt => left > right,
                EslAttributeOp::Lt => left < right,
                _ => false,
            }
        }
    }
}

/// Operator inside an ESL `calc()` expression.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EslBinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
}

/// Unary sign inside an ESL expression.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EslUnaryOp {
    Plus,
    Negate,
}

/// Expression parsed from ESL v2 `calc()`, `clamp()` or `var(--x)`.
///
/// Expressions are a distinct AST node from [`EslValue::Symbol`]; a v1
/// stylesheet keeps parsing the same text as a symbol, so the new syntax is
/// opt-in through `@version 2`.
#[derive(Clone, Debug, PartialEq)]
pub enum EslExpression {
    Number(f32),
    Percentage(f32),
    Unit {
        value: f32,
        unit: String,
    },
    Var(String),
    Calc(Box<EslExpression>),
    Clamp {
        min: Box<EslExpression>,
        value: Box<EslExpression>,
        max: Box<EslExpression>,
    },
    Binary {
        op: EslBinaryOp,
        left: Box<EslExpression>,
        right: Box<EslExpression>,
    },
    Unary {
        op: EslUnaryOp,
        operand: Box<EslExpression>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum EslValue {
    Number(f32),
    Percentage(f32),
    Unit {
        value: f32,
        unit: String,
    },
    Bool(bool),
    String(String),
    Symbol(String),
    Add(f32),
    Multiply(f32),
    /// `calc()`, `clamp()` or `var(--x)` expression (ESL v2).
    Expression(EslExpression),
}

impl EslValue {
    pub fn as_number(&self) -> Option<f32> {
        match self {
            Self::Number(value) | Self::Add(value) | Self::Multiply(value) => Some(*value),
            Self::Percentage(value) => Some(*value / 100.0),
            Self::Unit { value, .. } => Some(*value),
            Self::Bool(value) => Some(u8::from(*value) as f32),
            Self::String(_) | Self::Symbol(_) | Self::Expression(_) => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) | Self::Symbol(value) => Some(value),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EslDeclaration {
    pub property: String,
    pub value: EslValue,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EslRule {
    pub selector: EslSelector,
    pub declarations: Vec<EslDeclaration>,
    /// Layer active when the rule was declared, if any.
    pub layer: Option<String>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EslDomainBlock {
    pub domain: EslDomain,
    pub rules: Vec<EslRule>,
}

/// One element in the selector tree.
#[derive(Clone, Copy, Debug)]
pub struct EslSubject<'a> {
    pub tag: &'a str,
    pub id: &'a str,
    pub classes: &'a HashSet<String>,
    pub states: &'a HashSet<String>,
    pub attributes: &'a BTreeMap<String, String>,
    /// `false` for hierarchy gaps that must not match any compound selector.
    pub bound: bool,
}

/// Selector context: the subject plus its ancestors, nearest parent first.
#[derive(Clone, Copy, Debug)]
pub struct EslContext<'a> {
    pub subject: EslSubject<'a>,
    pub ancestors: &'a [EslSubject<'a>],
}

impl<'a> EslSubject<'a> {
    /// Creates a subject from its parts.
    pub const fn new(
        tag: &'a str,
        id: &'a str,
        classes: &'a HashSet<String>,
        states: &'a HashSet<String>,
        attributes: &'a BTreeMap<String, String>,
    ) -> Self {
        Self {
            tag,
            id,
            classes,
            states,
            attributes,
            bound: true,
        }
    }

    /// Creates a hierarchy gap that never matches a compound selector.
    ///
    /// The adapter inserts gaps for ancestors without an `EslBinding`, so `>`
    /// keeps meaning "direct parent" instead of collapsing the chain.
    pub fn gap() -> Self {
        Self {
            tag: "",
            id: "",
            classes: &EMPTY_CLASSES,
            states: &EMPTY_CLASSES,
            attributes: &EMPTY_ATTRIBUTES,
            bound: false,
        }
    }
}

impl<'a> EslContext<'a> {
    /// Creates a context without ancestors.
    pub const fn new(subject: EslSubject<'a>) -> Self {
        Self {
            subject,
            ancestors: &[],
        }
    }

    /// Creates a context from the subject fields without ancestors.
    pub const fn from_parts(
        tag: &'a str,
        id: &'a str,
        classes: &'a HashSet<String>,
        states: &'a HashSet<String>,
        attributes: &'a BTreeMap<String, String>,
    ) -> Self {
        Self::new(EslSubject::new(tag, id, classes, states, attributes))
    }

    /// Creates a context with ancestors ordered nearest parent first.
    pub const fn with_ancestors(subject: EslSubject<'a>, ancestors: &'a [EslSubject<'a>]) -> Self {
        Self { subject, ancestors }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EslStylesheet {
    pub version: u32,
    pub blocks: Vec<EslDomainBlock>,
    /// Declared layers in declaration order (earlier layers have lower
    /// priority). Unlayered rules have the highest priority.
    pub layers: Vec<String>,
    pub cascade: EslCascadePolicy,
}

impl Default for EslStylesheet {
    fn default() -> Self {
        Self {
            version: crate::version::SCHEMA_VERSION,
            blocks: Vec::new(),
            layers: Vec::new(),
            cascade: EslCascadePolicy::Strict,
        }
    }
}

impl EslStylesheet {
    pub fn rules(&self, domain: EslDomain) -> impl Iterator<Item = &EslRule> {
        self.blocks
            .iter()
            .filter(move |block| block.domain == domain)
            .flat_map(|block| block.rules.iter())
    }

    /// Returns the cascaded custom properties matching `context`.
    ///
    /// Custom properties are not domain-scoped: declarations from every block
    /// participate. Rules are ordered by layer priority (unlayered highest,
    /// later layers above earlier ones), then selector specificity; ties use
    /// document order (the last matching declaration). Values keep their raw
    /// form, including expressions, so `var()` chains are resolved lazily by
    /// [`EslEvaluator`].
    ///
    /// This infallible view ignores [`EslCascadePolicy::Strict`] ambiguities;
    /// use [`Self::try_custom_properties`] to observe them.
    pub fn custom_properties(&self, context: &EslContext<'_>) -> BTreeMap<String, EslValue> {
        self.collect_custom_properties(context).0
    }

    /// Fallible variant of [`Self::custom_properties`].
    ///
    /// # Errors
    ///
    /// In [`EslCascadePolicy::Strict`], returns
    /// [`EslEvalError::AmbiguousCascade`] when two declarations for the same
    /// custom property share the winning layer/specificity priority.
    pub fn try_custom_properties(
        &self,
        context: &EslContext<'_>,
    ) -> Result<BTreeMap<String, EslValue>, EslEvalError> {
        let (properties, ambiguities) = self.collect_custom_properties(context);
        if self.cascade == EslCascadePolicy::Strict {
            if let Some(error) = ambiguities.into_iter().next() {
                return Err(error);
            }
        }
        Ok(properties)
    }

    fn collect_custom_properties(
        &self,
        context: &EslContext<'_>,
    ) -> (BTreeMap<String, EslValue>, Vec<EslEvalError>) {
        // name -> (layer rank, specificity, occurrences, layer, value)
        let mut best: BTreeMap<String, (usize, u32, usize, Option<String>, EslValue)> =
            BTreeMap::new();
        for rule in self.blocks.iter().flat_map(|block| block.rules.iter()) {
            if !selector_matches(&rule.selector, context) {
                continue;
            }
            let rank = self.layer_rank(rule.layer.as_deref());
            for declaration in &rule.declarations {
                if !declaration.property.starts_with("--") {
                    continue;
                }
                match best.get_mut(&declaration.property) {
                    None => {
                        best.insert(
                            declaration.property.clone(),
                            (
                                rank,
                                rule.selector.specificity,
                                1,
                                rule.layer.clone(),
                                declaration.value.clone(),
                            ),
                        );
                    }
                    Some((best_rank, best_specificity, count, layer, value)) => {
                        let priority = (rank, rule.selector.specificity);
                        let best_priority = (*best_rank, *best_specificity);
                        if priority > best_priority {
                            *best_rank = rank;
                            *best_specificity = rule.selector.specificity;
                            *count = 1;
                            *layer = rule.layer.clone();
                            *value = declaration.value.clone();
                        } else if priority == best_priority {
                            *count += 1;
                            *value = declaration.value.clone();
                        }
                    }
                }
            }
        }

        let ambiguities = best
            .iter()
            .filter(|(_, (_, _, count, _, _))| *count > 1)
            .map(
                |(property, (_, specificity, _, layer, _))| EslEvalError::AmbiguousCascade {
                    property: property.clone(),
                    layer: layer.clone(),
                    specificity: *specificity,
                },
            )
            .collect();
        let properties = best
            .into_iter()
            .map(|(name, (_, _, _, _, value))| (name, value))
            .collect();
        (properties, ambiguities)
    }

    fn layer_rank(&self, layer: Option<&str>) -> usize {
        match layer {
            // Unlayered rules sit above every declared layer.
            None => self.layers.len() + 1,
            // Unknown layers (only reachable through hand-built ASTs) rank
            // below declared layers instead of tying with unlayered rules.
            Some(name) => self
                .layers
                .iter()
                .position(|declared| declared == name)
                .map_or(0, |index| index + 1),
        }
    }

    /// Resolves a numeric stat using `(base + sum(adds)) * product(multiplies)`.
    ///
    /// Expressions are evaluated with [`Self::custom_properties`]. If evaluation
    /// fails, the whole resolution falls back to `default_base`; use
    /// [`Self::try_resolve_number`] to observe the error.
    pub fn resolve_number(
        &self,
        context: &EslContext<'_>,
        property: &str,
        default_base: f32,
    ) -> f32 {
        self.try_resolve_number(context, property, default_base)
            .unwrap_or(default_base)
    }

    /// Fallible variant of [`Self::resolve_number`].
    ///
    /// # Errors
    ///
    /// Returns [`EslEvalError`] when a matching expression cannot be evaluated
    /// (missing or cyclic custom property, depth limit, invalid arithmetic) or
    /// when [`EslCascadePolicy::Strict`] finds two declarations at the same
    /// `(layer, specificity)` priority. Ambiguous custom properties fail even if
    /// the requested property does not reference them.
    pub fn try_resolve_number(
        &self,
        context: &EslContext<'_>,
        property: &str,
        default_base: f32,
    ) -> Result<f32, EslEvalError> {
        let variables = self.try_custom_properties(context)?;
        let evaluator = EslEvaluator::new(&variables);
        let mut candidates: Vec<(usize, u32, usize, Option<String>, &EslValue)> = Vec::new();
        let mut additive_sum = 0.0f32;
        let mut multiplier = 1.0f32;
        let mut order = 0usize;

        for rule in self.rules(EslDomain::Stats) {
            if !selector_matches(&rule.selector, context) {
                continue;
            }
            let rank = self.layer_rank(rule.layer.as_deref());
            for declaration in &rule.declarations {
                if declaration.property != property {
                    continue;
                }
                match &declaration.value {
                    EslValue::Add(value) => additive_sum += *value,
                    EslValue::Multiply(value) => multiplier *= *value,
                    EslValue::Number(_)
                    | EslValue::Percentage(_)
                    | EslValue::Unit { .. }
                    | EslValue::Expression(_)
                    | EslValue::Bool(_)
                    | EslValue::String(_)
                    | EslValue::Symbol(_) => candidates.push((
                        rank,
                        rule.selector.specificity,
                        order,
                        rule.layer.clone(),
                        &declaration.value,
                    )),
                }
                order += 1;
            }
        }

        // Layer priority first, then specificity; ties use the last declaration.
        // Non-strict stops at the first numeric candidate. Strict treats any two
        // declarations at the winning priority as ambiguous, including values
        // that would be ignored by the numeric cascade.
        candidates.sort_by(|left, right| {
            right
                .0
                .cmp(&left.0)
                .then_with(|| right.1.cmp(&left.1))
                .then_with(|| right.2.cmp(&left.2))
        });

        let strict = self.cascade == EslCascadePolicy::Strict;
        let mut base = default_base;
        let mut index = 0usize;
        while index < candidates.len() {
            let group_rank = candidates[index].0;
            let group_specificity = candidates[index].1;
            let mut group_end = index;
            while group_end < candidates.len()
                && candidates[group_end].0 == group_rank
                && candidates[group_end].1 == group_specificity
            {
                group_end += 1;
            }

            if strict && group_end - index > 1 {
                let layer = candidates[index].3.clone();
                return Err(EslEvalError::AmbiguousCascade {
                    property: property.to_string(),
                    layer,
                    specificity: group_specificity,
                });
            }

            let mut found = None;
            for candidate in &candidates[index..group_end] {
                if found.is_some() {
                    break;
                }
                let evaluated = evaluated_value(&evaluator, candidate.4)?;
                let numeric = match evaluated {
                    EslValue::Number(value) | EslValue::Unit { value, .. } => Some(value),
                    EslValue::Percentage(value) => Some(value / 100.0),
                    // Non-numeric stats values do not replace the base.
                    EslValue::Add(_)
                    | EslValue::Multiply(_)
                    | EslValue::Bool(_)
                    | EslValue::String(_)
                    | EslValue::Symbol(_)
                    | EslValue::Expression(_) => None,
                };
                if numeric.is_some() {
                    found = numeric;
                }
            }

            if let Some(value) = found {
                base = value;
                break;
            }
            index = group_end;
        }

        let result = (base + additive_sum) * multiplier;
        if result.is_finite() {
            Ok(result)
        } else {
            Err(EslEvalError::NonFinite)
        }
    }

    /// Resolves the highest-specificity visual value. Ties use declaration order.
    ///
    /// Expressions are evaluated with [`Self::custom_properties`]. If the winning
    /// expression fails to evaluate, returns `None`; use
    /// [`Self::try_resolve_visual`] to observe the error.
    pub fn resolve_visual(&self, context: &EslContext<'_>, property: &str) -> Option<EslValue> {
        self.try_resolve_visual(context, property).ok().flatten()
    }

    /// Fallible variant of [`Self::resolve_visual`].
    ///
    /// # Errors
    ///
    /// Returns [`EslEvalError`] when the winning expression cannot be evaluated
    /// or when [`EslCascadePolicy::Strict`] finds two declarations at the same
    /// `(layer, specificity)` priority. Ambiguous custom properties fail even if
    /// the requested property does not reference them.
    pub fn try_resolve_visual(
        &self,
        context: &EslContext<'_>,
        property: &str,
    ) -> Result<Option<EslValue>, EslEvalError> {
        let variables = self.try_custom_properties(context)?;
        let evaluator = EslEvaluator::new(&variables);
        let mut best: Option<(usize, u32, Option<String>, &EslValue)> = None;
        let mut best_count = 0usize;
        for rule in self.rules(EslDomain::Visual) {
            if !selector_matches(&rule.selector, context) {
                continue;
            }
            let rank = self.layer_rank(rule.layer.as_deref());
            for declaration in &rule.declarations {
                if declaration.property != property {
                    continue;
                }
                let priority = (rank, rule.selector.specificity);
                match &best {
                    None => {
                        best = Some((
                            rank,
                            rule.selector.specificity,
                            rule.layer.clone(),
                            &declaration.value,
                        ));
                        best_count = 1;
                    }
                    Some((best_rank, best_specificity, layer, _value)) => {
                        let best_priority = (*best_rank, *best_specificity);
                        if priority > best_priority {
                            best = Some((
                                rank,
                                rule.selector.specificity,
                                rule.layer.clone(),
                                &declaration.value,
                            ));
                            best_count = 1;
                        } else if priority == best_priority {
                            best = Some((
                                *best_rank,
                                *best_specificity,
                                layer.clone(),
                                &declaration.value,
                            ));
                            best_count += 1;
                        }
                    }
                }
            }
        }

        if self.cascade == EslCascadePolicy::Strict && best_count > 1 {
            if let Some((_, specificity, layer, _)) = best {
                return Err(EslEvalError::AmbiguousCascade {
                    property: property.to_string(),
                    layer,
                    specificity,
                });
            }
        }

        match best {
            Some((_, _, _, value)) => evaluated_value(&evaluator, value).map(Some),
            None => Ok(None),
        }
    }

    pub fn resolve_symbol(&self, context: &EslContext<'_>, property: &str) -> Option<String> {
        self.resolve_visual(context, property)
            .and_then(|value| value.as_str().map(str::to_string))
    }
}

fn selector_matches(selector: &EslSelector, context: &EslContext<'_>) -> bool {
    selector.matches(context)
}

fn evaluated_value(
    evaluator: &EslEvaluator<'_>,
    value: &EslValue,
) -> Result<EslValue, EslEvalError> {
    match value {
        EslValue::Expression(expression) => evaluator.evaluate(expression),
        value => Ok(value.clone()),
    }
}

fn strip_comments(source: &str) -> String {
    let mut output = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(start) = rest.find("/*") {
        output.push_str(&rest[..start]);
        let comment = &rest[start + 2..];
        if let Some(end) = comment.find("*/") {
            let total = start + 2 + end + 2;
            for byte in rest.as_bytes()[start..total].iter().copied() {
                output.push(if byte == b'\n' { '\n' } else { ' ' });
            }
            rest = &rest[total..];
        } else {
            for byte in rest.as_bytes()[start..].iter().copied() {
                output.push(if byte == b'\n' { '\n' } else { ' ' });
            }
            return output;
        }
    }
    output.push_str(rest);
    output
}

fn split_declarations(body: &str) -> Vec<(usize, usize)> {
    let mut declarations = Vec::new();
    let mut start = 0usize;
    let mut quote = None;
    for (index, character) in body.char_indices() {
        match character {
            '"' | '\'' => {
                if quote == Some(character) {
                    quote = None;
                } else if quote.is_none() {
                    quote = Some(character);
                }
            }
            ';' if quote.is_none() => {
                declarations.push((start, index));
                start = index + 1;
            }
            _ => {}
        }
    }
    declarations.push((start, body.len()));
    declarations
}

fn split_once_outside_quotes(value: &str, needle: char) -> Option<(&str, &str)> {
    let mut quote = None;
    for (index, character) in value.char_indices() {
        match character {
            '"' | '\'' => {
                if quote == Some(character) {
                    quote = None;
                } else if quote.is_none() {
                    quote = Some(character);
                }
            }
            character if character == needle && quote.is_none() => {
                return Some((&value[..index], &value[index + character.len_utf8()..]));
            }
            _ => {}
        }
    }
    None
}

fn parse_value(raw: &str, version: u32) -> Result<EslValue, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Err("valor vazio".to_string());
    }
    if value == "true" {
        return Ok(EslValue::Bool(true));
    }
    if value == "false" {
        return Ok(EslValue::Bool(false));
    }
    if let Some(rest) = value.strip_prefix('+') {
        return rest
            .trim()
            .parse::<f32>()
            .map(EslValue::Add)
            .map_err(|_| format!("valor aditivo inválido: {value}"));
    }
    if let Some(rest) = value.strip_prefix('*') {
        return rest
            .trim()
            .parse::<f32>()
            .map(EslValue::Multiply)
            .map_err(|_| format!("valor multiplicativo inválido: {value}"));
    }
    if (value.starts_with('"') && value.ends_with('"'))
        || (value.starts_with('\'') && value.ends_with('\''))
    {
        if value.len() < 2 {
            return Err("string vazia".to_string());
        }
        return Ok(EslValue::String(value[1..value.len() - 1].to_string()));
    }
    if let Some(number) = take_number(value) {
        let rest = value[number.len..].trim();
        if rest.is_empty() {
            return Ok(EslValue::Number(number.value));
        }
        if rest == "%" {
            return Ok(EslValue::Percentage(number.value));
        }
        return Ok(EslValue::Unit {
            value: number.value,
            unit: rest.to_string(),
        });
    }
    if version >= crate::version::ESL_EXPRESSION_VERSION {
        if let Some(name) = function_call_name(value) {
            if matches!(name, "calc" | "clamp" | "var") {
                return parse_expression(value).map(EslValue::Expression);
            }
        }
    }
    if value
        .chars()
        .all(|character| !character.is_whitespace() && character != '{' && character != '}')
    {
        return Ok(EslValue::Symbol(value.to_string()));
    }
    Err(format!("valor ESL inválido: {value}"))
}

/// Returns the function name when `value` is exactly a call form (`name(...)`).
fn function_call_name(value: &str) -> Option<&str> {
    let end = value
        .find(|character: char| {
            !(character.is_ascii_alphabetic() || character == '-' || character == '_')
        })
        .unwrap_or(value.len());
    if end == 0 {
        return None;
    }
    let name = &value[..end];
    if value[end..].trim_start().starts_with('(') {
        Some(name)
    } else {
        None
    }
}

fn parse_expression(source: &str) -> Result<EslExpression, String> {
    ExpressionParser::new(source).parse()
}

struct ExpressionParser<'a> {
    source: &'a str,
    position: usize,
}

impl<'a> ExpressionParser<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            position: 0,
        }
    }

    fn rest(&self) -> &'a str {
        &self.source[self.position..]
    }

    fn skip_whitespace(&mut self) {
        while let Some(character) = self.rest().chars().next() {
            if !character.is_whitespace() {
                break;
            }
            self.position += character.len_utf8();
        }
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn eat(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.position += expected.len_utf8();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, expected: char) -> Result<(), String> {
        self.skip_whitespace();
        if self.eat(expected) {
            Ok(())
        } else {
            Err(format!("esperado '{expected}' na expressão ESL"))
        }
    }

    fn parse(mut self) -> Result<EslExpression, String> {
        let expression = self.parse_sum()?;
        self.skip_whitespace();
        if let Some(character) = self.peek() {
            return Err(format!("token inesperado na expressão ESL: '{character}'"));
        }
        Ok(expression)
    }

    fn parse_sum(&mut self) -> Result<EslExpression, String> {
        let mut left = self.parse_product()?;
        loop {
            self.skip_whitespace();
            let op = match self.peek() {
                Some('+') => EslBinaryOp::Add,
                Some('-') => EslBinaryOp::Subtract,
                _ => break,
            };
            self.position += 1;
            let right = self.parse_product()?;
            left = EslExpression::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_product(&mut self) -> Result<EslExpression, String> {
        let mut left = self.parse_factor()?;
        loop {
            self.skip_whitespace();
            let op = match self.peek() {
                Some('*') => EslBinaryOp::Multiply,
                Some('/') => EslBinaryOp::Divide,
                _ => break,
            };
            self.position += 1;
            let right = self.parse_factor()?;
            left = EslExpression::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_factor(&mut self) -> Result<EslExpression, String> {
        self.skip_whitespace();
        match self.peek() {
            Some('+') => {
                self.position += 1;
                Ok(EslExpression::Unary {
                    op: EslUnaryOp::Plus,
                    operand: Box::new(self.parse_factor()?),
                })
            }
            Some('-') => {
                self.position += 1;
                Ok(EslExpression::Unary {
                    op: EslUnaryOp::Negate,
                    operand: Box::new(self.parse_factor()?),
                })
            }
            Some('(') => {
                self.position += 1;
                let expression = self.parse_sum()?;
                self.expect(')')?;
                Ok(expression)
            }
            Some(character) if character.is_ascii_alphabetic() || character == '_' => {
                let name = self.take_identifier();
                self.skip_whitespace();
                if !self.eat('(') {
                    return Err(format!("símbolo inesperado na expressão ESL: '{name}'"));
                }
                self.parse_function(name)
            }
            _ => self.parse_numeric(),
        }
    }

    fn take_identifier(&mut self) -> &'a str {
        let start = self.position;
        while let Some(character) = self.peek() {
            if character.is_ascii_alphanumeric() || matches!(character, '_' | '-') {
                self.position += character.len_utf8();
            } else {
                break;
            }
        }
        &self.source[start..self.position]
    }

    fn parse_function(&mut self, name: &str) -> Result<EslExpression, String> {
        match name {
            "calc" => {
                let expression = self.parse_sum()?;
                self.expect(')')?;
                Ok(EslExpression::Calc(Box::new(expression)))
            }
            "clamp" => {
                let min = self.parse_sum()?;
                self.expect(',')?;
                let value = self.parse_sum()?;
                self.expect(',')?;
                let max = self.parse_sum()?;
                self.expect(')')?;
                Ok(EslExpression::Clamp {
                    min: Box::new(min),
                    value: Box::new(value),
                    max: Box::new(max),
                })
            }
            "var" => {
                let name = self.parse_custom_property()?;
                self.expect(')')?;
                Ok(EslExpression::Var(name))
            }
            other => Err(format!("função desconhecida na expressão ESL: '{other}'")),
        }
    }

    fn parse_custom_property(&mut self) -> Result<String, String> {
        self.skip_whitespace();
        let start = self.position;
        if !self.rest().starts_with("--") {
            return Err("var() exige uma custom property '--nome'".to_string());
        }
        self.position += 2;
        let name_start = self.position;
        if self
            .peek()
            .is_some_and(|character| character.is_ascii_digit())
        {
            return Err("var() exige uma custom property '--nome'".to_string());
        }
        while let Some(character) = self.peek() {
            if character.is_ascii_alphanumeric() || matches!(character, '_' | '-') {
                self.position += character.len_utf8();
            } else {
                break;
            }
        }
        if self.position == name_start {
            return Err("var() exige uma custom property '--nome'".to_string());
        }
        Ok(self.source[start..self.position].to_string())
    }

    fn parse_numeric(&mut self) -> Result<EslExpression, String> {
        let rest = self.rest();
        let Some(number) = take_number(rest) else {
            return Err(match self.peek() {
                Some(character) => {
                    format!("esperado número ou função na expressão ESL, encontrado '{character}'")
                }
                None => "expressão ESL incompleta".to_string(),
            });
        };
        self.position += number.len;
        self.skip_whitespace();
        if self.eat('%') {
            return Ok(EslExpression::Percentage(number.value));
        }

        let unit_start = self.position;
        let mut cursor = self.position;
        let starts_unit = self.source[cursor..]
            .chars()
            .next()
            .is_some_and(|character| character.is_ascii_alphabetic() || character == '_');
        if starts_unit {
            while let Some(character) = self.source[cursor..].chars().next() {
                if character.is_ascii_alphanumeric() || character == '_' {
                    cursor += character.len_utf8();
                } else if character == '/' {
                    let next = self.source[cursor + 1..].chars().next();
                    if next.is_some_and(|character| {
                        character.is_ascii_alphabetic() || character == '_'
                    }) {
                        cursor += 1;
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
        }
        if cursor == unit_start {
            return Ok(EslExpression::Number(number.value));
        }
        let unit = self.source[unit_start..cursor].to_string();
        self.position = cursor;
        Ok(EslExpression::Unit {
            value: number.value,
            unit,
        })
    }
}

struct ParsedNumber {
    value: f32,
    len: usize,
}

fn take_number(value: &str) -> Option<ParsedNumber> {
    let mut seen_digit = false;
    let mut seen_dot = false;
    let mut end = 0usize;
    for (index, character) in value.char_indices() {
        match character {
            '0'..='9' => {
                seen_digit = true;
                end = index + character.len_utf8();
            }
            '.' if !seen_dot => {
                seen_dot = true;
                end = index + character.len_utf8();
            }
            '-' if index == 0 => {
                end = index + character.len_utf8();
            }
            _ => break,
        }
    }
    if !seen_digit {
        return None;
    }
    let parsed = value[..end].parse::<f32>().ok()?;
    Some(ParsedNumber {
        value: parsed,
        len: end,
    })
}

fn parse_selector(raw: &str) -> Result<EslSelector, String> {
    let mut parser = SelectorParser::new(raw);
    parser.skip_whitespace();
    if parser.at_end() {
        return Err("seletor vazio".to_string());
    }
    let selector = parser.parse_complex()?;
    parser.skip_whitespace();
    if let Some(character) = parser.peek() {
        return Err(format!("caractere inesperado no seletor: '{character}'"));
    }
    Ok(selector)
}

struct SelectorParser<'a> {
    source: &'a str,
    position: usize,
}

impl<'a> SelectorParser<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source: source.trim(),
            position: 0,
        }
    }

    fn rest(&self) -> &'a str {
        &self.source[self.position..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn at_end(&self) -> bool {
        self.position >= self.source.len()
    }

    fn skip_whitespace(&mut self) -> bool {
        let start = self.position;
        while let Some(character) = self.peek() {
            if !character.is_whitespace() {
                break;
            }
            self.position += character.len_utf8();
        }
        self.position > start
    }

    fn eat(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.position += expected.len_utf8();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, expected: char) -> Result<(), String> {
        self.skip_whitespace();
        if self.eat(expected) {
            Ok(())
        } else {
            Err(format!("esperado '{expected}' no seletor"))
        }
    }

    fn parse_complex(&mut self) -> Result<EslSelector, String> {
        if matches!(self.peek(), Some('+') | Some('~')) {
            let character = self.peek().unwrap_or(' ');
            return Err(format!("combinador não suportado: '{character}'"));
        }
        let mut compounds = vec![self.parse_compound()?];
        let mut combinators = Vec::new();
        loop {
            let had_whitespace = self.skip_whitespace();
            if self.at_end() || matches!(self.peek(), Some(')') | Some(',')) {
                break;
            }
            if matches!(self.peek(), Some('+') | Some('~')) {
                let character = self.peek().unwrap_or(' ');
                return Err(format!("combinador não suportado: '{character}'"));
            }
            let combinator = if self.eat('>') {
                EslCombinator::Child
            } else if had_whitespace {
                EslCombinator::Descendant
            } else {
                let character = self.peek().unwrap_or(' ');
                return Err(format!("combinador inválido: '{character}'"));
            };
            self.skip_whitespace();
            if self.at_end() || matches!(self.peek(), Some(')') | Some(',')) {
                return Err("combinador sem seletor".to_string());
            }
            combinators.push(combinator);
            compounds.push(self.parse_compound()?);
        }
        let specificity = compounds.iter().map(EslCompound::specificity).sum::<u32>();
        Ok(EslSelector {
            compounds,
            combinators,
            specificity,
        })
    }

    fn parse_compound(&mut self) -> Result<EslCompound, String> {
        let mut compound = EslCompound {
            tag: None,
            id: None,
            classes: Vec::new(),
            states: Vec::new(),
            attributes: Vec::new(),
            pseudos: Vec::new(),
        };
        let mut consumed = false;

        if !matches!(self.peek(), Some('.') | Some('#') | Some(':') | Some('[')) {
            let tag = self.take_until(&[
                '.', '#', ':', '[', ']', ' ', '\t', '\n', '\r', ',', '>', '+', '~', ')',
            ]);
            if tag.is_empty() {
                return Err("tag vazia".to_string());
            }
            compound.tag = Some(tag.to_string());
            consumed = true;
        }

        loop {
            match self.peek() {
                Some('.') => {
                    self.position += 1;
                    let class = self.take_until(&[
                        '.', '#', ':', '[', ']', ' ', '\t', '\n', '\r', ',', '>', ')',
                    ]);
                    if class.is_empty() {
                        return Err("classe vazia".to_string());
                    }
                    compound.classes.push(class.to_string());
                    consumed = true;
                }
                Some('#') => {
                    self.position += 1;
                    let id = self.take_id()?;
                    compound.id = Some(id);
                    consumed = true;
                }
                Some(':') => {
                    self.position += 1;
                    let name = self.take_until(&[
                        '.', '#', ':', '[', ']', ' ', '\t', '\n', '\r', ',', '>', '(', ')',
                    ]);
                    if name.is_empty() {
                        return Err("estado vazio".to_string());
                    }
                    match name {
                        "not" | "is" => {
                            self.skip_whitespace();
                            if !self.eat('(') {
                                return Err(format!("pseudo-classe :{name} exige '('"));
                            }
                            let selectors = self.parse_selector_list()?;
                            self.expect(')')?;
                            compound.pseudos.push(if name == "not" {
                                EslPseudo::Not(selectors)
                            } else {
                                EslPseudo::Is(selectors)
                            });
                        }
                        state => compound.states.push(state.to_string()),
                    }
                    consumed = true;
                }
                Some('[') => {
                    self.position += 1;
                    let Some(end) = self.rest().find(']') else {
                        return Err("atributo sem ']'".to_string());
                    };
                    let test = &self.source[self.position..self.position + end];
                    compound.attributes.push(parse_attribute(test)?);
                    self.position += end + 1;
                    consumed = true;
                }
                _ => break,
            }
        }

        if !consumed {
            return Err(format!("seletor inválido: {}", self.rest()));
        }
        Ok(compound)
    }

    fn parse_selector_list(&mut self) -> Result<Vec<EslSelector>, String> {
        let mut selectors = Vec::new();
        loop {
            self.skip_whitespace();
            if self.at_end() || self.peek() == Some(')') {
                break;
            }
            selectors.push(self.parse_complex()?);
            self.skip_whitespace();
            if !self.eat(',') {
                break;
            }
            self.skip_whitespace();
            if self.at_end() || self.peek() == Some(')') {
                return Err("seletor vazio em pseudo-classe".to_string());
            }
        }
        if selectors.is_empty() {
            return Err("pseudo-classe exige ao menos um seletor".to_string());
        }
        Ok(selectors)
    }

    fn take_until(&mut self, delimiters: &[char]) -> &'a str {
        let start = self.position;
        while let Some(character) = self.peek() {
            if delimiters.contains(&character) {
                break;
            }
            self.position += character.len_utf8();
        }
        &self.source[start..self.position]
    }

    fn take_id(&mut self) -> Result<String, String> {
        let start = self.position;
        while let Some(character) = self.peek() {
            if character == ':' {
                if self.rest().starts_with("::") {
                    self.position += 2;
                    continue;
                }
                break;
            }
            if matches!(
                character,
                '.' | '#' | '[' | ']' | ' ' | '\t' | '\n' | '\r' | ',' | '>' | ')'
            ) {
                break;
            }
            self.position += character.len_utf8();
        }
        if self.position == start {
            return Err("id vazio".to_string());
        }
        Ok(self.source[start..self.position].to_string())
    }
}

fn parse_attribute(raw: &str) -> Result<EslAttribute, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("atributo vazio".to_string());
    }
    let operators = ["!=", ">=", "<=", "=", ">", "<"];
    for operator in operators {
        if let Some(index) = raw.find(operator) {
            let key = raw[..index].trim();
            let value = raw[index + operator.len()..].trim();
            if key.is_empty() || value.is_empty() {
                return Err(format!("atributo inválido: {raw}"));
            }
            let op = match operator {
                "=" => EslAttributeOp::Eq,
                "!=" => EslAttributeOp::NotEq,
                ">=" => EslAttributeOp::Ge,
                "<=" => EslAttributeOp::Le,
                ">" => EslAttributeOp::Gt,
                "<" => EslAttributeOp::Lt,
                _ => unreachable!(),
            };
            return Ok(EslAttribute {
                key: key.to_string(),
                op,
                value: value.trim_matches(['"', '\'']).to_string(),
            });
        }
    }
    Ok(EslAttribute {
        key: raw.to_string(),
        op: EslAttributeOp::Exists,
        value: String::new(),
    })
}

struct Parser<'a> {
    source: &'a str,
    position: usize,
    map: SourceMap,
}

impl<'a> Parser<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            position: 0,
            map: SourceMap::new(source),
        }
    }

    fn error(&self, start: usize, end: usize, message: impl Into<String>) -> Diagnostic {
        Diagnostic::syntax(self.map.span(start, end), message)
    }

    fn skip_whitespace(&mut self) {
        while let Some(character) = self.source[self.position..].chars().next() {
            if !character.is_whitespace() {
                break;
            }
            self.position += character.len_utf8();
        }
    }

    fn parse(mut self) -> Result<EslStylesheet, Diagnostic> {
        let mut version = None;
        let mut blocks: Vec<EslDomainBlock> = Vec::new();
        let mut layers: Vec<String> = Vec::new();
        let mut current_layer: Option<String> = None;
        let mut cascade: Option<EslCascadePolicy> = None;
        let mut cascade_seen = false;
        loop {
            self.skip_whitespace();
            if self.position >= self.source.len() {
                break;
            }
            if self.source[self.position..].starts_with('@') {
                let start = self.position;
                self.position += 1;
                let (word, word_end) = take_word(self.source, self.position);
                self.position = word_end;
                if word == "version" {
                    if version.is_some() {
                        return Err(self.error(start, word_end, "version duplicada"));
                    }
                    if !blocks.is_empty() || !layers.is_empty() || cascade_seen {
                        return Err(self.error(
                            start,
                            word_end,
                            "version deve vir antes das regras e diretivas",
                        ));
                    }
                    self.skip_whitespace();
                    let (value_text, value_end) = take_word(self.source, self.position);
                    let value: u32 = value_text
                        .parse()
                        .map_err(|_| self.error(self.position, value_end, "versão ESL inválida"))?;
                    self.position = value_end;
                    self.skip_whitespace();
                    self.expect_char(';', start)?;
                    if !crate::version::is_supported_schema_version(value) {
                        return Err(self.error(
                            start,
                            value_end,
                            crate::version::unsupported_version_message("ESL", value),
                        ));
                    }
                    version = Some(value);
                    continue;
                }
                if word == "layer" {
                    let rule_version = version.unwrap_or(crate::version::SCHEMA_VERSION);
                    if rule_version < crate::version::ESL_LAYER_VERSION {
                        return Err(self.error(
                            start,
                            word_end,
                            format!(
                                "@layer exige version=\"{}\"",
                                crate::version::ESL_LAYER_VERSION
                            ),
                        ));
                    }
                    self.skip_whitespace();
                    let (name, name_end) = take_word(self.source, self.position);
                    let name = name.trim();
                    if !is_valid_layer_name(name) {
                        return Err(self.error(
                            self.position,
                            name_end,
                            format!("nome de layer inválido: '{name}'"),
                        ));
                    }
                    self.position = name_end;
                    self.skip_whitespace();
                    self.expect_char(';', start)?;
                    if !layers.iter().any(|layer| layer == name) {
                        layers.push(name.to_string());
                    }
                    current_layer = Some(name.to_string());
                    continue;
                }
                if word == "cascade" {
                    if cascade_seen {
                        return Err(self.error(start, word_end, "@cascade duplicado"));
                    }
                    if blocks.iter().any(|block| !block.rules.is_empty()) {
                        return Err(self.error(
                            start,
                            word_end,
                            "@cascade deve vir antes das regras",
                        ));
                    }
                    self.skip_whitespace();
                    let (policy, policy_end) = take_word(self.source, self.position);
                    let policy = match policy {
                        "strict" => EslCascadePolicy::Strict,
                        "default" | "last-wins" => EslCascadePolicy::LastWins,
                        other => {
                            return Err(self.error(
                                self.position,
                                policy_end,
                                format!(
                                    "política de cascata desconhecida: '{other}' (use strict ou default)"
                                ),
                            ));
                        }
                    };
                    let rule_version = version.unwrap_or(crate::version::SCHEMA_VERSION);
                    if policy == EslCascadePolicy::Strict
                        && rule_version < crate::version::ESL_LAYER_VERSION
                    {
                        return Err(self.error(
                            start,
                            policy_end,
                            format!(
                                "@cascade strict exige version=\"{}\"",
                                crate::version::ESL_LAYER_VERSION
                            ),
                        ));
                    }
                    self.position = policy_end;
                    self.skip_whitespace();
                    self.expect_char(';', start)?;
                    cascade_seen = true;
                    cascade = Some(policy);
                    continue;
                }
                if word != "domain" {
                    return Err(self.error(
                        start,
                        word_end,
                        format!("at-rule desconhecida: @{word}"),
                    ));
                }
                self.skip_whitespace();
                let (domain_name, domain_end) = take_word(self.source, self.position);
                let Some(domain) = EslDomain::parse(domain_name) else {
                    return Err(self.error(
                        self.position,
                        domain_end,
                        format!("domínio ESL desconhecido: '{domain_name}'"),
                    ));
                };
                self.position = domain_end;
                self.skip_whitespace();
                self.expect_char(';', start)?;
                blocks.push(EslDomainBlock {
                    domain,
                    rules: Vec::new(),
                });
                continue;
            }
            if blocks.is_empty() {
                return Err(self.error(self.position, self.position, "regra antes de @domain"));
            }
            let rule = self.parse_rule(
                version.unwrap_or(crate::version::SCHEMA_VERSION),
                current_layer.clone(),
            )?;
            if let Some(block) = blocks.last_mut() {
                block.rules.push(rule);
            }
        }
        let version = version.unwrap_or(crate::version::SCHEMA_VERSION);
        let cascade = cascade.unwrap_or(if version >= 2 {
            EslCascadePolicy::Strict
        } else {
            EslCascadePolicy::LastWins
        });
        Ok(EslStylesheet {
            version,
            blocks,
            layers,
            cascade,
        })
    }

    fn expect_char(&mut self, expected: char, start: usize) -> Result<(), Diagnostic> {
        self.skip_whitespace();
        match self.source[self.position..].chars().next() {
            Some(character) if character == expected => {
                self.position += character.len_utf8();
                Ok(())
            }
            _ => Err(self.error(start, self.position, format!("esperado '{expected}'"))),
        }
    }

    fn parse_rule(&mut self, version: u32, layer: Option<String>) -> Result<EslRule, Diagnostic> {
        let start = self.position;
        let Some(open) = self.source[self.position..].find('{') else {
            return Err(self.error(start, self.source.len(), "regra sem '{'"));
        };
        let open = start + open;
        let selector_raw = self.source[start..open].trim();
        let selector =
            parse_selector(selector_raw).map_err(|message| self.error(start, open, message))?;
        let Some(close) = self.source[open + 1..].find('}') else {
            return Err(self.error(open, self.source.len(), "regra sem '}'"));
        };
        let close = open + 1 + close;
        let body = &self.source[open + 1..close];
        self.position = close + 1;
        let mut declarations = Vec::new();
        for (start, end) in split_declarations(body) {
            let raw = &body[start..end];
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let leading = raw.len() - raw.trim_start().len();
            let declaration_start = open + 1 + start + leading;
            let declaration_end = declaration_start + trimmed.len();
            let span = self.map.span(declaration_start, declaration_end);
            let Some((property, value)) = split_once_outside_quotes(trimmed, ':') else {
                return Err(Diagnostic::syntax(
                    span,
                    format!("declaração sem ':': {trimmed}"),
                ));
            };
            let property = property.trim();
            if property.is_empty() {
                return Err(Diagnostic::syntax(span, "propriedade vazia"));
            }
            let value =
                parse_value(value, version).map_err(|message| Diagnostic::syntax(span, message))?;
            declarations.push(EslDeclaration {
                property: property.to_string(),
                value,
                span,
            });
        }
        if declarations.is_empty() {
            return Err(self.error(open, close, "regra sem declarações"));
        }
        Ok(EslRule {
            selector,
            declarations,
            layer,
            span: self.map.span(start, close + 1),
        })
    }
}

fn take_word(source: &str, start: usize) -> (&str, usize) {
    let mut end = start;
    for character in source[start..].chars() {
        if character.is_whitespace() || matches!(character, ';' | '{' | '}') {
            break;
        }
        end += character.len_utf8();
    }
    (&source[start..end], end)
}

fn is_valid_layer_name(name: &str) -> bool {
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    if first.is_ascii_digit() {
        return false;
    }
    (first.is_ascii_alphabetic() || matches!(first, '_' | '-'))
        && characters
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-'))
}

/// Parses and validates an ESL stylesheet.
pub fn parse_esl(source: &str) -> Result<EslStylesheet, Diagnostic> {
    let cleaned = strip_comments(source);
    let stylesheet = Parser::new(&cleaned).parse()?;
    validate_esl(&stylesheet)?;
    Ok(stylesheet)
}

pub fn validate_esl(stylesheet: &EslStylesheet) -> Result<(), Diagnostic> {
    for block in &stylesheet.blocks {
        for rule in &block.rules {
            if let Some(layer) = &rule.layer {
                if !stylesheet.layers.iter().any(|declared| declared == layer) {
                    return Err(Diagnostic::validation(
                        rule.span,
                        format!("layer não declarada: '{layer}'"),
                    ));
                }
            }
            for declaration in &rule.declarations {
                if block.domain == EslDomain::Visual
                    && matches!(declaration.value, EslValue::Add(_) | EslValue::Multiply(_))
                {
                    return Err(Diagnostic::validation(
                        declaration.span,
                        format!(
                            "'{}' usa modificador numérico no domínio visual",
                            declaration.property
                        ),
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Validates ESL declarations against a component schema.
///
/// A property is resolved by name across every component in `schema`. The
/// declaration is accepted when at least one matching field accepts it, which
/// keeps shared property names usable across components.
///
/// - Unknown properties are rejected.
/// - Custom properties (`--name`) are not schema fields and are skipped.
/// - `stats` only accepts numeric fields; `visual` accepts any field type.
/// - Numeric modifiers (`+`/`*`) are valid only in `stats`.
/// - Values must match the field type and, for numeric fields, its unit and
///   `min`/`max` bounds. Percentages are checked as proportions and do not
///   require a unit.
/// - ESL numbers are `f32`; integers above 2^24 may lose precision before
///   validation.
/// - Constant expressions are evaluated. In `visual`, values that need `var()`
///   are deferred because static validation does not know the matched subject;
///   in `stats` they are errors, since the value must be provably numeric. Use
///   [`validate_esl_against_context`] for complete validation.
///
/// # Errors
///
/// Returns a [`Diagnostic`] at the declaration span for evaluation failures or
/// the first declaration that no matching schema field accepts.
pub fn validate_esl_against(
    stylesheet: &EslStylesheet,
    schema: &SchemaCatalog,
) -> Result<(), Diagnostic> {
    validate_esl_values(stylesheet, schema, &BTreeMap::new(), true)
}

/// Validates declarations against a schema using `context` for custom properties.
///
/// Expressions are evaluated with the cascaded custom properties visible to
/// `context`, then checked for type, bounds, color, enum values and entity
/// reference shape. Unlike [`validate_esl_against`], missing variables are an
/// error because the context resolves them.
///
/// # Errors
///
/// Returns a [`Diagnostic`] at the declaration span for evaluation failures or
/// the first declaration that no matching schema field accepts.
pub fn validate_esl_against_context(
    stylesheet: &EslStylesheet,
    schema: &SchemaCatalog,
    context: &EslContext<'_>,
) -> Result<(), Diagnostic> {
    let variables = stylesheet.custom_properties(context);
    validate_esl_values(stylesheet, schema, &variables, false)
}

fn validate_esl_values(
    stylesheet: &EslStylesheet,
    schema: &SchemaCatalog,
    variables: &BTreeMap<String, EslValue>,
    allow_missing_variables: bool,
) -> Result<(), Diagnostic> {
    let evaluator = EslEvaluator::new(variables);
    for block in &stylesheet.blocks {
        for rule in &block.rules {
            for declaration in &rule.declarations {
                if declaration.property.starts_with("--") {
                    continue;
                }
                let value = match &declaration.value {
                    EslValue::Expression(expression) => match evaluator.evaluate(expression) {
                        Ok(value) => value,
                        Err(EslEvalError::VariableNotFound { .. })
                            if allow_missing_variables && block.domain == EslDomain::Visual =>
                        {
                            // Visual values may depend on the matched subject;
                            // static validation cannot know its custom properties.
                            // Numeric stats are not deferred: their values must be
                            // provably numeric, so callers use the context API.
                            continue;
                        }
                        Err(error) => {
                            return Err(Diagnostic::validation(
                                declaration.span,
                                error.to_string(),
                            ));
                        }
                    },
                    value => value.clone(),
                };
                validate_declaration(block.domain, declaration, &value, schema)?;
            }
        }
    }
    Ok(())
}

fn validate_declaration(
    domain: EslDomain,
    declaration: &EslDeclaration,
    value: &EslValue,
    schema: &SchemaCatalog,
) -> Result<(), Diagnostic> {
    let candidates = schema
        .components()
        .filter_map(|component| {
            component
                .field(&declaration.property)
                .map(|field| (component.name.as_str(), field))
        })
        .collect::<Vec<_>>();
    if candidates.is_empty() {
        return Err(Diagnostic::validation(
            declaration.span,
            format!(
                "propriedade desconhecida no schema: '{}'",
                declaration.property
            ),
        ));
    }

    let mut first_error = None;
    for (component, field) in candidates {
        match validate_esl_value(domain, field, value) {
            Ok(()) => return Ok(()),
            Err(error) => {
                first_error.get_or_insert_with(|| format!("{error} (componente '{component}')"));
            }
        }
    }
    let reason = first_error.unwrap_or_else(|| "valor incompatível".to_string());
    Err(Diagnostic::validation(
        declaration.span,
        format!("propriedade '{}': {reason}", declaration.property),
    ))
}

fn validate_esl_value(
    domain: EslDomain,
    field: &FieldSchema,
    value: &EslValue,
) -> Result<(), String> {
    if matches!(value, EslValue::Expression(_)) {
        return Err("expressão não resolvida antes da validação de schema".to_string());
    }

    if domain == EslDomain::Stats && !matches!(field.ty, FieldType::Integer | FieldType::Float) {
        return Err(format!(
            "propriedade não numérica ({}) não pertence ao domínio stats",
            field.ty.name()
        ));
    }

    match field.ty {
        FieldType::Integer | FieldType::Float => match value {
            EslValue::Add(_) | EslValue::Multiply(_) => {
                if domain == EslDomain::Stats {
                    Ok(())
                } else {
                    Err("modificador numérico exige o domínio stats".to_string())
                }
            }
            EslValue::Number(number) => {
                validate_unit(field, None)?;
                validate_numeric(field, f64::from(*number), true)
            }
            EslValue::Unit { value, unit } => {
                validate_unit(field, Some(unit))?;
                validate_numeric(field, f64::from(*value), true)
            }
            EslValue::Percentage(value) => {
                validate_numeric(field, f64::from(*value) / 100.0, false)
            }
            EslValue::Bool(_)
            | EslValue::String(_)
            | EslValue::Symbol(_)
            | EslValue::Expression(_) => {
                Err(format!("tipo inválido: esperado {}", field.ty.name()))
            }
        },
        FieldType::Bool => match value {
            EslValue::Bool(_) => Ok(()),
            _ => Err("tipo inválido: esperado bool".to_string()),
        },
        FieldType::Color => match value {
            EslValue::String(text) | EslValue::Symbol(text) => {
                if field.accepts_value(text) {
                    Ok(())
                } else {
                    Err(format!("cor inválida: '{text}'"))
                }
            }
            _ => Err("tipo inválido: esperado color".to_string()),
        },
        FieldType::Enum => match value {
            EslValue::String(text) | EslValue::Symbol(text) => field
                .validate(text)
                .map_err(|error| format!("valor inválido para enum: {error}")),
            _ => Err("tipo inválido: esperado enum".to_string()),
        },
        FieldType::String => match value {
            EslValue::String(text) | EslValue::Symbol(text) => {
                if field.scope == Some(FieldScope::Entity) && !is_entity_reference(text) {
                    Err(format!("referência de entidade inválida: '{text}'"))
                } else {
                    Ok(())
                }
            }
            _ => Err("tipo inválido: esperado string".to_string()),
        },
    }
}

fn is_entity_reference(value: &str) -> bool {
    value == value.trim()
        && !value.is_empty()
        && !value.chars().any(char::is_whitespace)
        && !value
            .chars()
            .any(|character| matches!(character, '{' | '}' | ';'))
}

fn validate_unit(field: &FieldSchema, unit: Option<&str>) -> Result<(), String> {
    match (&field.unit, unit) {
        (Some(expected), Some(found)) if expected == found => Ok(()),
        (Some(expected), Some(found)) => {
            Err(format!("unidade '{found}' não corresponde a '{expected}'"))
        }
        (Some(expected), None) => Err(format!("unidade obrigatória: '{expected}'")),
        (None, Some(found)) => Err(format!("unidade inesperada: '{found}'")),
        (None, None) => Ok(()),
    }
}

fn validate_numeric(field: &FieldSchema, number: f64, integral: bool) -> Result<(), String> {
    if !number.is_finite() {
        return Err("valor numérico não finito".to_string());
    }
    if integral && field.ty == FieldType::Integer && number.fract() != 0.0 {
        return Err(format!("esperado valor inteiro, encontrado {number}"));
    }
    if let Some(minimum) = field.min {
        if number < minimum {
            return Err(format!("valor {number} abaixo do mínimo {minimum}"));
        }
    }
    if let Some(maximum) = field.max {
        if number > maximum {
            return Err(format!("valor {number} acima do máximo {maximum}"));
        }
    }
    Ok(())
}
