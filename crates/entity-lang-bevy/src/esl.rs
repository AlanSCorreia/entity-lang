//! Automatic ESL resolution for Bevy entities.
//!
//! [`EslBinding`] attaches a stylesheet and a selector subject to an entity.
//! [`resolve_esl_bindings`] rebuilds [`EslResolved`] whenever the binding or the
//! stylesheet changes, using Bevy's `ChildOf` hierarchy as the ancestor chain.
//! Mapping resolved values into game components is the next layer
//! (`ComponentBinding`); this module only computes the cascade result.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use bevy::asset::AssetEvent;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use entity_lang::{EslDomain, EslEvalError, EslStylesheet, EslSubject, EslValue};

use crate::EslAsset;

/// System set that resolves [`EslBinding`] components in `Update`.
///
/// Order game systems after this set when they read [`EslResolved`] in the same
/// frame. Values inserted through `Commands` are visible after the deferred
/// synchronization point.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct EslResolveSet;

/// Subject metadata used by [`EslBinding`].
#[derive(Clone, Debug)]
pub struct EslBindingSubject {
    /// Selector tag, typically `entity`.
    pub tag: String,
    /// Entity id used by `#id` selectors.
    pub id: String,
    /// Classes used by `.class` selectors.
    pub classes: HashSet<String>,
    /// States used by `:state` selectors.
    pub states: HashSet<String>,
    /// Attributes used by `[key]` selectors.
    pub attributes: BTreeMap<String, String>,
}

impl Default for EslBindingSubject {
    fn default() -> Self {
        Self {
            tag: "entity".to_string(),
            id: String::new(),
            classes: HashSet::new(),
            states: HashSet::new(),
            attributes: BTreeMap::new(),
        }
    }
}

/// Component that binds an entity to an ESL stylesheet and selector subject.
#[derive(Component, Clone, Debug)]
pub struct EslBinding {
    /// Stylesheet used by this binding.
    pub stylesheet: Handle<EslAsset>,
    /// Selector subject.
    pub subject: EslBindingSubject,
}

impl EslBinding {
    /// Creates a binding for `stylesheet` with tag `entity` and no id/classes.
    pub fn new(stylesheet: Handle<EslAsset>) -> Self {
        Self {
            stylesheet,
            subject: EslBindingSubject::default(),
        }
    }

    /// Replaces the selector tag.
    #[must_use]
    pub fn with_tag(mut self, tag: impl Into<String>) -> Self {
        self.subject.tag = tag.into();
        self
    }

    /// Replaces the selector id.
    #[must_use]
    pub fn with_id(mut self, id: impl Into<String>) -> Self {
        self.subject.id = id.into();
        self
    }

    /// Adds a class.
    #[must_use]
    pub fn with_class(mut self, class: impl Into<String>) -> Self {
        self.subject.classes.insert(class.into());
        self
    }

    /// Adds a state.
    #[must_use]
    pub fn with_state(mut self, state: impl Into<String>) -> Self {
        self.subject.states.insert(state.into());
        self
    }

    /// Adds an attribute used by `[key]` selectors.
    #[must_use]
    pub fn with_attribute(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.subject.attributes.insert(key.into(), value.into());
        self
    }

    fn as_subject(&self) -> EslSubject<'_> {
        EslSubject::new(
            &self.subject.tag,
            &self.subject.id,
            &self.subject.classes,
            &self.subject.states,
            &self.subject.attributes,
        )
    }
}

/// Error produced while resolving one property for a binding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EslResolveError {
    /// Domain that failed; `None` for custom-property cascade errors.
    pub domain: Option<EslDomain>,
    /// Property or custom property that failed.
    pub property: String,
    /// Human-readable evaluation error.
    pub message: String,
}

impl From<EslEvalError> for EslResolveError {
    fn from(error: EslEvalError) -> Self {
        let property = match &error {
            EslEvalError::AmbiguousCascade { property, .. } => property.clone(),
            _ => String::new(),
        };
        Self {
            domain: None,
            property,
            message: error.to_string(),
        }
    }
}

fn resolve_error(domain: EslDomain, property: &str, error: &EslEvalError) -> EslResolveError {
    let property = match error {
        EslEvalError::AmbiguousCascade { property, .. } => property.clone(),
        _ => property.to_string(),
    };
    EslResolveError {
        domain: Some(domain),
        property,
        message: error.to_string(),
    }
}

/// Cached cascade result for an [`EslBinding`].
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct EslResolved {
    /// Resolved values from the `stats` domain.
    pub stats: BTreeMap<String, f32>,
    /// Resolved values from the `visual` domain.
    pub visuals: BTreeMap<String, EslValue>,
    /// Cascaded custom properties (raw, before evaluation).
    pub custom_properties: BTreeMap<String, EslValue>,
    /// Evaluation/cascade errors; empty when everything resolved.
    pub errors: Vec<EslResolveError>,
}

#[derive(SystemParam)]
pub(crate) struct EslHierarchy<'w, 's> {
    parents: Query<'w, 's, &'static ChildOf>,
    changed: Query<'w, 's, Entity, Changed<ChildOf>>,
    removed_bindings: RemovedComponents<'w, 's, EslBinding>,
    removed_children: RemovedComponents<'w, 's, ChildOf>,
}

/// Resolves all [`EslBinding`] components in `Update`.
pub(crate) fn resolve_esl_bindings(
    mut commands: Commands,
    bindings: Query<(Entity, Ref<EslBinding>, Option<&EslResolved>)>,
    mut hierarchy: EslHierarchy,
    assets: Res<Assets<EslAsset>>,
    mut events: MessageReader<AssetEvent<EslAsset>>,
) {
    let mut dirty_assets = BTreeSet::new();
    let mut removed_assets = BTreeSet::new();
    for event in events.read() {
        match event {
            AssetEvent::Added { id }
            | AssetEvent::Modified { id }
            | AssetEvent::LoadedWithDependencies { id } => {
                dirty_assets.insert(*id);
            }
            AssetEvent::Removed { id } => {
                removed_assets.insert(*id);
            }
            AssetEvent::Unused { .. } => {}
        }
    }

    let mut changed_bindings = BTreeSet::new();
    for (entity, binding, _) in &bindings {
        if binding.is_changed() {
            changed_bindings.insert(entity);
        }
    }
    let mut changed_ancestors = hierarchy.changed.iter().collect::<BTreeSet<_>>();
    changed_ancestors.extend(hierarchy.removed_children.read());
    let removed_bindings = hierarchy.removed_bindings.read().collect::<BTreeSet<_>>();

    for entity in &removed_bindings {
        if bindings.get(*entity).is_err() {
            commands.entity(*entity).remove::<EslResolved>();
        }
    }

    for (entity, binding_ref, resolved) in &bindings {
        let asset_id = binding_ref.stylesheet.id();
        if removed_assets.contains(&asset_id) && !assets.contains(asset_id) {
            if resolved.is_some() {
                commands.entity(entity).remove::<EslResolved>();
            }
            continue;
        }

        let asset_dirty = dirty_assets.contains(&asset_id) || removed_assets.contains(&asset_id);
        let mut needs_resolve = binding_ref.is_changed() || resolved.is_none() || asset_dirty;
        if !needs_resolve
            && (!changed_ancestors.is_empty()
                || !removed_bindings.is_empty()
                || !changed_bindings.is_empty())
        {
            needs_resolve = ancestors_changed(
                entity,
                &hierarchy.parents,
                &changed_ancestors,
                &changed_bindings,
                &removed_bindings,
            );
        }
        if !needs_resolve {
            continue;
        }

        let Some(asset) = assets.get(&binding_ref.stylesheet) else {
            if binding_ref.is_changed() {
                commands.entity(entity).remove::<EslResolved>();
            }
            continue;
        };
        let binding = binding_ref.into_inner();

        let mut ancestors = Vec::new();
        let mut current = entity;
        let mut visited = BTreeSet::new();
        while let Ok(parent) = hierarchy.parents.get(current) {
            let parent = parent.parent();
            if !visited.insert(parent) {
                break;
            }
            current = parent;
            if let Ok((_, ancestor_ref, _)) = bindings.get(current) {
                ancestors.push(ancestor_ref.into_inner().as_subject());
            } else {
                ancestors.push(EslSubject::gap());
            }
        }

        let subject = binding.as_subject();
        let context = entity_lang::EslContext::with_ancestors(subject, &ancestors);
        let new_resolved = resolve_stylesheet(&asset.stylesheet, &context);
        if resolved == Some(&new_resolved) {
            continue;
        }
        commands.entity(entity).insert(new_resolved);
    }
}

fn ancestors_changed(
    entity: Entity,
    parents: &Query<&ChildOf>,
    changed_hierarchy: &BTreeSet<Entity>,
    changed_bindings: &BTreeSet<Entity>,
    removed_bindings: &BTreeSet<Entity>,
) -> bool {
    if changed_hierarchy.contains(&entity)
        || changed_bindings.contains(&entity)
        || removed_bindings.contains(&entity)
    {
        return true;
    }
    let mut current = entity;
    let mut visited = BTreeSet::new();
    while let Ok(parent) = parents.get(current) {
        let parent = parent.parent();
        if !visited.insert(parent) {
            return false;
        }
        if changed_hierarchy.contains(&parent)
            || changed_bindings.contains(&parent)
            || removed_bindings.contains(&parent)
        {
            return true;
        }
        current = parent;
    }
    false
}

fn resolve_stylesheet(
    stylesheet: &EslStylesheet,
    context: &entity_lang::EslContext<'_>,
) -> EslResolved {
    let mut resolved = EslResolved::default();

    let mut stats_properties = BTreeSet::new();
    for rule in stylesheet.rules(EslDomain::Stats) {
        if rule.selector.matches(context) {
            for declaration in &rule.declarations {
                if !declaration.property.starts_with("--") {
                    stats_properties.insert(declaration.property.clone());
                }
            }
        }
    }
    for property in stats_properties {
        match stylesheet.try_resolve_number(context, &property, 0.0) {
            Ok(value) => {
                resolved.stats.insert(property, value);
            }
            Err(error) => resolved
                .errors
                .push(resolve_error(EslDomain::Stats, &property, &error)),
        }
    }

    let mut visual_properties = BTreeSet::new();
    for rule in stylesheet.rules(EslDomain::Visual) {
        if rule.selector.matches(context) {
            for declaration in &rule.declarations {
                if !declaration.property.starts_with("--") {
                    visual_properties.insert(declaration.property.clone());
                }
            }
        }
    }
    for property in visual_properties {
        match stylesheet.try_resolve_visual(context, &property) {
            Ok(Some(value)) => {
                resolved.visuals.insert(property, value);
            }
            Ok(None) => {}
            Err(error) => resolved
                .errors
                .push(resolve_error(EslDomain::Visual, &property, &error)),
        }
    }

    match stylesheet.try_custom_properties(context) {
        Ok(properties) => resolved.custom_properties = properties,
        Err(error) => resolved.errors.push(EslResolveError::from(error)),
    }

    let mut seen = BTreeSet::new();
    resolved.errors.retain(|error| {
        seen.insert((
            error.domain.map(|domain| domain.as_str().to_string()),
            error.property.clone(),
            error.message.clone(),
        ))
    });

    resolved
}
