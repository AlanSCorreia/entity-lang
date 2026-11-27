use std::fs;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn cli_prints_matching_values() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("relógio")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "entity-lang-complete-{}-{unique}",
        std::process::id()
    ));
    fs::create_dir_all(&directory).expect("temp dir");
    let file = directory.join("demo.ebl");
    let source = "actor.grant(SKILL::wo)";
    fs::write(&file, source).expect("write");
    let offset = source.len() - 1;

    let output = Command::new(env!("CARGO_BIN_EXE_entity-lang-complete"))
        .arg(&file)
        .arg(offset.to_string())
        .args([
            "--value",
            "SKILL::woodcutting",
            "--value",
            "SKILL::smithing",
        ])
        .output()
        .expect("completion");
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "woodcutting\n");

    let _ = fs::remove_dir_all(&directory);
}

#[test]
fn cli_completes_schema_properties_for_esl() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("relógio")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "entity-lang-complete-schema-{}-{unique}",
        std::process::id()
    ));
    fs::create_dir_all(&directory).expect("temp dir");

    let schema = directory.join("schema.edl");
    fs::write(
        &schema,
        r#"<edl version="2"><schema><component name="movement"><field name="speed" type="float" /></component></schema><body /></edl>"#,
    )
    .expect("schema");

    let file = directory.join("demo.esl");
    let source = "@domain stats;\nentity.actor {\nsp\n}\n";
    fs::write(&file, source).expect("write");
    let offset = source.find("sp\n").expect("prefixo") + "sp".len();

    let output = Command::new(env!("CARGO_BIN_EXE_entity-lang-complete"))
        .arg(&file)
        .arg(offset.to_string())
        .arg("--schema")
        .arg(&schema)
        .output()
        .expect("completion");
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "speed\n");

    let _ = fs::remove_dir_all(&directory);
}

#[test]
fn cli_completes_esl_v2_custom_properties_without_a_schema() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("relógio")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "entity-lang-complete-var-{}-{unique}",
        std::process::id()
    ));
    fs::create_dir_all(&directory).expect("temp dir");

    let file = directory.join("demo.esl");
    let source = "@version 2;\n@domain visual;\nentity { --accent: #fff; tint: var(--ac";
    fs::write(&file, source).expect("write");

    let output = Command::new(env!("CARGO_BIN_EXE_entity-lang-complete"))
        .arg(&file)
        .arg(source.len().to_string())
        .output()
        .expect("completion");
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "--accent\n");

    let cascade = directory.join("cascade.esl");
    let source = "@version 2;\n@cascade st";
    fs::write(&cascade, source).expect("write");
    let output = Command::new(env!("CARGO_BIN_EXE_entity-lang-complete"))
        .arg(&cascade)
        .arg(source.len().to_string())
        .output()
        .expect("completion");
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "strict\n");

    let _ = fs::remove_dir_all(&directory);
}

#[test]
fn cli_rejects_schema_completion_for_unknown_extension() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("relógio")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "entity-lang-complete-schema-error-{}-{unique}",
        std::process::id()
    ));
    fs::create_dir_all(&directory).expect("temp dir");

    let schema = directory.join("schema.edl");
    fs::write(
        &schema,
        r#"<edl version="2"><schema><component name="movement" /></schema><body /></edl>"#,
    )
    .expect("schema");

    let file = directory.join("demo.txt");
    fs::write(&file, "he").expect("write");

    let output = Command::new(env!("CARGO_BIN_EXE_entity-lang-complete"))
        .arg(&file)
        .arg("1")
        .arg("--schema")
        .arg(&schema)
        .output()
        .expect("completion");
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("extensão não suportada"));

    let _ = fs::remove_dir_all(&directory);
}
