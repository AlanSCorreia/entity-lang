use entity_lang::{SymbolCatalog, SymbolInterner};

#[test]
fn interner_reuses_ids_and_resolves_symbols() {
    let mut interner = SymbolInterner::new();
    let first = interner.intern("entity:player");
    let second = interner.intern("entity:player");
    let other = interner.intern("entity:bandit");
    assert_eq!(first, second);
    assert_ne!(first, other);
    assert_eq!(interner.resolve(first), Some("entity:player"));
    assert_eq!(interner.len(), 2);
}

#[test]
fn catalog_validates_namespaces_and_values() {
    let mut catalog = SymbolCatalog::new();
    catalog.register_namespace("STATUS");
    catalog.register_values("SKILL", ["woodcutting", "smithing"]);

    assert!(catalog.allows_namespace("STATUS"));
    assert!(catalog.allows_namespace("SKILL"));
    assert!(!catalog.allows_namespace("UNKNOWN"));
    assert!(catalog.allows_value("STATUS", "anything"));
    assert!(catalog.allows_value("SKILL", "woodcutting"));
    assert!(!catalog.allows_value("SKILL", "alchemy"));
    assert_eq!(
        catalog
            .values("SKILL")
            .expect("valores")
            .collect::<Vec<_>>(),
        ["smithing", "woodcutting"]
    );
    assert!(catalog.values("STATUS").is_none());
    assert!(catalog.values("UNKNOWN").is_none());
}

#[test]
fn schema_version_is_exposed() {
    assert_eq!(entity_lang::SCHEMA_VERSION, 1);
}

#[test]
fn empty_catalog_allows_any_symbol() {
    let catalog = SymbolCatalog::new();
    assert!(catalog.allows_namespace("ANY"));
    assert!(catalog.allows_value("ANY", "value"));
}
