use entity_lang::parse_edl;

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

    let unsupported = "<edl version=\"2\" namespace=\"core\"><body /></edl>";
    let error = parse_edl(unsupported).expect_err("EDL v2 deve falhar");
    assert!(error.message.contains("não suportada: 2"));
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
