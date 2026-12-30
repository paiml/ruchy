fn extract_nth_id(json: &str, target_idx: usize) -> Option<&str> {
    let needle = "\"id\":\"";
    let mut rest = json;
    for i in 0..=target_idx {
        let pos = rest.find(needle)? + needle.len();
        rest = &rest[pos..];
        let end = rest.find('"')?;
        if i == target_idx {
            return Some(&rest[..end]);
        }
        rest = &rest[end + 1..];
    }
    None
}

fn main() {
    let manifest = r#"{"jobs":[{"id":"build","ms":120},{"id":"verify","ms":85},{"id":"pack","ms":40}]}"#;
    match extract_nth_id(manifest, 1) {
        Some(v) => println!("Ok \"{v}\""),
        None => println!("Err NotFound"),
    }
}
