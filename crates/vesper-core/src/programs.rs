//! The applications that only Vesper chooses. The ones of each kind of file are in the lists of the system.

use crate::fields::{Fields, Place, Value, put};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Programs {
    /// The id of the terminal, the one of the system when it is empty.
    pub terminal: String,
}

impl Fields for Programs {
    fn fields(&self) -> Vec<(Place, Value)> {
        vec![(("programs", "terminal"), self.terminal.as_str().into())]
    }

    fn set(&mut self, (_, key): Place, value: &Value) {
        if key == "terminal" {
            put(&mut self.terminal, value.text().map(str::to_string));
        }
    }
}
