//! Panel 5: emitted Rust against the best safe Rust we found. Every number comes
//! from the manifest, so from a file in the repository.

use super::{ts, ACCENT, AMBER, GREEN, MUTED, TEXT};
use presentar_core::{Canvas, Point, RecordingCanvas, Rect};

/// One line of `bench/r4/results`: a program, seconds, and how many times as fast.
type Row = (String, f64, f64, f64);

#[derive(Clone, Debug, Default)]
pub struct Outputs {
    date: String,
    rows: Vec<Row>,
    /// For each track the average, and the target of the specification.
    tracks: Vec<(f64, f64)>,
}

impl Outputs {
    /// Takes one line of the manifest, if it is one of these panels'.
    pub fn take(&mut self, line: &str) {
        let p: Vec<&str> = line.split('|').collect();
        let num = |i: usize| p[i].parse::<f64>().ok();
        match p[..] {
            ["R4DATE", date] => self.date = date.into(),
            ["R4", name, ..] if p.len() == 5 => {
                if let (Some(a), Some(b), Some(c)) = (num(2), num(3), num(4)) {
                    self.rows.push((name.into(), a, b, c));
                }
            }
            ["R4T", _, _] => self.tracks.extend(num(1).zip(num(2))),
            _ => {}
        }
    }
}

pub fn draw_best_rust(c: &mut RecordingCanvas, d: &Outputs, w: f32, arch_idx: u32) {
    let at = |x, y| Point::new(x, y);
    let arch = ["x86_64", "aarch64"][arch_idx.min(1) as usize];
    let title = format!("Panel 5: Rust from Ruchy vs the best safe Rust we found — {arch}");
    c.draw_text(&title, at(20.0, 30.0), &ts(16.0, TEXT));
    if arch_idx == 0 {
        let why = "Not measured: we have no quiet x86-64 machine. Switch to aarch64.";
        return c.draw_text(why, at(20.0, 62.0), &ts(13.0, AMBER));
    }
    for (i, (average, target)) in d.tracks.iter().enumerate() {
        let who = ["only std", "aprender allowed"][i.min(1)];
        let (word, color) = if average >= target {
            ("met", GREEN)
        } else {
            ("not met", AMBER)
        };
        let line = format!(
            "{}: average {average:.3}x, {who}: target {target} {word}",
            d.date
        );
        c.draw_text(&line, at(20.0, 350.0 + 20.0 * i as f32), &ts(12.0, color));
    }
    let (left, full) = (150.0, (w - 410.0).max(80.0));
    for (i, (name, safe, ours, ratio)) in d.rows.iter().enumerate() {
        let y = 48.0 + 23.0 * i as f32;
        let bar = (*ratio as f32).clamp(0.0, 1.2) / 1.2 * full;
        c.fill_rect(Rect::new(left, y + 2.0, bar, 15.0), ACCENT);
        let figures = format!("{ratio:.3}x ({ours:.4} s, best {safe:.4} s)");
        c.draw_text(name, at(20.0, y + 13.0), &ts(11.5, TEXT));
        c.draw_text(&figures, at(left + full + 10.0, y + 13.0), &ts(11.5, MUTED));
    }
    let one = Rect::new(
        left + full / 1.2,
        44.0,
        1.5,
        23.0 * d.rows.len() as f32 + 4.0,
    );
    c.fill_rect(one, AMBER);
}

#[cfg(test)]
mod tests {
    use crate::{build_panel_commands, encode_commands_json, parse_manifest};

    const LINES: &str = "R4DATE|2026-12-24\nR4|dot|0.37|0.36|1.028\nR4|bad|x|1|1\nR4|short\n\
        R4T|1.008|0.996\nR4T|1.008|1.02\n";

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
    fn best_rust_shows_each_row_and_which_target_is_met() {
        let arm = page(LINES, 4, 1);
        for part in [
            "2026-12-24",
            "1.028x (0.3600 s, best 0.3700 s)",
            "only std: target 0.996 met",
            "allowed: target 1.02 not met",
        ] {
            assert!(arm.contains(part), "{part} is not in {arm}");
        }
        assert!(!arm.contains("bad") && !arm.contains("short"));
        let intel = page(LINES, 4, 0);
        assert!(intel.contains("Not measured") && !intel.contains("1.028"));
    }
}
