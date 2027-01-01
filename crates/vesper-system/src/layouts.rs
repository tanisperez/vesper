//! The layouts that a keyboard can have, with their names in the language of the user.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use vesper_core::input::join_layout;

const LIST: &str = "/usr/share/X11/xkb/rules/evdev.lst";
const TEXTS: &str = "/usr/share/locale";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// As `es` or `es(cat)`.
    pub code: String,
    pub name: String,
}

/// All of them, by name. It reads the disk.
pub fn all(language: &str) -> Vec<Layout> {
    let list = match fs::read_to_string(LIST) {
        Ok(list) => list,
        Err(error) => {
            log::warn!("the layouts of the keyboard are not known: {error}");
            return Vec::new();
        }
    };
    let texts = Path::new(TEXTS).join(language);
    let texts = fs::read(texts.join("LC_MESSAGES/xkeyboard-config.mo"));
    let texts = texts.map(|bytes| translations(&bytes)).unwrap_or_default();
    let mut layouts = parse(&list, &texts);
    layouts.sort_by_cached_key(|layout| layout.name.to_lowercase());
    layouts
}

fn parse(list: &str, texts: &HashMap<String, String>) -> Vec<Layout> {
    let mut section = "";
    let mut layouts = Vec::new();
    for line in list.lines() {
        if let Some(name) = line.strip_prefix('!') {
            section = name.trim();
            continue;
        }
        let Some((code, name)) = line.trim().split_once(char::is_whitespace) else {
            continue;
        };
        let name = name.trim();
        let (code, name) = match section {
            "layout" => (code.to_string(), name),
            // `cat   es: Catalan (Spain)`
            "variant" => match name.split_once(": ") {
                Some((layout, name)) => (join_layout(layout, code), name),
                None => continue,
            },
            _ => continue,
        };
        let name = texts.get(name).map_or(name, String::as_str).to_string();
        layouts.push(Layout { code, name });
    }
    layouts
}

/// What a file of gettext says: each text and the same one in its language.
fn translations(bytes: &[u8]) -> HashMap<String, String> {
    const MAGIC: u32 = 0x9504_12de;
    let number = |at: usize| {
        let bytes = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_le_bytes(bytes))
    };
    let text = |table: usize, index: usize| {
        let (length, start) = (number(table + 8 * index)?, number(table + 8 * index + 4)?);
        let (length, start) = (length as usize, start as usize);
        let text = bytes.get(start..start.checked_add(length)?)?;
        String::from_utf8(text.to_vec()).ok()
    };
    if number(0) != Some(MAGIC) {
        return HashMap::new();
    }
    let (Some(count), Some(from), Some(to)) = (number(8), number(12), number(16)) else {
        return HashMap::new();
    };
    // A broken file cannot say more than it has.
    let count = (count as usize).min(bytes.len() / 16);
    (0..count)
        .filter_map(|index| Some((text(from as usize, index)?, text(to as usize, index)?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const LIST: &str = "! model\n  pc105  Generic\n\n! layout\n  es  Spanish\n\
        ! variant\n  cat  es: Catalan (Spain)\n! option\n  grp  Switching\n";

    #[test]
    fn the_layouts_and_their_variants_are_read() {
        let texts = HashMap::from([("Spanish".to_string(), "Español".to_string())]);
        let layouts = parse(LIST, &texts);
        let layouts: Vec<_> = layouts
            .iter()
            .map(|layout| (layout.code.as_str(), layout.name.as_str()))
            .collect();
        assert_eq!(layouts, [("es", "Español"), ("es(cat)", "Catalan (Spain)")]);
    }

    #[test]
    fn a_file_of_gettext_is_read() {
        let (from, to) = ("Spanish", "Español");
        let mut file = Vec::new();
        for number in [
            0x9504_12de_u32,
            0,
            1,
            20,
            28,
            from.len() as u32,
            36,
            to.len() as u32,
            36 + from.len() as u32,
        ] {
            file.extend(number.to_le_bytes());
        }
        file.extend(from.bytes().chain(to.bytes()));
        let read = translations(&file);
        assert_eq!(read.get(from).map(String::as_str), Some(to));
        assert!(translations(&file[..30]).is_empty());
        assert!(translations(b"nothing").is_empty());
    }
}
