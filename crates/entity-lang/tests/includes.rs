use std::collections::BTreeMap;

use entity_lang::{
    parse_edl, parse_edl_unresolved, parse_edl_with_includes, ErrorKind, FieldType, IncludeError,
    IncludeResolver,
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

const BASE: &str = r#"
<edl version="1" namespace="base">
  <header>
    <meta name="title" value="Base" />
    <require namespace="shared" />
  </header>
  <body>
    <entity id="guard" prefab="true" class="actor">
      <component name="health" max="100" />
    </entity>
  </body>
</edl>"#;

#[test]
fn includes_merge_entities_meta_requires_and_cross_file_extends() {
    let source = r#"
<edl version="1" namespace="core">
  <include src="base.edl" />
  <body>
    <entity id="elite" extends="base::guard" class="elite">
      <component name="health" current="80" />
    </entity>
  </body>
</edl>"#;
    let mut resolver = MapResolver::new(&[("base.edl", BASE)]);
    let document =
        parse_edl_with_includes(source, &mut resolver).expect("include composição válida");

    assert!(document.includes.is_empty());
    assert_eq!(document.requires, ["shared"]);
    assert_eq!(document.meta[0].name, "title");
    assert!(document.entity("base:guard").is_some());
    let elite = document.entity("core:elite").expect("elite");
    assert_eq!(elite.classes, ["actor", "elite"]);
    assert_eq!(
        elite.component("health").expect("health").attributes["max"],
        "100"
    );
    assert_eq!(document.prefabs().count(), 1);
}

#[test]
fn resolves_nested_includes_recursively() {
    let source = r#"
<edl version="1" namespace="main">
  <include src="a.edl" />
  <body><entity id="root" /></body>
</edl>"#;
    let a = r#"
<edl version="1" namespace="a">
  <include src="b.edl" />
  <body><entity id="from_a" /></body>
</edl>"#;
    let b = r#"
<edl version="1" namespace="b">
  <body><entity id="from_b" /></body>
</edl>"#;
    let mut resolver = MapResolver::new(&[("a.edl", a), ("b.edl", b)]);
    let document = parse_edl_with_includes(source, &mut resolver).expect("includes aninhados");

    assert!(document.entity("b:from_b").is_some());
    assert!(document.entity("a:from_a").is_some());
    assert!(document.entity("main:root").is_some());
}

#[test]
fn reports_missing_includes_with_span() {
    let source = r#"
<edl version="1" namespace="core">
  <include src="missing.edl" />
  <body />
</edl>"#;
    let mut resolver = MapResolver::new(&[]);
    let error = parse_edl_with_includes(source, &mut resolver).expect_err("include ausente");
    assert!(error
        .message
        .contains("include não encontrado: 'missing.edl'"));
    assert!(error.message.contains("não encontrado"));
    assert!(error.span.line > 0);
}

#[test]
fn detects_include_cycles() {
    let source = r#"
<edl version="1" namespace="main">
  <include src="a.edl" />
  <body />
</edl>"#;
    let a = r#"
<edl version="1" namespace="a">
  <include src="b.edl" />
  <body />
</edl>"#;
    let b = r#"
<edl version="1" namespace="b">
  <include src="a.edl" />
  <body />
</edl>"#;
    let mut resolver = MapResolver::new(&[("a.edl", a), ("b.edl", b)]);
    let error = parse_edl_with_includes(source, &mut resolver).expect_err("ciclo");
    assert!(error.message.contains("ciclo de include"));
    assert!(error.message.contains("a.edl"));
    assert!(error.message.contains("b.edl"));
}

#[test]
fn resolves_relative_extends_in_included_namespace() {
    let source = r#"
<edl version="1" namespace="core">
  <include src="base.edl" />
  <body />
</edl>"#;
    let base = r#"
<edl version="1" namespace="base"><body>
  <entity id="guard" prefab="true" class="actor" />
  <entity id="elite" extends="guard" class="elite" />
</body></edl>"#;
    let mut resolver = MapResolver::new(&[("base.edl", base)]);
    let document =
        parse_edl_with_includes(source, &mut resolver).expect("extends relativo no include");

    let elite = document.entity("base:elite").expect("base:elite");
    assert_eq!(elite.classes, ["actor", "elite"]);
}

#[test]
fn diamond_includes_load_each_source_once() {
    let source = r#"
<edl version="1" namespace="main">
  <include src="a.edl" />
  <include src="b.edl" />
  <body />
</edl>"#;
    let a = r#"
<edl version="1" namespace="a">
  <include src="shared.edl" />
  <body><entity id="from_a" /></body>
</edl>"#;
    let b = r#"
<edl version="1" namespace="b">
  <include src="shared.edl" />
  <body><entity id="from_b" /></body>
</edl>"#;
    let shared = r#"
<edl version="1" namespace="shared">
  <body><entity id="thing" /></body>
</edl>"#;
    let mut resolver = MapResolver::new(&[("a.edl", a), ("b.edl", b), ("shared.edl", shared)]);
    let document = parse_edl_with_includes(source, &mut resolver).expect("diamante não duplica");

    assert_eq!(
        document
            .entities()
            .filter(|entity| entity.qualified_id == "shared:thing")
            .count(),
        1
    );
    assert!(document.entity("a:from_a").is_some());
    assert!(document.entity("b:from_b").is_some());
}

#[test]
fn reports_included_parse_errors_with_src_context() {
    let source = r#"
<edl version="1" namespace="core">
  <include src="bad.edl" />
  <body />
</edl>"#;
    let bad = r#"<edl version="1" namespace="bad"><body><entity id="x"</body></edl>"#;
    let mut resolver = MapResolver::new(&[("bad.edl", bad)]);
    let error = parse_edl_with_includes(source, &mut resolver).expect_err("parse do include");
    assert!(error.message.contains("include 'bad.edl':"));
    assert!(error.span.line > 0);
}

#[test]
fn rejects_version_mismatch_and_duplicate_entities() {
    let source = r#"
<edl version="1" namespace="core">
  <include src="v2.edl" />
  <body />
</edl>"#;
    let v2 = r#"<edl version="2" namespace="base"><body /></edl>"#;
    let mut resolver = MapResolver::new(&[("v2.edl", v2)]);
    let error = parse_edl_with_includes(source, &mut resolver).expect_err("versão");
    assert!(error.message.contains("usa versão 2"));

    let duplicate_source = r#"
<edl version="1" namespace="base">
  <include src="base.edl" />
  <body><entity id="guard" /></body>
</edl>"#;
    let mut resolver = MapResolver::new(&[("base.edl", BASE)]);
    let error =
        parse_edl_with_includes(duplicate_source, &mut resolver).expect_err("entity duplicada");
    assert!(error.message.contains("entity duplicada: base:guard"));
}

#[test]
fn merges_schema_with_local_precedence() {
    let source = r#"
<edl version="2" namespace="core">
  <include src="schema.edl" />
  <schema>
    <component name="health">
      <field name="max" type="int" />
      <field name="speed" type="float" />
    </component>
  </schema>
  <body>
    <entity id="player"><component name="health" max="10" speed="2.5" /></entity>
  </body>
</edl>"#;
    let included = r#"
<edl version="2" namespace="base">
  <schema>
    <component name="health">
      <field name="max" type="float" />
      <field name="tint" type="color" />
    </component>
  </schema>
  <body />
</edl>"#;
    let mut resolver = MapResolver::new(&[("schema.edl", included)]);
    let document = parse_edl_with_includes(source, &mut resolver).expect("schema mesclado");

    let schema = document.schema.expect("schema");
    let health = schema.component("health").expect("health");
    assert_eq!(
        health.field("max").expect("max").ty,
        FieldType::Integer,
        "definição local sobrescreve a incluída"
    );
    assert_eq!(health.field("speed").expect("speed").ty, FieldType::Float);
    assert_eq!(health.field("tint").expect("tint").ty, FieldType::Color);
}

#[test]
fn resolves_transitive_extends_across_nested_includes() {
    let source = r#"
<edl version="1" namespace="core">
  <include src="b.edl" />
  <body>
    <entity id="final" extends="b::mid" class="final">
      <component name="stats" z="3" />
    </entity>
  </body>
</edl>"#;
    let a = r#"
<edl version="1" namespace="a"><body>
  <entity id="base" prefab="true" class="base">
    <component name="stats" x="1" />
  </entity>
</body></edl>"#;
    let b = r#"
<edl version="1" namespace="b">
  <include src="a.edl" />
  <body>
    <entity id="mid" extends="a::base" prefab="true" class="mid">
      <component name="stats" y="2" />
    </entity>
  </body>
</edl>"#;
    let mut resolver = MapResolver::new(&[("a.edl", a), ("b.edl", b)]);
    let document = parse_edl_with_includes(source, &mut resolver).expect("cadeia entre includes");

    let final_entity = document.entity("core:final").expect("final");
    assert_eq!(final_entity.classes, ["base", "mid", "final"]);
    let stats = final_entity.component("stats").expect("stats");
    assert_eq!(stats.attributes["x"], "1");
    assert_eq!(stats.attributes["y"], "2");
    assert_eq!(stats.attributes["z"], "3");
}

#[test]
fn detects_extends_cycles_across_includes() {
    let source = r#"
<edl version="1" namespace="core">
  <include src="a.edl" />
  <include src="b.edl" />
  <body />
</edl>"#;
    let a = r#"<edl version="1" namespace="a"><body><entity id="x" extends="b::y" /></body></edl>"#;
    let b = r#"<edl version="1" namespace="b"><body><entity id="y" extends="a::x" /></body></edl>"#;
    let mut resolver = MapResolver::new(&[("a.edl", a), ("b.edl", b)]);
    let error = parse_edl_with_includes(source, &mut resolver).expect_err("ciclo entre includes");

    assert!(error.message.contains("ciclo de extends"));
    assert!(error.message.contains("a:x"));
    assert!(error.message.contains("b:y"));
}

#[test]
fn reports_missing_prefab_after_includes() {
    let source = r#"
<edl version="1" namespace="core">
  <include src="base.edl" />
  <body><entity id="elite" extends="base::nope" /></body>
</edl>"#;
    let mut resolver = MapResolver::new(&[("base.edl", BASE)]);
    let error = parse_edl_with_includes(source, &mut resolver).expect_err("prefab ausente");

    assert!(error
        .message
        .contains("prefab não encontrado: 'base::nope'"));
    assert_eq!(error.kind, ErrorKind::Validation);
    assert!(error.span.line > 0);
}

#[test]
fn merges_multiple_includes_in_declaration_order() {
    let source = r#"
<edl version="1" namespace="core">
  <include src="b.edl" />
  <include src="a.edl" />
  <header>
    <meta name="local" value="L" />
    <require namespace="other" />
  </header>
  <body><entity id="local" /></body>
</edl>"#;
    let a = r#"
<edl version="1" namespace="a">
  <header>
    <meta name="a" value="A" />
    <require namespace="shared" />
    <require namespace="extra" />
  </header>
  <body><entity id="a1" /></body>
</edl>"#;
    let b = r#"
<edl version="1" namespace="b">
  <header>
    <meta name="b" value="B" />
    <require namespace="shared" />
  </header>
  <body><entity id="b1" /></body>
</edl>"#;
    let mut resolver = MapResolver::new(&[("a.edl", a), ("b.edl", b)]);
    let document = parse_edl_with_includes(source, &mut resolver).expect("ordem determinística");

    assert_eq!(
        document
            .entities
            .iter()
            .map(|entity| entity.qualified_id.as_str())
            .collect::<Vec<_>>(),
        ["b:b1", "a:a1", "core:local"]
    );
    assert_eq!(
        document
            .meta
            .iter()
            .map(|meta| meta.name.as_str())
            .collect::<Vec<_>>(),
        ["b", "a", "local"]
    );
    assert_eq!(document.requires, ["shared", "extra", "other"]);
}

#[test]
fn unresolved_parse_preserves_includes_and_extends() {
    let source = r#"
<edl version="1" namespace="core">
  <include src="base.edl" />
  <body>
    <entity id="elite" extends="base::guard" />
  </body>
</edl>"#;
    let document = parse_edl_unresolved(source).expect("parse sem resolução");

    assert_eq!(document.includes.len(), 1);
    assert_eq!(document.includes[0].src, "base.edl");
    let elite = document.entity("core:elite").expect("elite");
    assert_eq!(elite.extends.as_deref(), Some("base::guard"));
    assert!(elite.classes.is_empty());
}

#[test]
fn parse_edl_preserves_includes_without_a_resolver() {
    let source = r#"
<edl version="1" namespace="core">
  <include src="base.edl" />
  <body><entity id="player" /></body>
</edl>"#;
    let document = parse_edl(source).expect("include preservado");
    assert_eq!(document.includes.len(), 1);
    assert_eq!(document.includes[0].src, "base.edl");
    assert!(document.entity("core:player").is_some());
}

#[test]
fn rejects_invalid_include_nodes() {
    let missing_src = parse_edl(r#"<edl version="1" namespace="core"><include /><body /></edl>"#)
        .expect_err("include sem src");
    assert!(missing_src.message.contains("<include> sem src"));

    let unknown_attribute = parse_edl(
        r#"<edl version="1" namespace="core"><include src="a.edl" when="x" /><body /></edl>"#,
    )
    .expect_err("atributo desconhecido");
    assert!(unknown_attribute
        .message
        .contains("atributo desconhecido em <include>"));

    let with_children = parse_edl(
        r#"<edl version="1" namespace="core"><include src="a.edl"><entity id="x" /></include><body /></edl>"#,
    )
    .expect_err("include com filhos");
    assert!(with_children.message.contains("não aceita filhos"));

    let in_body = parse_edl(
        r#"<edl version="1" namespace="core"><body><include src="a.edl" /></body></edl>"#,
    )
    .expect_err("include no body");
    assert!(in_body.message.contains("não permitida em <body>"));
}
