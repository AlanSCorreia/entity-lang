use std::collections::{BTreeMap, HashSet};

use entity_lang::{parse_esl, EslCascadePolicy, EslContext, EslDomain, EslEvalError, EslValue};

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
fn parses_layers_and_assigns_rules_in_declaration_order() {
    let sheet = parse_esl(
        r##"
@version 2;
@layer base;
@domain stats;
entity { health: 100; }
@layer theme;
entity.actor { health: 120; }
@domain visual;
entity { tint: "#fff"; }
"##,
    )
    .expect("ESL v2 válido");

    assert_eq!(sheet.cascade, EslCascadePolicy::Strict);
    assert_eq!(sheet.layers, ["base", "theme"]);
    let layers = sheet
        .rules(EslDomain::Stats)
        .map(|rule| rule.layer.clone())
        .collect::<Vec<_>>();
    assert_eq!(
        layers,
        [Some("base".to_string()), Some("theme".to_string())]
    );
    assert_eq!(
        sheet
            .rules(EslDomain::Visual)
            .next()
            .expect("regra visual")
            .layer,
        Some("theme".to_string()),
        "a layer ativa persiste entre domínios"
    );

    let redeclared = parse_esl(
        r#"
@version 2;
@layer base;
@domain stats;
entity { health: 1; }
@layer base;
entity { health: 2; }
"#,
    )
    .expect("redeclaração de layer");
    assert_eq!(redeclared.layers, ["base"]);
}

#[test]
fn later_layers_override_earlier_layers_regardless_of_specificity() {
    let sheet = parse_esl(
        r#"
@version 2;
@layer base;
@domain stats;
#core::x { health: 10; }
@layer theme;
entity { health: 99; }
"#,
    )
    .expect("ESL válido");

    let bare = Fixture::new(&[]);
    let context = context(&bare, "entity", "core:x");
    assert_eq!(
        sheet.resolve_number(&context, "health", 0.0),
        99.0,
        "layer posterior vence especificidade maior de layer anterior"
    );
}

#[test]
fn unlayered_rules_have_the_highest_priority() {
    let sheet = parse_esl(
        r#"
@version 2;
@domain stats;
entity { health: 5; }
@layer base;
entity.actor { health: 100; }
"#,
    )
    .expect("ESL válido");

    let actor = Fixture::new(&["actor"]);
    let context = context(&actor, "entity", "core:x");
    assert_eq!(sheet.resolve_number(&context, "health", 0.0), 5.0);
}

#[test]
fn custom_properties_follow_layer_priority() {
    let sheet = parse_esl(
        r#"
@version 2;
@layer base;
@domain stats;
entity { --token: 1; health: calc(var(--token)); }
@layer theme;
entity { --token: 2; health: calc(var(--token)); }
"#,
    )
    .expect("ESL válido");

    let bare = Fixture::new(&[]);
    let context = context(&bare, "entity", "core:x");
    assert_eq!(
        sheet.custom_properties(&context)["--token"],
        EslValue::Number(2.0)
    );
    assert_eq!(sheet.try_resolve_number(&context, "health", 0.0), Ok(2.0));
}

#[test]
fn strict_mode_reports_ambiguous_stats_and_visual_declarations() {
    let stats = parse_esl(
        r#"
@version 2;
@cascade strict;
@domain stats;
entity.actor { health: 10; }
entity.hero { health: 20; }
"#,
    )
    .expect("ESL strict válido");
    assert_eq!(stats.cascade, EslCascadePolicy::Strict);

    let actor_hero = Fixture::new(&["actor", "hero"]);
    let context = context(&actor_hero, "entity", "core:x");
    assert_eq!(
        stats.try_resolve_number(&context, "health", 0.0),
        Err(EslEvalError::AmbiguousCascade {
            property: "health".to_string(),
            layer: None,
            specificity: 11,
        })
    );
    assert_eq!(stats.resolve_number(&context, "health", 7.0), 7.0);

    let visual = parse_esl(
        r##"
@version 2;
@cascade strict;
@domain visual;
entity.actor { tint: "#111"; }
entity.hero { tint: "#222"; }
"##,
    )
    .expect("ESL strict válido");
    assert!(matches!(
        visual.try_resolve_visual(&context, "tint"),
        Err(EslEvalError::AmbiguousCascade { .. })
    ));
    assert_eq!(visual.resolve_visual(&context, "tint"), None);

    let loose = parse_esl(
        r#"
@version 2;
@cascade default;
@domain stats;
entity.actor { health: 10; }
entity.hero { health: 20; }
"#,
    )
    .expect("ESL default válido");
    assert_eq!(loose.cascade, EslCascadePolicy::LastWins);
    assert_eq!(
        loose.resolve_number(&context, "health", 0.0),
        20.0,
        "política default mantém a última declaração"
    );
}

#[test]
fn strict_mode_counts_non_numeric_duplicates_in_stats() {
    let sheet = parse_esl(
        r#"
@version 2;
@cascade strict;
@domain stats;
entity.actor { health: 10; }
entity.hero { health: "Hero"; }
"#,
    )
    .expect("ESL strict válido");

    let actor_hero = Fixture::new(&["actor", "hero"]);
    let context = context(&actor_hero, "entity", "core:x");
    assert!(matches!(
        sheet.try_resolve_number(&context, "health", 0.0),
        Err(EslEvalError::AmbiguousCascade {
            layer: None,
            specificity: 11,
            ..
        })
    ));
}

#[test]
fn strict_ambiguity_can_be_resolved_with_layers() {
    let sheet = parse_esl(
        r#"
@version 2;
@cascade strict;
@layer base;
@domain stats;
entity.actor { health: 10; }
@layer theme;
entity.hero { health: 20; }
"#,
    )
    .expect("ESL strict válido");

    let actor_hero = Fixture::new(&["actor", "hero"]);
    let context = context(&actor_hero, "entity", "core:x");
    assert_eq!(sheet.try_resolve_number(&context, "health", 0.0), Ok(20.0));
}

#[test]
fn strict_mode_reports_ambiguous_custom_properties() {
    let sheet = parse_esl(
        r#"
@version 2;
@cascade strict;
@domain stats;
entity.actor { --token: 1; }
entity.hero { --token: 2; }
entity { health: calc(var(--token)); }
"#,
    )
    .expect("ESL strict válido");

    let actor_hero = Fixture::new(&["actor", "hero"]);
    let context = context(&actor_hero, "entity", "core:x");
    assert!(matches!(
        sheet.try_custom_properties(&context),
        Err(EslEvalError::AmbiguousCascade {
            layer: None,
            specificity: 11,
            ..
        })
    ));
    assert!(matches!(
        sheet.try_resolve_number(&context, "health", 0.0),
        Err(EslEvalError::AmbiguousCascade { .. })
    ));
}

#[test]
fn strict_resolution_for_custom_properties_can_use_layers() {
    let sheet = parse_esl(
        r#"
@version 2;
@cascade strict;
@layer base;
@domain stats;
entity.actor { --token: 1; }
@layer theme;
entity.hero { --token: 2; }
entity { health: calc(var(--token)); }
"#,
    )
    .expect("ESL strict válido");

    let actor_hero = Fixture::new(&["actor", "hero"]);
    let context = context(&actor_hero, "entity", "core:x");
    assert_eq!(
        sheet.try_custom_properties(&context),
        Ok(BTreeMap::from([(
            "--token".to_string(),
            EslValue::Number(2.0)
        )]))
    );
    assert_eq!(sheet.try_resolve_number(&context, "health", 0.0), Ok(2.0));
}

#[test]
fn unreferenced_ambiguous_custom_property_fails_strict_resolution() {
    let sheet = parse_esl(
        r#"
@version 2;
@cascade strict;
@domain stats;
entity.actor { --token: 1; }
entity.hero { --token: 2; }
entity { health: 10; }
"#,
    )
    .expect("ESL strict válido");

    let actor_hero = Fixture::new(&["actor", "hero"]);
    let context = context(&actor_hero, "entity", "core:x");
    assert!(matches!(
        sheet.try_resolve_number(&context, "health", 0.0),
        Err(EslEvalError::AmbiguousCascade {
            property,
            layer: None,
            specificity: 11,
        }) if property == "--token"
    ));
}

#[test]
fn layer_redeclaration_keeps_its_original_rank_in_resolution() {
    let sheet = parse_esl(
        r#"
@version 2;
@layer base;
@domain stats;
entity.actor { health: 10; }
@layer theme;
entity { health: 20; }
@layer base;
entity.hero { health: 30; }
"#,
    )
    .expect("ESL válido");
    assert_eq!(sheet.layers, ["base", "theme"]);

    let actor_hero = Fixture::new(&["actor", "hero"]);
    let context = context(&actor_hero, "entity", "core:x");
    assert_eq!(
        sheet.resolve_number(&context, "health", 0.0),
        20.0,
        "voltar para @layer base não promove a regra acima de theme"
    );
}

#[test]
fn modifiers_accumulate_across_layers() {
    let sheet = parse_esl(
        r#"
@version 2;
@layer base;
@domain stats;
entity { health: 10; }
@layer theme;
entity.actor { health: +5; health: *2; }
"#,
    )
    .expect("ESL válido");

    let actor = Fixture::new(&["actor"]);
    let context = context(&actor, "entity", "core:x");
    assert_eq!(sheet.resolve_number(&context, "health", 0.0), 30.0);
}

#[test]
fn missing_layers_in_hand_built_documents_are_reported() {
    let mut sheet = parse_esl(
        r#"
@version 2;
@layer base;
@domain stats;
entity { health: 10; }
"#,
    )
    .expect("ESL válido");
    sheet.blocks[0].rules[0].layer = Some("ghost".to_string());
    let error = entity_lang::validate_esl(&sheet).expect_err("layer ausente");
    assert!(error.message.contains("layer não declarada: 'ghost'"));
}

#[test]
fn accepts_cascade_after_domain_without_rules() {
    let sheet = parse_esl(
        r#"
@version 2;
@domain stats;
@cascade strict;
entity { health: 1; }
"#,
    )
    .expect("@cascade antes da primeira regra");
    assert_eq!(sheet.cascade, EslCascadePolicy::Strict);

    let sheet = parse_esl(
        r#"
@version 2;
@layer base_1;
@layer -theme;
@domain stats;
entity { health: 1; }
"#,
    )
    .expect("layers válidas");
    assert_eq!(sheet.layers, ["base_1", "-theme"]);
}

#[test]
fn headerless_v2_is_strict_and_can_opt_out() {
    let strict = parse_esl(
        r#"
@domain stats;
entity.actor { health: 10; }
entity.hero { health: 20; }
"#,
    )
    .expect("ESL headerless v2");
    assert_eq!(strict.version, 2);
    assert_eq!(strict.cascade, EslCascadePolicy::Strict);

    let actor_hero = Fixture::new(&["actor", "hero"]);
    let context = context(&actor_hero, "entity", "core:x");
    assert!(matches!(
        strict.try_resolve_number(&context, "health", 0.0),
        Err(EslEvalError::AmbiguousCascade { .. })
    ));

    let loose = parse_esl(
        r#"
@cascade default;
@domain stats;
entity.actor { health: 10; }
entity.hero { health: 20; }
"#,
    )
    .expect("ESL headerless last-wins");
    assert_eq!(loose.cascade, EslCascadePolicy::LastWins);
    assert_eq!(loose.resolve_number(&context, "health", 0.0), 20.0);
}

#[test]
fn rejects_layer_and_cascade_misuse() {
    let unversioned =
        parse_esl("@version 1;\n@layer base;\n@domain stats;\nentity { health: 1; }\n")
            .expect_err("@layer exige v2");
    assert!(unversioned.message.contains("@layer exige version=\"2\""));

    let unversioned_cascade = parse_esl("@version 1;\n@cascade strict;\n@domain stats;\n")
        .expect_err("@cascade strict exige v2");
    assert!(unversioned_cascade
        .message
        .contains("@cascade strict exige version=\"2\""));

    let v1_default =
        parse_esl("@version 1;\n@cascade default;\n@domain stats;\nentity { health: 1; }\n")
            .expect("v1 aceita default como no-op");
    assert_eq!(v1_default.cascade, EslCascadePolicy::LastWins);

    let invalid_name =
        parse_esl("@version 2;\n@layer 1base;\n@domain stats;\n").expect_err("nome inválido");
    assert!(invalid_name.message.contains("nome de layer inválido"));

    let invalid_policy =
        parse_esl("@version 2;\n@cascade loose;\n@domain stats;\n").expect_err("política inválida");
    assert!(invalid_policy
        .message
        .contains("política de cascata desconhecida"));

    let duplicate = parse_esl("@version 2;\n@cascade strict;\n@cascade strict;\n@domain stats;\n")
        .expect_err("cascade duplicado");
    assert!(duplicate.message.contains("@cascade duplicado"));

    let late = parse_esl("@version 2;\n@domain stats;\nentity { health: 1; }\n@cascade strict;\n")
        .expect_err("cascade após regras");
    assert!(late.message.contains("@cascade deve vir antes das regras"));

    let version_after_layer =
        parse_esl("@layer base;\n@version 2;\n@domain stats;\n").expect_err("version tardia");
    assert!(!version_after_layer.message.is_empty());
}
