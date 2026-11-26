//! Optional symbol-catalog validation.
//!
//! The language parsers accept symbols such as `SKILL::woodcutting` without
//! knowing the game's catalogs. A catalog can be registered by the host game and
//! used to validate namespaces and, optionally, allowed values.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default)]
pub struct SymbolCatalog {
    namespaces: BTreeMap<String, Option<BTreeSet<String>>>,
}

impl SymbolCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a namespace without restricting its values.
    pub fn register_namespace(&mut self, namespace: impl Into<String>) -> &mut Self {
        self.namespaces.insert(namespace.into(), None);
        self
    }

    /// Registers a namespace and its closed set of values.
    pub fn register_values<I, S>(&mut self, namespace: impl Into<String>, values: I) -> &mut Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let values = values.into_iter().map(Into::into).collect();
        self.namespaces.insert(namespace.into(), Some(values));
        self
    }

    pub fn allows_namespace(&self, namespace: &str) -> bool {
        self.namespaces.is_empty() || self.namespaces.contains_key(namespace)
    }

    pub fn allows_value(&self, namespace: &str, value: &str) -> bool {
        match self.namespaces.get(namespace) {
            None => self.namespaces.is_empty(),
            Some(None) => true,
            Some(Some(values)) => values.contains(value),
        }
    }

    pub fn namespaces(&self) -> impl Iterator<Item = &str> {
        self.namespaces.keys().map(String::as_str)
    }

    /// Returns the closed value set for `namespace`, when one was registered.
    ///
    /// Open namespaces (`register_namespace`) and unknown namespaces return
    /// `None`, because their values cannot be enumerated.
    pub fn values(&self, namespace: &str) -> Option<impl Iterator<Item = &str>> {
        self.namespaces
            .get(namespace)
            .and_then(|values| values.as_ref())
            .map(|values| values.iter().map(String::as_str))
    }
}
