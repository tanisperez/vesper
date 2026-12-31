//! Finds what the user types inside the names of things, without accents or capitals.

use std::ops::Range;

/// Where the text was found. The first ones are better.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    Start,
    Word,
    Inside,
}

/// What a name has of a search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub place: Place,
    /// The bytes of the name to mark, in order and apart from each other.
    pub marks: Vec<Range<usize>>,
}

/// Looks for each word of `search` in `name`. All of them have to be there.
pub fn find(name: &str, search: &str) -> Option<Found> {
    let letters: Vec<(Range<usize>, char)> = name
        .char_indices()
        .map(|(at, letter)| (at..at + letter.len_utf8(), plain(letter)))
        .collect();
    let mut place = None;
    let mut marked = vec![false; letters.len()];
    for word in search.split_whitespace() {
        let word: Vec<char> = word.chars().map(plain).collect();
        let mut best = None;
        for (at, window) in letters.windows(word.len()).enumerate() {
            if !window.iter().map(|(_, letter)| letter).eq(&word) {
                continue;
            }
            marked[at..at + word.len()].fill(true);
            let here = match at.checked_sub(1).map(|before| letters[before].1) {
                None => Place::Start,
                Some(before) if !before.is_alphanumeric() => Place::Word,
                Some(_) => Place::Inside,
            };
            best = Some(best.map_or(here, |best: Place| best.min(here)));
        }
        let best = best?;
        place = Some(place.map_or(best, |place: Place| place.min(best)));
    }
    let mut marks: Vec<Range<usize>> = Vec::new();
    for ((bytes, _), _) in letters.iter().zip(&marked).filter(|(_, marked)| **marked) {
        match marks.last_mut() {
            Some(last) if last.end == bytes.start => last.end = bytes.end,
            _ => marks.push(bytes.clone()),
        }
    }
    place.map(|place| Found { place, marks })
}

/// A letter without its accent, in lower case. One letter gives always one, so the places stay.
fn plain(letter: char) -> char {
    let letter = letter.to_lowercase().next().unwrap_or(letter);
    match letter {
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        _ => letter,
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn marked(name: &str, search: &str) -> Option<(Place, Vec<String>)> {
        let found = find(name, search)?;
        let marks = found.marks.into_iter().map(|mark| name[mark].to_string());
        Some((found.place, marks.collect()))
    }

    fn some(place: Place, marks: &[&str]) -> Option<(Place, Vec<String>)> {
        Some((place, marks.iter().map(|mark| mark.to_string()).collect()))
    }

    #[test]
    fn accents_and_capitals_do_not_matter() {
        assert_eq!(marked("Hórreo", "HORR"), some(Place::Start, &["Hórr"]));
        assert_eq!(marked("Muiñeira", "ñe"), some(Place::Inside, &["ñe"]));
        assert_eq!(marked("Muiñeira", "nei"), some(Place::Inside, &["ñei"]));
    }

    #[test]
    fn every_place_is_marked_and_the_best_one_counts() {
        assert_eq!(
            marked("Planos de la casa", "la"),
            some(Place::Word, &["la", "la"])
        );
        assert_eq!(marked("aaaa", "aa"), some(Place::Start, &["aaaa"]));
    }

    #[test]
    fn all_the_words_have_to_be_there() {
        assert_eq!(
            marked("Editor de texto", "tex  edi"),
            some(Place::Start, &["Edi", "tex"])
        );
        assert_eq!(marked("Editor", "edi x"), None);
        assert_eq!(marked("Editor", " "), None);
        assert_eq!(marked("a", "abc"), None);
        assert_eq!(marked("", "a"), None);
    }
}
