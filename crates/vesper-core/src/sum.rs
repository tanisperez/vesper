//! The sums that are written where the applications are searched: `1250 * 21%`.

/// A sum inside of more parentheses than this is not one.
const DEEPEST: usize = 64;

/// The result, or nothing when it is not a sum. A number alone is not one either.
pub fn solve(text: &str) -> Option<f64> {
    let letters: Vec<char> = text
        .chars()
        .filter(|letter| !letter.is_whitespace())
        .collect();
    let mut sum = Sum {
        letters: &letters,
        at: 0,
        did: false,
        deep: 0,
    };
    let Part { value, .. } = sum.add()?;
    let whole = sum.at == letters.len() && sum.did;
    (whole && value.is_finite()).then_some(value)
}

struct Sum<'a> {
    letters: &'a [char],
    at: usize,
    /// Whether there was something to do.
    did: bool,
    deep: usize,
}

#[derive(Clone, Copy)]
struct Part {
    value: f64,
    /// A percentage alone, which in `100 + 10%` is of what comes before.
    percent: bool,
}

impl From<f64> for Part {
    fn from(value: f64) -> Self {
        let percent = false;
        Self { value, percent }
    }
}

impl Sum<'_> {
    fn next(&self) -> Option<char> {
        self.letters.get(self.at).copied()
    }

    /// Takes the next letter when it is one of those.
    fn take(&mut self, wanted: &[char]) -> Option<char> {
        let next = self.next().filter(|next| wanted.contains(next))?;
        self.at += 1;
        Some(next)
    }

    fn add(&mut self) -> Option<Part> {
        let mut left = self.multiply()?;
        while let Some(sign) = self.take(&['+', '-', '−']) {
            self.did = true;
            let right = self.multiply()?;
            let value = match right.percent {
                true => left.value * right.value,
                false => right.value,
            };
            left = Part::from(match sign {
                '+' => left.value + value,
                _ => left.value - value,
            });
        }
        Some(left)
    }

    fn multiply(&mut self) -> Option<Part> {
        let mut left = self.power()?;
        while let Some(sign) = self.take(&['*', '×', 'x', '/', '÷', ':']) {
            self.did = true;
            let right = self.power()?.value;
            left = Part::from(match sign {
                '*' | '×' | 'x' => left.value * right,
                _ => left.value / right,
            });
        }
        Some(left)
    }

    fn power(&mut self) -> Option<Part> {
        let negative = self.take(&['-', '−', '+']).is_some_and(|sign| sign != '+');
        let mut part = self.one()?;
        if self.take(&['^']).is_some() {
            self.did = true;
            self.enter()?;
            part = part.value.powf(self.power()?.value).into();
            self.deep -= 1;
        }
        if negative {
            part.value = -part.value;
        }
        Some(part)
    }

    fn one(&mut self) -> Option<Part> {
        let value = if self.take(&['(']).is_some() {
            self.enter()?;
            let inside = self.add()?.value;
            self.deep -= 1;
            self.take(&[')'])?;
            inside
        } else {
            self.number()?
        };
        if self.take(&['%']).is_some() {
            return Some(Part {
                value: value / 100.0,
                percent: true,
            });
        }
        Some(value.into())
    }

    fn enter(&mut self) -> Option<()> {
        self.deep += 1;
        (self.deep <= DEEPEST).then_some(())
    }

    /// With a point or a comma for the decimals. The one that is there twice, or before the other, only separates
    /// the thousands.
    fn number(&mut self) -> Option<f64> {
        let from = self.at;
        while self
            .next()
            .is_some_and(|next| next.is_ascii_digit() || matches!(next, '.' | ','))
        {
            self.at += 1;
        }
        let digits = &self.letters[from..self.at];
        let last = digits.iter().rposition(|letter| !letter.is_ascii_digit());
        let decimal = last.filter(|last| {
            let same = digits.iter().filter(|letter| **letter == digits[*last]);
            same.count() == 1
        });
        let text: String = digits
            .iter()
            .enumerate()
            .filter_map(|(at, letter)| match (Some(at) == decimal, letter) {
                (true, _) => Some('.'),
                (_, '.' | ',') => None,
                (_, digit) => Some(*digit),
            })
            .collect();
        text.parse().ok()
    }
}

/// How a result is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Writing {
    pub decimal: char,
    /// What separates the thousands, in numbers of at least `from` digits.
    pub thousands: Option<(char, usize)>,
}

impl Writing {
    /// For a language, by its code.
    pub fn of(language: &str) -> Self {
        match language {
            "en" => Self {
                decimal: '.',
                thousands: Some((',', 4)),
            },
            _ => Self {
                decimal: ',',
                thousands: Some(('.', 5)),
            },
        }
    }

    /// Without the thousands, as it is copied.
    pub fn plain(self) -> Self {
        let thousands = None;
        Self { thousands, ..self }
    }

    pub fn write(self, value: f64) -> String {
        /// The digits that a `f64` has for sure.
        const DIGITS: i32 = 15;
        const DECIMALS: i32 = 10;
        let size = value.abs();
        if size != 0.0 && !(1e-6..1e15).contains(&size) {
            return format!("{value:e}").replace('.', &self.decimal.to_string());
        }
        let whole = if size < 1.0 {
            1
        } else {
            size.log10() as i32 + 1
        };
        let decimals = (DIGITS - whole).clamp(0, DECIMALS) as usize;
        let text = format!("{size:.decimals$}");
        let (whole, rest) = text.split_once('.').unwrap_or((&text, ""));
        let rest = rest.trim_end_matches('0');
        let mut written = String::new();
        if value < 0.0 && !(rest.is_empty() && whole == "0") {
            written.push('-');
        }
        let separator = self.thousands.filter(|(_, from)| whole.len() >= *from);
        for (at, digit) in whole.chars().enumerate() {
            if let Some((separator, _)) = separator
                && at > 0
                && (whole.len() - at).is_multiple_of(3)
            {
                written.push(separator);
            }
            written.push(digit);
        }
        if !rest.is_empty() {
            written.push(self.decimal);
            written.push_str(rest);
        }
        written
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn the_sums_follow_the_usual_order() {
        assert_eq!(solve("1250 * 21%"), Some(262.5));
        assert_eq!(solve("2 + 3 * 4"), Some(14.0));
        assert_eq!(solve("(2 + 3) × -4"), Some(-20.0));
        assert_eq!(solve("10 - 3 - 2"), Some(5.0));
        assert_eq!(solve("-2^2"), Some(-4.0));
        assert_eq!(solve("2^3^2"), Some(512.0));
        assert_eq!(solve("2^-1"), Some(0.5));
        assert_eq!(solve("7/2"), Some(3.5));
    }

    #[test]
    fn a_percentage_is_of_what_comes_before() {
        assert_eq!(solve("100 + 10%"), Some(110.0));
        assert_eq!(solve("80 - 25%"), Some(60.0));
        assert_eq!(solve("50% * 50%"), Some(0.25));
    }

    #[test]
    fn a_comma_or_a_point_is_for_the_decimals() {
        assert_eq!(solve("1,5 + 1.5"), Some(3.0));
        assert_eq!(solve("1.234.567,5 * 1"), Some(1_234_567.5));
        assert_eq!(solve("1,234.5 * 1"), Some(1_234.5));
    }

    #[test]
    fn what_is_not_a_sum_has_no_result() {
        for text in [
            "", "12", "50%", "2 +", "(2 + 3", "7zip", "1/0", "+", "a-b", ".", "1 2)", "()",
        ] {
            assert_eq!(solve(text), None, "{text}");
        }
        assert_eq!(solve(&format!("{}1+1", "(".repeat(100_000))), None);
        assert_eq!(solve(&format!("1{}", "^1".repeat(100_000))), None);
    }

    #[test]
    fn a_result_is_written_as_in_the_language() {
        let spanish = Writing::of("es");
        assert_eq!(spanish.write(262.5), "262,5");
        assert_eq!(spanish.write(1234.5), "1234,5");
        assert_eq!(spanish.write(-1_234_567.0), "-1.234.567");
        assert_eq!(spanish.plain().write(1_234_567.25), "1234567,25");
        assert_eq!(Writing::of("en").write(1234.5), "1,234.5");
        assert_eq!(Writing::of("en").write(0.1 + 0.2), "0.3");
        assert_eq!(Writing::of("en").write(-0.0), "0");
        assert_eq!(Writing::of("en").write(2e20), "2e20");
    }
}
