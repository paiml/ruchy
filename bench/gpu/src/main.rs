//! `check` compares `dot.ptx` and `cases.ptx` with what the kernels give;
//! `write` writes them; `run` runs the kernels on a GPU and compares every
//! bit; `time` also compares the speed of the dot product with cuBLAS.

use std::path::Path;

mod run;
#[path = "../../../src/replace/simulate.rs"]
mod simulate;

fn main() {
    let word = std::env::args().nth(1).unwrap_or_default();
    if word == "run" || word == "time" {
        run::run(word == "time").expect("run the kernels");
        return;
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../kernels");
    let texts = [
        ("dot.ptx", ruchy_gpu_bench::dot()),
        ("cases.ptx", ruchy_gpu_bench::all_cases()),
    ];
    for (name, text) in texts {
        let file = dir.join(name);
        match word.as_str() {
            "write" => std::fs::write(&file, text).expect("write the PTX text"),
            "check" => {
                let old = std::fs::read_to_string(&file).expect("read the PTX text");
                assert!(old == text, "{name} is not what the kernels give");
            }
            _ => panic!("say `check`, `write`, `run` or `time`"),
        }
    }
}
