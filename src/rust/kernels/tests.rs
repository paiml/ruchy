//! The text of the kernels: which of them a program gets. What they compute
//! is held against the aprender crates in `../../aprender/compare.rs`.

/// A program that calls no built-in of aprender is written without looking for
/// kernels. None of those here would have been given one.
#[test]
fn no_other_built_in_needs_a_kernel() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for (folder, each) in [
        ("corpus", 1),
        ("tests/data", 1),
        ("bench/r4", 1),
        ("examples/wasm", 40),
    ] {
        if folder == "examples/wasm" && crate::tests::in_package() {
            continue;
        }
        let entries = std::fs::read_dir(root.join(folder)).expect("a folder");
        let mut all: Vec<_> = entries.map(|e| e.expect("an entry").path()).collect();
        all.retain(|p| p.extension().is_some_and(|e| e == "ruchy"));
        all.sort();
        files.extend(all.into_iter().step_by(each));
    }
    let (mut with, mut without) = (0, 0);
    for file in files {
        let src = std::fs::read_to_string(&file).expect("a program");
        let Ok(prog) = crate::parse::parse(&src) else {
            continue;
        };
        let Ok(checked) = crate::check::check(&prog) else {
            continue;
        };
        let module = crate::lower::lower(&checked);
        let Ok(text) = crate::rust::emit(&module, "p") else {
            continue;
        };
        let calls = |f| crate::rust::recursion::runs(f).any(super::calls_aprender);
        if module.fns.iter().any(calls) {
            with += 1;
        } else {
            without += 1;
            assert_eq!(super::needed(&text), "", "{}", file.display());
        }
    }
    let least = [100, 20][usize::from(crate::tests::in_package())];
    assert!(with > 5 && without > least, "{with} and {without}");
}

/// A kernel comes with what it uses, once, and nothing else.
#[test]
fn a_program_gets_the_kernels_it_uses() {
    let names = |body: &str| -> Vec<String> {
        super::needed(body)
            .split("\n\n")
            .filter_map(super::mark)
            .collect()
    };
    assert!(names("let r1 = f0(rt)?;").is_empty());
    let words = r#"mysquare(1); square_of(2); print("Floats, square: own")"#;
    assert_eq!(names(words), [""; 0]);
    let mut solve = names("match lu_solve_f32(&r1, &r2, r3)? {");
    solve.sort();
    assert_eq!(
        solve,
        [
            "Given",
            "Lu",
            "lu_factor_f32(",
            "lu_solve_f32(",
            "own(",
            "room(",
            "square("
        ]
    );
}
