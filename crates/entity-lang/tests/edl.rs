use entity_lang::{parse_edl, FieldType};

const DOC: &str = r#"
<edl version="1" namespace="core">
  <header>
    <meta name="title" value="Demo" />
    <require namespace="base" />
  </header>
  <body>
    <entity id="player" class="actor player">
      <component name="health" max="100" />
      <component name="inventory" slots="6" />
    </entity>
    <entity id="oak" class="resource">
      <component name="item" weight="0.5" />
    </entity>
  </body>
</edl>
"#;

#[test]
fn parses_entities_components_and_namespace() {
    let document = parse_edl(DOC).expect("EDL válido");
    assert_eq!(document.namespace, "core");
    assert_eq!(document.entities.len(), 2);
    assert_eq!(document.requires, vec!["base"]);
    let player = document.entity("player").expect("player");
    assert_eq!(player.qualified_id, "core:player");
    assert!(player.has_class("actor"));
    assert_eq!(player.component("health").unwrap().attributes["max"], "100");
    assert!(document.entity("core::oak").is_some());
}

#[test]
fn requires_explicit_version_and_rejects_duplicates() {
    let missing = parse_edl("<edl namespace=\"core\"><body /></edl>")
        .expect_err("EDL sem version deve falhar");
    assert!(missing.message.contains("sem version"));

    let document =
        parse_edl("<edl version=\"1\" namespace=\"core\"><body /></edl>").expect("EDL versionado");
    assert_eq!(document.version, entity_lang::SCHEMA_VERSION);

    let unsupported = "<edl version=\"3\" namespace=\"core\"><body /></edl>";
    let error = parse_edl(unsupported).expect_err("EDL v3 deve falhar");
    assert!(error.message.contains("não suportada: 3"));
    assert!(error.message.contains("suportado:"));

    let duplicate = "<edl version=\"1\" version=\"1\" namespace=\"core\"><body /></edl>";
    assert!(parse_edl(duplicate).is_err());
}

#[test]
fn rejects_duplicate_entity_and_unknown_root() {
    let duplicate = r#"
    <edl version="1" namespace="core"><body>
      <entity id="a" />
      <entity id="core:a" />
    </body></edl>"#;
    assert!(parse_edl(duplicate).is_err());

    let wrong_root = r#"<vml version="1"><body /></vml>"#;
    assert!(parse_edl(wrong_root).is_err());

    let missing_body = r#"<edl version="1"><header /></edl>"#;
    assert!(parse_edl(missing_body).is_err());
}

#[test]
fn rejects_duplicate_component_on_entity() {
    let source = r#"
    <edl version="1" namespace="core"><body>
      <entity id="a">
        <component name="health" max="10" />
        <component name="health" max="20" />
      </entity>
    </body></edl>"#;
    assert!(parse_edl(source).is_err());
}

#[test]
fn parses_nested_entities() {
    let source = r#"
    <edl version="1" namespace="core"><body>
      <entity id="parent" class="group">
        <entity id="child" class="unit">
          <component name="health" max="5" />
        </entity>
      </entity>
    </body></edl>"#;
    let document = parse_edl(source).expect("EDL aninhado");
    let parent = document.entity("parent").expect("parent");
    assert_eq!(parent.children.len(), 1);
    assert_eq!(parent.children[0].qualified_id, "core:child");
    assert!(document.entity("child").is_some());
}

const SCHEMA_V2: &str = r#"
<edl version="2" namespace="core">
  <schema>
    <component name="health">
      <field name="max" type="int" min="0" max="100" required="true" default="100" />
      <field name="speed" type="float" min="0.5" unit="units/s" />
      <field name="alive" type="bool" />
      <field name="tint" type="color" />
      <field name="label" type="string" />
      <field name="alias" type="integer" />
    </component>
    <component name="marker" />
  </schema>
  <body>
    <entity id="a"><component name="health" max="50" /></entity>
  </body>
</edl>
"#;

#[test]
fn parses_v2_schema_blocks() {
    let document = parse_edl(SCHEMA_V2).expect("EDL v2 com schema");
    assert_eq!(document.version, 2);
    assert_eq!(document.entities().count(), 1);

    let schema = document.schema.expect("schema explícito");
    assert_eq!(schema.len(), 2);
    let health = schema.component("health").expect("componente health");
    assert_eq!(health.fields.len(), 6);

    let max = health.field("max").expect("campo max");
    assert_eq!(max.ty, FieldType::Integer);
    assert_eq!(max.min, Some(0.0));
    assert_eq!(max.max, Some(100.0));
    assert!(max.required);
    assert_eq!(max.default.as_deref(), Some("100"));

    assert_eq!(
        health.field("speed").expect("campo speed").ty,
        FieldType::Float
    );
    assert_eq!(
        health.field("speed").expect("campo speed").unit.as_deref(),
        Some("units/s")
    );
    assert_eq!(
        health.field("alive").expect("campo alive").ty,
        FieldType::Bool
    );
    assert_eq!(
        health.field("tint").expect("campo tint").ty,
        FieldType::Color
    );
    assert_eq!(
        health.field("label").expect("campo label").ty,
        FieldType::String
    );
    assert_eq!(
        health.field("alias").expect("campo alias").ty,
        FieldType::Integer
    );
    assert!(schema
        .component("marker")
        .expect("marker")
        .fields
        .is_empty());
}

#[test]
fn v2_without_schema_is_valid_and_v1_rejects_schema() {
    let document = parse_edl(r#"<edl version="2"><body /></edl>"#).expect("v2 sem schema");
    assert!(document.schema.is_none());

    let error =
        parse_edl(r#"<edl version="1"><schema><component name="health" /></schema><body /></edl>"#)
            .expect_err("v1 com schema");
    assert!(error.message.contains("exige version=\"2\""));
}

fn parse_schema_block(children: &str) -> Result<entity_lang::EdlDocument, entity_lang::Diagnostic> {
    parse_edl(&format!(
        r#"<edl version="2"><schema>{children}</schema><body /></edl>"#
    ))
}

#[test]
fn rejects_invalid_schema_declarations() {
    let duplicate_component = parse_schema_block(r#"<component name="a" /><component name="a" />"#)
        .expect_err("componente duplicado");
    assert!(duplicate_component.message.contains("componente duplicado"));

    let duplicate_field = parse_schema_block(
        r#"<component name="a">
             <field name="x" type="int" />
             <field name="x" type="float" />
           </component>"#,
    )
    .expect_err("campo duplicado");
    assert!(duplicate_field.message.contains("campo duplicado"));

    let missing_type = parse_schema_block(r#"<component name="a"><field name="x" /></component>"#)
        .expect_err("campo sem tipo");
    assert!(missing_type.message.contains("sem type"));

    let unknown_type =
        parse_schema_block(r#"<component name="a"><field name="x" type="u8" /></component>"#)
            .expect_err("tipo desconhecido");
    assert!(unknown_type.message.contains("tipo de campo desconhecido"));

    let unknown_attribute = parse_schema_block(
        r#"<component name="a"><field name="x" type="int" precision="2" /></component>"#,
    )
    .expect_err("atributo desconhecido");
    assert!(unknown_attribute.message.contains("atributo desconhecido"));

    let unknown_component_attribute = parse_schema_block(r#"<component name="a" extra="x" />"#)
        .expect_err("atributo desconhecido no componente");
    assert!(unknown_component_attribute
        .message
        .contains("atributo desconhecido em <component>"));

    let unknown_schema_attribute =
        parse_edl(r#"<edl version="2"><schema foo="bar" /><body /></edl>"#)
            .expect_err("atributo desconhecido no schema");
    assert!(unknown_schema_attribute
        .message
        .contains("atributo desconhecido em <schema>"));

    let empty_component_name =
        parse_schema_block(r#"<component name="" />"#).expect_err("componente sem nome");
    assert!(empty_component_name
        .message
        .contains("<component> sem name"));

    let empty_field_name =
        parse_schema_block(r#"<component name="a"><field name="" type="int" /></component>"#)
            .expect_err("campo sem nome");
    assert!(empty_field_name.message.contains("<field> sem name"));

    let infinite_bound = parse_schema_block(
        r#"<component name="a"><field name="x" type="float" min="inf" /></component>"#,
    )
    .expect_err("limite infinito");
    assert!(infinite_bound.message.contains("valor inválido para min"));

    let nan_bound = parse_schema_block(
        r#"<component name="a"><field name="x" type="float" max="nan" /></component>"#,
    )
    .expect_err("limite NaN");
    assert!(nan_bound.message.contains("valor inválido para max"));

    let invalid_bound = parse_schema_block(
        r#"<component name="a"><field name="x" type="int" min="zero" /></component>"#,
    )
    .expect_err("limite inválido");
    assert!(invalid_bound.message.contains("valor inválido para min"));

    let fractional_integer = parse_schema_block(
        r#"<component name="a"><field name="x" type="int" min="0.5" /></component>"#,
    )
    .expect_err("limite fracionário");
    assert!(fractional_integer.message.contains("deve ser inteiro"));

    let inverted_bounds = parse_schema_block(
        r#"<component name="a"><field name="x" type="float" min="2" max="1" /></component>"#,
    )
    .expect_err("min maior que max");
    assert!(inverted_bounds.message.contains("min maior que max"));

    let non_numeric_bound = parse_schema_block(
        r#"<component name="a"><field name="x" type="bool" min="0" /></component>"#,
    )
    .expect_err("limite em bool");
    assert!(non_numeric_bound.message.contains("fora de tipo numérico"));

    let non_numeric_unit = parse_schema_block(
        r#"<component name="a"><field name="x" type="string" unit="m" /></component>"#,
    )
    .expect_err("unidade em string");
    assert!(non_numeric_unit
        .message
        .contains("não aceita unit fora de tipo numérico"));

    let empty_unit = parse_schema_block(
        r#"<component name="a"><field name="x" type="float" unit="" /></component>"#,
    )
    .expect_err("unidade vazia");
    assert!(empty_unit.message.contains("unit vazio"));

    let blank_unit = parse_schema_block(
        r#"<component name="a"><field name="x" type="float" unit="   " /></component>"#,
    )
    .expect_err("unidade em branco");
    assert!(blank_unit.message.contains("unit vazio"));

    let invalid_required = parse_schema_block(
        r#"<component name="a"><field name="x" type="int" required="yes" /></component>"#,
    )
    .expect_err("required inválido");
    assert!(invalid_required.message.contains("true ou false"));

    let nested_tag = parse_schema_block(r#"<component name="a"><other /></component>"#)
        .expect_err("tag inválida");
    assert!(nested_tag.message.contains("não permitida em <component>"));

    let duplicate_schema = parse_edl(r#"<edl version="2"><schema /><schema /><body /></edl>"#)
        .expect_err("schema duplicado");
    assert!(duplicate_schema.message.contains("<schema> repetido"));
}
