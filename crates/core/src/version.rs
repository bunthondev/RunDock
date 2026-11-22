use semver::Version;
use std::cmp::Ordering;

/// Normalizes a version string by trimming whitespace and a leading `v`.
pub fn normalize(raw: &str) -> String {
    raw.trim().trim_start_matches(['v', 'V']).to_string()
}

/// Parses a lenient version string (`"22"`, `"3.12"`, `"8.4.12"`, `"17.12.0"`) into semver.
pub fn parse_lenient(raw: &str) -> Option<Version> {
    let cleaned = normalize(raw);
    if let Ok(v) = Version::parse(&cleaned) {
        return Some(v);
    }
    let parts: Vec<&str> = cleaned.split('.').collect();
    match parts.as_slice() {
        [maj] => Version::parse(&format!("{maj}.0.0")).ok(),
        [maj, min] => Version::parse(&format!("{maj}.{min}.0")).ok(),
        _ => None,
    }
}

/// Compare two version strings descending (newest first).
pub fn compare_desc(a: &str, b: &str) -> Ordering {
    match (parse_lenient(a), parse_lenient(b)) {
        (Some(va), Some(vb)) => vb.cmp(&va),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => b.cmp(a),
    }
}

/// Checks if `candidate` matches a user-supplied `query`:
/// - `"latest"` matches any stable candidate (caller picks highest).
/// - `"22"` matches `"22.14.0"`, `"22.0.1"`.
/// - `"3.12"` matches `"3.12.16"`.
/// - `"8.4.12"` matches `"8.4.12"`.
pub fn matches_query(candidate: &str, query: &str) -> bool {
    let c = normalize(candidate);
    let q = normalize(query);
    if q.is_empty() || q.eq_ignore_ascii_case("latest") {
        return true;
    }
    if c == q {
        return true;
    }
    c.starts_with(&format!("{q}."))
}

/// Pick the highest matching version from a list of version strings.
pub fn resolve_best<'a>(candidates: &'a [String], query: &str) -> Option<&'a str> {
    let q = normalize(query);
    let mut matching: Vec<&String> = candidates
        .iter()
        .filter(|c| matches_query(c, &q))
        .collect();
    matching.sort_by(|a, b| compare_desc(a, b));
    matching.first().map(|s| s.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_best() {
        let versions = vec![
            "20.18.0".to_string(),
            "22.11.0".to_string(),
            "22.14.1".to_string(),
            "22.2.0".to_string(),
        ];
        assert_eq!(resolve_best(&versions, "22"), Some("22.14.1"));
        assert_eq!(resolve_best(&versions, "v22.11"), Some("22.11.0"));
        assert_eq!(resolve_best(&versions, "latest"), Some("22.14.1"));
        assert_eq!(resolve_best(&versions, "18"), None);
    }
}
