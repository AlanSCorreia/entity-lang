use entity_lang::ebl::{StateItem, Stmt};
use entity_lang::{parse_ebl, validate_ebl, SymbolCatalog};

const NPC: &str = r#"
module bandit {
  memory {
    last_seen: Position?
    alert: u8 = 0
  }

  sense sight(range: 20.0 blocks, fov: 120deg)
  sense hearing(range: 10.0 blocks)

  state patrol (default) {
    when sight.sees(player) -> combat
    every 1.0s { wander(around: spawn, radius: 12.0 blocks) }
  }

  state combat {
    on enter { last_seen = player.position }
    when target? and target.distance <= self.weapon_reach {
      attack(target)
    } else when target? {
      chase(target, speed: 1.15 blocks/s)
    }
    after 5.0s when not sight.sees(player) -> search
  }

  state search {
    on enter { if last_seen? { move_to(last_seen) } }
    after 8.0s -> patrol
  }
}
"#;

#[test]
fn parses_npc_module() {
    let module = parse_ebl(NPC).expect("EBL válido");
    assert_eq!(module.id, "bandit");
    assert_eq!(module.memories[0].fields.len(), 2);
    assert_eq!(module.senses.len(), 2);
    assert_eq!(module.states.len(), 3);
    assert!(module.states[0].default);
    assert!(matches!(module.states[1].items[0], StateItem::OnEnter(_)));
    assert!(matches!(module.states[1].items[1], StateItem::When { .. }));
    assert!(matches!(module.states[1].items[2], StateItem::After { .. }));
}

#[test]
fn rejects_missing_default_and_bad_transition() {
    let missing_default = "module m { state a { } }";
    assert!(parse_ebl(missing_default).is_err());

    let bad_transition = "module m { state a (default) { when x -> missing } }";
    assert!(parse_ebl(bad_transition).is_err());
}

#[test]
fn parses_event_result_and_transaction() {
    let source = r#"
module combat {
  on damage_taken(hit: DamageEvent) priority: high -> DamageResult {
    if hit.target.has(STATUS::shielded) {
      return hit.modify(amount: hit.amount * 0.5)
    }
    if hit.target.has(STATUS::invulnerable) {
      return DamageResult::deny
    }
    hit
  }

  on craft_request(recipe: RECIPE::iron_axe, actor) {
    transaction when actor.skill(SKILL::smithing) >= 15 {
      actor.inventory.take(ITEM::iron_ingot, amount: 3)
      actor.inventory.take(ITEM::wood_stick, amount: 2)
      actor.inventory.give(ITEM::iron_axe)
    } else {
      actor.notify("Ingredientes insuficientes")
    }
  }
}
"#;
    let module = parse_ebl(source).expect("EBL de combate");
    assert_eq!(module.handlers.len(), 2);
    assert_eq!(module.handlers[0].event, "damage_taken");
    assert!(matches!(
        module.handlers[1].body.statements[0],
        Stmt::Transaction { .. }
    ));
}

#[test]
fn version_header_defaults_and_is_validated() {
    let default = parse_ebl("module m { }").expect("EBL");
    assert_eq!(default.version, entity_lang::SCHEMA_VERSION);

    let versioned = parse_ebl("module m { version 1; }").expect("EBL versionado");
    assert_eq!(versioned.version, entity_lang::SCHEMA_VERSION);

    let error = parse_ebl("module m { version 3; }").expect_err("EBL v3 deve falhar");
    assert!(error.message.contains("não suportada: 3"));
    assert!(error.message.contains("suportado:"));
    assert!(parse_ebl("module m { version 1.5; }").is_err());
    assert!(parse_ebl("module m { on x() {} version 1; }").is_err());
    assert!(parse_ebl("module m { version 1; version 1; }").is_err());
}

#[test]
fn validation_errors_point_to_the_expression_statement() {
    let source = "module m {\n  on x() {\n    actor.grant(BAD::value)\n  }\n}\n";
    let module = parse_ebl(source).expect("module base");
    let mut catalog = SymbolCatalog::new();
    catalog.register_namespace("KNOWN");
    let error = validate_ebl(&module, &catalog).expect_err("símbolo inválido");
    assert_eq!(error.span.line, 3);
    assert_eq!(error.span.column, 5);
}

#[test]
fn symbol_catalog_validates_namespaces_and_values() {
    let mut catalog = SymbolCatalog::new();
    catalog
        .register_values("SKILL", ["woodcutting"])
        .register_namespace("STATUS");

    let source = "module m { on x() { actor.grant(SKILL::woodcutting) } }";
    let module = parse_ebl(source).expect("module base");
    assert!(validate_ebl(&module, &catalog).is_ok());

    let bad = "module m { on x() { actor.grant(SKILL::smithing) } }";
    let module = parse_ebl(bad).expect("module base");
    assert!(validate_ebl(&module, &catalog).is_err());
}

#[test]
fn accepts_custom_symbols() {
    let source = r#"module m { on x() { actor.grant(SKILL::custom("mod:alchemy")) } }"#;
    let module = parse_ebl(source).expect("custom symbol");
    assert!(module.handlers[0].body.statements.len() == 1);
}

#[test]
fn number_at_line_end_does_not_consume_next_identifier_as_unit() {
    let source = r#"
module m {
  memory {
    first: u8 = 0
    second: u8 = 1
  }
}
"#;
    let module = parse_ebl(source).expect("números no fim da linha");
    assert_eq!(module.memories[0].fields.len(), 2);
    match &module.memories[0].fields[0].default {
        Some(entity_lang::ebl::Expr::Number { unit, .. }) => assert!(unit.is_none()),
        other => panic!("default inesperado: {other:?}"),
    }
}

#[test]
fn parses_duration_units_priority_and_let_fallback() {
    let source = r#"
module m {
  every 250 ms { tick() }
  after 20 ticks -> idle
  state idle (default) {
    after 1.5s { tick() }
  }
  on x(a: DamageEvent) priority: 5 phase: post -> Result {
    let target = find() else { return }
    target.hit()
  }
}
"#;
    let module = parse_ebl(source).expect("EBL com unidades");
    assert_eq!(module.timers.len(), 2);
    assert_eq!(
        module.handlers[0].priority,
        Some(entity_lang::ebl::Priority::Number(5))
    );
    assert_eq!(
        module.handlers[0].phase,
        Some(entity_lang::ebl::Phase::Post)
    );
    let has_fallback = match &module.handlers[0].body.statements[0] {
        Stmt::Let { fallback, .. } => fallback.is_some(),
        _ => false,
    };
    assert!(has_fallback);
}
