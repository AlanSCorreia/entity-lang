use std::collections::{BTreeMap, HashSet};

use entity_lang::{parse_esl, EslContext, EslEvalError, EslValue};

fn strings(values: &[&str]) -> HashSet<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

struct Fixture {
    classes: HashSet<String>,
    states: HashSet<String>,
    attributes: BTreeMap<String, String>,
}

impl Fixture {
    fn new(classes: &[&str]) -> Self {
        Self {
            classes: strings(classes),
            states: HashSet::new(),
            attributes: BTreeMap::new(),
        }
    }
}

fn context<'a>(fixture: &'a Fixture, tag: &'a str, id: &'a str) -> EslContext<'a> {
    EslContext::from_parts(
        tag,
        id,
        &fixture.classes,
        &fixture.states,
        &fixture.attributes,
    )
}

#[test]
fn cascades_custom_properties_by_specificity_and_order() {
    let sheet = parse_esl(
        r#"
@version 2;
@domain stats;
entity { --base: 10; }
entity.actor { --base: 20; }
entity.actor { --base: 30; }
entity.actor.hero { --base: 40; }
entity.mage { --only-mage: 99; }
"#,
    )
    .expect("ESL válido");

    let actor = Fixture::new(&["actor"]);
    let properties = sheet.custom_properties(&context(&actor, "entity", "core:x"));
    assert_eq!(properties["--base"], EslValue::Number(30.0));
    assert!(
        !properties.contains_key("--only-mage"),
        "seletor não correspondente não contribui"
    );

    let hero = Fixture::new(&["actor", "hero"]);
    let properties = sheet.custom_properties(&context(&hero, "entity", "core:x"));
    assert_eq!(properties["--base"], EslValue::Number(40.0));

    let bare = Fixture::new(&[]);
    let properties = sheet.custom_properties(&context(&bare, "entity", "core:x"));
    assert_eq!(properties["--base"], EslValue::Number(10.0));
}

#[test]
fn resolves_var_in_stats_expressions() {
    let sheet = parse_esl(
        r#"
@version 2;
@domain stats;
entity.actor {
  --base: 10;
  --scale: 2;
  health: calc(var(--base) * var(--scale));
  speed: calc(var(--base) + 2);
}
"#,
    )
    .expect("ESL válido");

    let actor = Fixture::new(&["actor"]);
    let context = context(&actor, "entity", "core:x");
    assert_eq!(sheet.resolve_number(&context, "health", 0.0), 20.0);
    assert_eq!(sheet.try_resolve_number(&context, "health", 0.0), Ok(20.0));
    assert_eq!(sheet.resolve_number(&context, "speed", 0.0), 12.0);
}

#[test]
fn resolves_var_chains_with_base_add_and_multipliers() {
    let sheet = parse_esl(
        r#"
@version 2;
@domain stats;
entity.actor {
  --base: 4;
  --double: calc(var(--base) * 2);
  health: calc(var(--double) + 1);
}
#core::x { health: +5; }
entity.actor { health: *2; }
"#,
    )
    .expect("ESL válido");

    let actor = Fixture::new(&["actor"]);
    let context = context(&actor, "entity", "core:x");
    assert_eq!(
        sheet.try_resolve_number(&context, "health", 0.0),
        Ok(28.0),
        "(calc(var(--double) + 1) + 5) * 2"
    );
}

#[test]
fn reports_cyclic_and_missing_custom_properties() {
    let cyclic = parse_esl(
        r#"
@version 2;
@domain stats;
entity {
  --a: var(--b);
  --b: var(--a);
  health: calc(var(--a));
}
"#,
    )
    .expect("ESL válido");
    let bare = Fixture::new(&[]);
    let context = context(&bare, "entity", "core:x");

    let error = cyclic
        .try_resolve_number(&context, "health", 0.0)
        .expect_err("ciclo");
    assert_eq!(
        error,
        EslEvalError::Cycle {
            chain: vec!["--a".to_string(), "--b".to_string(), "--a".to_string()],
        }
    );
    assert_eq!(
        cyclic.resolve_number(&context, "health", 7.0),
        7.0,
        "versão infalível usa o default quando a avaliação falha"
    );

    let missing = parse_esl(
        r#"
@version 2;
@domain stats;
entity { health: calc(var(--missing)); }
"#,
    )
    .expect("ESL válido");
    assert_eq!(
        missing.try_resolve_number(&context, "health", 0.0),
        Err(EslEvalError::VariableNotFound {
            name: "--missing".to_string(),
        })
    );
}

#[test]
fn resolves_var_in_visual_values_and_symbols() {
    let sheet = parse_esl(
        r##"
@version 2;
@domain visual;
entity {
  --ratio: 1.5;
  --accent: "#ffcc00";
  tint: var(--accent);
  scale: calc(var(--ratio) * 2);
  broken: calc(var(--missing));
}
"##,
    )
    .expect("ESL válido");

    let bare = Fixture::new(&[]);
    let context = context(&bare, "entity", "core:x");
    assert_eq!(
        sheet.try_resolve_visual(&context, "tint"),
        Ok(Some(EslValue::String("#ffcc00".to_string())))
    );
    assert_eq!(
        sheet.resolve_symbol(&context, "tint"),
        Some("#ffcc00".to_string())
    );
    assert_eq!(
        sheet.try_resolve_visual(&context, "scale"),
        Ok(Some(EslValue::Number(3.0)))
    );
    assert!(sheet.try_resolve_visual(&context, "broken").is_err());
    assert_eq!(sheet.resolve_visual(&context, "broken"), None);
}

#[test]
fn losing_broken_expressions_do_not_poison_number_resolution() {
    let sheet = parse_esl(
        r#"
@version 2;
@domain stats;
entity { health: calc(var(--missing)); }
#core::x { health: 50; }
"#,
    )
    .expect("ESL válido");

    let bare = Fixture::new(&[]);
    let context = context(&bare, "entity", "core:x");
    assert_eq!(
        sheet.try_resolve_number(&context, "health", 0.0),
        Ok(50.0),
        "erro de declaração perdedora não deve propagar"
    );
    assert_eq!(sheet.resolve_number(&context, "health", 0.0), 50.0);
}

#[test]
fn non_numeric_stats_values_do_not_replace_the_base() {
    let sheet = parse_esl(
        r#"
@version 2;
@domain stats;
entity { health: 10; }
entity.actor { --label: "Hero"; health: var(--label); }
"#,
    )
    .expect("ESL válido");

    let actor = Fixture::new(&["actor"]);
    let context = context(&actor, "entity", "core:x");
    assert_eq!(sheet.try_resolve_number(&context, "health", 0.0), Ok(10.0));
    assert_eq!(
        sheet.try_resolve_number(&context, "missing", 5.0),
        Ok(5.0),
        "propriedade sem declarações usa o default"
    );
}

#[test]
fn same_rule_duplicates_and_selector_ties_use_the_last_declaration() {
    let sheet = parse_esl(
        r#"
@version 2;
@domain stats;
entity.actor { --token: 1; --token: 2; }
entity.hero { --token: 3; }
"#,
    )
    .expect("ESL válido");

    let actor = Fixture::new(&["actor", "hero"]);
    let properties = sheet.custom_properties(&context(&actor, "entity", "core:x"));
    assert_eq!(properties["--token"], EslValue::Number(3.0));
}

#[test]
fn custom_property_with_modifier_fails_when_referenced() {
    let sheet = parse_esl(
        r#"
@version 2;
@domain stats;
entity { --boost: +2; health: calc(var(--boost)); }
"#,
    )
    .expect("ESL válido");

    let bare = Fixture::new(&[]);
    let context = context(&bare, "entity", "core:x");
    assert_eq!(
        sheet.try_resolve_number(&context, "health", 0.0),
        Err(EslEvalError::InvalidVariable {
            name: "--boost".to_string(),
        })
    );
}

#[test]
fn rejects_non_finite_number_resolution() {
    let sheet = parse_esl(
        r#"
@version 2;
@domain stats;
entity { health: 1; health: *1000000000000000000000000000000000000000; }
"#,
    )
    .expect("ESL válido");
    let bare = Fixture::new(&[]);
    let context = context(&bare, "entity", "core:x");
    assert_eq!(
        sheet.try_resolve_number(&context, "health", 0.0),
        Err(EslEvalError::NonFinite)
    );
    assert_eq!(sheet.resolve_number(&context, "health", 7.0), 7.0);
}

#[test]
fn custom_properties_cascade_across_domains() {
    let sheet = parse_esl(
        r#"
@version 2;
@cascade default;
@domain stats;
entity {
  --token: 1;
  --stats-only: 3;
}
@domain visual;
entity {
  --token: 2;
  opacity: var(--token);
  level: var(--stats-only);
}
"#,
    )
    .expect("ESL válido");

    let bare = Fixture::new(&[]);
    let context = context(&bare, "entity", "core:x");
    let properties = sheet.custom_properties(&context);
    assert_eq!(
        properties["--token"],
        EslValue::Number(2.0),
        "mesma especificidade: última declaração vence"
    );
    assert_eq!(
        sheet.try_resolve_visual(&context, "opacity"),
        Ok(Some(EslValue::Number(2.0)))
    );
    assert_eq!(
        sheet.try_resolve_visual(&context, "level"),
        Ok(Some(EslValue::Number(3.0))),
        "custom properties não são escopadas por domínio"
    );
}
