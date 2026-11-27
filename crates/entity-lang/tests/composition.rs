use std::collections::BTreeMap;

use entity_lang::{parse_edl, validate_edl, EdlDocument, EdlEntity, Span};

#[test]
fn merges_classes_attributes_and_components() {
    let document = parse_edl(
        r#"
<edl version="1" namespace="core"><body>
  <entity id="base" prefab="true" class="actor base" speed="1">
    <component name="health" max="100" />
    <component name="weapon" reach="2.0" />
  </entity>
  <entity id="elite" extends="base" class="elite" speed="2">
    <component name="health" current="50" />
    <component name="armor" value="10" />
  </entity>
</body></edl>"#,
    )
    .expect("composição válida");

    let elite = document.entity("elite").expect("elite");
    assert_eq!(elite.classes, ["actor", "base", "elite"]);
    assert_eq!(elite.attributes["speed"], "2");
    assert_eq!(elite.extends.as_deref(), Some("base"));
    assert!(!elite.prefab);

    assert_eq!(elite.components.len(), 3);
    assert_eq!(
        elite
            .components
            .iter()
            .map(|component| component.name.as_str())
            .collect::<Vec<_>>(),
        ["health", "weapon", "armor"]
    );
    let health = elite.component("health").expect("health");
    assert_eq!(health.attributes["max"], "100");
    assert_eq!(health.attributes["current"], "50");
    assert_eq!(
        elite.component("weapon").expect("weapon").attributes["reach"],
        "2.0"
    );
    assert_eq!(
        elite.component("armor").expect("armor").attributes["value"],
        "10"
    );

    assert!(document.entity("base").expect("base").prefab);
    assert_eq!(document.prefabs().count(), 1);
    assert_eq!(document.spawnable_entities().count(), 1);
}

#[test]
fn resolves_chains_and_qualified_references() {
    let document = parse_edl(
        r#"
<edl version="1" namespace="core"><body>
  <entity id="a" prefab="true" class="a">
    <component name="stats" x="1" />
  </entity>
  <entity id="b" extends="core::a" prefab="true" class="b">
    <component name="stats" y="2" />
  </entity>
  <entity id="c" extends="b" class="c">
    <component name="stats" z="3" />
  </entity>
</body></edl>"#,
    )
    .expect("cadeia válida");

    let c = document.entity("c").expect("c");
    assert_eq!(c.classes, ["a", "b", "c"]);
    let stats = c.component("stats").expect("stats");
    assert_eq!(stats.attributes["x"], "1");
    assert_eq!(stats.attributes["y"], "2");
    assert_eq!(stats.attributes["z"], "3");
}

#[test]
fn reports_missing_prefabs_and_cycles() {
    let missing = parse_edl(
        r#"<edl version="1" namespace="core"><body>
<entity id="x" extends="nope" />
</body></edl>"#,
    )
    .expect_err("prefab ausente");
    assert!(missing.message.contains("prefab não encontrado: 'nope'"));

    let cycle = parse_edl(
        r#"<edl version="1" namespace="core"><body>
<entity id="a" extends="b" />
<entity id="b" extends="a" />
</body></edl>"#,
    )
    .expect_err("ciclo");
    assert!(cycle.message.contains("ciclo de extends"));
    assert!(cycle.message.contains("core:a"));
    assert!(cycle.message.contains("core:b"));

    let self_cycle = parse_edl(
        r#"<edl version="1" namespace="core"><body>
<entity id="a" extends="a" />
</body></edl>"#,
    )
    .expect_err("auto-ciclo");
    assert!(self_cycle.message.contains("core:a -> core:a"));
}

#[test]
fn does_not_inherit_nested_entities_but_allows_structural_extends() {
    let document = parse_edl(
        r#"
<edl version="1" namespace="core"><body>
  <entity id="base" prefab="true" class="actor">
    <entity id="nested" extends="base" class="nested" />
  </entity>
  <entity id="child" extends="base" />
</body></edl>"#,
    )
    .expect("composição aninhada");

    let child = document.entity("child").expect("child");
    assert!(child.children.is_empty(), "filhos não são herdados");
    let nested = document.entity("nested").expect("nested");
    assert_eq!(nested.classes, ["actor", "nested"]);
}

#[test]
fn prefabs_skip_required_fields_but_children_do_not() {
    const SCHEMA: &str = r#"
<edl version="2" namespace="core">
  <schema>
    <component name="health">
      <field name="max" type="int" required="true" />
    </component>
  </schema>
  <body>
    <entity id="base" prefab="true">
      <component name="health" />
    </entity>
    %s
  </body>
</edl>"#;

    let only_prefab = parse_edl(&SCHEMA.replace("%s", "")).expect("prefab pode omitir required");
    assert!(only_prefab.entity("base").expect("base").prefab);

    let child_missing = parse_edl(&SCHEMA.replace("%s", r#"<entity id="child" extends="base" />"#))
        .expect_err("filho concreto precisa do required herdado");
    assert!(child_missing.message.contains("campo obrigatório ausente"));

    parse_edl(&SCHEMA.replace(
        "%s",
        r#"<entity id="child" extends="base"><component name="health" max="10" /></entity>"#,
    ))
    .expect("filho fornece o required");
}

#[test]
fn extends_accepts_non_prefab_entities_and_trims_references() {
    let document = parse_edl(
        r#"
<edl version="1" namespace="core"><body>
  <entity id="base" class="base" />
  <entity id="child" extends=" base " class="child" />
</body></edl>"#,
    )
    .expect("entidade concreta pode ser estendida");

    assert!(!document.entity("base").expect("base").prefab);
    let child = document.entity("child").expect("child");
    assert_eq!(child.classes, ["base", "child"]);
    assert_eq!(child.extends.as_deref(), Some("base"));
}

fn manual_entity(id: &str, extends: Option<&str>) -> EdlEntity {
    EdlEntity {
        id: id.to_string(),
        qualified_id: format!("core:{id}"),
        classes: Vec::new(),
        attributes: BTreeMap::new(),
        components: Vec::new(),
        children: Vec::new(),
        prefab: false,
        extends: extends.map(str::to_string),
        span: Span::new(0, 0, 1, 1),
    }
}

fn manual_document(entities: Vec<EdlEntity>) -> EdlDocument {
    EdlDocument {
        version: 1,
        namespace: "core".to_string(),
        meta: Vec::new(),
        requires: Vec::new(),
        entities,
        schema: None,
        includes: Vec::new(),
    }
}

#[test]
fn validate_edl_handles_manual_documents_and_is_idempotent() {
    let resolved = parse_edl(
        r#"<edl version="1" namespace="core"><body>
<entity id="base" prefab="true" /><entity id="child" extends="base" />
</body></edl>"#,
    )
    .expect("parse");
    validate_edl(&resolved).expect("saída resolvida é válida");
    validate_edl(&resolved).expect("validação é idempotente");

    let cycle = manual_document(vec![
        manual_entity("a", Some("b")),
        manual_entity("b", Some("a")),
    ]);
    let error = validate_edl(&cycle).expect_err("ciclo manual");
    assert!(error.message.contains("ciclo de extends"));

    let missing = manual_document(vec![manual_entity("a", Some("nope"))]);
    assert!(validate_edl(&missing)
        .expect_err("referência ausente")
        .message
        .contains("prefab não encontrado"));

    let duplicate = manual_document(vec![manual_entity("a", None), manual_entity("a", None)]);
    assert!(validate_edl(&duplicate)
        .expect_err("id duplicado")
        .message
        .contains("entity duplicada"));
}

#[test]
fn rejects_invalid_prefab_markers() {
    let invalid_prefab = parse_edl(
        r#"<edl version="1" namespace="core"><body>
<entity id="a" prefab="yes" />
</body></edl>"#,
    )
    .expect_err("prefab inválido");
    assert!(invalid_prefab
        .message
        .contains("prefab deve ser true ou false"));

    let empty_extends = parse_edl(
        r#"<edl version="1" namespace="core"><body>
<entity id="a" extends="" />
</body></edl>"#,
    )
    .expect_err("extends vazio");
    assert!(empty_extends.message.contains("extends vazio"));
}
