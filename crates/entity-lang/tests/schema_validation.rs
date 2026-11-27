use entity_lang::{parse_edl, Diagnostic, EdlDocument};

fn with_schema(body: &str) -> String {
    format!(
        r##"<edl version="2"><schema>
<component name="stats">
  <field name="max" type="int" min="0" max="100" required="true" />
  <field name="speed" type="float" min="0.5" />
  <field name="alive" type="bool" />
  <field name="tint" type="color" />
  <field name="label" type="string" />
  <field name="note" type="string" default="ok" />
</component>
</schema><body>{body}</body></edl>"##
    )
}

fn parse_body(body: &str) -> Result<EdlDocument, Diagnostic> {
    parse_edl(&with_schema(body))
}

fn expect_error(body: &str, expected: &str) {
    let error = parse_body(body).expect_err(expected);
    assert!(
        error.message.contains(expected),
        "esperado '{expected}' em: {}",
        error.message
    );
}

#[test]
fn accepts_instances_that_match_the_schema() {
    parse_body(
        r##"<entity id="a">
             <component name="stats" max="50" speed="1.5" alive="true" tint="#fff" label="x" />
           </entity>"##,
    )
    .expect("instância válida");

    parse_body(
        r#"<entity id="a">
             <component name="stats" max="0" label="" />
             <component name="other" anything="goes" />
           </entity>"#,
    )
    .expect("componente fora do schema é ignorado");
}

#[test]
fn validates_enum_fields_and_values() {
    let document = parse_edl(
        r#"<edl version="2"><schema>
<component name="ai">
  <field name="mode" type="enum" values="idle, patrol, combat" default="idle" />
</component>
</schema><body>
  <entity id="guard"><component name="ai" mode="patrol" /></entity>
</body></edl>"#,
    )
    .expect("enum válido");
    let field = document
        .schema
        .expect("schema")
        .component("ai")
        .expect("ai")
        .field("mode")
        .expect("mode")
        .clone();
    assert_eq!(field.ty, entity_lang::FieldType::Enum);
    assert_eq!(field.values, ["idle", "patrol", "combat"]);

    let invalid_instance = parse_edl(
        r#"<edl version="2"><schema>
<component name="ai"><field name="mode" type="enum" values="idle, patrol" /></component>
</schema><body>
  <entity id="guard"><component name="ai" mode="dance" /></entity>
</body></edl>"#,
    )
    .expect_err("valor fora do enum");
    assert!(invalid_instance
        .message
        .contains("valor 'dance' fora do enum (aceitos: idle, patrol)"));

    let invalid_default = parse_edl(
        r#"<edl version="2"><schema>
<component name="ai"><field name="mode" type="enum" values="idle, patrol" default="dance" /></component>
</schema><body /></edl>"#,
    )
    .expect_err("default fora do enum");
    assert!(invalid_default
        .message
        .contains("default inválido para campo 'mode'"));
}

#[test]
fn rejects_invalid_enum_declarations() {
    let missing_values = parse_edl(
        r#"<edl version="2"><schema>
<component name="ai"><field name="mode" type="enum" /></component>
</schema><body /></edl>"#,
    )
    .expect_err("enum sem values");
    assert!(missing_values
        .message
        .contains("campo enum 'mode' exige values"));

    let values_outside_enum = parse_edl(
        r#"<edl version="2"><schema>
<component name="ai"><field name="label" type="string" values="a,b" /></component>
</schema><body /></edl>"#,
    )
    .expect_err("values fora de enum");
    assert!(values_outside_enum
        .message
        .contains("values só vale para type=\"enum\""));

    let empty_value = parse_edl(
        r#"<edl version="2"><schema>
<component name="ai"><field name="mode" type="enum" values="idle,,patrol" /></component>
</schema><body /></edl>"#,
    )
    .expect_err("entrada vazia");
    assert!(empty_value.message.contains("values com entrada vazia"));

    let duplicate = parse_edl(
        r#"<edl version="2"><schema>
<component name="ai"><field name="mode" type="enum" values="idle,idle" /></component>
</schema><body /></edl>"#,
    )
    .expect_err("valor duplicado");
    assert!(duplicate
        .message
        .contains("valor duplicado 'idle' em values"));

    let bounds = parse_edl(
        r#"<edl version="2"><schema>
<component name="ai"><field name="mode" type="enum" values="idle" min="0" /></component>
</schema><body /></edl>"#,
    )
    .expect_err("bounds em enum");
    assert!(bounds
        .message
        .contains("não aceita min fora de tipo numérico"));
}

#[test]
fn rejects_values_with_the_wrong_type() {
    expect_error(
        r#"<entity id="a"><component name="stats" max="abc" /></entity>"#,
        "campo 'max' do componente 'stats': tipo inválido: esperado int",
    );
    expect_error(
        r#"<entity id="a"><component name="stats" max="1" speed="fast" /></entity>"#,
        "campo 'speed' do componente 'stats': tipo inválido: esperado float",
    );
    expect_error(
        r#"<entity id="a"><component name="stats" max="1" alive="yes" /></entity>"#,
        "campo 'alive' do componente 'stats': tipo inválido: esperado bool",
    );
    expect_error(
        r#"<entity id="a"><component name="stats" max="1" tint="red" /></entity>"#,
        "campo 'tint' do componente 'stats': tipo inválido: esperado color",
    );
}

#[test]
fn rejects_numeric_values_outside_the_bounds() {
    expect_error(
        r#"<entity id="a"><component name="stats" max="-1" /></entity>"#,
        "valor -1 abaixo do mínimo 0",
    );
    expect_error(
        r#"<entity id="a"><component name="stats" max="101" /></entity>"#,
        "valor 101 acima do máximo 100",
    );
    expect_error(
        r#"<entity id="a"><component name="stats" max="1" speed="0.1" /></entity>"#,
        "valor 0.1 abaixo do mínimo 0.5",
    );
}

#[test]
fn rejects_missing_required_and_unknown_fields() {
    expect_error(
        r#"<entity id="a"><component name="stats" /></entity>"#,
        "campo obrigatório ausente: 'max' no componente 'stats'",
    );
    expect_error(
        r#"<entity id="a"><component name="stats" max="1" extra="x" /></entity>"#,
        "campo desconhecido 'extra' no componente 'stats'",
    );
}

#[test]
fn validates_defaults_while_parsing_the_schema() {
    parse_edl(
        r#"<edl version="2"><schema>
<component name="c"><field name="x" type="int" min="0" max="10" default="5" required="true" /></component>
</schema><body /></edl>"#,
    )
    .expect("default válido, inclusive com required");

    let invalid_type = parse_edl(
        r#"<edl version="2"><schema>
<component name="c"><field name="x" type="int" default="abc" /></component>
</schema><body /></edl>"#,
    )
    .expect_err("default de tipo inválido");
    assert!(invalid_type
        .message
        .contains("default inválido para campo 'x'"));

    let below_minimum = parse_edl(
        r#"<edl version="2"><schema>
<component name="c"><field name="x" type="int" min="10" default="5" /></component>
</schema><body /></edl>"#,
    )
    .expect_err("default abaixo do mínimo");
    assert!(below_minimum.message.contains("abaixo do mínimo"));

    let invalid_bool = parse_edl(
        r#"<edl version="2"><schema>
<component name="c"><field name="x" type="bool" default="yes" /></component>
</schema><body /></edl>"#,
    )
    .expect_err("default booleano inválido");
    assert!(invalid_bool
        .message
        .contains("tipo inválido: esperado bool"));
}

#[test]
fn missing_inherited_required_field_points_to_the_concrete_entity() {
    let source = r#"<edl version="2">
<schema><component name="stats"><field name="max" type="int" required="true" /></component></schema>
<body>
<entity id="base" prefab="true"><component name="stats" /></entity>
<entity id="guard" extends="base" />
</body></edl>"#;
    let error = parse_edl(source).expect_err("campo obrigatório ausente");
    assert!(
        error.message.contains("campo obrigatório ausente"),
        "mensagem inesperada: {}",
        error.message
    );
    assert_eq!(
        error.span.line, 5,
        "span deve apontar para a entidade concreta"
    );
}
