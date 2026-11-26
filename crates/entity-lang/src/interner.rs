//! String interner used by parsed symbols and selectors.

use std::collections::HashMap;

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SymbolId(pub u32);

#[derive(Clone, Debug, Default)]
pub struct SymbolInterner {
    symbols: Vec<String>,
    lookup: HashMap<String, SymbolId>,
}

impl SymbolInterner {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn intern(&mut self, value: &str) -> SymbolId {
        if let Some(id) = self.lookup.get(value) {
            return *id;
        }
        let id = SymbolId(self.symbols.len() as u32);
        self.symbols.push(value.to_string());
        self.lookup.insert(value.to_string(), id);
        id
    }

    pub fn get(&self, value: &str) -> Option<SymbolId> {
        self.lookup.get(value).copied()
    }

    pub fn resolve(&self, id: SymbolId) -> Option<&str> {
        self.symbols.get(id.0 as usize).map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.symbols.len()
    }

    pub fn is_empty(&self) -> bool {
        self.symbols.is_empty()
    }
}
