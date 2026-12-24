//! Panel 6: what `ruchy` writes, and what checks each. It has no figures.

use super::{ts, ACCENT, BORDER, CARD, MUTED, TEXT};
use presentar_core::{Canvas, Point, RecordingCanvas, Rect};

/// Output, command, and what checks it. `THREAT_MODEL.md` has each in full.
const ROWS: [[&str; 3]; 6] = [
    [
        "Rust",
        "ruchy transpile",
        "Keeps every check that Lean did not prove",
    ],
    [
        "WebAssembly",
        "ruchy wasm --direct",
        "Tested to give the interpreter's results and faults",
    ],
    [
        "A function of your crate",
        "ruchy replace",
        "Taken if it was faster (--allow-tie: or as fast), with the same result for every input tried",
    ],
    [
        "The same for AVX2",
        "ruchy replace --avx2",
        "Compiled a second time, for AVX2, and used if the processor has it",
    ],
    [
        "PTX for NVIDIA GPUs",
        "ruchy replace --ptx",
        "No proof covers it, and the command does not run it",
    ],
    [
        "Machine code",
        "ruchy replace --asm",
        "Proven by Lean, to the byte: count on arm64 and x86_64, parse on x86_64",
    ],
];

pub fn draw(c: &mut RecordingCanvas, w: f32) {
    let title = "Panel 6: What Ruchy writes, and what checks it";
    c.draw_text(title, Point::new(20.0, 30.0), &ts(16.0, TEXT));
    for (i, [output, command, check]) in ROWS.into_iter().enumerate() {
        let y = 48.0 + 56.0 * i as f32;
        let card = Rect::new(20.0, y, w - 40.0, 48.0);
        c.fill_rect(card, CARD);
        c.stroke_rect(card, BORDER, 1.0);
        c.draw_text(output, Point::new(34.0, y + 19.0), &ts(13.0, TEXT));
        c.draw_text(command, Point::new(250.0, y + 19.0), &ts(12.0, ACCENT));
        c.draw_text(check, Point::new(34.0, y + 38.0), &ts(11.5, MUTED));
    }
}

#[cfg(test)]
mod tests {
    /// Each function that the page calls proven has its bytes in `lean/asm`, and the
    /// other way round.
    #[test]
    fn the_functions_in_machine_code_are_those_of_lean_asm() {
        let mut found = Vec::new();
        for arch in ["arm64", "x86_64"] {
            for file in std::fs::read_dir(format!("../lean/asm/{arch}")).unwrap() {
                let file = file.unwrap().file_name().into_string().unwrap();
                if let Some((name, "bytes" | "words")) = file.split_once('.') {
                    found.push((name.replace("_simple", ""), arch));
                }
            }
        }
        found.sort();
        let named = [("count", "arm64"), ("count", "x86_64"), ("parse", "x86_64")];
        assert_eq!(found, named.map(|(n, a)| (n.to_string(), a)));
        assert!(super::ROWS[5][2].ends_with(": count on arm64 and x86_64, parse on x86_64"));
    }
}
