use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::process;

fn main() {
    let logfile = env::var("RUCHY_VRC_WORKFILE").unwrap_or_else(|_| {
        let dir = env::var("TMPDIR").unwrap_or_else(|_| ".".to_string());
        format!("{dir}/ruchy_vrc_037_{}.tmp", process::id())
    });
    fs::write(&logfile, "boot;").expect("write");
    for chunk in ["ready;", "done"] {
        let mut f = OpenOptions::new().append(true).open(&logfile).expect("open");
        f.write_all(chunk.as_bytes()).expect("append");
    }
    let text = fs::read_to_string(&logfile).expect("read");
    fs::remove_file(&logfile).expect("remove");
    println!("Ok \"{text}\"");
}
