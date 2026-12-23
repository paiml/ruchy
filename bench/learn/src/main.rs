//! `ruchy-learn tasks <how many> <folder>` writes tasks as programs.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let ["tasks", many, folder] = args[..] else {
        return Err("usage: ruchy-learn tasks <how many> <folder>".into());
    };
    std::fs::create_dir_all(folder)?;
    for number in 0..many.parse()? {
        let task = ruchy_learn::task(1, number, false);
        let name = format!("{folder}/{number:04}-{}.ruchy", task.kernel);
        std::fs::write(name, task.text)?;
    }
    Ok(())
}
