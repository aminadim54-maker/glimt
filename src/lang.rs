//! The words in every language. `words.tsv` has one line per text: Swedish, which the code uses, and then the others.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// In the order of the settings. English is first, because that is what a new user gets.
pub const LANGUAGES: [(&str, &str); 4] = [("en", "English"), ("sv", "Svenska"), ("de", "Deutsch"), ("es", "Español")];
const SWEDISH: usize = 1;

static CHOSEN: AtomicUsize = AtomicUsize::new(0);

// The tests run beside each other, so there each thread has a language of its own.
#[cfg(test)]
thread_local! {
    static TESTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub fn choose(language: usize) {
    CHOSEN.store(language, Ordering::Relaxed);
    #[cfg(test)]
    TESTED.set(language);
}

fn chosen() -> usize {
    #[cfg(test)]
    return TESTED.get();
    #[cfg(not(test))]
    CHOSEN.load(Ordering::Relaxed)
}

/// The text in the chosen language, or as it is if nobody has translated it.
pub fn t(text: &str) -> &str {
    let column = match chosen() {
        SWEDISH => return text,
        0 => 0,
        other => other - 1,
    };
    words().get(text).map_or(text, |line| line[column])
}

/// Whether the language writes a comma before the decimals.
pub fn comma() -> bool {
    chosen() != 0
}

/// The same for a text with a gap in it.
pub fn fill(text: &str, what: impl std::fmt::Display) -> String {
    t(text).replacen("{}", &what.to_string(), 1)
}

/// Days and months are written in capitals in the list. Only English and German keep the first one inside a sentence.
pub fn inside(text: &str) -> String {
    let small = t(text).to_lowercase();
    if matches!(chosen(), 0 | 2) { small[..1].to_uppercase() + &small[1..] } else { small }
}

fn words() -> &'static HashMap<&'static str, [&'static str; 3]> {
    static WORDS: OnceLock<HashMap<&str, [&str; 3]>> = OnceLock::new();
    WORDS.get_or_init(|| {
        let mut lines = HashMap::new();
        for line in include_str!("words.tsv").lines() {
            let line: &'static str = if line.contains("\\n") { line.replace("\\n", "\n").leak() } else { line };
            let mut parts = line.split('\t');
            if let (Some(key), Some(a), Some(b), Some(c)) = (parts.next(), parts.next(), parts.next(), parts.next()) {
                lines.insert(key, [a, b, c]);
            }
        }
        lines
    })
}

/// Texts that were drawn without being translated.
#[cfg(test)]
pub static SWEDISH_SHOWN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(vec![]);

#[cfg(test)]
pub fn look_for_swedish(text: &str) {
    // A word that some other language shares says nothing.
    if chosen() == 0 && words().contains_key(text) && !words().values().any(|line| line[0] == text) {
        SWEDISH_SHOWN.lock().unwrap().push(text.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_has_every_language() {
        for (i, line) in include_str!("words.tsv").lines().enumerate() {
            let parts: Vec<_> = line.split('\t').collect();
            assert!(parts.len() == 4 && parts.iter().all(|p| !p.is_empty() && p.matches("{}").count() == parts[0].matches("{}").count()), "line {}: {line}", i + 1);
        }
        // Texts with Swedish letters in the code that nobody has put in the list.
        let sources = [include_str!("main.rs"), include_str!("view.rs"), include_str!("note.rs"), include_str!("lock.rs"), include_str!("net.rs"), include_str!("trust.rs"), include_str!("clean.rs"), include_str!("logic.rs"), include_str!("settings.rs"), include_str!("sys.rs"), include_str!("commands.rs"), include_str!("pin.rs"), include_str!("snip.rs"), include_str!("switch.rs"), include_str!("watch.rs"), include_str!("toolbox.rs"), include_str!("mac.rs"), include_str!("mac_settings.rs"), include_str!("mac_icons.rs"), include_str!("mac_controls.rs")];
        let mut missing = vec![];
        for source in sources {
            for line in source.split("#[cfg(test)]").next().unwrap().lines().filter(|l| !l.trim_start().starts_with("//")) {
                for text in line.split('"').skip(1).step_by(2).filter(|t| t.contains(['å', 'ä', 'ö', 'Å', 'Ä', 'Ö'])) {
                    let text = text.replace("\\n", "\n");
                    if !words().contains_key(text.as_str()) && !["Fråga", "Öppnar"].contains(&text.as_str()) && !text.starts_with("Glimt – ") && !text.starts_with("Skrivrutans") && !text.contains('|') {
                        missing.push(text);
                    }
                }
            }
        }
        // Everything that is sent to be translated, also without those letters.
        for source in sources.map(|s| s.split("#[cfg(test)]\nmod tests").next().unwrap()) {
            for call in ["t(\"", "fill(\""] {
                for (at, _) in source.match_indices(call).filter(|(at, _)| !source[..*at].ends_with(|c: char| c.is_alphanumeric() || c == '_')) {
                    let text = source[at + call.len()..].split('"').next().unwrap().replace("\\n", "\n");
                    if !text.contains('\\') && !words().contains_key(text.as_str()) {
                        missing.push(text);
                    }
                }
            }
        }
        let tables = crate::wallpaper::SCENES.into_iter().chain(crate::wallpaper::FAMILIES).chain(crate::wallpaper::KINDS).chain(crate::wallpaper::COLOURS.map(|c| c.0)).chain(crate::logic::READY.iter().map(|r| r.0)).chain(crate::logic::TWEAKS.iter().flat_map(|t| [t.name, t.detail])).chain(crate::logic::CLEAN_TABS).chain(crate::logic::UNWANTED.iter().map(|a| a.2)).chain(crate::logic::JUNK.iter().flat_map(|j| [j.1, j.2])).chain(crate::logic::LINKS.iter().flat_map(|l| [l.1, l.2])).chain(crate::view::Kind::ALL.iter().map(|k| k.name())).chain(crate::view::page_words());
        missing.extend(tables.filter(|text| !words().contains_key(text) && !["Ö", "Fråga", "Öppnar", "Glimt", "Windows", "Meny"].contains(text)).map(String::from));
        assert!(missing.is_empty(), "{missing:#?}");
    }

    #[test]
    fn texts_are_translated() {
        assert_eq!((t("Vila"), t("Spotify"), fill("Stäng {}", "Paint")), ("Sleep", "Spotify", "Close Paint".into()));
        assert_eq!(inside("DECEMBER"), "December");
        assert!(t("Ta bort Glimt?") == "Remove Glimt?" && words().keys().any(|k| k.contains("\n\n")));
    }
}
