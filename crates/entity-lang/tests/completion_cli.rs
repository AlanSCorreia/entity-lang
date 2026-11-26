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
