use entity_lang::{parse_edl, schema_completions, Language, SchemaCatalog};

fn schema() -> SchemaCatalog {
    let document = parse_edl(
        r#"<edl version="2"><schema>
<component name="health"><field name="max" type="int" /></component>
<component name="mana"><field name="current" type="int" /></component>
<component name="render">
  <field name="speed" type="float" />
  <field name="tint" type="color" />
  <field name="label" type="string" />
</component>
</schema><body /></edl>"#,
    )
    .expect("EDL v2 válido");
    document.schema.expect("schema explícito")
}

fn labels(items: Vec<entity_lang::SchemaCompletion>) -> Vec<String> {
    items.into_iter().map(|item| item.label).collect()
}

#[test]
fn completes_component_names_in_edl() {
    let source = r#"<edl version="2"><schema>
<component name="health" />
<component name="mana" />
</schema><body>
<entity id="a"><component name="he" /></entity>
</body></edl>"#;
    let value_start = source.rfind("name=\"he\"").expect("atributo") + "name=\"".len();
    let offset = value_start + "he".len();

    let items = schema_completions(source, offset, &schema(), Language::Edl);
    assert_eq!(labels(items.clone()), ["health"]);
    assert_eq!(items[0].replace_start, value_start);
    assert_eq!(items[0].replace_end, value_start + "he".len());
    assert_eq!(items[0].component, None);
}

#[test]
fn ignores_edl_attributes_outside_component_names() {
    let source = r#"<edl version="2"><schema /><body><entity id="he" /></body></edl>"#;
    let offset = source.find("id=\"he\"").expect("id") + "id=\"he".len();
    assert!(schema_completions(source, offset, &schema(), Language::Edl).is_empty());
}

#[test]
fn completes_unterminated_body_tags_but_not_schema_declarations() {
    let body = r#"<edl version="2"><schema><component name="health" /></schema><body><entity id="a"><component name="he""#;
    let offset = body.rfind("name=\"he").expect("atributo") + "name=\"he".len();
    assert_eq!(
        labels(schema_completions(body, offset, &schema(), Language::Edl)),
        ["health"]
    );

    let schema_block = r#"<edl version="2"><schema><component name="he" /></schema><body /></edl>"#;
    let offset = schema_block.find("name=\"he").expect("atributo") + "name=\"he".len();
    assert!(schema_completions(schema_block, offset, &schema(), Language::Edl).is_empty());
}

#[test]
fn completes_properties_filtered_by_esl_domain() {
    let stats = "@domain stats;\nentity.actor {\nsp\n}\n";
    let offset = stats.find("sp\n").expect("prefixo") + "sp".len();
    assert_eq!(
        labels(schema_completions(stats, offset, &schema(), Language::Esl)),
        ["speed"]
    );

    let visual = "@domain visual;\nentity.actor {\nti\n}\n";
    let offset = visual.find("ti\n").expect("prefixo") + "ti".len();
    assert_eq!(
        labels(schema_completions(visual, offset, &schema(), Language::Esl)),
        ["tint"]
    );

    // `tint` is non-numeric and therefore not offered in `stats`.
    let stats = "@domain stats;\nentity.actor {\nti\n}\n";
    let offset = stats.find("ti\n").expect("prefixo") + "ti".len();
    assert!(schema_completions(stats, offset, &schema(), Language::Esl).is_empty());
}

#[test]
fn completes_all_visual_properties_without_prefix() {
    let source = "@domain visual;\nentity.actor {\n\n}\n";
    let offset = source.find("\n\n}\n").expect("corpo") + 1;
    assert_eq!(
        labels(schema_completions(source, offset, &schema(), Language::Esl)),
        ["current", "label", "max", "speed", "tint"]
    );
}

#[test]
fn ignores_esl_values_selectors_and_other_languages() {
    let value = "@domain stats;\nentity.actor {\nhealth: ti\n}\n";
    let offset = value.find("ti\n").expect("valor") + "ti".len();
    assert!(schema_completions(value, offset, &schema(), Language::Esl).is_empty());

    let selector = "@domain stats;\nentity.actor {\n}\n";
    let offset = selector.find("actor").expect("seletor") + "act".len();
    assert!(schema_completions(selector, offset, &schema(), Language::Esl).is_empty());

    let ebl = "module m { version 1; }";
    assert!(schema_completions(ebl, 3, &schema(), Language::Ebl).is_empty());
}

#[test]
fn reports_the_component_that_declares_a_property() {
    let source = "@domain visual;\nentity.actor {\nti\n}\n";
    let offset = source.find("ti\n").expect("prefixo") + "ti".len();
    let items = schema_completions(source, offset, &schema(), Language::Esl);
    assert_eq!(labels(items.clone()), ["tint"]);
    assert_eq!(items[0].component.as_deref(), Some("render"));
}

#[test]
fn shared_fields_report_the_first_component_in_sorted_order() {
    let document = parse_edl(
        r#"<edl version="2"><schema>
<component name="alpha"><field name="speed" type="float" /></component>
<component name="beta"><field name="speed" type="float" /></component>
</schema><body /></edl>"#,
    )
    .expect("EDL v2 válido");
    let schema = document.schema.expect("schema");

    let source = "@domain stats;\nentity {\nspe\n}\n";
    let offset = source.find("spe\n").expect("prefixo") + "spe".len();
    let items = schema_completions(source, offset, &schema, Language::Esl);
    assert_eq!(labels(items.clone()), ["speed"]);
    assert_eq!(items[0].component.as_deref(), Some("alpha"));
}

#[test]
fn completes_after_malformed_previous_attributes() {
    fn items(source: &str) -> Vec<entity_lang::SchemaCompletion> {
        let value_start = source.rfind("name=\"he\"").expect("atributo") + "name=\"".len();
        schema_completions(source, value_start + "he".len(), &schema(), Language::Edl)
    }

    let bare = r#"<edl version="2"><schema><component name="health" /></schema><body><entity id="a"><component bad name="he" /></entity></body></edl>"#;
    let completions = items(bare);
    assert_eq!(labels(completions.clone()), ["health"]);
    let value_start = bare.rfind("name=\"he\"").expect("atributo") + "name=\"".len();
    assert_eq!(completions[0].replace_start, value_start);
    assert_eq!(completions[0].replace_end, value_start + "he".len());
    assert!(
        parse_edl(bare).is_err(),
        "completion é tolerante, mas o parser continua rejeitando"
    );

    let unquoted = r#"<edl version="2"><schema><component name="health" /></schema><body><entity id="a"><component bad=1 name="he" /></entity></body></edl>"#;
    assert_eq!(labels(items(unquoted)), ["health"]);

    let lone_slash = r#"<edl version="2"><schema><component name="health" /></schema><body><entity id="a"><component / name="he" /></entity></body></edl>"#;
    assert_eq!(labels(items(lone_slash)), ["health"]);

    let slash_in_key = r#"<edl version="2"><schema><component name="health" /></schema><body><entity id="a"><component foo/name="he" /></entity></body></edl>"#;
    assert!(
        items(slash_in_key).is_empty(),
        "`foo/name` é um único atributo, não `name`"
    );

    let empty_key = r#"<edl version="2"><schema><component name="health" /></schema><body><entity id="a"><component = name="he" /></entity></body></edl>"#;
    assert!(
        items(empty_key).is_empty(),
        "entrada inválida não entra em loop"
    );
}
