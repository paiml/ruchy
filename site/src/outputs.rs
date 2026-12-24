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
    tracks: Vec<Track>,
}

/// One of the two verdicts of R4, with the figures rounded as the file has them.
#[derive(Clone, Debug)]
struct Track {
    /// What the best Rust may use.
    who: &'static str,
    average: f64,
    target: f64,
    slowest: f64,
    floor: f64,
}

impl Track {
    /// Like `tests/r4.rs`, on the average and on the slowest program. Half of the
    /// last digit is taken off, so that rounding never turns a miss into "met".
    fn met(&self) -> bool {
        self.average - 0.0005 >= self.target && self.slowest - 0.0005 >= self.floor
    }
}

impl Outputs {
    /// Takes one line of the manifest, if it is one of this panel's.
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
            ["R4T", track, ..] if p.len() == 6 => {
                let who = ["only std", "aprender allowed"][usize::from(track != "1")];
                if let [Some(average), Some(target), Some(slowest), Some(floor)] =
                    [2, 3, 4, 5].map(num)
                {
                    self.tracks.push(Track {
                        who,
                        average,
                        target,
                        slowest,
                        floor,
                    });
                }
            }
            _ => {}
        }
    }
}

pub fn draw_best_rust(c: &mut RecordingCanvas, d: &Outputs, w: f32, arch_idx: u32) {
    let at = |x, y| Point::new(x, y);
    let arch = ["x86_64", "aarch64"][arch_idx.min(1) as usize];
    let title = format!("Panel 5: Rust from Ruchy vs the best safe Rust with only std — {arch}");
    c.draw_text(&title, at(20.0, 30.0), &ts(16.0, TEXT));
    if arch_idx == 0 {
        let why = "Not measured: we have no quiet x86-64 machine. Switch to aarch64.";
        return c.draw_text(why, at(20.0, 62.0), &ts(13.0, AMBER));
    }
    for (i, t) in d.tracks.iter().enumerate() {
        let (word, color) = if t.met() {
            ("met", GREEN)
        } else {
            ("not met", AMBER)
        };
        let line = format!(
            "{}, {}: {word}. Average {:.3}x (target {}), slowest {:.3}x (at least {})",
            d.date, t.who, t.average, t.target, t.slowest, t.floor
        );
        let y = 74.0 + 23.0 * d.rows.len() as f32 + 20.0 * i as f32;
        c.draw_text(&line, at(20.0, y), &ts(12.0, color));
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
        R4T|1|1.008|0.996|0.998|0.97\nR4T|2|1.008|1.02|0.998|0.97\nR4T|1|1.008|0.996\n";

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
            "only std: met. Average 1.008x (target 0.996), slowest 0.998x (at least 0.97)",
            "aprender allowed: not met. Average 1.008x (target 1.02)",
        ] {
            assert!(arm.contains(part), "{part} is not in {arm}");
        }
        assert!(!arm.contains("bad") && !arm.contains("short"));
        let intel = page(LINES, 4, 0);
        assert!(intel.contains("Not measured") && !intel.contains("1.028"));
    }
    #[test]
    fn a_target_is_met_only_as_the_r4_test_says() {
        let met = |figures: &str| page(&format!("R4T|1|{figures}\n"), 4, 1).contains(": met.");
        assert!(met("0.997|0.996|0.971|0.97"));
        assert!(!met("1.001|0.996|0.918|0.97"), "one program is too slow");
        assert!(!met("0.996|0.996|0.998|0.97"), "it may be 0.9956, rounded");
        assert!(!met("1.001|0.996|0.97|0.97"), "it may be 0.9696, rounded");
    }
}
