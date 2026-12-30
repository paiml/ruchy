fn extract_nested_team(json: &str) -> Option<&str> {
    let needle = "\"team\":\"";
    let start = json.find(needle)? + needle.len();
    let rest = &json[start..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn main() {
    let payload = r#"{"service":{"region":"us-east-1","replicas":4,"owner":{"team":"core"}}}"#;
    match extract_nested_team(payload) {
        Some(v) => println!("Ok \"{v}\""),
        None => println!("Err NotFound"),
    }
}
