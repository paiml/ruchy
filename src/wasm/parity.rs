//! Each built-in and each operation on floats gives the bits that the
//! interpreter gives, for every choice of the values where they differ first.

use crate::value::Value;
use crate::vm::{Engine, Ready};
use std::fmt::Write;

/// An odd number with bits everywhere.
const MIX: i64 = 0x1E37_79B9_7F4A_7C15;
const SPECIAL: [(&str, f64); 10] = [
    ("nan", f64::NAN),
    ("-nan", -f64::NAN),
    ("inf", f64::INFINITY),
    ("-inf", f64::NEG_INFINITY),
    ("0", 0.0),
    ("-0", -0.0),
    ("0.75", 0.75),
    ("-1", -1.0),
    ("2.5", 2.5),
    ("-1e30", -1e30),
];

/// Written with `a`, `b` and `c`, which are of the type before the colon.
const WRITTEN: &str = "f64: -a|f64: a + b|f64: a - b|f64: a * b|f64: a / b|f64: a * 1.0\
    |f64: 1.0 * a|f64: a / 1.0|f64: a * (-1.0)|f64: (-1.0) * a|f64: a + 0.0|f64: a - 0.0\
    |f64: ([a, b] + [b, c])[0]|f64: ([a, b] - [a, c])[0]|f64: ([a, b] * [c, c])[1]\
    |f64: ([a, b] / [b, c])[0]|f64: sum [a, b, c]|f64: fold (fun s x => s * x) a [b, c]\
    |f64: (map (fun x => x - a) [b, c])[1]|f64: 0.0 / 0.0|f64: 0.0 * a\
    |f32: -a|f32: a + b|f32: a - b|f32: a * b|f32: a / b|f32: ([a, b] + [b, c])[0]\
    |f32: ([a, b] - [a, c])[0]|f32: ([a, b] * [c, c])[1]|f32: ([a, b] / [b, c])[0]";

/// A function for each built-in from floats to a float: its text, the types of
/// its parameters and that of its result.
fn functions() -> Vec<(String, Vec<&'static str>, &'static str)> {
    let float = |t: &&str| matches!(*t, "f64" | "f32");
    let mut all = Vec::new();
    for (name, scheme, _) in crate::prelude::PRIMS {
        let mut types: Vec<&str> = scheme.split("->").map(str::trim).collect();
        if let (true, Some(ret)) = (types.iter().all(float), types.pop()) {
            let args = &["a", "b", "c"][..types.len()];
            all.push((format!("{name} {}", args.join(" ")), types, ret));
        }
    }
    for text in WRITTEN.split('|') {
        let (ty, text) = text.split_once(": ").expect("a type");
        all.push((text.to_string(), vec![ty; 3], ty));
    }
    all
}

fn lowered(src: &str) -> crate::ir::Module {
    let parsed = crate::parse::parse(src).unwrap_or_else(|e| panic!("{e}\n{src}"));
    let checked = crate::check::check(&parsed).unwrap_or_else(|e| panic!("{e}\n{src}"));
    crate::lower::lower(&checked)
}

#[test]
fn every_operation_on_floats_gives_the_bits_of_the_interpreter() {
    let (mut source, mut wat) = (String::new(), String::from("(module\n"));
    let (mut names, mut checks, mut refused) = (Vec::new(), String::new(), Vec::new());
    let mut want = Vec::new();
    for (k, (text, types, ret)) in functions().into_iter().enumerate() {
        let params: Vec<String> = ["a", "b", "c"]
            .iter()
            .zip(&types)
            .map(|(p, t)| format!("({p} : {t})"))
            .collect();
        let one = format!("def p{k} {} : {ret} := {text}\n", params.join(" "));
        let module = lowered(&format!("{one}def main : Int := 0\n"));
        let name = format!("p{k}");
        if super::emit_direct(&module, &[&name]).is_err() {
            refused.push(text);
            continue;
        }
        source += &one;
        let ready = Ready::new(&module, Engine::Interpreter).unwrap_or_else(|e| panic!("{e}"));
        let _ = writeln!(
            wat,
            r#"(import "m" "{name}" (func ${name} (param {}) (result {ret})))"#,
            types.join(" ")
        );
        let _ = writeln!(checks, "(func $c{k} (result i64) (local $h i64)");
        let mut hash = 0i64;
        for pick in 0..SPECIAL.len().pow(types.len() as u32) {
            let picks = (0..types.len())
                .map(|i| SPECIAL[pick / SPECIAL.len().pow(i as u32) % SPECIAL.len()]);
            let (mut call, mut args) = (String::new(), Vec::new());
            for ((text, x), ty) in picks.zip(&types) {
                let _ = write!(call, "({ty}.const {text}) ");
                args.push(if *ty == "f64" {
                    Value::F64(x)
                } else {
                    Value::F32(x as f32)
                });
            }
            let bits = if ret == "f64" {
                "i64.reinterpret_f64"
            } else {
                "i64.extend_i32_u (i32.reinterpret_f32"
            };
            let end = if ret == "f64" { "" } else { ")" };
            let _ = writeln!(checks, "(local.set $h (i64.mul (i64.const {MIX}) (i64.xor (i64.rotl (local.get $h) (i64.const 17)) ({bits} (call ${name} {call}){end}))))");
            let bits = match ready.call(&name, args, &|_: &[u8]| Ok(())) {
                Ok(Value::F64(x)) => x.to_bits() as i64,
                Ok(Value::F32(x)) => i64::from(x.to_bits()),
                _ => panic!("{one}: no float"),
            };
            // The turn keeps two differences of a sign from cancelling out.
            hash = (hash.rotate_left(17) ^ bits).wrapping_mul(MIX);
        }
        checks += "(local.get $h))\n";
        want.push((text, hash));
        names.push(name);
    }
    assert!(
        names.len() > 70,
        "{} functions, refused: {refused:?}",
        names.len()
    );
    let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") else {
        return assert_eq!(std::env::var_os("RUCHY_REQUIRE_WASMTIME"), None);
    };
    let results = "i64 ".repeat(names.len());
    let calls: String = names
        .iter()
        .map(|n| format!("(call $c{})", &n[1..]))
        .collect();
    wat += &format!("{checks}(func (export \"check\") (result {results}) {calls}))\n");
    let module = lowered(&format!("{source}def main : Int := 0\n"));
    let all: Vec<&str> = names.iter().map(String::as_str).collect();
    let wasm = super::emit_direct(&module, &all).unwrap_or_else(|e| panic!("{e}"));
    let dir = std::env::temp_dir().join(format!("ruchy-parity-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a folder");
    std::fs::write(dir.join("m.wasm"), wasm).expect("written");
    std::fs::write(dir.join("h.wat"), wat).expect("written");
    let ran = std::process::Command::new(wasmtime)
        .current_dir(&dir)
        .args([
            "run",
            "-W",
            "nan-canonicalization=n",
            "--preload",
            "m=m.wasm",
            "--invoke",
            "check",
            "h.wat",
        ])
        .output()
        .expect("wasmtime runs");
    std::fs::remove_dir_all(&dir).expect("removed");
    let err = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{}", &err[..err.len().min(2000)]);
    let out = String::from_utf8_lossy(&ran.stdout);
    let got: Vec<i64> = out.lines().map(|n| n.parse().expect("a number")).collect();
    assert_eq!(got.len(), want.len());
    let differ = want
        .iter()
        .zip(&got)
        .filter(|((_, want), got)| want != *got);
    let differ: Vec<&str> = differ.map(|((text, _), _)| text.as_str()).collect();
    assert!(
        differ.is_empty(),
        "other bits than the interpreter's: {differ:?}"
    );
}
