use anyhow::{Result, ensure};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{fs, path::Path, sync::LazyLock};

#[derive(Deserialize, Serialize)]
pub struct Language {
    pub code: String,
    pub name: String,
    pub model: String,
}
pub static LANGS: LazyLock<Vec<Language>> =
    LazyLock::new(|| serde_json::from_str(include_str!("languages.json")).unwrap());

pub fn language(code: &str) -> Option<&'static Language> {
    LANGS.iter().find(|l| l.code == code)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Key {
    pub mods: u32, // Windows ALT = 1, CTRL = 2, SHIFT = 4
    pub vk: u32,
}

impl Key {
    fn valid(&self) -> bool {
        let function = (112..=135).contains(&self.vk);
        let ordinary = matches!(self.vk, 32 | 48..=57 | 65..=90);
        self.mods <= 7
            && (function || (ordinary && self.mods & 3 != 0))
            && !(self.mods == 2 && matches!(self.vk, 65 | 67 | 86 | 88 | 89 | 90))
            && !(self.mods == 1 && self.vk == 115)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rule {
    pub spoken: String,
    pub written: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: String,
    pub favorites: Vec<String>,
    pub talk: Option<Key>,
    pub cycle: Option<Key>,
    pub hold: bool,
    pub insert: bool,
    pub history: bool,
    pub overlay: bool,
    pub low_cpu: bool,
    pub reduce_motion: bool,
    pub mic: String,
    pub words: Vec<String>,
    pub rules: Vec<Rule>,
    pub style: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "auto".into(),
            favorites: vec!["en".into(), "hi".into()],
            talk: Some(Key { mods: 1, vk: 81 }),
            cycle: Some(Key { mods: 1, vk: 76 }),
            hold: true,
            insert: true,
            history: false,
            overlay: true,
            low_cpu: true,
            reduce_motion: false,
            mic: String::new(),
            words: vec![],
            rules: vec![],
            style: "natural".into(),
        }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.talk.is_none() || self.talk != self.cycle,
            "Choose two different shortcuts."
        );
        for key in self.talk.iter().chain(&self.cycle) {
            ensure!(
                key.valid(),
                "Use Alt or Ctrl with a letter, digit or Space, or a function key. Keep editing shortcuts free."
            );
        }
        ensure!(
            matches!(self.language.as_str(), "auto" | "all") || language(&self.language).is_some(),
            "Unknown language."
        );
        ensure!(
            (2..=LANGS.len()).contains(&self.favorites.len())
                && self.favorites.iter().all(|code| language(code).is_some()),
            "Choose at least two languages for Auto."
        );
        ensure!(
            self.favorites
                .iter()
                .enumerate()
                .all(|(i, f)| !self.favorites[..i].contains(f)),
            "Duplicate favorite."
        );
        ensure!(
            matches!(self.style.as_str(), "natural" | "clean" | "plain"),
            "Unknown writing style."
        );
        ensure!(
            self.words.len() <= 64
                && self
                    .words
                    .iter()
                    .all(|s| !s.trim().is_empty() && s.len() <= 240),
            "Use up to 64 short words or names."
        );
        ensure!(
            self.rules.len() <= 100
                && self.rules.iter().all(|r| !r.spoken.trim().is_empty()
                    && !r.written.trim().is_empty()
                    && r.spoken.len() <= 160
                    && r.written.len() <= 2048),
            "Use up to 100 short, nonempty shortcuts."
        );
        Ok(())
    }

    pub fn next_language(&self) -> String {
        let items: Vec<_> = ["auto"]
            .into_iter()
            .chain(self.favorites.iter().map(String::as_str))
            .collect();
        items
            .iter()
            .position(|&l| l == self.language)
            .map(|i| items[(i + 1) % items.len()])
            .unwrap_or("auto")
            .to_owned()
    }

    pub fn format(&self, input: &str, lang: &str) -> String {
        let mut s = input.trim().to_owned();
        if self.style == "clean" && lang == "en" {
            let fillers = Regex::new(r"(?i)\b(?:u+h+|u+m+|e+r+m+|h+m+)\b[, ]*").unwrap();
            s = fillers.replace_all(&s, "").trim().to_owned();
            if let Some(c) = s.chars().next() {
                s.replace_range(..c.len_utf8(), &c.to_uppercase().to_string());
            }
        }
        if self.style == "plain" {
            s = s.trim_end_matches(['.', '。', '।', '۔']).to_lowercase();
        }
        // One pass only. A replacement cannot expand into another trigger.
        if !self.rules.is_empty() {
            let mut rules: Vec<_> = self.rules.iter().collect();
            rules.sort_by_key(|r| std::cmp::Reverse(r.spoken.len()));
            let patterns: Vec<_> = rules
                .iter()
                .map(|r| regex::escape(r.spoken.trim()))
                .collect();
            let pattern = format!(r"(?i)\b(?:{})\b", patterns.join("|"));
            if let Ok(re) = Regex::new(&pattern) {
                s = re
                    .replace_all(&s, |caps: &regex::Captures| {
                        let token = caps[0].to_lowercase();
                        rules
                            .iter()
                            .find(|r| r.spoken.trim().to_lowercase() == token)
                            .map(|r| r.written.clone())
                            .unwrap_or_else(|| caps[0].to_owned())
                    })
                    .into_owned();
            }
        }
        s.trim().to_owned()
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Entry {
    pub at: u64,
    pub language: String,
    pub text: String,
    pub duration: u64,
}

pub fn save(path: &Path, value: &impl Serialize) -> Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    fs::rename(tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protected_keys_and_duplicates() {
        let mut s = Settings::default();
        s.validate().unwrap();
        for vk in [17, 65, 67, 86, 88, 89, 90] {
            s.talk = Some(Key { mods: 2, vk });
            assert!(s.validate().is_err());
        }
        s.talk = s.cycle.clone();
        assert!(s.validate().is_err());
        s.talk = None;
        s.validate().unwrap();
    }
    #[test]
    fn cycle_and_format() {
        let mut s = Settings::default();
        for code in ["en", "hi", "auto"] {
            s.language = s.next_language();
            assert_eq!(s.language, code);
        }
        s.style = "clean".into();
        s.rules = vec![
            Rule {
                spoken: "cat".into(),
                written: "dog".into(),
            },
            Rule {
                spoken: "my cat".into(),
                written: "$1 cat".into(),
            },
        ];
        assert_eq!(
            s.format("Um, meet my cat and CAT in a category.", "en"),
            "Meet $1 cat and dog in a category."
        );
        assert_eq!(s.format("नमस्ते दुनिया।", "hi"), "नमस्ते दुनिया।");
    }
}
