use mtg_scenario::run_scenario_file;
use std::fs;
use std::path::PathBuf;

#[test]
fn run_all_scenarios() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let scenarios_dir = manifest_dir.join("../../tests/scenarios");

    assert!(
        scenarios_dir.exists(),
        "Scenarios directory {:?} must exist",
        scenarios_dir
    );

    let mut scenario_files: Vec<PathBuf> = fs::read_dir(&scenarios_dir)
        .expect("read scenarios directory")
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            if path.extension().is_some_and(|ext| ext == "scenario") {
                Some(path)
            } else {
                None
            }
        })
        .collect();

    scenario_files.sort();
    assert!(
        !scenario_files.is_empty(),
        "Must have scenario files to run in {:?}",
        scenarios_dir
    );

    let mut failures = Vec::new();
    for path in scenario_files {
        let file_name = path.file_name().unwrap().to_string_lossy().to_string();
        println!("Running scenario: {file_name}");
        if let Err(err) = run_scenario_file(&path) {
            failures.push(format!("Scenario {file_name} failed: {err}"));
        }
    }
    assert!(
        failures.is_empty(),
        "{}",
        failures.join(
            "
"
        )
    );
}
