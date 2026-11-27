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
