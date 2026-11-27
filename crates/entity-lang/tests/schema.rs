use entity_lang::{
    parse_edl, ComponentSchema, FieldSchema, FieldScope, FieldType, FieldValueError, SchemaCatalog,
};

fn parse(source: &str) -> entity_lang::EdlDocument {
    parse_edl(source).expect("EDL válido")
}

#[test]
fn field_schema_builder_sets_bounds_required_and_default() {
    let field = FieldSchema::new("health", FieldType::Integer)
        .with_min(0.0)
        .with_max(100.0)
        .with_required(true)
        .with_default("100")
        .with_unit("hp")
        .with_scope(FieldScope::Entity);

    assert_eq!(field.name, "health");
    assert_eq!(field.ty, FieldType::Integer);
    assert_eq!(field.min, Some(0.0));
    assert_eq!(field.max, Some(100.0));
    assert!(field.required);
    assert_eq!(field.default.as_deref(), Some("100"));
    assert_eq!(field.unit.as_deref(), Some("hp"));
    assert_eq!(field.scope, Some(FieldScope::Entity));

    let bare = FieldSchema::new("tint", FieldType::Color);
    assert_eq!(bare.min, None);
    assert_eq!(bare.max, None);
    assert!(!bare.required);
    assert_eq!(bare.default, None);
    assert_eq!(bare.unit, None);
    assert_eq!(bare.scope, None);
}

#[test]
fn catalog_registers_components_and_fields() {
    let mut health = ComponentSchema::new("health");
    health.insert_field(
        FieldSchema::new("max", FieldType::Integer)
            .with_min(0.0)
            .with_max(100.0)
            .with_required(true),
    );
    health.insert_field(FieldSchema::new("label", FieldType::String));

    let mut catalog = SchemaCatalog::new();
    assert!(catalog.is_empty());
    assert!(catalog.insert_component(health).is_none());
    assert_eq!(catalog.len(), 1);

    let health = catalog.component("health").expect("componente registrado");
    assert_eq!(health.fields.len(), 2);
    assert!(health.field("max").expect("campo obrigatório").required);
    assert_eq!(
        health.field("label").expect("campo opcional").ty,
        FieldType::String
    );
    assert!(catalog.component("unknown").is_none());

    let replacement = ComponentSchema::new("health");
    assert!(catalog.insert_component(replacement).is_some());
    assert!(catalog
        .component("health")
        .expect("componente substituído")
        .fields
        .is_empty());
}

#[test]
fn from_edl_infers_fields_types_bounds_and_requiredness() {
    let document = parse(
        r##"<edl version="1" namespace="core"><body>
<entity id="a">
  <component name="health" max="100" current="80" alive="true" tint="#ff0000" label="ok" base="#00ff00" level="5" huge="9223372036854775808" />
  <component name="marker" />
  <component name="conflict" value="1" />
</entity>
<entity id="b">
  <component name="health" max="120" current="1.5" tint="#12345" base="#fff" />
  <component name="conflict" value="abc" />
</entity>
</body></edl>"##,
    );
    let catalog = SchemaCatalog::from_edl(&document);

    let names = catalog
        .components()
        .map(|component| component.name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(names, ["conflict", "health", "marker"]);

    let health = catalog.component("health").expect("health inferido");
    let max = health.field("max").expect("campo max");
    assert_eq!(max.ty, FieldType::Integer);
    assert!(max.required);
    assert_eq!(max.min, Some(100.0));
    assert_eq!(max.max, Some(120.0));
    assert_eq!(max.default, None, "defaults nunca são inferidos");

    let current = health.field("current").expect("campo current");
    assert_eq!(current.ty, FieldType::Float);
    assert!(current.required);
    assert_eq!(current.min, Some(1.5));
    assert_eq!(current.max, Some(80.0));

    let alive = health.field("alive").expect("campo alive");
    assert_eq!(alive.ty, FieldType::Bool);
    assert!(!alive.required);
    assert_eq!(alive.min, None);

    let base = health.field("base").expect("campo base");
    assert_eq!(base.ty, FieldType::Color);
    assert!(base.required);
    assert_eq!(base.min, None);

    let level = health.field("level").expect("campo level");
    assert_eq!(level.ty, FieldType::Integer);
    assert!(!level.required);
    assert_eq!(level.min, Some(5.0));
    assert_eq!(level.max, Some(5.0));

    let huge = health.field("huge").expect("campo huge");
    assert_eq!(huge.ty, FieldType::Float);
    assert_eq!(huge.min, Some(9_223_372_036_854_775_808.0));

    assert_eq!(
        health.field("tint").expect("campo tint").ty,
        FieldType::String,
        "valores de cor não uniformes caem para texto"
    );
    assert_eq!(
        health.field("label").expect("campo label").ty,
        FieldType::String
    );

    let marker = catalog.component("marker").expect("marker inferido");
    assert!(marker.fields.is_empty());

    let conflict = catalog.component("conflict").expect("conflict inferido");
    let value = conflict.field("value").expect("campo value");
    assert_eq!(value.ty, FieldType::String);
    assert!(value.required);
    assert_eq!(value.min, None);
    assert_eq!(value.max, None);
}

#[test]
fn from_edl_merges_numeric_types_and_falls_back_to_string_on_conflict() {
    let document = parse(
        r#"<edl version="1" namespace="core"><body>
<entity id="a">
  <component name="blend" value="2" flag="true" />
</entity>
<entity id="b">
  <component name="blend" value="2.5" flag="1" />
</entity>
</body></edl>"#,
    );
    let catalog = SchemaCatalog::from_edl(&document);
    let blend = catalog.component("blend").expect("blend inferido");

    let value = blend.field("value").expect("campo value");
    assert_eq!(value.ty, FieldType::Float);
    assert_eq!(value.min, Some(2.0));
    assert_eq!(value.max, Some(2.5));

    let flag = blend.field("flag").expect("campo flag");
    assert_eq!(flag.ty, FieldType::String);
    assert_eq!(flag.min, None);
    assert_eq!(flag.max, None);
}

#[test]
fn field_schema_validates_type_and_bounds() {
    let field = FieldSchema::new("max", FieldType::Integer)
        .with_min(0.0)
        .with_max(10.0);

    assert!(field.validate("0").is_ok());
    assert!(field.validate("10").is_ok());
    assert_eq!(
        field.validate("11"),
        Err(FieldValueError::AboveMaximum {
            maximum: 10.0,
            value: 11.0,
        })
    );
    assert_eq!(
        field.validate("-1"),
        Err(FieldValueError::BelowMinimum {
            minimum: 0.0,
            value: -1.0,
        })
    );
    assert_eq!(
        field.validate("1.5"),
        Err(FieldValueError::InvalidType {
            expected: FieldType::Integer,
            value: "1.5".to_string(),
        })
    );

    let float = FieldSchema::new("speed", FieldType::Float);
    assert!(float.validate("2").is_ok());
    assert!(float.validate("2.5").is_ok());
    assert!(float.validate("inf").is_err());
    assert!(float.validate("x").is_err());
}

#[test]
fn field_type_names_roundtrip() {
    for ty in [
        FieldType::Bool,
        FieldType::Integer,
        FieldType::Float,
        FieldType::Color,
        FieldType::String,
    ] {
        assert_eq!(FieldType::from_name(ty.name()), Some(ty));
    }
    assert_eq!(FieldType::from_name("integer"), Some(FieldType::Integer));
    assert_eq!(FieldType::from_name("u8"), None);
}

#[test]
fn from_edl_uses_explicit_schema_over_inference() {
    let document = parse(
        r#"<edl version="2"><schema>
<component name="health"><field name="max" type="string" required="true" /></component>
</schema><body>
<entity id="a"><component name="health" max="10" /></entity>
</body></edl>"#,
    );
    let catalog = SchemaCatalog::from_edl(&document);
    let health = catalog.component("health").expect("health explícito");
    assert_eq!(health.fields.len(), 1);
    let max = health.field("max").expect("campo max");
    assert_eq!(max.ty, FieldType::String);
    assert!(max.required);

    let empty = parse(
        r#"<edl version="2"><schema /><body>
<entity id="a"><component name="health" max="10" /></entity>
</body></edl>"#,
    );
    assert!(
        SchemaCatalog::from_edl(&empty).is_empty(),
        "schema explícito vazio não deve cair na inferência"
    );
}

#[test]
fn from_edl_walks_nested_entities_and_empty_documents() {
    let nested = parse(
        r#"<edl version="1" namespace="core"><body>
<entity id="parent">
  <entity id="child">
    <component name="health" max="10" />
  </entity>
</entity>
</body></edl>"#,
    );
    let catalog = SchemaCatalog::from_edl(&nested);
    assert_eq!(catalog.len(), 1);
    assert!(catalog
        .component("health")
        .expect("health aninhado")
        .field("max")
        .is_some());

    let empty = parse("<edl version=\"1\" namespace=\"core\"><body /></edl>");
    assert!(SchemaCatalog::from_edl(&empty).is_empty());
}
