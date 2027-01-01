//! What is behind the windows, and behind the lock.

use crate::fields::{Fields, Place, Value, put};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Background {
    /// The file of a picture. The sky of Vesper when it is empty.
    pub desktop: String,
    /// The same one as the desktop when it is empty.
    pub lock: String,
}

impl Background {
    /// The picture of the lock.
    pub fn of_lock(&self) -> &str {
        match self.lock.is_empty() {
            true => &self.desktop,
            false => &self.lock,
        }
    }
}

impl Fields for Background {
    fn fields(&self) -> Vec<(Place, Value)> {
        vec![
            (("background", "desktop"), self.desktop.as_str().into()),
            (("background", "lock"), self.lock.as_str().into()),
        ]
    }

    fn set(&mut self, (_, key): Place, value: &Value) {
        let text = value.text().map(str::to_string);
        match key {
            "desktop" => put(&mut self.desktop, text),
            "lock" => put(&mut self.lock, text),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn the_lock_follows_the_desktop_until_it_has_its_own() {
        let mut background = Background {
            desktop: "/a.png".to_string(),
            ..Background::default()
        };
        assert_eq!(background.of_lock(), "/a.png");
        background.lock = "/b.png".to_string();
        assert_eq!(background.of_lock(), "/b.png");
    }
}
