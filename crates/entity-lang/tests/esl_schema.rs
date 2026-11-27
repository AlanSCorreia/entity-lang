use std::collections::{BTreeMap, HashSet};

use entity_lang::{
    parse_edl, parse_esl, validate_esl_against, validate_esl_against_context, EslContext,
    EslStylesheet, SchemaCatalog,
};

fn schema() -> SchemaCatalog {
    let document = parse_edl(
        r#"<edl version="2"><schema>
<component name="combat">
  <field name="health" type="int" min="0" max="100" />
  <field name="speed" type="float" min="0" max="10" unit="units/s" />
  <field name="alive" type="bool" />
  <field name="tint" type="color" />
  <field name="label" type="string" />
  <field name="mode" type="enum" values="idle, patrol, combat" />
  <field name="target" type="string" scope="entity" />
</component>
<component name="render">
  <field name="opacity" type="float" min="0" max="1" />
</component>
</schema><body /></edl>"#,
    )
    .expect("EDL v2 válido");
    document.schema.expect("schema explícito")
}

fn context<'a>(
    classes: &'a HashSet<String>,
    states: &'a HashSet<String>,
    attributes: &'a BTreeMap<String, String>,
) -> EslContext<'a> {
    EslContext {
        tag: "entity",
        id: "core:x",
        classes,
        states,
        attributes,
    }
}

fn stylesheet(domain: &str, body: &str) -> EslStylesheet {
    parse_esl(&format!(
        "@version 2;\n@domain {domain};\nentity.actor {{ {body} }}\n"
    ))
    .expect("ESL válido")
}

fn expect_error(domain: &str, body: &str, expected: &str) {
    let error = validate_esl_against(&stylesheet(domain, body), &schema()).expect_err(expected);
    assert!(
        error.message.contains(expected),
        "esperado '{expected}' em: {}",
        error.message
    );
}

#[test]
fn accepts_declarations_that_match_the_schema() {
    let sheet = parse_esl(
        r##"@version 2;
@domain stats;
entity.actor { health: 100; speed: 4.5 units/s; health: 50%; speed: 50%; }
#player { health: +10; speed: *1.5; }
@domain visual;
entity.actor { tint: "#ffcc00"; tint: #000; label: "Hero"; alive: true; opacity: 0.5; }
"##,
    )
    .expect("ESL válido");
    validate_esl_against(&sheet, &schema()).expect("declarações compatíveis");
}

#[test]
fn skips_custom_property_declarations() {
    let sheet = stylesheet("stats", "--boost: 2; health: 50;");
    validate_esl_against(&sheet, &schema()).expect("custom properties não são campos do schema");
}

#[test]
fn evaluates_expressions_before_schema_validation() {
    let sheet = stylesheet(
        "stats",
        "health: calc(50 + 50); speed: calc(2 units/s * 3);",
    );
    validate_esl_against(&sheet, &schema()).expect("expressões avaliadas dentro dos limites");

    expect_error("stats", "health: calc(50 + 60);", "acima do máximo 100");
    expect_error("stats", "health: calc(1 / 0);", "divisão por zero");
}

#[test]
fn validates_enum_values_and_entity_references() {
    validate_esl_against(
        &stylesheet("visual", r##"mode: "patrol"; target: "core::player";"##),
        &schema(),
    )
    .expect("enum e referência válidos");
    validate_esl_against(&stylesheet("visual", "mode: patrol;"), &schema())
        .expect("símbolo também é aceito em enum");
    expect_error("visual", r##"mode: "Patrol";"##, "fora do enum");

    expect_error(
        "visual",
        r##"mode: "dance";"##,
        "fora do enum (aceitos: idle, patrol, combat)",
    );
    expect_error(
        "visual",
        r##"target: "bad reference";"##,
        "referência de entidade inválida",
    );
    expect_error("visual", "mode: 1;", "esperado enum");
    expect_error("visual", "target: 1;", "esperado string");
    expect_error("stats", "mode: combat;", "não pertence ao domínio stats");
}

#[test]
fn context_validation_resolves_custom_properties_and_checks_types() {
    let sheet = parse_esl(
        r##"
@version 2;
@domain stats;
entity.actor {
  --health: 120;
  health: calc(var(--health) - 20);
}
@domain visual;
entity.actor {
  --accent: "#ffcc00";
  --mode: patrol;
  --target: core::player;
  tint: var(--accent);
  mode: var(--mode);
  target: var(--target);
}
"##,
    )
    .expect("ESL válido");

    let classes = HashSet::from(["actor".to_string()]);
    let states = HashSet::new();
    let attributes = BTreeMap::new();
    let context = context(&classes, &states, &attributes);
    validate_esl_against_context(&sheet, &schema(), &context)
        .expect("custom properties resolvidas e tipadas");

    let broken = |body: &str| {
        parse_esl(&format!(
            "@version 2;\n@domain visual;\nentity.actor {{ {body} }}\n"
        ))
        .expect("ESL válido")
    };
    let cases = [
        (
            r##"--accent: "#xyz"; tint: var(--accent);"##,
            "cor inválida: '#xyz'",
        ),
        ("--mode: dance; mode: var(--mode);", "fora do enum"),
        (
            r##"--target: "bad reference"; target: var(--target);"##,
            "referência de entidade inválida",
        ),
    ];
    for (body, expected) in cases {
        let error =
            validate_esl_against_context(&broken(body), &schema(), &context).expect_err(expected);
        assert!(
            error.message.contains(expected),
            "esperado '{expected}' em: {}",
            error.message
        );
    }

    let out_of_range = parse_esl(
        r#"
@version 2;
@domain stats;
entity.actor { --health: 200; health: calc(var(--health) - 10); }
"#,
    )
    .expect("ESL válido");
    let error = validate_esl_against_context(&out_of_range, &schema(), &context)
        .expect_err("fora da faixa");
    assert!(error.message.contains("acima do máximo 100"));
}

#[test]
fn static_validation_defers_only_variable_dependent_values() {
    let sheet = parse_esl(
        r##"
@version 2;
@domain stats;
entity.actor { health: calc(50 + 60); }
@domain visual;
entity.actor { tint: var(--accent); }
"##,
    )
    .expect("ESL válido");
    let error = validate_esl_against(&sheet, &schema()).expect_err("faixa constante");
    assert!(error.message.contains("acima do máximo 100"));

    let valid = parse_esl(
        r##"
@version 2;
@domain visual;
entity.actor { tint: var(--accent); mode: var(--mode); }
"##,
    )
    .expect("ESL válido");
    validate_esl_against(&valid, &schema()).expect("valores dependentes de contexto são adiados");

    let stats_var = parse_esl(
        r#"
@version 2;
@domain stats;
entity.actor { health: calc(var(--missing)); }
"#,
    )
    .expect("ESL válido");
    let error =
        validate_esl_against(&stats_var, &schema()).expect_err("stats não pode adiar var()");
    assert!(error.message.contains("custom property não encontrada"));
}

#[test]
fn rejects_unknown_properties() {
    expect_error("stats", "mana: 10;", "propriedade desconhecida");
    expect_error("visual", "shadow: true;", "propriedade desconhecida");
}

#[test]
fn rejects_wrong_domains_and_types() {
    expect_error(
        "stats",
        r##"tint: "#fff";"##,
        "não pertence ao domínio stats",
    );
    expect_error("stats", "alive: true;", "não pertence ao domínio stats");
    expect_error("stats", r#"health: "high";"#, "esperado int");
    expect_error("visual", "label: 42;", "esperado string");
    expect_error("visual", r#"tint: "red";"#, "cor inválida: 'red'");
    expect_error("visual", "alive: 1;", "esperado bool");
}

#[test]
fn rejects_bounds_and_fractional_integers() {
    expect_error("stats", "health: 101;", "acima do máximo 100");
    expect_error("stats", "health: -1;", "abaixo do mínimo 0");
    expect_error("stats", "health: 99.5;", "esperado valor inteiro");
    expect_error("stats", "speed: 20 units/s;", "acima do máximo 10");
}

#[test]
fn rejects_unit_mismatches() {
    expect_error("stats", "speed: 4.5;", "unidade obrigatória: 'units/s'");
    expect_error(
        "stats",
        "speed: 4.5 blocks/s;",
        "unidade 'blocks/s' não corresponde a 'units/s'",
    );
    expect_error("stats", "health: 10 hp;", "unidade inesperada: 'hp'");
}
