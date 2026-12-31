use crate::settings::{LANGS, Settings, language};
use anyhow::{Context, Result, anyhow, bail};
use flate2::read::GzDecoder;
use std::{collections::VecDeque, fs, io::Read, path::PathBuf, sync::mpsc::Receiver};
use tinyasr::{Event, Files, Models, Session, Word, lid};

pub enum Audio {
    Samples(Vec<f32>),
    Stop,
    Error(String),
}

pub struct Engine {
    root: PathBuf,
    vad: Vec<u8>,
    paragraphs: Vec<u8>,
    detector: lid::Model,
    // Keep the two most recently used packs in memory, regardless of catalog size.
    cache: VecDeque<(String, Models)>,
}

fn root_dir() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    for dir in exe.ancestors().skip(1).take(4) {
        for path in [dir.join("models"), dir.join("tinyasr/models")] {
            if path.join("tinylid.bin.gz").is_file() {
                return Ok(path);
            }
        }
    }
    bail!("Model folder missing. Keep SwarLipi beside tinyasr/models or a models folder.")
}

fn read_model(root: &std::path::Path, file: &str) -> Result<Vec<u8>> {
    let path = root.join(format!("{file}.gz"));
    let mut bytes = Vec::new();
    GzDecoder::new(fs::File::open(&path).with_context(|| format!("Missing {file}.gz"))?)
        .read_to_end(&mut bytes)
        .with_context(|| format!("Could not unpack {file}"))?;
    Ok(bytes)
}

fn threads() -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 4))
}

impl Engine {
    pub fn new() -> Result<Self> {
        let root = root_dir()?;
        let vad = read_model(&root, "silero_vad.onnx")?;
        let paragraphs = read_model(&root, "tinypar.tpar")?;
        let mut detector =
            lid::Model::from_bytes(&read_model(&root, "tinylid.bin")?).map_err(|e| anyhow!(e))?;
        detector.set_vad(&vad).map_err(|e| anyhow!(e))?;
        detector.set_threads(threads());
        Ok(Self {
            root,
            vad,
            paragraphs,
            detector,
            cache: VecDeque::new(),
        })
    }

    pub fn warm(&mut self, settings: &Settings) {
        // This is only a hint. A missing pack shouldn't block the rest of the catalog.
        if language(&settings.language).is_some() {
            let _ = self.load(&settings.language);
        } else {
            for code in settings.favorites.iter().take(2) {
                let _ = self.load(code);
            }
        }
    }

    fn load(&mut self, code: &str) -> Result<()> {
        let pack = &language(code).context("Unrecognized language")?.model;
        let entry = if let Some(i) = self.cache.iter().position(|(file, _)| file == pack) {
            self.cache.remove(i).unwrap()
        } else {
            self.cache.truncate(1);
            let asr = read_model(&self.root, &format!("{pack}.tzf"))?;
            let mut models = Models::load(Files {
                asr: &asr,
                vad: &self.vad,
            })
            .map_err(|e| anyhow!(e))?;
            models
                .set_para(Some(&self.paragraphs))
                .map_err(|e| anyhow!(e))?;
            models.set_threads(threads());
            (pack.clone(), models)
        };
        self.cache.push_front(entry);
        Ok(())
    }

    pub fn recognize(
        &mut self,
        settings: &Settings,
        source: Receiver<Audio>,
        mut preview: impl FnMut(&str, &str),
    ) -> Result<(String, String)> {
        let candidates: Vec<_> = match settings.language.as_str() {
            "auto" => settings.favorites.iter().map(String::as_str).collect(),
            "all" => LANGS.iter().map(|l| l.code.as_str()).collect(),
            _ => vec![],
        };
        let mut lang = settings.language.clone();
        let mut prefix = Vec::new();
        let mut stopped = false;
        let mut confirm = false;
        if !candidates.is_empty() {
            // Buffer first speech, not just the first second of a possibly silent microphone.
            // Reuse that same audio for the recognizer, so the first word isn't lost.
            let wide_search = candidates.len() > 5;
            let mut next_check = if wide_search { 36_864 } else { 20_480 };
            loop {
                match receive(&source)? {
                    Some(frame) => prefix.extend(frame),
                    None => stopped = true,
                }
                if !stopped && prefix.len() < next_check {
                    continue;
                }
                next_check = prefix.len() + 8_192;
                if !stopped {
                    let samples = self.detector.speech(&prefix).map_or(0, |x| x.len());
                    if samples == 0 && prefix.len() > 80_000 {
                        // Bound silent pre-roll, but preserve a short word followed by a long pause.
                        prefix.drain(..48_000);
                        next_check -= 48_000;
                        continue;
                    }
                    let required = if wide_search { 32_000 } else { 17_600 };
                    if samples < required && prefix.len() <= 80_000 {
                        continue;
                    }
                }
                if let Some((choice, confidence)) = self.detector.detect(&prefix, &candidates) {
                    lang = choice;
                    confirm = !stopped && confidence < 0.97;
                    break;
                }
                if stopped {
                    return Ok((lang, String::new()));
                }
            }
        }
        'select: loop {
            preview(&lang, "");
            self.load(&lang)?;
            let options = tinyasr::Options {
                low_cpu: settings.low_cpu,
                ..Default::default()
            };
            let mut session =
                Session::new(&self.cache[0].1, &lang, options).map_err(|e| anyhow!(e))?;
            let phrases: Vec<_> = settings.words.iter().map(String::as_str).collect();
            session.set_context_phrases(&phrases, 0.0);
            let mut text = Transcript::default();
            for chunk in prefix.chunks(1600) {
                text.update(session.push(chunk));
            }
            if !prefix.is_empty() && !stopped {
                preview(&lang, &text.current());
            }
            let first_len = prefix.len();
            if !confirm {
                prefix.clear()
            }
            while !stopped {
                let frame = receive(&source)?;
                stopped = frame.is_none();
                if confirm {
                    if let Some(chunk) = &frame {
                        prefix.extend_from_slice(chunk);
                    }
                    // Give short or ambiguous openings one more chance, then lock the language.
                    if stopped || prefix.len() >= 72_000 {
                        confirm = false;
                        if prefix.len() >= first_len + 8_000
                            && let Some((new, p)) = self.detector.detect(&prefix, &candidates)
                            && new != lang
                            && p > 0.45
                        {
                            lang = new;
                            continue 'select;
                        }
                        prefix.clear();
                    }
                }
                if let Some(data) = frame
                    && text.update(session.push(&data))
                {
                    preview(&lang, &text.current());
                }
            }
            text.update(session.finish());
            let result = settings.format(&text.committed, &lang);
            return Ok((lang, result));
        }
    }
}

fn receive(rx: &Receiver<Audio>) -> Result<Option<Vec<f32>>> {
    match rx.recv().context("Microphone stream disconnected")? {
        Audio::Stop => Ok(None),
        Audio::Samples(data) => Ok(Some(data)),
        Audio::Error(msg) => bail!("{msg}"),
    }
}

#[derive(Default)]
struct Transcript {
    committed: String,
    pending: Vec<Word>,
}

fn append(s: &mut String, words: &[Word]) {
    for w in words {
        if !s.is_empty() && !w.join && !w.text.starts_with('\n') && !s.ends_with('\n') {
            s.push(' ');
        }
        s.push_str(&w.text);
    }
}

impl Transcript {
    fn update(&mut self, events: Vec<Event>) -> bool {
        let mut changed = false;
        for e in events {
            match e {
                Event::Commit(words) => {
                    append(&mut self.committed, &words);
                    self.pending.clear();
                }
                Event::Replace(words) => {
                    self.committed.clear();
                    append(&mut self.committed, &words);
                    self.pending.clear();
                }
                Event::Partial { mut open, tail } => {
                    open.extend(tail);
                    self.pending = open;
                }
                Event::Eou { .. } => continue,
            }
            changed = true;
        }
        changed
    }
    fn current(&self) -> String {
        let mut s = self.committed.clone();
        append(&mut s, &self.pending);
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    #[test]
    fn partial_commit_replace_and_spacing() {
        let word = |s: &str, join| Word {
            text: s.to_owned(),
            start: 0.,
            end: 1.,
            join,
        };
        let mut t = Transcript::default();
        t.update(vec![Event::Partial {
            open: vec![word("One", false)],
            tail: vec![word("too", false)],
        }]);
        assert_eq!(t.current(), "One too");
        t.update(vec![Event::Commit(vec![
            word("One", false),
            word("two", false),
        ])]);
        assert_eq!(t.current(), "One two");
        t.update(vec![Event::Replace(vec![
            word("你好", false),
            word("！", true),
            word("\n", false),
            word("Hi", false),
        ])]);
        assert_eq!(t.current(), "你好！\nHi");
    }

    #[test]
    #[ignore = "loads all local model packs"]
    fn verify_catalog() -> Result<()> {
        let mut engine = Engine::new()?;
        let mut packs = std::collections::BTreeSet::new();
        for l in LANGS.iter() {
            packs.insert(&l.model);
        }
        for pack in &packs {
            let mut entries = LANGS.iter().filter(|l| &l.model == *pack).peekable();
            engine.load(&entries.peek().unwrap().code)?;
            let models = &engine.cache[0].1;
            for l in entries {
                Session::new(models, &l.code, Default::default())
                    .map_err(|e| anyhow!("{}: {e}", l.name))?;
            }
        }
        println!("Checked {} modes from {} packs", LANGS.len(), packs.len());
        println!("Detector: {:?}", engine.detector.languages());
        Ok(())
    }

    #[test]
    #[ignore = "runs offline speech inference on a supplied 16 kHz s16le fixture"]
    fn speech_stream() -> Result<()> {
        stream_fixture("SWARLIPI_TEST_PCM", "en")
    }
    #[test]
    #[ignore = "requires synthetic Hindi from tests/hindi_fixture.py"]
    fn hindi_stream() -> Result<()> {
        stream_fixture("SWARLIPI_HINDI_PCM", "hi")
    }

    fn stream_fixture(path: &str, expected: &str) -> Result<()> {
        let mut engine = Engine::new()?;
        let bytes = fs::read(std::env::var(path)?)?;
        for mode in [expected, "auto", "all", "silence"] {
            let (tx, rx) = mpsc::channel();
            let mut cfg = Settings::default();
            if mode == "silence" {
                tx.send(Audio::Samples(vec![0.; 32_000])).unwrap();
            } else {
                cfg.language = mode.to_owned();
                for frame in bytes.chunks(1024) {
                    tx.send(Audio::Samples(
                        frame
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .map(|s| i16::from_le_bytes(*s) as f32 / 32768.)
                            .collect(),
                    ))
                    .unwrap();
                }
            }
            tx.send(Audio::Stop).unwrap();
            let mut partials = 0;
            let start = std::time::Instant::now();
            let mut first = None;
            let (lang, text) = engine.recognize(&cfg, rx, |_, s| {
                if !s.is_empty() {
                    first.get_or_insert(start.elapsed().as_millis());
                    partials += 1;
                }
            })?;
            println!(
                "{mode} -> {lang}, {partials} live updates, first {first:?} ms, total {} ms, {text}",
                start.elapsed().as_millis()
            );
            if mode == "silence" {
                assert!(text.is_empty())
            } else {
                assert_eq!(lang, expected);
                assert!(partials > 0);
                if expected == "en" {
                    assert!(text.to_lowercase().contains("morning"))
                } else {
                    assert!(text.contains("नमस्ते") || text.contains("मौसम"))
                }
            }
        }
        Ok(())
    }
}
