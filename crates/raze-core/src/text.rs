//! Name normalisation used by the matcher. Kept deliberately small and predictable.

/// Words that say nothing about *which* app something belongs to.
const NOISE: &[&str] = &[
    "the",
    "and",
    "for",
    "inc",
    "llc",
    "ltd",
    "gmbh",
    "corp",
    "corporation",
    "co",
    "company",
    "software",
    "technologies",
    "technology",
    "systems",
    "studio",
    "studios",
    "app",
    "application",
    "x64",
    "x86",
    "64",
    "32",
    "bit",
    "64bit",
    "32bit",
    "win",
    "win64",
    "win32",
    "windows",
    "edition",
    "version",
    "setup",
    "installer",
    "update",
    "free",
    "pro",
    "en",
    "us",
];

/// Lowercase alphanumeric tokens with noise words, version numbers and very short words removed.
///
/// `"Mozilla Firefox (x64 en-US) 128.0.3"` -> `["mozilla", "firefox"]`
pub fn tokens(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in s.split(|c: char| !c.is_alphanumeric()) {
        if raw.is_empty() {
            continue;
        }
        let t = raw.to_lowercase();
        if t.len() < 2 || t.chars().all(|c| c.is_ascii_digit()) || NOISE.contains(&t.as_str()) {
            continue;
        }
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

/// Collapse a name to the form most vendors use for folder names: alphanumerics only, lowercase.
///
/// `"Notepad++"` -> `"notepad"`, `"VLC media player"` -> `"vlcmediaplayer"`.
pub fn squash(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Strip a trailing version or architecture suffix from a display name.
///
/// `"7-Zip 24.08 (x64)"` -> `"7-Zip"`
pub fn base_name(display_name: &str) -> String {
    let mut words: Vec<&str> = display_name.split_whitespace().collect();
    while let Some(last) = words.last() {
        let l = last
            .trim_matches(|c| c == '(' || c == ')')
            .to_ascii_lowercase();
        let versionish = l
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit() || c == 'v')
            && l.chars().any(|c| c.is_ascii_digit())
            && l.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
        // Any trailing parenthetical: "(User)", "(Machine)", "(64-bit)", "(en-US)".
        let parenthetical = last.starts_with('(') && last.ends_with(')');
        let archish = parenthetical
            || matches!(
                l.as_str(),
                "x64" | "x86" | "64-bit" | "32-bit" | "arm64" | "(x64)" | "(x86)"
            );
        if words.len() > 1 && (versionish || archish) {
            words.pop();
        } else {
            break;
        }
    }
    words.join(" ")
}

/// Fraction of `needle` tokens that appear in `hay` tokens, 0.0..=1.0.
pub fn token_overlap(needle: &[String], hay: &[String]) -> f32 {
    if needle.is_empty() {
        return 0.0;
    }
    let hits = needle.iter().filter(|t| hay.contains(t)).count();
    hits as f32 / needle.len() as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_drop_noise_and_versions() {
        assert_eq!(
            tokens("Mozilla Firefox (x64 en-US) 128.0.3"),
            ["mozilla", "firefox"]
        );
        assert_eq!(tokens("JetBrains Toolbox App"), ["jetbrains", "toolbox"]);
    }

    #[test]
    fn squash_keeps_alnum() {
        assert_eq!(squash("Notepad++"), "notepad");
        assert_eq!(squash("VLC media player"), "vlcmediaplayer");
    }

    #[test]
    fn base_name_strips_suffixes() {
        assert_eq!(base_name("7-Zip 24.08 (x64)"), "7-Zip");
        assert_eq!(base_name("Git version 2.50.0"), "Git version");
        assert_eq!(base_name("Python 3.12.4 (64-bit)"), "Python");
        assert_eq!(base_name("Steam"), "Steam");
        assert_eq!(base_name("Antigravity IDE (User)"), "Antigravity IDE");
    }

    #[test]
    fn overlap() {
        let a = tokens("Visual Studio Code");
        let b = tokens("Microsoft VS Code");
        assert!(token_overlap(&a, &b) > 0.0 && token_overlap(&a, &b) < 1.0);
    }
}
