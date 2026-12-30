use std::fs::{self, OpenOptions};
use std::io::Write;

fn main() {
    let logfile = "/tmp/ruchy_vrc_037_append.log";
    fs::write(logfile, "boot;").expect("write");
    for chunk in ["ready;", "done"] {
        let mut f = OpenOptions::new().append(true).open(logfile).expect("open");
        f.write_all(chunk.as_bytes()).expect("append");
    }
    let text = fs::read_to_string(logfile).expect("read");
    fs::remove_file(logfile).expect("remove");
    println!("Ok \"{text}\"");
}
