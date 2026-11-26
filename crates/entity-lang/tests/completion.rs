use entity_lang::{completions, symbol_context, SymbolCatalog};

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
fn clamps_offsets_to_source_and_utf8_boundaries() {
    let source = "SKILL::açúcar";
    let context = symbol_context(source, usize::MAX).expect("contexto");
    assert_eq!(context.prefix, "açúcar");
    assert_eq!(context.replace_end, source.len());

    let middle = source.find('ç').expect("ç") + 1;
    let context = symbol_context(source, middle).expect("contexto");
    assert_eq!(context.prefix, "a");
}
