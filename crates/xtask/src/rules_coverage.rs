//! Rules coverage report and manifest verification.

use crate::rules::natural_sort_key;
use anyhow::{Result, anyhow, bail};
use regex::Regex;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

static RULE_SUBRULE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^(\d{3}\.\d+[a-z]{0,2})\.?\s"#).unwrap());

static MANIFEST_SECTION_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^\[(\w+)\]"#).unwrap());

static MANIFEST_ENTRY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^"([^"]+)"\s*=\s*"([^"]+)""#).unwrap());

#[derive(Debug, Clone, Serialize)]
pub struct SectionCoverage {
    pub section: String,
    pub tested: usize,
    pub pending: usize,
    pub untested: usize,
    pub definition: usize,
    pub out_of_scope: usize,
    pub total: usize,
    pub percent_done: f64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub untested_rules: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pending_rules: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RulesCoverageReport {
    pub total_rules: usize,
    pub tested: usize,
    pub pending: usize,
    pub untested: usize,
    pub definition: usize,
    pub out_of_scope: usize,
    pub percent_done: f64,
    pub sections: Vec<SectionCoverage>,
}

/// Finds the newest MagicCompRules-*.txt file in docs/rules/.
pub fn find_local_rules_text(repo_root: &Path) -> Option<PathBuf> {
    let rules_dir = repo_root.join("docs/rules");
    if !rules_dir.exists() {
        return None;
    }
    let mut files = Vec::new();
    if let Ok(entries) = fs::read_dir(&rules_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("MagicCompRules-") && name.ends_with(".txt") {
                files.push((name, entry.path()));
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files.pop().map(|(_, p)| p)
}

/// Extracts all subrule numbers (e.g. 100.1, 100.1a) from a rules text file.
pub fn extract_rules_from_text(path: &Path) -> Result<BTreeSet<String>> {
    let bytes = fs::read(path)?;
    let raw = String::from_utf8_lossy(&bytes);
    let text = raw.strip_prefix('\u{feff}').unwrap_or(&raw);

    let mut rules = BTreeSet::new();
    let mut seen_subrules = false;

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed == "Glossary" {
            if seen_subrules {
                break;
            } else {
                rules.clear();
                continue;
            }
        }

        if let Some(caps) = RULE_SUBRULE_RE.captures(line) {
            seen_subrules = true;
            rules.insert(caps.get(1).unwrap().as_str().to_string());
        }
    }

    Ok(rules)
}

/// Parses the manifest.toml file into a map of rule -> (section, status_string).
pub fn parse_manifest(manifest_path: &Path) -> Result<BTreeMap<String, (String, String)>> {
    let content = fs::read_to_string(manifest_path)
        .map_err(|e| anyhow!("Failed to read {}: {e}", manifest_path.display()))?;

    let mut current_sec = String::new();
    let mut map = BTreeMap::new();

    for (line_idx, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        if let Some(caps) = MANIFEST_SECTION_RE.captures(trimmed) {
            current_sec = caps.get(1).unwrap().as_str().to_string();
            continue;
        }

        if let Some(caps) = MANIFEST_ENTRY_RE.captures(trimmed) {
            let rule = caps.get(1).unwrap().as_str().to_string();
            let status = caps.get(2).unwrap().as_str().to_string();
            if current_sec.is_empty() {
                bail!(
                    "Line {}: Rule '{rule}' before any section header",
                    line_idx + 1
                );
            }
            map.insert(rule, (current_sec.clone(), status));
            continue;
        }

        bail!(
            "Line {}: Unrecognized line in manifest: '{trimmed}'",
            line_idx + 1
        );
    }

    Ok(map)
}

/// Collects tested and pending rule numbers from all .rules files in tests/rules/.
pub fn collect_test_statuses(rules_dir: &Path) -> Result<(BTreeSet<String>, BTreeSet<String>)> {
    let mut tested = BTreeSet::new();
    let mut pending = BTreeSet::new();

    let mut files = Vec::new();
    collect_files_recursive(rules_dir, &mut files)?;

    for file_path in files {
        let content = fs::read_to_string(&file_path)?;
        let mut file_rules = Vec::new();
        let mut has_pending = false;

        for line in content.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("rule ") {
                for r in rest.split_whitespace() {
                    file_rules.push(r.to_string());
                }
            }
            if trimmed.starts_with("pending ") {
                has_pending = true;
            }
        }

        for r in file_rules {
            if has_pending {
                pending.insert(r);
            } else {
                tested.insert(r);
            }
        }
    }

    Ok((tested, pending))
}

fn collect_files_recursive(dir: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_files_recursive(&path, files)?;
        } else if path.extension().is_some_and(|ext| ext == "rules") {
            files.push(path);
        }
    }
    Ok(())
}

/// Runs cargo xtask rules-coverage.
pub fn run_rules_coverage(
    repo_root: &Path,
    section_filter: Option<&str>,
    json_path: Option<&Path>,
    fix: bool,
) -> Result<()> {
    let rules_text_path = match find_local_rules_text(repo_root) {
        Some(p) => p,
        None => {
            println!(
                "Local Comprehensive Rules text not found in docs/rules/. Skipping rules-coverage check."
            );
            return Ok(());
        }
    };

    println!(
        "Reading local rules text: {}...",
        rules_text_path.file_name().unwrap().to_string_lossy()
    );
    let rules_in_text = extract_rules_from_text(&rules_text_path)?;

    let manifest_path = repo_root.join("tests/rules/manifest.toml");
    if !manifest_path.exists() {
        bail!("Manifest file {:?} does not exist", manifest_path);
    }
    let mut manifest = parse_manifest(&manifest_path)?;

    // 1. Verify numbers in rules text vs manifest
    let mut missing_in_manifest = Vec::new();
    for r in &rules_in_text {
        if !manifest.contains_key(r) {
            missing_in_manifest.push(r.clone());
        }
    }

    let mut extra_in_manifest = Vec::new();
    for r in manifest.keys() {
        if !rules_in_text.contains(r) {
            extra_in_manifest.push(r.clone());
        }
    }

    if !missing_in_manifest.is_empty() || !extra_in_manifest.is_empty() {
        bail!(
            "Rules manifest mismatch against rules text:\n  Missing in manifest ({}): {:?}\n  Extra in manifest ({}): {:?}",
            missing_in_manifest.len(),
            missing_in_manifest,
            extra_in_manifest.len(),
            extra_in_manifest
        );
    }

    // 2. Collect tested and pending rules from .rules files
    let rules_dir = repo_root.join("tests/rules");
    let (tested_rules, pending_rules) = collect_test_statuses(&rules_dir)?;

    // 3. Compare manifest status vs test files
    let mut discrepancies = Vec::new();
    for (rule, (_sec, status)) in &manifest {
        let is_tested = tested_rules.contains(rule);
        let is_pending = pending_rules.contains(rule);

        let actual_status = if is_pending {
            "pending"
        } else if is_tested {
            "tested"
        } else if status == "tested" || status == "pending" {
            "untested"
        } else {
            status.as_str()
        };

        if actual_status != status.as_str() {
            discrepancies.push((rule.clone(), status.clone(), actual_status.to_string()));
        }
    }

    if !discrepancies.is_empty() {
        if fix {
            println!(
                "Fixing {} status discrepancy(ies) in manifest.toml...",
                discrepancies.len()
            );
            for (rule, _old, new_st) in &discrepancies {
                if let Some(entry) = manifest.get_mut(rule) {
                    entry.1 = new_st.clone();
                }
            }
            write_manifest(&manifest_path, &manifest)?;
            println!("Updated {}.", manifest_path.display());
        } else {
            let mut msgs = Vec::new();
            for (r, old, new_st) in &discrepancies {
                msgs.push(format!(
                    "  Rule {r}: manifest says '{old}', but tests show '{new_st}'"
                ));
            }
            bail!(
                "Manifest status does not match test files ({} rule(s)):\n{}\nRun 'cargo xtask rules-coverage --fix' to update manifest.toml",
                discrepancies.len(),
                msgs.join("\n")
            );
        }
    }

    // 4. Compute coverage report
    let mut by_section: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for (rule, (sec, status)) in &manifest {
        by_section
            .entry(sec.clone())
            .or_default()
            .push((rule.clone(), status.clone()));
    }

    let mut section_reports = Vec::new();
    let mut total_tested = 0;
    let mut total_pending = 0;
    let mut total_untested = 0;
    let mut total_definition = 0;
    let mut total_out_of_scope = 0;

    for (sec, entries) in by_section {
        let mut sec_tested = 0;
        let mut sec_pending = 0;
        let mut sec_untested = 0;
        let mut sec_def = 0;
        let mut sec_oos = 0;
        let mut untested_rules = Vec::new();
        let mut pending_rules = Vec::new();

        for (r, st) in entries {
            if st == "tested" {
                sec_tested += 1;
            } else if st == "pending" {
                sec_pending += 1;
                pending_rules.push(r);
            } else if st == "untested" {
                sec_untested += 1;
                untested_rules.push(r);
            } else if st == "definition" {
                sec_def += 1;
            } else if st.starts_with("out-of-scope") {
                sec_oos += 1;
            } else {
                sec_untested += 1;
                untested_rules.push(r);
            }
        }

        let sec_total = sec_tested + sec_pending + sec_untested + sec_def + sec_oos;
        let denominator = sec_tested + sec_pending + sec_untested;
        let percent_done = if denominator > 0 {
            (sec_tested as f64 / denominator as f64) * 100.0
        } else {
            0.0
        };

        total_tested += sec_tested;
        total_pending += sec_pending;
        total_untested += sec_untested;
        total_definition += sec_def;
        total_out_of_scope += sec_oos;

        section_reports.push(SectionCoverage {
            section: sec,
            tested: sec_tested,
            pending: sec_pending,
            untested: sec_untested,
            definition: sec_def,
            out_of_scope: sec_oos,
            total: sec_total,
            percent_done,
            untested_rules,
            pending_rules,
        });
    }

    let overall_total =
        total_tested + total_pending + total_untested + total_definition + total_out_of_scope;
    let overall_denominator = total_tested + total_pending + total_untested;
    let overall_percent = if overall_denominator > 0 {
        (total_tested as f64 / overall_denominator as f64) * 100.0
    } else {
        0.0
    };

    let report = RulesCoverageReport {
        total_rules: overall_total,
        tested: total_tested,
        pending: total_pending,
        untested: total_untested,
        definition: total_definition,
        out_of_scope: total_out_of_scope,
        percent_done: overall_percent,
        sections: section_reports.clone(),
    };

    // Print table
    println!("\nRules Coverage Report:");
    println!(
        "{:<8} | {:>6} | {:>7} | {:>8} | {:>10} | {:>12} | {:>6}",
        "Section", "Tested", "Pending", "Untested", "Definition", "Out of Scope", "% Done"
    );
    println!(
        "{:-<8}-+-{:-<6}-+-{:-<7}-+-{:-<8}-+-{:-<10}-+-{:-<12}-+-{:-<6}",
        "", "", "", "", "", "", ""
    );

    for sec in &section_reports {
        if let Some(filter) = section_filter
            && sec.section != filter
        {
            continue;
        }
        println!(
            "{:<8} | {:>6} | {:>7} | {:>8} | {:>10} | {:>12} | {:>5.1}%",
            sec.section,
            sec.tested,
            sec.pending,
            sec.untested,
            sec.definition,
            sec.out_of_scope,
            sec.percent_done
        );
    }

    println!(
        "{:-<8}-+-{:-<6}-+-{:-<7}-+-{:-<8}-+-{:-<10}-+-{:-<12}-+-{:-<6}",
        "", "", "", "", "", "", ""
    );
    println!(
        "{:<8} | {:>6} | {:>7} | {:>8} | {:>10} | {:>12} | {:>5.1}%",
        "TOTAL",
        total_tested,
        total_pending,
        total_untested,
        total_definition,
        total_out_of_scope,
        overall_percent
    );

    // If section filter was requested, list its untested and pending rules
    if let Some(filter) = section_filter {
        if let Some(sec) = section_reports.iter().find(|s| s.section == filter) {
            println!("\nSection {} details:", sec.section);
            println!("  Tested ({}):", sec.tested);
            println!(
                "  Pending ({}): {}",
                sec.pending,
                if sec.pending_rules.is_empty() {
                    "none".to_string()
                } else {
                    sec.pending_rules.join(", ")
                }
            );
            println!(
                "  Untested ({}): {}",
                sec.untested,
                if sec.untested_rules.is_empty() {
                    "none".to_string()
                } else {
                    sec.untested_rules.join(", ")
                }
            );
        } else {
            println!("\nSection {filter} not found in manifest.");
        }
    }

    // Write JSON if requested
    if let Some(path) = json_path {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json_str = serde_json::to_string_pretty(&report)?;
        fs::write(path, json_str)?;
        println!("\nWrote coverage report JSON to {}", path.display());
    }

    Ok(())
}

fn write_manifest(path: &Path, manifest: &BTreeMap<String, (String, String)>) -> Result<()> {
    let mut by_sec: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for (rule, (sec, status)) in manifest {
        by_sec
            .entry(sec.clone())
            .or_default()
            .push((rule.clone(), status.clone()));
    }

    let mut lines = vec![
        "# Rules coverage manifest".to_string(),
        "# Generated from local Comprehensive Rules text".to_string(),
        "# Statuses: tested, pending, untested, definition, out-of-scope:<reason>".to_string(),
        String::new(),
    ];

    for (sec, mut entries) in by_sec {
        lines.push(format!("[{sec}]"));
        entries.sort_by(|a, b| natural_sort_key(&a.0).cmp(&natural_sort_key(&b.0)));
        for (r, st) in entries {
            lines.push(format!("\"{r}\" = \"{st}\""));
        }
        lines.push(String::new());
    }

    let content = lines.join("\n").trim_end().to_string() + "\n";
    fs::write(path, content)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_manifest_snippet() {
        let snippet = "\
# Header comment
[100]
\"100.1\" = \"definition\"
\"100.2\" = \"tested\"
\"100.3\" = \"out-of-scope:physical-only\"

[101]
\"101.1\" = \"untested\"
";
        let temp = tempfile::NamedTempFile::new().unwrap();
        fs::write(temp.path(), snippet).unwrap();

        let parsed = parse_manifest(temp.path()).unwrap();
        assert_eq!(parsed.len(), 4);
        assert_eq!(parsed.get("100.1").unwrap().1, "definition");
        assert_eq!(parsed.get("100.2").unwrap().1, "tested");
        assert_eq!(parsed.get("100.3").unwrap().1, "out-of-scope:physical-only");
        assert_eq!(parsed.get("101.1").unwrap().1, "untested");
    }

    #[test]
    fn test_extract_rules_from_synthetic_text() {
        let text = "\
100. General
100.1. A synthetic rule.
100.1a A subrule.
100.2. Another synthetic rule.
Glossary
Some glossary term
";
        let temp = tempfile::NamedTempFile::new().unwrap();
        fs::write(temp.path(), text).unwrap();

        let rules = extract_rules_from_text(temp.path()).unwrap();
        assert_eq!(rules.len(), 3);
        assert!(rules.contains("100.1"));
        assert!(rules.contains("100.1a"));
        assert!(rules.contains("100.2"));
    }
}
