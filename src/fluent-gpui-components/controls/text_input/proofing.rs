//! Local, opt-in vocabulary for domain terms and offline correction.
//! Only dictionary entries are stored. User input is never added to it.
use gpui::SharedString;
use std::{collections::BTreeMap, ops::Range, rc::Rc};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Default)]
struct Entries {
    by_word: BTreeMap<String, SharedString>,
    by_length: BTreeMap<usize, Vec<String>>,
}

/// Case-insensitive Unicode vocabulary. Create once and clone the handle
/// into TextBox builders. No dictionary is loaded or sent off the UI thread.
#[derive(Clone, Default)]
pub struct TextDictionary(Rc<Entries>);

impl TextDictionary {
    pub fn new(words: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        let mut data = Entries::default();
        for word in words {
            let display = word.into();
            let key = display.trim().to_lowercase();
            if key.is_empty()
                || key.chars().any(char::is_control)
                || data.by_word.contains_key(&key)
            {
                continue;
            }
            data.by_length
                .entry(key.chars().count())
                .or_default()
                .push(key.clone());
            data.by_word.insert(key, display.trim().to_owned().into());
        }
        Self(Rc::new(data))
    }
    /// UTF-8 ranges, suitable for slicing the original text.
    pub fn misspelled_ranges(&self, text: &str) -> Vec<Range<usize>> {
        text.unicode_word_indices()
            .filter(|(_, s)| {
                s.chars().any(char::is_alphabetic)
                    && !self.0.by_word.contains_key(&s.to_lowercase())
            })
            .map(|(i, s)| i..i + s.len())
            .collect()
    }
    pub(super) fn word_at(text: &str, byte: usize) -> Option<Range<usize>> {
        text.unicode_word_indices().find_map(|(i, s)| {
            let end = i + s.len();
            (i <= byte && byte <= end).then_some(i..end)
        })
    }
    /// The suffix to display without changing the committed text.
    pub fn completion(&self, prefix: &str) -> Option<SharedString> {
        let key = prefix.to_lowercase();
        if key.is_empty() || self.0.by_word.contains_key(&key) {
            return None;
        }
        let (candidate, display) = self.0.by_word.range(key.clone()..).next()?;
        if !candidate.starts_with(&key) {
            return None;
        }
        let offset = display.char_indices().nth(prefix.chars().count())?.0;
        if display[..offset].to_lowercase() != key {
            return None;
        }
        Some(display[offset..].to_string().into())
    }
    pub(crate) fn predict(&self, text: &str) -> Option<SharedString> {
        let (start, word) = text.unicode_word_indices().next_back()?;
        if start + word.len() != text.len() {
            return None;
        }
        self.completion(word)
    }
    /// Return at most five corrections. Adjacent transpositions cost one
    /// edit, and only words within two edits can become candidates.
    pub fn corrections(&self, word: &str) -> Vec<SharedString> {
        const LIMIT: usize = 48;
        let key = word.to_lowercase();
        if key.is_empty() || self.0.by_word.contains_key(&key) {
            return vec![];
        }
        let query = key.chars().take(LIMIT + 1).collect::<Vec<_>>();
        if query.len() > LIMIT {
            return vec![];
        }
        let distance = if query.len() < 4 { 1 } else { 2 };
        let mut suggestions = Vec::new();
        for (_, values) in self
            .0
            .by_length
            .range(query.len().saturating_sub(distance)..=query.len() + distance)
        {
            for candidate in values {
                if let Some(cost) = bounded_distance(&query, candidate, distance) {
                    let entry = (cost, candidate);
                    let i = suggestions.partition_point(|other| *other < entry);
                    if i < 5 {
                        suggestions.insert(i, entry);
                        suggestions.truncate(5);
                    }
                }
            }
        }
        suggestions
            .into_iter()
            .map(|(_, candidate)| self.0.by_word[candidate].clone())
            .collect()
    }
}

fn bounded_distance(query: &[char], candidate: &str, limit: usize) -> Option<usize> {
    // The caller bounds query length to 48. Fixed scratch rows avoid
    // allocating a matrix for every entry in a large vocabulary.
    let mut prev2 = [0usize; 49];
    let mut prev = std::array::from_fn::<_, 49, _>(|i| i);
    let mut next = [0usize; 49];
    let mut last = None;
    for (j, ch) in candidate.chars().enumerate() {
        next[0] = j + 1;
        let mut best = next[0];
        for i in 1..=query.len() {
            let cost = usize::from(query[i - 1] != ch);
            next[i] = (prev[i - 1] + cost).min(next[i - 1] + 1).min(prev[i] + 1);
            if i > 1 && Some(query[i - 1]) == last && query[i - 2] == ch {
                next[i] = next[i].min(prev2[i - 2] + 1)
            }
            best = best.min(next[i]);
        }
        if best > limit {
            return None;
        }
        last = Some(ch);
        std::mem::swap(&mut prev2, &mut prev);
        std::mem::swap(&mut prev, &mut next);
    }
    (prev[query.len()] <= limit).then_some(prev[query.len()])
}
