use std::collections::BTreeMap;

use entity_lang::{
    parse_edl, parse_edl_with_includes, ErrorKind, FieldScope, IncludeError, IncludeResolver,
};

struct MapResolver {
    files: BTreeMap<String, String>,
}

impl MapResolver {
    fn new(files: &[(&str, &str)]) -> Self {
        Self {
            files: files
                .iter()
                .map(|(src, source)| (src.to_string(), source.to_string()))
                .collect(),
        }
    }
}

impl IncludeResolver for MapResolver {
    fn resolve(&mut self, src: &str) -> Result<String, IncludeError> {
        self.files
            .get(src)
            .cloned()
            .ok_or_else(|| IncludeError::not_found(src))
    }
}

const SCHEMA: &str = r#"
<edl version="2" namespace="core">
  <schema>
    <component name="ai">
      <field name="target" type="string" scope="entity" />
    </component>
  </schema>
  <body>
    <entity id="player" />
    <entity id="guard" />
    <entity id="template" prefab="true" />
    %s
  </body>
</edl>"#;

fn with_body(body: &str) -> String {
    SCHEMA.replace("%s", body)
}

#[test]
fn exposes_scope_and_accepts_local_qualified_and_self_references() {
    let document = parse_edl(&with_body(
        r#"
<entity id="scout"><component name="ai" target="player" /></entity>
<entity id="hunter"><component name="ai" target="core::guard" /></entity>
<entity id="self"><component name="ai" target="self" /></entity>
<entity id="clone"><component name="ai" target="template" /></entity>
"#,
    ))
    .expect("referências válidas");

    let schema = document.schema.expect("schema");
    assert_eq!(
        schema
            .component("ai")
            .expect("ai")
            .field("target")
            .expect("target")
            .scope,
        Some(FieldScope::Entity)
    );
}

#[test]
fn rejects_missing_and_empty_references() {
    let missing = parse_edl(&with_body(
        r#"<entity id="scout"><component name="ai" target="ghost" /></entity>"#,
    ))
    .expect_err("referência ausente");
    assert!(missing
        .message
        .contains("referência de entidade inexistente: 'ghost'"));
    assert!(missing.message.contains("core:ghost"));

    let empty = parse_edl(&with_body(
        r#"<entity id="scout"><component name="ai" target="" /></entity>"#,
    ))
    .expect_err("referência vazia");
    assert!(empty.message.contains("referência de entidade vazia"));
}

#[test]
fn validates_references_after_includes() {
    let source = r#"
<edl version="2" namespace="core">
  <include src="base.edl" />
  <schema>
    <component name="ai">
      <field name="target" type="string" scope="entity" />
    </component>
  </schema>
  <body>
    <entity id="scout"><component name="ai" target="base::guard" /></entity>
  </body>
</edl>"#;
    let base = r#"
<edl version="2" namespace="base">
  <body>
    <entity id="guard" />
    <entity id="helper"><component name="ai" target="guard" /></entity>
  </body>
</edl>"#;
    let mut resolver = MapResolver::new(&[("base.edl", base)]);
    parse_edl_with_includes(source, &mut resolver).expect("referências pós-include");

    let broken = source.replace("base::guard", "base::missing");
    let mut resolver = MapResolver::new(&[("base.edl", base)]);
    let error = parse_edl_with_includes(&broken, &mut resolver)
        .expect_err("referência pós-include ausente");
    assert!(error.message.contains("base:missing"));
}

#[test]
fn validates_references_between_sibling_includes() {
    let source = r#"
<edl version="2" namespace="core">
  <include src="actors.edl" />
  <include src="targets.edl" />
  <schema>
    <component name="ai">
      <field name="target" type="string" scope="entity" />
    </component>
  </schema>
  <body />
</edl>"#;
    let actors = r#"
<edl version="2" namespace="actors">
  <body><entity id="scout"><component name="ai" target="targets::guard" /></entity></body>
</edl>"#;
    let targets = r#"
<edl version="2" namespace="targets">
  <body><entity id="guard" /></body>
</edl>"#;
    let mut resolver = MapResolver::new(&[("actors.edl", actors), ("targets.edl", targets)]);
    parse_edl_with_includes(source, &mut resolver).expect("referência entre includes irmãos");

    let broken = actors.replace("targets::guard", "targets::ghost");
    let mut resolver =
        MapResolver::new(&[("actors.edl", broken.as_str()), ("targets.edl", targets)]);
    let error = parse_edl_with_includes(source, &mut resolver).expect_err("referência ausente");
    assert!(error.message.contains("targets::ghost"));
    assert!(error.message.contains("targets:ghost"));
    assert!(error.message.contains("campo 'target' do componente 'ai'"));
    assert_eq!(error.kind, ErrorKind::Validation);
    assert!(error.span.line > 0);
}

#[test]
fn validates_references_in_nested_entities_after_includes() {
    let source = r#"
<edl version="2" namespace="core">
  <include src="base.edl" />
  <schema>
    <component name="ai">
      <field name="target" type="string" scope="entity" />
    </component>
  </schema>
  <body><entity id="root" /></body>
</edl>"#;
    let base = r#"
<edl version="2" namespace="base"><body>
  <entity id="parent">
    <entity id="child"><component name="ai" target="core::root" /></entity>
  </entity>
</body></edl>"#;
    let mut resolver = MapResolver::new(&[("base.edl", base)]);
    parse_edl_with_includes(source, &mut resolver).expect("referência aninhada ao root");

    let broken = base.replace("core::root", "core::missing");
    let mut resolver = MapResolver::new(&[("base.edl", broken.as_str())]);
    let error =
        parse_edl_with_includes(source, &mut resolver).expect_err("referência aninhada ausente");
    assert!(error.message.contains("core::missing"));
    assert!(error.message.contains("core:missing"));
    assert!(error.message.contains("campo 'target' do componente 'ai'"));
    assert_eq!(error.kind, ErrorKind::Validation);
    assert!(error.span.line > 0);
}

#[test]
fn validates_inherited_references_after_extends() {
    let source = r#"
<edl version="2" namespace="core">
  <schema>
    <component name="ai">
      <field name="target" type="string" scope="entity" />
    </component>
  </schema>
  <body>
    <entity id="guard" />
    <entity id="base" prefab="true">
      <component name="ai" target="guard" />
    </entity>
    <entity id="scout" extends="base" />
  </body>
</edl>"#;
    parse_edl(source).expect("referência herdada válida");

    let broken = source.replace(r#"id="guard" />"#, r#"id="other" />"#);
    let error = parse_edl(&broken).expect_err("referência herdada ausente");
    assert!(error
        .message
        .contains("referência de entidade inexistente: 'guard'"));
}

#[test]
fn trims_scope_attribute() {
    let document = parse_edl(
        r#"
<edl version="2" namespace="core">
  <schema>
    <component name="ai"><field name="target" type="string" scope=" entity " /></component>
  </schema>
  <body><entity id="self"><component name="ai" target="self" /></entity></body>
</edl>"#,
    )
    .expect("scope com espaços");
    assert_eq!(
        document
            .schema
            .expect("schema")
            .component("ai")
            .expect("ai")
            .field("target")
            .expect("target")
            .scope,
        Some(FieldScope::Entity)
    );
}

#[test]
fn validates_scope_declared_in_included_schema() {
    let source = r#"
<edl version="2" namespace="core">
  <include src="base.edl" />
  <body>
    <entity id="scout"><component name="ai" target="base::guard" /></entity>
  </body>
</edl>"#;
    let base = r#"
<edl version="2" namespace="base">
  <schema>
    <component name="ai"><field name="target" type="string" scope="entity" /></component>
  </schema>
  <body><entity id="guard" /></body>
</edl>"#;
    let mut resolver = MapResolver::new(&[("base.edl", base)]);
    let document = parse_edl_with_includes(source, &mut resolver).expect("scope vindo de include");
    assert_eq!(
        document
            .schema
            .expect("schema")
            .component("ai")
            .expect("ai")
            .field("target")
            .expect("target")
            .scope,
        Some(FieldScope::Entity)
    );
}

#[test]
fn rejects_invalid_scope_declarations() {
    let non_string = parse_edl(
        r#"
<edl version="2" namespace="core">
  <schema>
    <component name="ai"><field name="target" type="int" scope="entity" /></component>
  </schema>
  <body />
</edl>"#,
    )
    .expect_err("scope em não-string");
    assert!(non_string.message.contains("exige type=\"string\""));

    let unknown = parse_edl(
        r#"
<edl version="2" namespace="core">
  <schema>
    <component name="ai"><field name="target" type="string" scope="item" /></component>
  </schema>
  <body />
</edl>"#,
    )
    .expect_err("scope desconhecido");
    assert!(unknown.message.contains("scope de campo desconhecido"));
}
