use std::collections::{BTreeMap, HashSet};

use entity_lang::{
    parse_esl, EslBinaryOp, EslCascadePolicy, EslContext, EslDomain, EslExpression, EslUnaryOp,
    EslValue,
};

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

    let context = EslContext::from_parts("entity", "core:player", &classes, &states, &attributes);
    let health = sheet.resolve_number(&context, "health", 1.0);
    assert!((health - 60.0).abs() < 1e-6, "health={health}");

    let speed = sheet.resolve_number(&context, "speed", 1.0);
    assert!((speed - 5.5).abs() < 1e-6, "speed={speed}");
}

#[test]
fn resolves_visual_by_specificity() {
    let sheet = parse_esl(SHEET).expect("ESL válido");
    let (classes, states, attributes) = context();
    let context = EslContext::from_parts("entity", "core:player", &classes, &states, &attributes);
    let tint = sheet.resolve_visual(&context, "tint").expect("tint");
    assert_eq!(tint, EslValue::String("#00ff00".to_string()));
}

#[test]
fn version_header_defaults_and_is_validated() {
    let default = parse_esl("@domain stats;\nentity { health: 1; }\n").expect("ESL");
    assert_eq!(default.version, entity_lang::SCHEMA_VERSION);
    assert_eq!(default.cascade, EslCascadePolicy::Strict);

    let versioned =
        parse_esl("@version 1;\n@domain stats;\nentity { health: 1; }\n").expect("ESL versionado");
    assert_eq!(versioned.version, 1);
    assert_eq!(versioned.cascade, EslCascadePolicy::LastWins);

    let opt_out =
        parse_esl("@version 2;\n@cascade default;\n@domain stats;\nentity { health: 1; }\n")
            .expect("ESL v2 last-wins");
    assert_eq!(opt_out.cascade, EslCascadePolicy::LastWins);

    let error = parse_esl("@version 3;\n@domain stats;").expect_err("ESL v3 deve falhar");
    assert!(error.message.contains("não suportada: 3"));
    assert!(error.message.contains("suportado:"));
    assert!(parse_esl("@domain stats;\n@version 1;").is_err());
    assert!(parse_esl("@version 1;\n@version 1;").is_err());
}

#[test]
fn declaration_spans_point_to_the_declaration() {
    let sheet = parse_esl("@domain stats;\nentity {\n  health: 100;\n}\n").expect("ESL");
    let rule = sheet.rules(EslDomain::Stats).next().expect("regra");
    assert_eq!(rule.declarations[0].span.line, 3);
    assert_eq!(rule.declarations[0].span.column, 3);

    let error = parse_esl("@domain stats;\nentity {\n  health: 100;\n  speed: nope nope;\n}\n")
        .expect_err("valor inválido");
    assert_eq!(error.span.line, 4);
    assert_eq!(error.span.column, 3);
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
fn version_gates_function_like_values() {
    let headerless =
        parse_esl("@domain visual;\nentity { a: calc(1+2); b: clamp(1,2,3); c: var(--x); }\n")
            .expect("ESL sem header usa v2");
    assert_eq!(headerless.version, entity_lang::SCHEMA_VERSION);
    let values = headerless
        .rules(EslDomain::Visual)
        .next()
        .expect("regra")
        .declarations
        .iter()
        .map(|declaration| declaration.value.clone())
        .collect::<Vec<_>>();
    assert!(matches!(values[0], EslValue::Expression(_)));
    assert!(matches!(values[1], EslValue::Expression(_)));
    assert!(matches!(values[2], EslValue::Expression(_)));

    let versioned =
        parse_esl("@version 1;\n@domain visual;\nentity { scale: calc(1+2); }\n").expect("ESL v1");
    assert!(matches!(
        versioned
            .rules(EslDomain::Visual)
            .next()
            .expect("regra")
            .declarations[0]
            .value,
        EslValue::Symbol(_)
    ));
    assert!(
        parse_esl("@version 1;\n@domain visual;\nentity { scale: calc(1 + 2); }\n").is_err(),
        "v1 não valida expressões com espaços"
    );
}

#[test]
fn v2_parses_calc_clamp_and_var_as_expressions() {
    let sheet = parse_esl(
        r##"
@version 2;
@domain visual;
entity {
  scale: calc(1 + 2 * 3);
  width: clamp(1, 2, 3);
  tint: var(--accent);
  plain: calc;
  literal: "calc(1)";
}
"##,
    )
    .expect("ESL v2");
    assert_eq!(sheet.version, 2);

    let declarations = &sheet
        .rules(EslDomain::Visual)
        .next()
        .expect("regra")
        .declarations;

    assert_eq!(
        declarations[0].value,
        EslValue::Expression(EslExpression::Calc(Box::new(EslExpression::Binary {
            op: EslBinaryOp::Add,
            left: Box::new(EslExpression::Number(1.0)),
            right: Box::new(EslExpression::Binary {
                op: EslBinaryOp::Multiply,
                left: Box::new(EslExpression::Number(2.0)),
                right: Box::new(EslExpression::Number(3.0)),
            }),
        })))
    );
    assert_eq!(
        declarations[1].value,
        EslValue::Expression(EslExpression::Clamp {
            min: Box::new(EslExpression::Number(1.0)),
            value: Box::new(EslExpression::Number(2.0)),
            max: Box::new(EslExpression::Number(3.0)),
        })
    );
    assert_eq!(
        declarations[2].value,
        EslValue::Expression(EslExpression::Var("--accent".to_string()))
    );
    assert_eq!(declarations[3].value, EslValue::Symbol("calc".to_string()));
    assert_eq!(
        declarations[4].value,
        EslValue::String("calc(1)".to_string())
    );
}

#[test]
fn v2_expressions_support_units_percentages_and_nesting() {
    let sheet = parse_esl(
        r#"
@version 2;
@domain stats;
entity {
  reduced: calc(100% - 10%);
  speed: calc(4.5 units/s + 2 units/s);
  inverted: calc(var(--x) * -2);
  bounded: clamp(1, calc(2 + 3), 10);
  ratio: calc(10px / 2);
  compound: calc(2x/y);
}
"#,
    )
    .expect("ESL v2");

    let declarations = &sheet
        .rules(EslDomain::Stats)
        .next()
        .expect("regra")
        .declarations;

    assert_eq!(
        declarations[0].value,
        EslValue::Expression(EslExpression::Calc(Box::new(EslExpression::Binary {
            op: EslBinaryOp::Subtract,
            left: Box::new(EslExpression::Percentage(100.0)),
            right: Box::new(EslExpression::Percentage(10.0)),
        })))
    );
    assert_eq!(
        declarations[1].value,
        EslValue::Expression(EslExpression::Calc(Box::new(EslExpression::Binary {
            op: EslBinaryOp::Add,
            left: Box::new(EslExpression::Unit {
                value: 4.5,
                unit: "units/s".to_string(),
            }),
            right: Box::new(EslExpression::Unit {
                value: 2.0,
                unit: "units/s".to_string(),
            }),
        })))
    );
    assert_eq!(
        declarations[2].value,
        EslValue::Expression(EslExpression::Calc(Box::new(EslExpression::Binary {
            op: EslBinaryOp::Multiply,
            left: Box::new(EslExpression::Var("--x".to_string())),
            right: Box::new(EslExpression::Unary {
                op: EslUnaryOp::Negate,
                operand: Box::new(EslExpression::Number(2.0)),
            }),
        })))
    );
    assert_eq!(
        declarations[3].value,
        EslValue::Expression(EslExpression::Clamp {
            min: Box::new(EslExpression::Number(1.0)),
            value: Box::new(EslExpression::Calc(Box::new(EslExpression::Binary {
                op: EslBinaryOp::Add,
                left: Box::new(EslExpression::Number(2.0)),
                right: Box::new(EslExpression::Number(3.0)),
            }))),
            max: Box::new(EslExpression::Number(10.0)),
        })
    );
    assert_eq!(
        declarations[4].value,
        EslValue::Expression(EslExpression::Calc(Box::new(EslExpression::Binary {
            op: EslBinaryOp::Divide,
            left: Box::new(EslExpression::Unit {
                value: 10.0,
                unit: "px".to_string(),
            }),
            right: Box::new(EslExpression::Number(2.0)),
        })))
    );
    assert_eq!(
        declarations[5].value,
        EslValue::Expression(EslExpression::Calc(Box::new(EslExpression::Unit {
            value: 2.0,
            unit: "x/y".to_string(),
        })))
    );
}

#[test]
fn v2_reports_malformed_expressions_at_the_declaration() {
    let cases = [
        ("calc(1 +)", "esperado número"),
        ("calc(1", "esperado ')'"),
        ("calc()", "esperado número"),
        ("clamp(1, 2)", "esperado ','"),
        ("var(x)", "custom property"),
        ("var(--)", "custom property"),
        ("var(--1)", "custom property"),
        ("var(--x, 10)", "esperado ')'"),
        ("calc(unknown(1))", "função desconhecida"),
    ];
    for (value, expected) in cases {
        let source = format!("@version 2;\n@domain stats;\nentity {{ x: {value}; }}\n");
        let error = parse_esl(&source).expect_err(value);
        assert!(
            error.message.contains(expected),
            "{value}: esperado '{expected}', obtido '{}'",
            error.message
        );
        assert_eq!(error.span.line, 3, "{value}");
        assert!(error.span.column > 0, "{value}");
    }
}

#[test]
fn v2_custom_property_declarations_are_regular_properties() {
    let sheet = parse_esl(
        r##"@version 2;
@domain visual;
entity { --accent: "#ffcc00"; tint: var(--accent); }
"##,
    )
    .expect("custom property");
    let declarations = &sheet
        .rules(EslDomain::Visual)
        .next()
        .expect("regra")
        .declarations;
    assert_eq!(declarations[0].property, "--accent");
    assert_eq!(
        declarations[0].value,
        EslValue::String("#ffcc00".to_string())
    );
    assert_eq!(
        declarations[1].value,
        EslValue::Expression(EslExpression::Var("--accent".to_string()))
    );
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
    let context = EslContext::from_parts("entity", "core:player", &classes, &states, &high);
    assert!((sheet.resolve_number(&context, "chance", 0.0) - 0.25).abs() < 1e-6);

    let low = BTreeMap::from([("level".to_string(), "1".to_string())]);
    let context = EslContext::from_parts("entity", "core:player", &classes, &states, &low);
    assert!((sheet.resolve_number(&context, "chance", 0.0) - 0.0).abs() < 1e-6);
}
