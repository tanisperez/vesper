//! The file where the KDE and Qt applications read their colors, their fonts and their icons.
//!
//! Every desktop shares it, and other things of the user are in it. Only the lines of the looks are ever changed,
//! so what was there before can come back as it was.

/// Groups that are only of the looks.
const GROUPS: [&str; 3] = ["[Colors:", "[ColorEffects:", "[WM]"];
/// Lines of the looks in groups with other things.
const LINES: [(&str, &[&str]); 2] = [
    (
        "[General]",
        &[
            "ColorScheme",
            "ColorSchemeHash",
            "font",
            "fixed",
            "smallestReadableFont",
            "toolBarFont",
            "menuFont",
        ],
    ),
    ("[Icons]", &["Theme"]),
];
/// The size of a font that was never chosen, in points.
const SIZE: &str = "10";

/// A header and its lines, without the empty ones.
type Group<'a> = (&'a str, Vec<&'a str>);

fn groups(text: &str) -> Vec<Group<'_>> {
    let mut groups: Vec<Group> = vec![("", Vec::new())];
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        if line.starts_with('[') {
            groups.push((line, Vec::new()));
        } else if let Some((_, lines)) = groups.last_mut() {
            lines.push(line);
        }
    }
    groups
}

fn is_of_looks(header: &str, line: &str) -> bool {
    let known = LINES.iter().find(|(group, _)| *group == header);
    known.is_some_and(|(_, names)| names.contains(&name(line)))
}

/// Without what KDE writes after some, as in `Theme[$i]`.
fn name(line: &str) -> &str {
    let name = line.split_once('=').map_or(line, |(name, _)| name);
    name.split('[').next().unwrap_or(name).trim()
}

fn is_only_looks(header: &str) -> bool {
    GROUPS.iter().any(|group| header.starts_with(group))
}

/// The value of a line, `None` when it is not there.
pub fn value<'a>(text: &'a str, header: &str, wanted: &str) -> Option<&'a str> {
    let groups = groups(text).into_iter();
    let mut lines = groups
        .filter(|(group, _)| *group == header)
        .flat_map(|(_, lines)| lines);
    let line = lines.find(|line| name(line) == wanted)?;
    line.split_once('=').map(|(_, value)| value.trim())
}

/// The file with the looks of another one, and the rest as it is.
pub fn with_looks(file: &str, looks: &str) -> String {
    let mut all: Vec<Group> = groups(file)
        .into_iter()
        .filter(|(header, _)| !is_only_looks(header))
        .filter_map(|(header, mut lines)| {
            let before = lines.len();
            lines.retain(|line| !is_of_looks(header, line));
            // One that only had looks goes with them.
            (before == 0 || !lines.is_empty()).then_some((header, lines))
        })
        .collect();
    for (header, mut lines) in groups(looks) {
        if !is_only_looks(header) {
            lines.retain(|line| is_of_looks(header, line));
        }
        if lines.is_empty() {
            continue;
        }
        match all.iter_mut().find(|(group, _)| *group == header) {
            Some((_, old)) => old.extend(lines),
            None => all.push((header, lines)),
        }
    }
    let mut text = String::new();
    for (header, lines) in all {
        if header.is_empty() && lines.is_empty() {
            continue;
        }
        if !text.is_empty() {
            text.push('\n');
        }
        for line in [header]
            .into_iter()
            .filter(|line| !line.is_empty())
            .chain(lines)
        {
            text.push_str(line);
            text.push('\n');
        }
    }
    text
}

/// The lines of the fonts, each with the size that it has now.
pub fn fonts(file: &str, text: &str, code: &str) -> String {
    let line = |group: &str, name: &str, family: &str, other: &str| {
        let size = value(file, group, name).and_then(|font| font.split(',').nth(1));
        let size = size.filter(|size| size.parse::<f32>().is_ok_and(|size| size > 0.0));
        let size = size.unwrap_or(other);
        format!("{name}={family},{size},-1,5,400,0,0,0,0,0,0,0,0,0,0,1\n")
    };
    let general = "[General]";
    [
        format!("{general}\n"),
        line(general, "font", text, SIZE),
        line(general, "menuFont", text, SIZE),
        line(general, "toolBarFont", text, SIZE),
        line(general, "smallestReadableFont", text, "8"),
        line(general, "fixed", code, SIZE),
        "[WM]\n".to_string(),
        line("[WM]", "activeFont", text, SIZE),
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const MINE: &str = "[Colors:View]\nBackgroundNormal=1,2,3\n\n[General]\nBrowserApplication=brave.desktop\n\
                        ColorScheme=Mine\nfont=Noto Sans,11,-1,5,400,0\n\n[KDE]\ncontrast=4\n\n\
                        [KFileDialog Settings]\nSort by=Name\n\n[Icons]\nTheme[$i]=papirus\n";
    const OWN: &str = "# Written by Vesper\n[Colors:View]\nBackgroundNormal=9,9,9\n[Colors:Header][Inactive]\nA=1\n\
                       [General]\nColorScheme=VesperIndigoDark\nName=Vesper\n[KDE]\ncontrast=7\n[Icons]\nTheme=breeze\n";

    /// In an order that does not matter to KDE.
    fn sorted(text: &str) -> Vec<Group<'_>> {
        let mut groups = groups(text);
        for (_, lines) in &mut groups {
            lines.sort_unstable();
        }
        groups.sort_unstable();
        groups
    }

    #[test]
    fn only_the_looks_change() {
        let file = with_looks(MINE, OWN);
        let get = |group, name| value(&file, group, name);
        assert_eq!(get("[Colors:View]", "BackgroundNormal"), Some("9,9,9"));
        assert_eq!(get("[General]", "ColorScheme"), Some("VesperIndigoDark"));
        assert_eq!(get("[General]", "Name"), None);
        assert_eq!(get("[KDE]", "contrast"), Some("4"));
        assert_eq!(get("[Icons]", "Theme"), Some("breeze"));
        assert_eq!(get("[KFileDialog Settings]", "Sort by"), Some("Name"));
        assert!(!file.contains('#'));
    }

    #[test]
    fn what_was_before_comes_back_as_it_was() {
        for before in [MINE, "", "[General]\nBrowserApplication=brave.desktop\n"] {
            let after = with_looks(&with_looks(before, OWN), before);
            assert_eq!(sorted(&after), sorted(before));
        }
        let changed = with_looks(MINE, OWN).replace("Sort by=Name", "Sort by=Size");
        let after = with_looks(&changed, MINE);
        assert_eq!(
            sorted(&after),
            sorted(&MINE.replace("Sort by=Name", "Sort by=Size"))
        );
    }

    #[test]
    fn a_font_keeps_its_size() {
        let fonts = fonts(MINE, "Geist", "Geist Mono");
        assert!(fonts.contains("\nfont=Geist,11,-1,5,400,"));
        assert!(fonts.contains("\nfixed=Geist Mono,10,-1,"));
        assert!(fonts.contains("\nsmallestReadableFont=Geist,8,"));
    }
}
