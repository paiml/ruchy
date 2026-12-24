//! Panel 6: what `ruchy` writes, and what checks each. It has no figures.

use super::{ts, ACCENT, BORDER, CARD, MUTED, TEXT};
use presentar_core::{Canvas, Point, RecordingCanvas, Rect};

/// Output, command, and what checks it, in one line each.
const ROWS: [[&str; 3]; 6] = [
    [
        "Rust",
        "ruchy transpile",
        "Makes the interpreter's checks, but for two limits and those that a theorem of Lean covers",
    ],
    [
        "WebAssembly",
        "ruchy wasm --direct",
        "Tests compare its results and faults with the interpreter's",
    ],
    [
        "A function of your crate",
        "ruchy replace",
        "Compared with the old one (--new-order: with the interpreter) on many inputs, and timed",
    ],
    [
        "The same for AVX2",
        "ruchy replace --avx2",
        "No proof: compared in the same way. Runs from a measured length on, if there is AVX2",
    ],
    [
        "PTX for NVIDIA GPUs",
        "ruchy replace --ptx",
        "No proof covers it, and the command does not run it",
    ],
    [
        "Machine code",
        "ruchy replace --asm",
        "Proven by Lean, to the byte: count on arm64, count on x86_64, parse on x86_64. \
         Short slices run safe Rust",
    ],
];

pub fn draw(c: &mut RecordingCanvas, w: f32) {
    let title = "Panel 6: What Ruchy writes, and what checks it (in full: THREAT_MODEL.md)";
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
    /// The functions that the page calls proven are those with their bytes in `lean/asm`.
    #[test]
    fn the_functions_in_machine_code_are_those_of_lean_asm() {
        let mut found = Vec::new();
        for arch in ["arm64", "x86_64"] {
            for file in std::fs::read_dir(format!("../lean/asm/{arch}")).unwrap() {
                let file = file.unwrap().file_name().into_string().unwrap();
                if let Some((name, "bytes" | "words")) = file.split_once('.') {
                    found.push(format!("{} on {arch}", name.replace("_simple", "")));
                }
            }
        }
        found.sort();
        let row = super::ROWS[5][2];
        let named = row.split(". ").next().unwrap().split(": ").nth(1);
        assert_eq!(named, Some(found.join(", ").as_str()));
    }
}
