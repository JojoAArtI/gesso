//! App search ranking.

/// How well `name` matches `query`, higher is better. None means it doesn't.
pub fn score(query: &str, name: &str) -> Option<u32> {
    let query = query.trim().to_lowercase();
    let name = name.to_lowercase();
    if query.is_empty() {
        return Some(0);
    }
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let initials: String = words.iter().filter_map(|w| w.chars().next()).collect();

    // Shorter names win ties: "Code" before "Code Runner" for "code".
    let tidy = 50u32.saturating_sub(name.chars().count() as u32);
    let base = if name == query {
        1000
    } else if name.starts_with(&query) {
        800
    } else if words.iter().any(|w| w.starts_with(&query)) {
        600
    } else if query.chars().count() > 1 && initials.starts_with(&query) {
        500
    } else if name.contains(&query) {
        400
    } else if query.chars().count() > 2 && is_subsequence(&query, &name) {
        100
    } else {
        return None;
    };
    Some(base + tidy)
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut rest = haystack.chars();
    needle.chars().filter(|c| !c.is_whitespace()).all(|c| rest.any(|h| h == c))
}

#[cfg(test)]
mod tests {
    use super::score;

    fn best<'a>(query: &str, names: &[&'a str]) -> Vec<&'a str> {
        let mut hits: Vec<_> = names.iter().filter_map(|n| Some((score(query, n)?, *n))).collect();
        hits.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        hits.into_iter().map(|(_, n)| n).collect()
    }

    #[test]
    fn ranks_like_a_person_expects() {
        let apps = ["Visual Studio Code", "Code Runner", "Barcode Maker", "Calculator", "Code"];
        assert_eq!(best("code", &apps), ["Code", "Code Runner", "Visual Studio Code", "Barcode Maker"]);
        assert_eq!(best("vsc", &apps), ["Visual Studio Code"]);
        assert_eq!(best("clcltr", &apps), ["Calculator"]);
        assert!(best("zzz", &apps).is_empty());
        assert_eq!(best("  ", &apps).len(), apps.len());
    }

    #[test]
    fn handles_other_scripts() {
        assert!(score("блок", "Блокнот").is_some());
        assert!(score("計", "計算機").is_some());
    }
}
