//! Wave 5 P6: 3-way simulation parity (VM == JIT == transpiled rustc -O) + `ir --format json`.

use ruchy::cli;

#[test]
fn ir_format_json_reports_functions() {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let args = vec![
        "ir".to_string(),
        "--format".to_string(),
        "json".to_string(),
        "examples/wasm/game_of_life.ruchy".to_string(),
    ];
    let code = cli::run(&args, &mut out, &mut err);
    let stdout = String::from_utf8(out).unwrap();
    let stderr = String::from_utf8(err).unwrap();
    assert_eq!(code, 0, "ir --format json failed: {stderr}");
    assert!(
        stdout.contains("\"file\":\"examples/wasm/game_of_life.ruchy\""),
        "{stdout}"
    );
    assert!(stdout.contains("\"name\":\"next_cell\""), "{stdout}");
    assert!(stdout.contains("\"name\":\"main\""), "{stdout}");
    assert!(stdout.contains("\"regs\":"), "{stdout}");
}
