mod common;

use std::fs;
use std::process::Command;

#[test]
fn cli_formats_in_place_and_supports_check_mode() {
    let directory = common::temp_dir("entity-lang-fmt");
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
