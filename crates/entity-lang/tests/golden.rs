use std::collections::{BTreeMap, HashSet};

use entity_lang::{
    format_ebl, format_edl, format_esl, parse_ebl, parse_edl, parse_esl, validate_ebl,
    EslCascadePolicy, EslContext, EslDomain, EslValue, SymbolCatalog, SCHEMA_VERSION,
};

const EDL: &str = include_str!("golden/core.edl");
const EDL_GOLDEN: &str = include_str!("golden/core.edl.golden");
const EDL_V2: &str = include_str!("golden/schema_v2.edl");
const EDL_V2_GOLDEN: &str = include_str!("golden/schema_v2.edl.golden");
const ESL: &str = include_str!("golden/theme.esl");
const ESL_GOLDEN: &str = include_str!("golden/theme.esl.golden");
const ESL_V2: &str = include_str!("golden/esl_v2.esl");
const ESL_V2_GOLDEN: &str = include_str!("golden/esl_v2.esl.golden");
const EBL: &str = include_str!("golden/bandit.ebl");
const EBL_GOLDEN: &str = include_str!("golden/bandit.ebl.golden");

#[test]
fn golden_edl_parses_and_formats_stably() {
    let document = parse_edl(EDL).expect("EDL golden");
    assert_eq!(document.version, SCHEMA_VERSION);
    assert_eq!(document.namespace, "golden");
    assert_eq!(document.entities().count(), 3);
    let player = document.entity("player").expect("player");
    assert_eq!(
        player.component("health").expect("health").attributes["max"],
        "100"
    );
    assert!(document.entity("bandit_child").is_some());

    let formatted = format_edl(EDL).expect("format EDL");
    assert_eq!(formatted, EDL_GOLDEN);
    assert_eq!(format_edl(EDL_GOLDEN).expect("idempotente"), EDL_GOLDEN);
}

#[test]
fn golden_edl_v2_parses_formats_and_validates_stably() {
    let document = parse_edl(EDL_V2).expect("EDL v2 golden");
    assert_eq!(document.version, 2);
    let schema = document.schema.as_ref().expect("schema explícito");
    assert_eq!(schema.len(), 2);
    let health = schema.component("health").expect("health");
    assert_eq!(
        health.field("speed").expect("speed").unit.as_deref(),
        Some("units/s")
    );
    assert!(health.field("max").expect("max").required);
    assert!(schema
        .component("marker")
        .expect("marker")
        .fields
        .is_empty());

    let formatted = format_edl(EDL_V2).expect("format EDL v2");
    assert_eq!(formatted, EDL_V2_GOLDEN);
    assert_eq!(
        format_edl(EDL_V2_GOLDEN).expect("idempotente"),
        EDL_V2_GOLDEN
    );
}

#[test]
fn golden_esl_v2_parses_resolves_and_formats_stably() {
    let sheet = parse_esl(ESL_V2).expect("ESL v2 golden");
    assert_eq!(sheet.version, 2);
    assert_eq!(sheet.layers, ["base", "theme"]);
    assert_eq!(sheet.cascade, EslCascadePolicy::Strict);

    let classes = HashSet::from(["actor".to_string(), "hero".to_string()]);
    let states = HashSet::new();
    let attributes = BTreeMap::new();
    let context = EslContext {
        tag: "entity",
        id: "golden:hero",
        classes: &classes,
        states: &states,
        attributes: &attributes,
    };
    assert!((sheet.resolve_number(&context, "health", 0.0) - 15.0).abs() < 1e-6);
    assert_eq!(
        sheet.resolve_visual(&context, "tint"),
        Some(EslValue::String("#ffcc00".to_string()))
    );

    let formatted = format_esl(ESL_V2).expect("format ESL v2");
    assert_eq!(formatted, ESL_V2_GOLDEN);
    assert_eq!(
        format_esl(ESL_V2_GOLDEN).expect("idempotente"),
        ESL_V2_GOLDEN
    );
}

#[test]
fn golden_esl_parses_resolves_and_formats_stably() {
    let sheet = parse_esl(ESL).expect("ESL golden");
    assert_eq!(sheet.version, SCHEMA_VERSION);
    assert_eq!(sheet.rules(EslDomain::Stats).count(), 3);
    assert_eq!(sheet.rules(EslDomain::Visual).count(), 2);

    let classes = HashSet::from(["actor".to_string(), "player".to_string()]);
    let states = HashSet::from(["burning".to_string()]);
    let attributes = BTreeMap::new();
    let context = EslContext {
        tag: "entity",
        id: "golden:player",
        classes: &classes,
        states: &states,
        attributes: &attributes,
    };
    assert!((sheet.resolve_number(&context, "health", 0.0) - 60.0).abs() < 1e-6);
    assert!((sheet.resolve_number(&context, "speed", 0.0) - 5.5).abs() < 1e-6);
    assert_eq!(
        sheet.resolve_visual(&context, "tint"),
        Some(EslValue::String("#00ff00".to_string()))
    );

    let formatted = format_esl(ESL).expect("format ESL");
    assert_eq!(formatted, ESL_GOLDEN);
    assert_eq!(format_esl(ESL_GOLDEN).expect("idempotente"), ESL_GOLDEN);
}

#[test]
fn golden_ebl_parses_validates_and_formats_stably() {
    let module = parse_ebl(EBL).expect("EBL golden");
    assert_eq!(module.version, SCHEMA_VERSION);
    assert_eq!(module.states.len(), 3);
    assert_eq!(module.handlers.len(), 2);
    assert_eq!(module.memories[0].fields.len(), 2);
    assert_eq!(module.senses.len(), 1);
    validate_ebl(&module, &SymbolCatalog::new()).expect("validação golden");

    let formatted = format_ebl(EBL).expect("format EBL");
    assert_eq!(formatted, EBL_GOLDEN);
    assert_eq!(format_ebl(EBL_GOLDEN).expect("idempotente"), EBL_GOLDEN);
}

#[test]
fn legacy_files_without_headers_default_to_current_version() {
    let esl = parse_esl(include_str!("golden/legacy.esl")).expect("ESL legado");
    assert_eq!(esl.version, SCHEMA_VERSION);

    let ebl = parse_ebl(include_str!("golden/legacy.ebl")).expect("EBL legado");
    assert_eq!(ebl.version, SCHEMA_VERSION);
}

#[test]
fn future_versions_are_rejected_with_spans() {
    for error in [
        parse_edl(include_str!("golden/unsupported.edl")).expect_err("EDL futuro"),
        parse_esl(include_str!("golden/unsupported.esl")).expect_err("ESL futuro"),
        parse_ebl(include_str!("golden/unsupported.ebl")).expect_err("EBL futuro"),
    ] {
        assert!(error.message.contains("não suportada"), "{}", error.message);
        assert!(error.span.line > 0);
    }
}
