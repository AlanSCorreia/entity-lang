use entity_lang::{format_ebl, format_edl, format_esl, format_source, Language};

const EDL: &str = r#"<edl version="1" namespace="demo">
<!-- comentário -->
<body>
<entity id="player" class="actor">
<component name="health" max="100" />
<component name="mana" max="50" />
</entity>
</body>
</edl>
"#;

const EDL_FORMATTED: &str = r#"<edl version="1" namespace="demo">
    <!-- comentário -->
    <body>
        <entity id="player" class="actor">
            <component name="health" max="100" />
            <component name="mana" max="50" />
        </entity>
    </body>
</edl>
"#;

const ESL: &str = r#"@domain stats;
entity.actor {
health: 100;
/* comentário { } */
speed: 4.5 units/s;
tint: "{";
}
"#;

const ESL_FORMATTED: &str = r#"@domain stats;
entity.actor {
    health: 100;
    /* comentário { } */
    speed: 4.5 units/s;
    tint: "{";
}
"#;

const EBL: &str = r#"module bandit {
memory {
last_seen: Position?
}
state patrol (default) {
when sight.sees(player) -> combat
every 1.0s {
wander(around: spawn, radius: 12.0 blocks)
// comentário { }
}
}
state combat {
}
}
"#;

const EBL_FORMATTED: &str = r#"module bandit {
    memory {
        last_seen: Position?
    }
    state patrol (default) {
        when sight.sees(player) -> combat
        every 1.0s {
            wander(around: spawn, radius: 12.0 blocks)
            // comentário { }
        }
    }
    state combat {
    }
}
"#;

#[test]
fn formats_edl_and_preserves_comments() {
    let formatted = format_edl(EDL).expect("EDL válido");
    assert_eq!(formatted, EDL_FORMATTED);
    assert!(formatted.contains("<!-- comentário -->"));
    assert_eq!(format_edl(&formatted).expect("idempotente"), formatted);
}

#[test]
fn formatter_rejects_invalid_v2_schema() {
    let source = r#"<edl version="2"><schema><component name="a"><field name="x" type="u8" /></component></schema><body /></edl>"#;
    let error = format_edl(source).expect_err("schema inválido");
    assert!(error.message.contains("tipo de campo desconhecido"));
}

#[test]
fn formats_esl_and_preserves_strings_and_comments() {
    let formatted = format_esl(ESL).expect("ESL válido");
    assert_eq!(formatted, ESL_FORMATTED);
    assert!(formatted.contains("/* comentário { } */"));
    assert!(formatted.contains("\"{\""));
    assert_eq!(format_esl(&formatted).expect("idempotente"), formatted);
}

#[test]
fn formats_ebl_and_preserves_comments() {
    let formatted = format_ebl(EBL).expect("EBL válido");
    assert_eq!(formatted, EBL_FORMATTED);
    assert!(formatted.contains("// comentário { }"));
    assert_eq!(format_ebl(&formatted).expect("idempotente"), formatted);
}

#[test]
fn preserves_multiline_string_lines_verbatim() {
    let source = "module m {\non ping() {\nlet text = \"linha\n  com espaços  \"\n}\n}\n";
    let formatted = format_ebl(source).expect("EBL válido");
    assert_eq!(
        formatted,
        "module m {\n    on ping() {\n        let text = \"linha\n  com espaços  \"\n    }\n}\n"
    );
}

#[test]
fn preserves_crlf_and_trailing_spaces_inside_multiline_string() {
    let source =
        "module m {\r\non ping() {\r\nlet text = \"linha   \r\n  com espaços  \"\r\n}\r\n}\r\n";
    let formatted = format_ebl(source).expect("EBL válido");
    assert_eq!(
        formatted,
        "module m {\n    on ping() {\n        let text = \"linha   \r\n  com espaços  \"\n    }\n}\n"
    );
}

#[test]
fn preserves_crlf_inside_multiline_edl_attribute() {
    let source = "<edl version=\"1\" namespace=\"demo\">\r\n<body>\r\n<entity id=\"player\"\r\nclass=\"actor\" data=\"linha   \r\n  com espaços\">\r\n</entity>\r\n</body>\r\n</edl>\r\n";
    let formatted = format_edl(source).expect("EDL válido");
    assert_eq!(
        formatted,
        "<edl version=\"1\" namespace=\"demo\">\n    <body>\n        <entity id=\"player\"\n            class=\"actor\" data=\"linha   \r\n  com espaços\">\n        </entity>\n    </body>\n</edl>\n"
    );
}

#[test]
fn normalizes_crlf_trailing_space_and_final_newline() {
    let source = "module m {  \r\nstate a (default) {   \r\n}\r\n}\r\n";
    let formatted = format_ebl(source).expect("EBL válido");
    assert_eq!(formatted, "module m {\n    state a (default) {\n    }\n}\n");
}

#[test]
fn detects_language_from_extension_and_path() {
    assert_eq!(Language::from_extension(".edl"), Some(Language::Edl));
    assert_eq!(Language::from_extension("ESL"), Some(Language::Esl));
    assert_eq!(
        Language::from_path("assets/bandit.ebl"),
        Some(Language::Ebl)
    );
    assert_eq!(Language::from_path("assets/readme.md"), None);
    assert_eq!(
        format_source(Language::Ebl, "module m {\n}\n").expect("EBL"),
        "module m {\n}\n"
    );
}

#[test]
fn empty_esl_is_valid_and_stays_empty() {
    assert_eq!(format_esl("").expect("ESL vazio"), "");
}

#[test]
fn formats_edl_with_unresolved_includes_and_extends() {
    let source = r#"<edl version="2" namespace="demo">
<include src="shared.edl" />
<body>
<entity id="guard" extends="shared::base">
<component name="health" max="10" />
</entity>
</body>
</edl>
"#;
    let formatted = format_edl(source).expect("formata sem resolver includes");
    assert!(formatted.contains(r#"<include src="shared.edl" />"#));
    assert!(formatted.contains(r#"extends="shared::base""#));
}

#[test]
fn invalid_sources_return_diagnostics() {
    assert!(format_edl("<edl>").is_err());
    assert!(format_edl("<edl version=\"2\"><body><entity></body></edl>").is_err());
    assert!(format_esl("@domain nope;").is_err());
    assert!(format_ebl("module m {").is_err());
}
