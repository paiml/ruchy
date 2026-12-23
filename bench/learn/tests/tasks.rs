//! Every task is a program that runs, and no two are the same.

fn module(text: &str) -> Result<ruchy::ir::Module, String> {
    let ast = ruchy::parse::parse(text).map_err(|e| e.to_string())?;
    let typed = ruchy::check::check(&ast).map_err(|e| e.to_string())?;
    Ok(ruchy::lower::lower(&typed))
}

#[test]
fn every_task_is_a_program() {
    let mut wrong = Vec::new();
    for number in 0..500 {
        let task = ruchy_learn::task(1, number, false);
        if let Err(e) = module(&task.text) {
            wrong.push(format!("{number} {}: {e}\n{}", task.kernel, task.text));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong, such as\n{}",
        wrong.len(),
        wrong[0]
    );
}

#[test]
fn one_call_of_each_kernel_gives_a_number() {
    for number in 0..50 {
        let task = ruchy_learn::task(1, number, true);
        let module = module(&task.text).unwrap_or_else(|e| panic!("{e}\n{}", task.text));
        let printed = ruchy::vm::run(&module).unwrap_or_else(|e| panic!("{e:?}\n{}", task.text));
        let x: f64 = printed.trim().parse().expect("a number");
        assert!(x.is_finite(), "{x}\n{}", task.text);
    }
}

#[test]
fn few_tasks_are_the_same() {
    let all: std::collections::HashSet<String> = (0..500)
        .map(|n| ruchy_learn::task(1, n, false).text)
        .collect();
    assert!(all.len() >= 400, "{} different ones", all.len());
}
