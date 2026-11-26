use std::fs;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn cli_formats_in_place_and_supports_check_mode() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("relógio")
        .as_nanos();
    let directory =
        std::env::temp_dir().join(format!("entity-lang-fmt-{}-{unique}", std::process::id()));
    fs::create_dir_all(&directory).expect("temp dir");
    let file = directory.join("demo.ebl");
    fs::write(&file, "module m {\nstate a (default) {\n}\n}\n").expect("write");

    let check = Command::new(env!("CARGO_BIN_EXE_entity-lang-fmt"))
        .arg("--check")
        .arg(&file)
        .output()
        .expect("check");
    assert!(!check.status.success(), "check deveria falhar");

    let format = Command::new(env!("CARGO_BIN_EXE_entity-lang-fmt"))
        .arg(&file)
        .output()
        .expect("format");
    assert!(format.status.success(), "format deveria passar");
    assert_eq!(
        fs::read_to_string(&file).expect("read"),
        "module m {\n    state a (default) {\n    }\n}\n"
    );

    let check = Command::new(env!("CARGO_BIN_EXE_entity-lang-fmt"))
        .arg("--check")
        .arg(&file)
        .output()
        .expect("check idempotente");
    assert!(check.status.success(), "check deveria passar após formatar");

    let _ = fs::remove_dir_all(&directory);
}
