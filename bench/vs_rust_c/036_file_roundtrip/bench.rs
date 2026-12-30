use std::fs;

fn main() {
    let path = "/tmp/ruchy_vrc_036_roundtrip.txt";
    fs::write(path, "alpha:10,beta:20,gamma:30").expect("write");
    let content = fs::read_to_string(path).expect("read");
    fs::remove_file(path).expect("remove");
    println!("Ok \"{content}\"");
}
