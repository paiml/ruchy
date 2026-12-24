//! Panel 5: emitted Rust against the references of `bench/r4`. Every number comes
//! from the manifest, so from a file in the repository.

use super::{room, ts, ACCENT, AMBER, MUTED, TEXT};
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
    let title = "Panel 5: Rust from Ruchy vs the fastest safe std-only reference of bench/r4";
    c.draw_text(
        &format!("{title} — {arch}"),
        at(20.0, 30.0),
        &ts(16.0, TEXT),
    );
    if arch_idx == 0 {
        let why = "No verdict: we have no quiet x86-64 machine. Switch to aarch64.";
        return c.draw_text(why, at(20.0, 62.0), &ts(13.0, AMBER));
    }
    for (i, line) in d.notes.iter().enumerate() {
        c.draw_text(line, at(20.0, 332.0 + 14.0 * i as f32), &ts(11.0, TEXT));
    }
    let forms = "How many times as fast Rust from Ruchy is. On each side the fastest of several \
        forms counts, not always the plain one.";
    let rules = "Each row is of track 1, only std. In track 2 a reference may also use aprender. \
        Left out: methods Ruchy cannot be written in.";
    c.draw_text(forms, at(20.0, 49.0), &ts(11.0, MUTED));
    c.draw_text(rules, at(20.0, 63.0), &ts(11.0, MUTED));
    let step = 240.0 / d.rows.len().max(1) as f32;
    let names: Vec<_> = d.rows.iter().map(|r| r.0.clone()).collect();
    let figures = |r: &Row| format!("{:.3}x (Ruchy {:.4} s, reference {:.4} s)", r.3, r.2, r.1);
    let figures: Vec<_> = d.rows.iter().map(figures).collect();
    let left = 32.0 + room(&names, 11.5);
    let full = (w - left - room(&figures, 11.5) - 30.0).max(20.0);
    let top = d.rows.iter().map(|r| r.3 as f32).fold(1.2, f32::max);
    for (i, (_, _, _, ratio)) in d.rows.iter().enumerate() {
        let y = 70.0 + step * i as f32;
        let bar = *ratio as f32 / top * full;
        c.draw_text(&names[i], at(20.0, y + 13.0), &ts(11.5, TEXT));
        c.draw_text(
            &figures[i],
            at(left + full + 10.0, y + 13.0),
            &ts(11.5, MUTED),
        );
        c.fill_rect(Rect::new(left, y + 2.0, bar, 15.0), ACCENT);
    }
    let one = Rect::new(left + full / top, 68.0, 1.5, 242.0);
    c.fill_rect(one, AMBER);
}

#[cfg(test)]
mod tests {
    use crate::{build_panel_commands, encode_commands_json, parse_manifest};

    const LINES: &str = "R4N|quiet|load = 0.42\nR4|dot|0.37|0.36|1.028\nR4|bad|x|1|1\nR4|short\n\
        R4N|track 1: geometric mean 1.008 (target 0.996)\n";

    fn page(text: &str, arch: u32) -> String {
        let data = parse_manifest(text);
        encode_commands_json(&build_panel_commands(
            &data, 4, 980.0, 420.0, arch, 0.0, 0.0,
        ))
    }

    #[test]
    fn best_rust_shows_each_row_and_the_notes_word_for_word() {
        let arm = page(LINES, 1);
        for part in [
            "1.028x (Ruchy 0.3600 s, reference 0.3700 s)",
            "quiet|load = 0.42",
            "track 1: geometric mean 1.008 (target 0.996)",
        ] {
            assert!(arm.contains(part), "{part} is not in {arm}");
        }
        assert!(!arm.contains("bad") && !arm.contains("short"));
        let intel = page(LINES, 0);
        assert!(intel.contains("No verdict") && !intel.contains("1.028"));
    }
}
