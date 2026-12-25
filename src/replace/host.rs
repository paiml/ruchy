//! Where and when a measurement was made, for `--report`. No host name,
//! user or path: a report is made to be shown.

use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, PartialEq)]
#[cfg_attr(test, derive(Debug))]
pub(super) struct Host {
    /// The day, in UTC.
    pub date: String,
    pub cpu: String,
    /// Such as `x86_64-linux`.
    pub system: String,
    pub threads: usize,
    /// The mean number of running programs in the last minute.
    pub load: Option<f64>,
    pub rustc: String,
}

pub(super) fn here() -> Host {
    let file = |path: &str| std::fs::read_to_string(path).unwrap_or_default();
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    let rustc = Command::new("rustc").arg("-V").output();
    let rustc = rustc.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    Host {
        date: day(since.map_or(0, |d| d.as_secs() / 86_400)),
        cpu: cpu(&file("/proc/cpuinfo")),
        system: format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS),
        threads: std::thread::available_parallelism().map_or(1, usize::from),
        load: load(&file("/proc/loadavg")),
        rustc: rustc.unwrap_or_default(),
    }
}

/// The name of the first processor in the text of `/proc/cpuinfo`. An Arm
/// one has numbers in its place.
fn cpu(text: &str) -> String {
    let of = |name: &str| {
        let mut lines = text.lines().filter_map(|l| l.split_once(':'));
        let found = lines.find(|(key, _)| key.trim() == name);
        found.map(|(_, value)| value.trim().to_string())
    };
    match (of("model name"), of("CPU implementer"), of("CPU part")) {
        (Some(name), _, _) => name,
        (None, Some(maker), Some(part)) => format!("Arm, implementer {maker}, part {part}"),
        _ => "not known".to_string(),
    }
}

fn load(text: &str) -> Option<f64> {
    text.split_whitespace().next()?.parse().ok()
}

/// `YYYY-MM-DD` of a number of days after 1970-01-01.
fn day(mut days: u64) -> String {
    let leap = |y: u64| y.is_multiple_of(4) && !y.is_multiple_of(100) || y.is_multiple_of(400);
    let mut year = 1970;
    while days >= 365 + u64::from(leap(year)) {
        days -= 365 + u64::from(leap(year));
        year += 1;
    }
    let february = 28 + u64::from(leap(year));
    let mut month = 1;
    for long in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30] {
        if days < long {
            break;
        }
        days -= long;
        month += 1;
    }
    format!("{year}-{month:02}-{:02}", days + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_has_its_date() {
        let all = [
            (0, "1970-01-01"),
            (364, "1970-12-31"),
            (11_016, "2000-02-29"),
            (11_017, "2000-03-01"),
            (20_454, "2026-01-01"),
            (20_809, "2026-12-22"),
            (47_540, "2100-02-28"),
            (47_541, "2100-03-01"),
        ];
        for (days, date) in all {
            assert_eq!(day(days), date);
        }
    }

    #[test]
    fn a_processor_is_named_as_the_system_does() {
        assert_eq!(cpu("processor\t: 0\nmodel name\t: A 7: B\n"), "A 7: B");
        let arm = "CPU implementer\t: 0x41\nCPU part\t: 0xd85\n";
        assert_eq!(cpu(arm), "Arm, implementer 0x41, part 0xd85");
        assert_eq!(cpu(""), "not known");
        assert_eq!(load("1.25 0.5 0.1 1/2 3\n"), Some(1.25));
        assert_eq!(load(""), None);
        let here = here();
        assert!(here.rustc.starts_with("rustc 1."), "{here:?}");
        assert!(here.date.as_str() > "2026" && here.threads > 0);
    }
}
