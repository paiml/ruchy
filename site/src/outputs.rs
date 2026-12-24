//! Panel 5: emitted Rust against the best safe Rust in `bench/r4`. Every number
//! comes from the manifest, so from a file in the repository.

use super::{ts, ACCENT, AMBER, MUTED, TEXT};
use presentar_core::{Canvas, Point, RecordingCanvas, Rect};

/// One line of `bench/r4/results`: a program, seconds, and how many times as fast.
type Row = (String, f64, f64, f64);

#[derive(Clone, Debug, Default)]
pub struct Outputs {
    rows: Vec<Row>,
    /// The comments of the file, word for word: how it was measured, and both
    /// means. The verdict is for `tests/r4.rs`, on figures that are not rounded.
    notes: Vec<String>,
}

impl Outputs {
    /// Takes one line of the manifest, if it is one of this panel's.
    pub fn take(&mut self, line: &str) {
        if let Some(note) = line.strip_prefix("R4N|") {
            return self.notes.push(note.into());
        }
        let p: Vec<&str> = line.split('|').collect();
        let num = |i: usize| p[i].parse::<f64>().ok();
        if let ["R4", name, _, _, _] = p[..] {
            if let (Some(a), Some(b), Some(c)) = (num(2), num(3), num(4)) {
                self.rows.push((name.into(), a, b, c));
            }
        }
    }
}

pub fn draw_best_rust(c: &mut RecordingCanvas, d: &Outputs, w: f32, arch_idx: u32) {
    let at = |x, y| Point::new(x, y);
    let arch = ["x86_64", "aarch64"][arch_idx.min(1) as usize];
    let title =
        format!("Panel 5: Rust from Ruchy vs the best safe Rust by the rules of bench/r4 — {arch}");
    c.draw_text(&title, at(20.0, 30.0), &ts(16.0, TEXT));
    if arch_idx == 0 {
        let why = "Not measured: we have no quiet x86-64 machine. Switch to aarch64.";
        return c.draw_text(why, at(20.0, 62.0), &ts(13.0, AMBER));
    }
    for (i, line) in d.notes.iter().enumerate() {
        let y = 66.0 + 22.0 * d.rows.len() as f32 + 15.0 * i as f32;
        c.draw_text(line, at(20.0, y), &ts(11.0, TEXT));
    }
    let (left, full) = (150.0, (w - 410.0).max(80.0));
    for (i, (name, safe, ours, ratio)) in d.rows.iter().enumerate() {
        let y = 44.0 + 22.0 * i as f32;
        let bar = (*ratio as f32).clamp(0.0, 1.2) / 1.2 * full;
        c.fill_rect(Rect::new(left, y + 2.0, bar, 15.0), ACCENT);
        let figures = format!("{ratio:.3}x ({ours:.4} s, best {safe:.4} s)");
        c.draw_text(name, at(20.0, y + 13.0), &ts(11.5, TEXT));
        c.draw_text(&figures, at(left + full + 10.0, y + 13.0), &ts(11.5, MUTED));
    }
    let one = Rect::new(
        left + full / 1.2,
        40.0,
        1.5,
        22.0 * d.rows.len() as f32 + 4.0,
    );
    c.fill_rect(one, AMBER);
}

#[cfg(test)]
mod tests {
    use crate::{build_panel_commands, encode_commands_json, parse_manifest};

    const LINES: &str = "R4N|quiet|load = 0.42\nR4|dot|0.37|0.36|1.028\nR4|bad|x|1|1\nR4|short\n\
        R4N|track 1: geometric mean 1.008 (target 0.996)\n";

    fn page(text: &str, panel: u32, arch: u32) -> String {
        encode_commands_json(&build_panel_commands(
            &parse_manifest(text),
            panel,
            980.0,
            420.0,
            arch,
            0.0,
            0.0,
        ))
    }

    #[test]
    fn best_rust_shows_each_row_and_the_notes_word_for_word() {
        let arm = page(LINES, 4, 1);
        for part in [
            "1.028x (0.3600 s, best 0.3700 s)",
            "quiet|load = 0.42",
            "track 1: geometric mean 1.008 (target 0.996)",
        ] {
            assert!(arm.contains(part), "{part} is not in {arm}");
        }
        assert!(!arm.contains("bad") && !arm.contains("short"));
        let intel = page(LINES, 4, 0);
        assert!(intel.contains("Not measured") && !intel.contains("1.028"));
    }
}
