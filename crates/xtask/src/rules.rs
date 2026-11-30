//! Rules parsing, diffing, and fetching.

use regex::Regex;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

static LINK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"https://media\.wizards\.com/[^"'<>]*?MagicCompRules(?:%20|[ _\-])?(\d{8})\.txt"#)
        .expect("invalid link regex")
});

static RULE_START_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:(\d{3}\.\d+[a-z]?)\.?\s|(\d{3})\.\s)").expect("invalid rule start regex")
});

static SORT_KEY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d+)(?:\.(\d+)([a-z]?))?").expect("invalid sort key regex"));

/// Computes a natural sort key for a rule number (e.g. "100", "100.1", "100.1a", "100.10").
pub fn natural_sort_key(s: &str) -> (u32, Option<u32>, Option<char>, String) {
    if let Some(caps) = SORT_KEY_RE.captures(s) {
        let section: u32 = caps
            .get(1)
            .and_then(|m| m.as_str().parse().ok())
            .unwrap_or(0);
        let subrule: Option<u32> = caps.get(2).and_then(|m| m.as_str().parse().ok());
        let letter: Option<char> = caps.get(3).and_then(|m| m.as_str().chars().next());
        (section, subrule, letter, s.to_string())
    } else {
        (u32::MAX, None, None, s.to_string())
    }
}

/// Finds all rules download links and their dates from HTML text.
pub fn find_rule_links(html: &str) -> Vec<(String, String)> {
    let mut links = Vec::new();
    for caps in LINK_RE.captures_iter(html) {
        let raw_url = caps.get(0).map_or("", |m| m.as_str());
        let date = caps.get(1).map_or("", |m| m.as_str()).to_string();
        let encoded_url = raw_url.replace(' ', "%20");
        links.push((date, encoded_url));
    }
    links.sort_by(|a, b| a.0.cmp(&b.0));
    links
}

/// Parses rules text bytes into a mapping of rule number to body SHA-256 hash.
pub fn parse_rules(bytes: &[u8]) -> BTreeMap<String, String> {
    let raw_text = String::from_utf8_lossy(bytes);
    let text = raw_text.strip_prefix('\u{feff}').unwrap_or(&raw_text);

    let mut rules: BTreeMap<String, String> = BTreeMap::new();
    let mut current_rule: Option<String> = None;
    let mut current_body_lines: Vec<String> = Vec::new();
    let mut seen_subrules = false;

    let flush = |rules: &mut BTreeMap<String, String>, rule: Option<String>, lines: &[String]| {
        if let Some(r) = rule {
            rules.entry(r).or_insert_with(|| {
                let normalized = lines.join("\n").trim().to_string();
                let mut hasher = Sha256::new();
                hasher.update(normalized.as_bytes());
                let result = hasher.finalize();
                result.iter().map(|b| format!("{b:02x}")).collect()
            });
        }
    };

    for line in text.lines() {
        let trimmed = line.trim();

        if trimmed == "Glossary" {
            if seen_subrules {
                // End of numbered rules; stop before glossary
                break;
            } else {
                // Table of contents ended; discard TOC headings
                current_rule = None;
                current_body_lines.clear();
                rules.clear();
                continue;
            }
        }

        if let Some(caps) = RULE_START_RE.captures(line) {
            let rule_num = if let Some(m) = caps.get(1) {
                seen_subrules = true;
                m.as_str().to_string()
            } else if let Some(m) = caps.get(2) {
                m.as_str().to_string()
            } else {
                unreachable!()
            };

            flush(&mut rules, current_rule.take(), &current_body_lines);
            current_body_lines.clear();
            current_rule = Some(rule_num);
            current_body_lines.push(line.to_string());
        } else if current_rule.is_some() {
            current_body_lines.push(line.to_string());
        }
    }

    flush(&mut rules, current_rule.take(), &current_body_lines);
    rules
}

#[derive(Debug, PartialEq, Eq)]
pub struct DiffResult {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<String>,
    pub unchanged: Vec<String>,
}

/// Compares two parsed rule maps and returns added, removed, changed, and unchanged rule numbers.
pub fn diff_rules(
    old_rules: &BTreeMap<String, String>,
    new_rules: &BTreeMap<String, String>,
) -> DiffResult {
    let mut added = Vec::new();
    let mut removed = Vec::new();
    let mut changed = Vec::new();
    let mut unchanged = Vec::new();

    for (rule, new_hash) in new_rules {
        match old_rules.get(rule) {
            None => added.push(rule.clone()),
            Some(old_hash) => {
                if old_hash != new_hash {
                    changed.push(rule.clone());
                } else {
                    unchanged.push(rule.clone());
                }
            }
        }
    }

    for rule in old_rules.keys() {
        if !new_rules.contains_key(rule) {
            removed.push(rule.clone());
        }
    }

    added.sort_by_key(|a| natural_sort_key(a));
    removed.sort_by_key(|a| natural_sort_key(a));
    changed.sort_by_key(|a| natural_sort_key(a));
    unchanged.sort_by_key(|a| natural_sort_key(a));

    DiffResult {
        added,
        removed,
        changed,
        unchanged,
    }
}

/// Prints diff report.
pub fn print_diff_report(result: &DiffResult) {
    println!("Added ({}):", result.added.len());
    for r in &result.added {
        println!("  {r}");
    }
    println!("Removed ({}):", result.removed.len());
    for r in &result.removed {
        println!("  {r}");
    }
    println!("Changed ({}):", result.changed.len());
    for r in &result.changed {
        println!("  {r}");
    }
}

/// Diffs two local rules files and prints the report.
pub fn run_rules_diff(old_path: &Path, new_path: &Path) -> anyhow::Result<DiffResult> {
    let old_bytes = std::fs::read(old_path)?;
    let new_bytes = std::fs::read(new_path)?;

    let old_rules = parse_rules(&old_bytes);
    let new_rules = parse_rules(&new_bytes);

    let result = diff_rules(&old_rules, &new_rules);
    print_diff_report(&result);
    Ok(result)
}

/// Discovers and updates rules text or processes the given URL.
pub fn run_rules_update(root: &Path, opt_url: Option<&str>) -> anyhow::Result<()> {
    let rules_dir = root.join("docs").join("rules");
    std::fs::create_dir_all(&rules_dir)?;

    let (date, url) = if let Some(url) = opt_url {
        let date = LINK_RE
            .captures(url)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_string())
            .unwrap_or_else(|| "custom".to_string());
        (date, url.to_string())
    } else {
        println!("Checking https://magic.wizards.com/en/rules for latest rules link...");
        let response = ureq::get("https://magic.wizards.com/en/rules")
            .header("User-Agent", "mtgsim-xtask")
            .call()?;
        let mut body = String::new();
        let mut reader = response.into_body().into_reader();
        std::io::Read::read_to_string(&mut reader, &mut body)?;

        let links = find_rule_links(&body);
        if links.is_empty() {
            anyhow::bail!(
                "No MagicCompRules download link found on https://magic.wizards.com/en/rules. Provide one with --url <link>."
            );
        }

        // Greatest date
        links.last().cloned().expect("non-empty links")
    };

    let filename = format!("MagicCompRules-{date}.txt");
    let target_path = rules_dir.join(&filename);

    if target_path.exists() {
        println!(
            "Local copy {} is already the newest.",
            target_path.display()
        );
        return Ok(());
    }

    println!("Downloading {url} to {}...", target_path.display());
    let dl_response = ureq::get(&url)
        .header("User-Agent", "mtgsim-xtask")
        .call()?;
    let mut dl_bytes = Vec::new();
    let mut reader = dl_response.into_body().into_reader();
    std::io::Read::read_to_end(&mut reader, &mut dl_bytes)?;

    // Refuse a download that is not a rules document, such as an error page.
    if parse_rules(&dl_bytes).is_empty() {
        anyhow::bail!("The download from {url} contains no numbered rules. Nothing was saved.");
    }

    std::fs::write(&target_path, &dl_bytes)?;
    println!("Downloaded {} successfully.", target_path.display());

    // Find newest earlier MagicCompRules-*.txt
    let mut earlier_files: Vec<(String, PathBuf)> = Vec::new();
    for entry in std::fs::read_dir(&rules_dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("MagicCompRules-")
            && name.ends_with(".txt")
            && name != filename
            && let Some(file_date) = name
                .strip_prefix("MagicCompRules-")
                .and_then(|s| s.strip_suffix(".txt"))
                .filter(|fd| *fd < date.as_str())
        {
            earlier_files.push((file_date.to_string(), entry.path()));
        }
    }

    earlier_files.sort_by(|a, b| a.0.cmp(&b.0));
    if let Some((_, earlier_path)) = earlier_files.last() {
        println!(
            "\nDiff against previous rules ({}):",
            earlier_path.display()
        );
        let _ = run_rules_diff(earlier_path, &target_path)?;
    }

    // Check against manifest.toml
    let manifest_path = root.join("tests/rules/manifest.toml");
    if manifest_path.exists()
        && let Ok(manifest) = crate::rules_coverage::parse_manifest(&manifest_path)
    {
        let new_subrules = crate::rules_coverage::extract_rules_from_text(&target_path)?;
        let manifest_rules: std::collections::BTreeSet<_> = manifest.keys().cloned().collect();
        let added_to_manifest: Vec<_> = new_subrules.difference(&manifest_rules).cloned().collect();
        let removed_from_manifest: Vec<_> =
            manifest_rules.difference(&new_subrules).cloned().collect();

        println!("\nManifest comparison against new rules:");
        if added_to_manifest.is_empty() && removed_from_manifest.is_empty() {
            println!("  No rule numbers added or removed from manifest.");
        } else {
            if !added_to_manifest.is_empty() {
                println!(
                    "  Rule numbers added in new rules (not in manifest): {:?}",
                    added_to_manifest
                );
            }
            if !removed_from_manifest.is_empty() {
                println!(
                    "  Rule numbers in manifest but removed in new rules: {:?}",
                    removed_from_manifest
                );
            }
        }
    }

    Ok(())
}

/// Runs .rules test files against the scenario engine.
pub fn run_rules_test(repo_root: &Path, prefix: Option<&str>) -> anyhow::Result<()> {
    let rules_dir = repo_root.join("tests/rules");
    if !rules_dir.exists() {
        anyhow::bail!("Rules directory {:?} does not exist", rules_dir);
    }
    let res = mtg_scenario::run_rules_suite(&rules_dir, prefix)?;
    println!(
        "Rules test summary: {} file(s) run, {} passed, {} pending, {} failed",
        res.files_run, res.passed, res.pending, res.failed
    );
    if res.failed > 0 {
        for fail in &res.failures {
            eprintln!("\n{fail}");
        }
        anyhow::bail!("{} test(s) failed in rules test suite", res.failed);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_link_search_html_snippet() {
        let html = r#"
            <div>
                <a href="https://media.wizards.com/2026/downloads/MagicCompRules 20260901.txt">Sep</a>
                <a href="https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt">Nov</a>
                <a href="https://media.wizards.com/2026/downloads/MagicCompRules-20261015.txt">Oct</a>
            </div>
        "#;
        let links = find_rule_links(html);
        assert_eq!(links.len(), 3);
        assert_eq!(links[0].0, "20260901");
        assert_eq!(
            links[0].1,
            "https://media.wizards.com/2026/downloads/MagicCompRules%2020260901.txt"
        );
        assert_eq!(links[1].0, "20261015");
        assert_eq!(links[2].0, "20261106");
    }

    #[test]
    fn test_parse_and_diff_synthetic_rules() {
        let old_content = "\
100. Synthetic section
100.1. A synthetic rule that will change.
100.1a A subrule that stays unchanged.
100.2. A rule that will be removed.
101. Second synthetic section
";

        let new_content_crlf_bom = "\u{feff}100. Synthetic section\r\n\
100.1. A synthetic rule that has been altered.\r\n\
100.1a A subrule that stays unchanged.\r\n\
100.3. A newly added synthetic rule.\r\n\
101. Second synthetic section\r\n";

        let old_rules = parse_rules(old_content.as_bytes());
        let new_rules = parse_rules(new_content_crlf_bom.as_bytes());

        let diff = diff_rules(&old_rules, &new_rules);

        assert_eq!(diff.added, vec!["100.3"]);
        assert_eq!(diff.removed, vec!["100.2"]);
        assert_eq!(diff.changed, vec!["100.1"]);
        assert!(diff.unchanged.contains(&"100.1a".to_string()));
        assert!(diff.unchanged.contains(&"100".to_string()));
        assert!(diff.unchanged.contains(&"101".to_string()));
    }

    #[test]
    fn test_natural_sort_order() {
        let mut list = vec![
            "100.10".to_string(),
            "100.1".to_string(),
            "100".to_string(),
            "100.2".to_string(),
            "100.1b".to_string(),
            "100.1a".to_string(),
            "101".to_string(),
        ];
        list.sort_by_key(|a| natural_sort_key(a));
        assert_eq!(
            list,
            vec!["100", "100.1", "100.1a", "100.1b", "100.2", "100.10", "101"]
        );
    }
}
