use regex::Regex;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn collect_rules_files(dir: &Path, files: &mut Vec<PathBuf>) {
    if !dir.exists() {
        return;
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_rules_files(&path, files);
            } else if path.extension().is_some_and(|ext| ext == "rules") {
                files.push(path);
            }
        }
    }
}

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

    // Verify that every rule marked 'tested' in manifest.toml has a test file naming it
    let manifest_path = rules_dir.join("manifest.toml");
    if manifest_path.exists() {
        let manifest_content = fs::read_to_string(&manifest_path).expect("read manifest.toml");
        let entry_re = Regex::new(r#"^"([^"]+)"\s*=\s*"tested""#).unwrap();
        let mut tested_in_manifest = Vec::new();
        for line in manifest_content.lines() {
            if let Some(caps) = entry_re.captures(line.trim()) {
                tested_in_manifest.push(caps.get(1).unwrap().as_str().to_string());
            }
        }

        let mut files = Vec::new();
        collect_rules_files(&rules_dir, &mut files);
        let mut named_rules = BTreeSet::new();
        for f in files {
            if let Ok(content) = fs::read_to_string(f) {
                for line in content.lines() {
                    let trimmed = line.trim();
                    if let Some(rest) = trimmed.strip_prefix("rule ") {
                        for r in rest.split_whitespace() {
                            named_rules.insert(r.to_string());
                        }
                    }
                }
            }
        }

        let mut missing = Vec::new();
        for r in tested_in_manifest {
            if !named_rules.contains(&r) {
                missing.push(r);
            }
        }

        assert!(
            missing.is_empty(),
            "Manifest marks {} rule(s) as 'tested', but no test file names them: {:?}",
            missing.len(),
            missing
        );
    }
}
