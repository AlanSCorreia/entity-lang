use entity_lang::{
    completions, esl_completions, parse_edl, schema_completions, symbol_context, Language,
    SchemaCatalog, SymbolCatalog,
};

fn catalog() -> SymbolCatalog {
    let mut catalog = SymbolCatalog::new();
    catalog
        .register_values("SKILL", ["woodcutting", "smithing"])
        .register_values("ITEM", ["iron_ingot", "wood_stick"])
        .register_namespace("STATUS");
    catalog
}

#[test]
fn finds_namespace_value_context_and_replaces_the_whole_word() {
    let source = "actor.grant(SKILL::woodcutting)";
    let value_start = source.find("woodcutting").expect("valor");
    let offset = value_start + "wood".len();

    let context = symbol_context(source, offset).expect("contexto");
    assert_eq!(context.namespace, "SKILL");
    assert_eq!(context.prefix, "wood");
    assert_eq!(context.replace_start, value_start);
    assert_eq!(context.replace_end, value_start + "woodcutting".len());

    let labels: Vec<_> = completions(source, offset, &catalog())
        .into_iter()
        .map(|completion| completion.label)
        .collect();
    assert_eq!(labels, ["woodcutting"]);
}

#[test]
fn empty_prefix_lists_all_closed_values_sorted() {
    let source = "SKILL::";
    let labels: Vec<_> = completions(source, source.len(), &catalog())
        .into_iter()
        .map(|completion| completion.label)
        .collect();
    assert_eq!(labels, ["smithing", "woodcutting"]);
}

#[test]
fn open_or_unknown_namespace_has_no_completions() {
    let source = "STATUS::";
    assert!(completions(source, source.len(), &catalog()).is_empty());
    let source = "UNKNOWN::";
    assert!(completions(source, source.len(), &catalog()).is_empty());
}

#[test]
fn requires_a_namespace_separator() {
    assert!(symbol_context("wood", 4).is_none());
    assert!(symbol_context("SKILL:wood", 10).is_none());
    assert!(symbol_context("SKI::wood", 3).is_none());
}

#[test]
fn completes_custom_properties_inside_var_without_a_schema() {
    let source = "@version 2;\n@domain visual;\nentity.actor { --accent: \"#fff\"; --alpha: 0.5; tint: var(--ac";
    let offset = source.len();
    let items = esl_completions(source, offset, None);
    let labels: Vec<_> = items
        .iter()
        .map(|completion| completion.label.as_str())
        .collect();
    assert_eq!(labels, ["--accent"]);
    assert_eq!(
        items[0].replace_start,
        source.rfind("--ac").expect("prefixo")
    );
}

#[test]
fn completes_cascade_strict() {
    let source = "@version 2;\n@cascade st";
    let items = esl_completions(source, source.len(), None);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].label, "strict");
    assert_eq!(items[0].replace_start, source.rfind("st").expect("prefixo"));
}

fn enum_schema() -> SchemaCatalog {
    let document = parse_edl(
        r#"<edl version="2"><schema>
<component name="ai"><field name="mode" type="enum" values="idle, patrol, combat" /></component>
</schema><body /></edl>"#,
    )
    .expect("schema");
    document.schema.expect("schema explícito")
}

#[test]
fn completes_enum_values_from_the_schema() {
    let schema = enum_schema();
    let source = "@version 2;\n@domain visual;\nentity.actor { mode: pat";
    let items = esl_completions(source, source.len(), Some(&schema));
    let labels: Vec<_> = items
        .iter()
        .map(|completion| completion.label.as_str())
        .collect();
    assert_eq!(labels, ["patrol"]);

    assert!(
        esl_completions(source, source.len(), None).is_empty(),
        "enum exige schema"
    );

    let stats = "@version 2;\n@domain stats;\nentity.actor { mode: pat";
    assert!(
        esl_completions(stats, stats.len(), Some(&schema)).is_empty(),
        "enum não pertence a stats"
    );
}

#[test]
fn schema_completions_include_esl_v2_contexts() {
    let schema = enum_schema();
    let source = "@version 2;\n@domain visual;\nentity.actor { mode: pat";
    let items = schema_completions(source, source.len(), &schema, Language::Esl);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].label, "patrol");
}

#[test]
fn completes_cascade_policies() {
    let source = "@version 2;\n@cascade ";
    let labels: Vec<_> = esl_completions(source, source.len(), None)
        .into_iter()
        .map(|completion| completion.label)
        .collect();
    assert_eq!(labels, ["default", "strict"]);
}

#[test]
fn completes_quoted_enum_values_inside_the_quotes() {
    let schema = enum_schema();
    let source = "@version 2;\n@domain visual;\nentity.actor { mode: \"pat";
    let items = esl_completions(source, source.len(), Some(&schema));
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].label, "patrol");
    assert_eq!(
        items[0].replace_start,
        source.rfind("\"pat").expect("aspa") + 1,
        "substitui apenas o conteúdo, preservando as aspas"
    );
    assert_eq!(items[0].replace_end, source.len());
}

#[test]
fn var_completion_accepts_a_single_dash_prefix() {
    let source = "@version 2;\n@domain visual;\nentity { --accent: #fff; tint: var(-";
    let items = esl_completions(source, source.len(), None);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].label, "--accent");
}

#[test]
fn ignores_custom_property_like_text_in_strings_and_comments() {
    let source = "@version 2;\n@domain visual;\nentity { --real: 1; label: \"--fake: x\"; /* --ghost: 1 */ tint: var(--";
    let labels: Vec<_> = esl_completions(source, source.len(), None)
        .into_iter()
        .map(|completion| completion.label)
        .collect();
    assert_eq!(labels, ["--real"]);
    assert!(!labels
        .iter()
        .any(|label| label == "--fake" || label == "--ghost"));
}

#[test]
fn cascade_completion_requires_a_position_the_parser_accepts() {
    let after_rule = "@version 2;\n@domain stats;\nentity { health: 1; }\n@cascade st";
    assert!(esl_completions(after_rule, after_rule.len(), None).is_empty());

    let after_domain = "@version 2;\n@domain stats;\n@cascade st";
    let items = esl_completions(after_domain, after_domain.len(), None);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].label, "strict");
}

#[test]
fn clamps_offsets_to_source_and_utf8_boundaries() {
    let source = "SKILL::açúcar";
    let context = symbol_context(source, usize::MAX).expect("contexto");
    assert_eq!(context.prefix, "açúcar");
    assert_eq!(context.replace_end, source.len());

    let middle = source.find('ç').expect("ç") + 1;
    let context = symbol_context(source, middle).expect("contexto");
    assert_eq!(context.prefix, "a");
}
