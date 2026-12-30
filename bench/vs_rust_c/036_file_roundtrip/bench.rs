use std::env;
use std::fs;
use std::process;

fn main() {
    let path = env::var("RUCHY_VRC_WORKFILE").unwrap_or_else(|_| {
        let dir = env::var("TMPDIR").unwrap_or_else(|_| ".".to_string());
        format!("{dir}/ruchy_vrc_036_{}.tmp", process::id())
    });
    fs::write(&path, "alpha:10,beta:20,gamma:30").expect("write");
    let content = fs::read_to_string(&path).expect("read");
    fs::remove_file(&path).expect("remove");
    println!("Ok \"{content}\"");
}
