//! Settings as the file has them: a value with its table and its key. A part of the settings that only has plain values
//! says which ones, and the rest is the same for all.

/// A value of the file.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Switch(bool),
    Number(i64),
    Text(String),
    List(Vec<String>),
}

impl From<bool> for Value {
    fn from(on: bool) -> Self {
        Value::Switch(on)
    }
}

impl From<i64> for Value {
    fn from(number: i64) -> Self {
        Value::Number(number)
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Value::Text(text.to_string())
    }
}

impl From<&[String]> for Value {
    fn from(list: &[String]) -> Self {
        Value::List(list.to_vec())
    }
}

impl Value {
    pub fn switch(&self) -> Option<bool> {
        match self {
            Value::Switch(on) => Some(*on),
            _ => None,
        }
    }

    /// The number, as near as it can be.
    pub fn number(&self, from: i64, to: i64) -> Option<i64> {
        match self {
            Value::Number(number) => Some((*number).clamp(from, to)),
            _ => None,
        }
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn list(&self) -> Option<&[String]> {
        match self {
            Value::List(list) => Some(list),
            _ => None,
        }
    }
}

/// Where a value is in the file.
pub type Place = (&'static str, &'static str);

pub trait Fields {
    /// Every value with its place, always the same places in the same order.
    fn fields(&self) -> Vec<(Place, Value)>;

    /// Changes one. What it cannot be changes nothing.
    fn set(&mut self, place: Place, value: &Value);
}

/// A choice with a few values, as the file writes them.
macro_rules! choice {
    ($(#[$about:meta])* $name:ident { $($(#[$first:meta])* $value:ident => $key:literal,)+ }) => {
        $(#[$about])*
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize,
        )]
        pub enum $name { $($(#[$first])* $value,)+ }

        impl $name {
            pub const ALL: &[$name] = &[$($name::$value),+];

            pub fn key(self) -> &'static str {
                match self { $($name::$value => $key,)+ }
            }

            pub fn parse(key: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|choice| choice.key() == key)
            }
        }
    };
}
pub(crate) use choice;

/// Writes `value` when there is one.
pub(crate) fn put<T>(field: &mut T, value: Option<T>) {
    if let Some(value) = value {
        *field = value;
    }
}
