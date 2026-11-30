use std::path::PathBuf;

#[test]
fn run_all_rules() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let rules_dir = manifest_dir.join("../../tests/rules");

    assert!(
        rules_dir.exists(),
        "Rules directory {:?} must exist",
        rules_dir
    );

    let result = mtg_scenario::run_rules_suite(&rules_dir, None).expect("run rules suite");

    assert!(
        result.files_run > 0,
        "Must run at least one rules file in {:?}",
        rules_dir
    );

    println!(
        "Rules suite: {} files, {} tests passed, {} pending, {} failed",
        result.files_run, result.passed, result.pending, result.failed
    );

    assert!(
        result.failures.is_empty(),
        "{} failure(s) in rules suite:\n\n{}",
        result.failures.len(),
        result.failures.join("\n\n")
    );
}
