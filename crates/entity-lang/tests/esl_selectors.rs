use std::collections::{BTreeMap, HashSet};

use entity_lang::{parse_esl, EslContext, EslDomain, EslSubject};

struct Fixture {
    classes: HashSet<String>,
    states: HashSet<String>,
    attributes: BTreeMap<String, String>,
}

impl Fixture {
    fn new(classes: &[&str], states: &[&str]) -> Self {
        Self {
            classes: classes.iter().map(|class| (*class).to_string()).collect(),
            states: states.iter().map(|state| (*state).to_string()).collect(),
            attributes: BTreeMap::new(),
        }
    }
}

fn subject<'a>(fixture: &'a Fixture, tag: &'a str, id: &'a str) -> EslSubject<'a> {
    EslSubject::new(
        tag,
        id,
        &fixture.classes,
        &fixture.states,
        &fixture.attributes,
    )
}

#[test]
fn matches_descendant_and_child_combinators() {
    let sheet = parse_esl(
        r#"
@domain stats;
entity .actor { health: 10; }
entity > .hero { speed: 5; }
"#,
    )
    .expect("seletores válidos");

    let actor = Fixture::new(&["actor"], &[]);
    let parent = Fixture::new(&[], &[]);
    let grandparent = Fixture::new(&[], &[]);
    let ancestors = [subject(&parent, "entity", "core:parent")];
    let actor_subject = subject(&actor, "entity", "core:x");
    let context = EslContext::with_ancestors(actor_subject, &ancestors);
    assert_eq!(sheet.resolve_number(&context, "health", 0.0), 10.0);

    let hero = Fixture::new(&["hero"], &[]);
    let hero_subject = subject(&hero, "entity", "core:x");
    let context = EslContext::with_ancestors(hero_subject, &ancestors);
    assert_eq!(sheet.resolve_number(&context, "speed", 0.0), 5.0);

    let context = EslContext::new(hero_subject);
    assert_eq!(
        sheet.resolve_number(&context, "speed", 0.0),
        0.0,
        "child exige um pai"
    );

    let farther = [
        subject(&parent, "other", "core:parent"),
        subject(&grandparent, "entity", "core:root"),
    ];
    let actor_subject = subject(&actor, "entity", "core:x");
    let descendant = EslContext::with_ancestors(actor_subject, &farther);
    assert_eq!(
        sheet.resolve_number(&descendant, "health", 0.0),
        10.0,
        "descendente aceita avô"
    );
    let child = EslContext::with_ancestors(hero_subject, &farther);
    assert_eq!(
        sheet.resolve_number(&child, "speed", 0.0),
        0.0,
        "child não olha além do pai imediato"
    );
}

#[test]
fn matches_not_and_is_pseudo_classes() {
    let sheet = parse_esl(
        r#"
@domain stats;
entity:not(.dead) { health: 10; }
entity:is(.actor, .hero) { speed: 5; }
entity.actor:not(.dead):is(.hero) { armor: 7; }
:is(entity > .actor) { mana: 3; }
"#,
    )
    .expect("pseudo-classes válidas");

    let actor_hero = Fixture::new(&["actor", "hero"], &[]);
    let parent = Fixture::new(&[], &[]);
    let ancestors = [subject(&parent, "entity", "core:parent")];
    let hero_subject = subject(&actor_hero, "entity", "core:x");
    let context = EslContext::with_ancestors(hero_subject, &ancestors);
    assert_eq!(sheet.resolve_number(&context, "health", 0.0), 10.0);
    assert_eq!(sheet.resolve_number(&context, "speed", 0.0), 5.0);
    assert_eq!(sheet.resolve_number(&context, "armor", 0.0), 7.0);
    assert_eq!(sheet.resolve_number(&context, "mana", 0.0), 3.0);

    let dead = Fixture::new(&["actor", "hero", "dead"], &[]);
    let dead_subject = subject(&dead, "entity", "core:x");
    let context = EslContext::with_ancestors(dead_subject, &ancestors);
    assert_eq!(sheet.resolve_number(&context, "health", 0.0), 0.0);
    assert_eq!(sheet.resolve_number(&context, "armor", 0.0), 0.0);

    let plain = Fixture::new(&[], &[]);
    let plain_subject = subject(&plain, "entity", "core:x");
    let context = EslContext::with_ancestors(plain_subject, &ancestors);
    assert_eq!(sheet.resolve_number(&context, "speed", 0.0), 0.0);
    assert_eq!(sheet.resolve_number(&context, "mana", 0.0), 0.0);
}

#[test]
fn specificity_includes_pseudo_class_arguments() {
    let sheet = parse_esl(
        r#"
@domain stats;
entity.actor:not(#core::player) { health: 1; }
entity:is(.a, .b) { health: 2; }
.entity > .actor { health: 3; }
"#,
    )
    .expect("seletores válidos");
    let specificities = sheet
        .rules(EslDomain::Stats)
        .map(|rule| rule.selector.specificity)
        .collect::<Vec<_>>();
    assert_eq!(specificities, [111, 11, 20]);
}

#[test]
fn descendant_backtracks_before_a_child_combinator() {
    let sheet = parse_esl(
        r#"
@domain stats;
entity > .container .hero { speed: 5; }
"#,
    )
    .expect("seletor válido");

    let hero = Fixture::new(&["hero"], &[]);
    let inner = Fixture::new(&["container"], &[]);
    let outer = Fixture::new(&["container"], &[]);
    let root = Fixture::new(&[], &[]);
    let ancestors = [
        subject(&inner, "entity", "core:inner"),
        subject(&outer, "entity", "core:outer"),
        subject(&root, "entity", "core:root"),
    ];
    let hero_subject = subject(&hero, "entity", "core:hero");
    let context = EslContext::with_ancestors(hero_subject, &ancestors);
    assert_eq!(
        sheet.resolve_number(&context, "speed", 0.0),
        5.0,
        "descendente deve voltar para o .container cujo pai é entity"
    );

    let other = Fixture::new(&[], &[]);
    let negative = [
        subject(&inner, "entity", "core:inner"),
        subject(&other, "other", "core:other"),
        subject(&root, "entity", "core:root"),
    ];
    let context = EslContext::with_ancestors(hero_subject, &negative);
    assert_eq!(sheet.resolve_number(&context, "speed", 0.0), 0.0);
}

#[test]
fn accepts_crlf_between_compounds() {
    let sheet =
        parse_esl("@domain stats;\r\nentity\r\n.actor { health: 10; }\r\n").expect("CRLF válido");
    let actor = Fixture::new(&["actor"], &[]);
    let parent = Fixture::new(&[], &[]);
    let ancestors = [subject(&parent, "entity", "core:parent")];
    let actor_subject = subject(&actor, "entity", "core:x");
    let context = EslContext::with_ancestors(actor_subject, &ancestors);
    assert_eq!(sheet.resolve_number(&context, "health", 0.0), 10.0);
}

#[test]
fn inconsistent_hand_built_selector_does_not_panic() {
    use entity_lang::{EslCompound, EslSelector};

    let sheet = parse_esl("@domain stats;\nentity { health: 1; }\n").expect("ESL");
    let rule = sheet.rules(EslDomain::Stats).next().expect("regra");
    let malformed = EslSelector {
        compounds: vec![
            rule.selector.compounds[0].clone(),
            EslCompound {
                tag: Some("entity".to_string()),
                id: None,
                classes: Vec::new(),
                states: Vec::new(),
                attributes: Vec::new(),
                pseudos: Vec::new(),
            },
        ],
        combinators: Vec::new(),
        specificity: 1,
    };
    let fixture = Fixture::new(&[], &[]);
    let context = EslContext::new(subject(&fixture, "entity", "core:x"));
    assert!(!malformed.matches(&context));
}

#[test]
fn rejects_unsupported_or_incomplete_selectors() {
    let cases = [
        ("entity >", "combinador sem seletor"),
        ("entity + .actor", "combinador não suportado"),
        ("entity ~ .actor", "combinador não suportado"),
        ("+ .actor", "combinador não suportado"),
        (":is()", "pseudo-classe exige"),
        (":not(.a,)", "seletor vazio em pseudo-classe"),
        ("entity.", "classe vazia"),
        ("entity[", "atributo sem ']'"),
        ("entity, .actor", "caractere inesperado"),
    ];
    for (selector, expected) in cases {
        let source = format!("@domain stats;\n{selector} {{ health: 1; }}\n");
        let error = parse_esl(&source).expect_err(selector);
        assert!(
            error.message.contains(expected),
            "{selector}: esperado '{expected}', obtido '{}'",
            error.message
        );
    }
}
