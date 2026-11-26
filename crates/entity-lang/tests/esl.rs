use std::collections::{BTreeMap, HashSet};

use entity_lang::{parse_esl, EslContext, EslDomain, EslValue};

const SHEET: &str = r##"
@domain stats;

entity.actor {
  health: 100;
  speed: 4.5 units/s;
}

entity.actor:burning {
  health: *0.5;
  speed: +1.0;
}

#core::player {
  health: +20;
}

@domain visual;

entity.actor {
  tint: "#ffcc00";
  scale: 1.2;
}

#core::player {
  tint: "#00ff00";
}
"##;

fn context() -> (HashSet<String>, HashSet<String>, BTreeMap<String, String>) {
    let classes = HashSet::from(["actor".to_string()]);
    let states = HashSet::from(["burning".to_string()]);
    let attributes = BTreeMap::from([("level".to_string(), "3".to_string())]);
    (classes, states, attributes)
}

#[test]
fn parses_domains_and_resolves_stats_cascade() {
    let sheet = parse_esl(SHEET).expect("ESL válido");
    let (classes, states, attributes) = context();

    let context = EslContext {
        tag: "entity",
        id: "core:player",
        classes: &classes,
        states: &states,
        attributes: &attributes,
    };
    let health = sheet.resolve_number(&context, "health", 1.0);
    assert!((health - 60.0).abs() < 1e-6, "health={health}");

    let speed = sheet.resolve_number(&context, "speed", 1.0);
    assert!((speed - 5.5).abs() < 1e-6, "speed={speed}");
}

#[test]
fn resolves_visual_by_specificity() {
    let sheet = parse_esl(SHEET).expect("ESL válido");
    let (classes, states, attributes) = context();
    let context = EslContext {
        tag: "entity",
        id: "core:player",
        classes: &classes,
        states: &states,
        attributes: &attributes,
    };
    let tint = sheet.resolve_visual(&context, "tint").expect("tint");
    assert_eq!(tint, EslValue::String("#00ff00".to_string()));
}

#[test]
fn rejects_modifier_in_visual_and_unknown_domain() {
    let visual_modifier = "@domain visual; entity { scale: *1.2; }";
    assert!(parse_esl(visual_modifier).is_err());

    let unknown = "@domain audio; entity { x: 1; }";
    assert!(parse_esl(unknown).is_err());
}

#[test]
fn domain_blocks_are_preserved() {
    let sheet = parse_esl(SHEET).expect("ESL válido");
    assert_eq!(sheet.blocks.len(), 2);
    assert_eq!(sheet.blocks[0].domain, EslDomain::Stats);
    assert!(sheet.rules(EslDomain::Stats).count() >= 3);
    assert!(sheet.rules(EslDomain::Visual).count() >= 2);
}

#[test]
fn resolves_percentage_and_attribute_selectors() {
    let source = r#"
    @domain stats;
    entity[level>=2] { chance: 25%; }
    "#;
    let sheet = parse_esl(source).expect("ESL válido");
    let classes = HashSet::new();
    let states = HashSet::new();
    let high = BTreeMap::from([("level".to_string(), "3".to_string())]);
    let context = EslContext {
        tag: "entity",
        id: "core:player",
        classes: &classes,
        states: &states,
        attributes: &high,
    };
    assert!((sheet.resolve_number(&context, "chance", 0.0) - 0.25).abs() < 1e-6);

    let low = BTreeMap::from([("level".to_string(), "1".to_string())]);
    let context = EslContext {
        attributes: &low,
        ..context
    };
    assert!((sheet.resolve_number(&context, "chance", 0.0) - 0.0).abs() < 1e-6);
}
