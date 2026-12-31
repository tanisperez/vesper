//! The colors of telaio in the words of Qt, KDE and GTK, for the applications that are not of Vesper.

use std::fmt::Write as _;

/// Red, green and blue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub u8, pub u8, pub u8);

impl Color {
    /// From `#rrggbb`. What comes after, as the alpha, is left out.
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#')?;
        let part = |at: usize| u8::from_str_radix(digits.get(at..at + 2)?, 16).ok();
        Some(Color(part(0)?, part(2)?, part(4)?))
    }

    fn distance(self, other: Self) -> u32 {
        let part = |a: u8, b: u8| u32::from(a.abs_diff(b)).pow(2);
        part(self.0, other.0) + part(self.1, other.1) + part(self.2, other.2)
    }

    fn kde(self) -> String {
        format!("{},{},{}", self.0, self.1, self.2)
    }

    fn css(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }
}

/// How the applications have to look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    /// Of the family of colors, such as `Indigo`.
    pub family: String,
    pub dark: bool,
    pub bg: Color,
    pub surface: Color,
    pub raised: Color,
    pub overlay: Color,
    pub border: Color,
    pub border_strong: Color,
    pub fg: Color,
    pub fg_muted: Color,
    pub accent: Color,
    pub accent_fg: Color,
    pub accent_text: Color,
    pub accent_subtle: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
}

/// The accents that GNOME lets choose, with the color of each one.
const ACCENTS: [(&str, Color); 9] = [
    ("blue", Color(0x35, 0x84, 0xe4)),
    ("teal", Color(0x21, 0x90, 0xa4)),
    ("green", Color(0x3a, 0x94, 0x4a)),
    ("yellow", Color(0xc8, 0x88, 0x00)),
    ("orange", Color(0xed, 0x5b, 0x00)),
    ("red", Color(0xe6, 0x2d, 0x42)),
    ("pink", Color(0xd5, 0x61, 0x99)),
    ("purple", Color(0x91, 0x41, 0xac)),
    ("slate", Color(0x6f, 0x83, 0x96)),
];

impl Look {
    /// What the user reads in a list of themes.
    pub fn name(&self) -> String {
        let mode = if self.dark { "Dark" } else { "Light" };
        format!("Vesper {} {mode}", self.family)
    }

    /// The name of its files.
    pub fn id(&self) -> String {
        self.name().replace(' ', "")
    }

    /// The accent of GNOME that looks more like the own one.
    pub fn accent_name(&self) -> &'static str {
        let nearest = ACCENTS
            .iter()
            .min_by_key(|(_, color)| color.distance(self.accent));
        nearest.map_or("blue", |(name, _)| name)
    }

    /// A color scheme of KDE, the content of a `.colors` file.
    pub fn kde(&self) -> String {
        let mut text =
            String::from("# Written by Vesper. It writes it again when its colors change.\n");
        let sets = [
            ("Button", self.raised, self.accent_subtle),
            ("Complementary", self.surface, self.raised),
            ("Header", self.surface, self.raised),
            ("Header][Inactive", self.surface, self.raised),
            ("Tooltip", self.overlay, self.raised),
            ("View", self.bg, self.surface),
            ("Window", self.surface, self.raised),
        ];
        for (set, normal, alternate) in sets {
            let colors = [
                ("BackgroundAlternate", alternate),
                ("BackgroundNormal", normal),
                ("DecorationFocus", self.accent),
                ("DecorationHover", self.accent),
                ("ForegroundActive", self.accent_text),
                ("ForegroundInactive", self.fg_muted),
                ("ForegroundLink", self.accent_text),
                ("ForegroundNegative", self.danger),
                ("ForegroundNeutral", self.warning),
                ("ForegroundNormal", self.fg),
                ("ForegroundPositive", self.success),
                ("ForegroundVisited", self.accent_text),
            ];
            group(&mut text, &format!("Colors:{set}"), &colors);
        }
        let on_accent = [
            "ForegroundActive",
            "ForegroundInactive",
            "ForegroundLink",
            "ForegroundNegative",
            "ForegroundNeutral",
            "ForegroundNormal",
            "ForegroundPositive",
            "ForegroundVisited",
        ];
        let mut selection = vec![
            ("BackgroundAlternate", self.accent),
            ("BackgroundNormal", self.accent),
            ("DecorationFocus", self.accent),
            ("DecorationHover", self.accent),
        ];
        selection.extend(on_accent.map(|name| (name, self.accent_fg)));
        group(&mut text, "Colors:Selection", &selection);
        let window = [
            ("activeBackground", self.surface),
            ("activeBlend", self.fg),
            ("activeForeground", self.fg),
            ("inactiveBackground", self.surface),
            ("inactiveBlend", self.fg_muted),
            ("inactiveForeground", self.fg_muted),
        ];
        group(&mut text, "WM", &window);
        let _ = write!(
            text,
            "\n[ColorEffects:Disabled]\nColor={}\nColorAmount=0\nColorEffect=0\nContrastAmount=0.65\n\
             ContrastEffect=1\nIntensityAmount=0\nIntensityEffect=0\n\
             \n[ColorEffects:Inactive]\nEnable=false\n\
             \n[General]\nColorScheme={}\nName={}\nshadeSortColumn=true\n\
             \n[KDE]\ncontrast=4\n",
            self.surface.kde(),
            self.id(),
            self.name()
        );
        text
    }

    /// The `gtk.css` of a theme of GTK 3: the one that comes inside of GTK with these colors.
    pub fn gtk3(&self) -> String {
        let base = if self.dark {
            "gtk-contained-dark"
        } else {
            "gtk-contained"
        };
        let mut css = format!(
            "/* Written by Vesper. It writes it again when its colors change. */\n\
             @import url(\"resource:///org/gtk/libgtk/theme/Adwaita/{base}.css\");\n\n"
        );
        let names = [
            ("theme_bg_color", self.surface),
            ("theme_fg_color", self.fg),
            ("theme_base_color", self.bg),
            ("theme_text_color", self.fg),
            ("theme_selected_bg_color", self.accent),
            ("theme_selected_fg_color", self.accent_fg),
            ("insensitive_fg_color", self.fg_muted),
            ("borders", self.border),
            ("warning_color", self.warning),
            ("error_color", self.danger),
            ("success_color", self.success),
            ("vesper_raised", self.raised),
            ("vesper_overlay", self.overlay),
            ("vesper_border_strong", self.border_strong),
            ("vesper_muted", self.fg_muted),
            ("vesper_accent_text", self.accent_text),
            ("vesper_accent_subtle", self.accent_subtle),
        ];
        for (name, color) in names {
            let _ = writeln!(css, "@define-color {name} {};", color.css());
        }
        css.push_str(GTK3);
        css
    }
}

/// The names that the icons like these may have for a dark or a light desktop, the better one first. The icons are
/// the ones that the user chose, and only their variant changes.
pub fn icons_for(current: &str, dark: bool) -> Vec<String> {
    let ends = ["-dark", "-Dark", "-light", "-Light"];
    let stem = ends.iter().find_map(|end| current.strip_suffix(end));
    let stem = stem.unwrap_or(current);
    let ends = if dark { &ends[..2] } else { &ends[2..] };
    let variants = ends.iter().map(|end| format!("{stem}{end}"));
    variants.chain([stem.to_string()]).collect()
}

/// A font as GTK names it, with the size of the one that was chosen.
pub fn gtk_font(current: &str, family: &str) -> String {
    let size = current.rsplit(' ').next().unwrap_or_default();
    let size = size.parse::<f32>().ok().filter(|size| *size > 0.0);
    format!("{family} {}", size.unwrap_or(10.0))
}

fn group(text: &mut String, name: &str, colors: &[(&str, Color)]) {
    let _ = writeln!(text, "\n[{name}]");
    for (name, color) in colors {
        let _ = writeln!(text, "{name}={}", color.kde());
    }
}

/// The parts of a GTK 3 window that have a color of their own in its theme.
const GTK3: &str = include_str!("gtk3.css");

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn look(accent: Color) -> Look {
        let color = Color(1, 2, 3);
        Look {
            family: "Blue Moon".to_string(),
            dark: true,
            bg: Color(21, 22, 26),
            surface: color,
            raised: color,
            overlay: color,
            border: color,
            border_strong: color,
            fg: color,
            fg_muted: color,
            accent,
            accent_fg: Color(255, 255, 255),
            accent_text: color,
            accent_subtle: color,
            success: color,
            warning: color,
            danger: color,
        }
    }

    #[test]
    fn a_color_is_read_with_or_without_alpha() {
        assert_eq!(Color::parse("#5b63e6"), Some(Color(0x5b, 0x63, 0xe6)));
        assert_eq!(Color::parse("#ffffff0d"), Some(Color(255, 255, 255)));
        assert_eq!(Color::parse("5b63e6"), None);
        assert_eq!(Color::parse("#5b6"), None);
    }

    #[test]
    fn the_accent_is_the_nearest_one() {
        assert_eq!(look(Color(0x5b, 0x63, 0xe6)).accent_name(), "blue");
        assert_eq!(look(Color(0x70, 0x80, 0x90)).accent_name(), "slate");
        assert_eq!(look(Color(0xe0, 0x30, 0x30)).accent_name(), "red");
    }

    #[test]
    fn the_icons_only_change_of_variant() {
        assert_eq!(
            icons_for("breeze-dark", false),
            ["breeze-light", "breeze-Light", "breeze"]
        );
        assert_eq!(
            icons_for("Papirus", true),
            ["Papirus-dark", "Papirus-Dark", "Papirus"]
        );
        assert_eq!(gtk_font("Noto Sans,  11.5", "Geist"), "Geist 11.5");
        assert_eq!(gtk_font("Cantarell", "Geist"), "Geist 10");
    }

    #[test]
    fn a_scheme_of_kde_has_every_set_once() {
        let text = look(Color(9, 8, 7)).kde();
        let groups: Vec<&str> = text.lines().filter(|line| line.starts_with('[')).collect();
        let mut once = groups.clone();
        once.sort_unstable();
        once.dedup();
        assert_eq!((groups.len(), once.len()), (13, 13));
        assert!(text.contains("[Colors:Header][Inactive]\n"));
        assert!(
            text.contains("[Colors:View]\nBackgroundAlternate=1,2,3\nBackgroundNormal=21,22,26\n")
        );
        assert!(text.contains("ColorScheme=VesperBlueMoonDark\nName=Vesper Blue Moon Dark\n"));
    }

    #[test]
    fn the_theme_of_gtk_defines_every_color_that_it_uses() {
        let css = look(Color(9, 8, 7)).gtk3();
        assert!(css.contains("gtk-contained-dark.css"));
        assert!(css.contains("@define-color theme_selected_bg_color #090807;"));
        for used in GTK3.split('@').skip(1) {
            let end = used.find(|c: char| c != '_' && !c.is_alphanumeric());
            let name = &used[..end.unwrap_or(used.len())];
            assert!(css.contains(&format!("@define-color {name} ")), "{name}");
        }
    }
}
