use entity_lang::{
    is_supported_schema_version, Diagnostic, Diagnostics, ErrorKind, Span, SymbolCatalog,
    SymbolInterner, MAX_SCHEMA_VERSION, MIN_SCHEMA_VERSION, SCHEMA_VERSION,
    SUPPORTED_SCHEMA_VERSIONS,
};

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
fn schema_version_range_is_consistent() {
    assert!(SUPPORTED_SCHEMA_VERSIONS.contains(&SCHEMA_VERSION));
    assert!(SUPPORTED_SCHEMA_VERSIONS.contains(&MAX_SCHEMA_VERSION));
    assert!(is_supported_schema_version(SCHEMA_VERSION));
    assert!(!is_supported_schema_version(MIN_SCHEMA_VERSION - 1));
    assert!(!is_supported_schema_version(MAX_SCHEMA_VERSION + 1));

    let label = entity_lang::version::supported_versions_label();
    if MIN_SCHEMA_VERSION == MAX_SCHEMA_VERSION {
        assert_eq!(label, MIN_SCHEMA_VERSION.to_string());
    } else {
        assert_eq!(
            label,
            format!("{MIN_SCHEMA_VERSION}..={MAX_SCHEMA_VERSION}")
        );
    }
}

#[test]
fn diagnostics_collects_in_order_and_converts_to_result() {
    let first = Diagnostic::syntax(Span::new(0, 1, 1, 1), "primeiro");
    let second = Diagnostic::validation(Span::new(4, 5, 2, 3), "segundo");

    let mut diagnostics = Diagnostics::new();
    assert!(diagnostics.is_empty());
    diagnostics.push(first.clone());
    diagnostics.extend([second.clone()]);

    assert_eq!(diagnostics.len(), 2);
    assert_eq!(diagnostics.as_slice(), [first.clone(), second.clone()]);
    assert!(diagnostics.has_kind(ErrorKind::Syntax));
    assert!(diagnostics.has_kind(ErrorKind::Validation));
    assert_eq!(diagnostics.to_string(), "1:1: primeiro\n2:3: segundo");

    let collected: Diagnostics = [first.clone()].into_iter().collect();
    assert_eq!(collected.len(), 1);

    assert_eq!(Diagnostics::new().into_result(), Ok(()));
    let error = diagnostics.into_result().expect_err("agregado não vazio");
    assert_eq!(error.as_slice(), [first, second]);
    assert_eq!(error.iter().count(), 2);
}

#[test]
fn empty_catalog_allows_any_symbol() {
    let catalog = SymbolCatalog::new();
    assert!(catalog.allows_namespace("ANY"));
    assert!(catalog.allows_value("ANY", "value"));
}
