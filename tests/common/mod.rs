//! What the measurements of R3 and R5 share: the benchmark set, which is
//! the programs of `corpus/` and `bench/r5/`, and when a host counts.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// No verdict where the 1-minute load at the start is this or more.
const LOAD: f64 = 1.0;

/// The programs, in order: twelve, of different kinds of work.
pub const SET: [&str; 12] = [
    "calls", "cholesky", "collatz", "float", "fold", "gather", "list", "loop", "matmul", "record",
    "sieve", "vector",
];

/// A file of the set: from `corpus/` if it is there, else `bench/r5/`.
#[allow(dead_code)]
pub fn text(name: &str, extension: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let file = format!("{name}.{extension}");
    let first = root.join("corpus").join(&file);
    let path = if first.exists() {
        first
    } else {
        root.join("bench/r5").join(&file)
    };
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The names of the files with this ending in both directories, sorted.
#[allow(dead_code)]
pub fn names(extension: &str) -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut names = Vec::new();
    for dir in ["corpus", "bench/r5"] {
        for entry in std::fs::read_dir(root.join(dir)).expect("the set") {
            let path = entry.expect("an entry").path();
            if path.extension().is_some_and(|e| e == extension) {
                let stem = path.file_stem().and_then(|s| s.to_str());
                names.push(stem.expect("a name").to_string());
            }
        }
    }
    names.sort();
    names
}

#[allow(dead_code)]
pub fn median(mut times: Vec<f64>) -> f64 {
    times.sort_by(f64::total_cmp);
    (times[(times.len() - 1) / 2] + times[times.len() / 2]) / 2.0
}

/// A new directory for one measurement.
pub fn fresh(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ruchy-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a directory");
    dir
}

/// The state of the host before a measurement.
pub struct Host {
    load: String,
    cores: usize,
}

/// Waits up to two minutes for the load of the build to leave the host,
/// and prints what the figures were taken on.
#[allow(dead_code)]
pub fn host() -> Host {
    let load = || {
        let all = std::fs::read_to_string("/proc/loadavg").unwrap_or_default();
        all.split(' ').next().unwrap_or_default().to_string()
    };
    for _ in 0..24 {
        if load().parse::<f64>().is_ok_and(|l| l < LOAD) {
            break;
        }
        std::thread::sleep(Duration::from_secs(5));
    }
    let cores = std::thread::available_parallelism().map_or(0, usize::from);
    let host = Host {
        load: load(),
        cores,
    };
    let (load, arch) = (&host.load, std::env::consts::ARCH);
    println!("# {arch}, cores allowed {cores}, load at start {load}");
    host
}

impl Host {
    /// Panics unless these figures may be a verdict: the host was quiet,
    /// and the test was held to one core (`taskset -c N cargo test ...`).
    #[allow(dead_code)]
    pub fn counts(&self) {
        self.has(1);
    }

    /// The same for a test that may use every core of the host.
    #[allow(dead_code)]
    pub fn counts_with_all_cores(&self) {
        let cpus = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
        self.has(cpus.lines().filter(|l| l.starts_with("processor")).count());
    }

    fn has(&self, cores: usize) {
        let quiet = self.load.parse::<f64>().is_ok_and(|l| l < LOAD);
        assert!(
            quiet && self.cores == cores,
            "no verdict: it needs a load under {LOAD} at the start (was {}) and {cores} cores (had {})",
            self.load,
            self.cores
        );
    }
}
