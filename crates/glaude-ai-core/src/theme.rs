//! Makes the site look like a libadwaita app. This is the only file that knows how claude.ai
//! is styled: it overrides the site's own CSS variables and nothing else. If the site renames
//! them, the rules stop matching and the page simply keeps its normal look.

/// The parts of the desktop's style that the user can change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Style {
    pub font: String,
    pub mono_font: String,
    /// The accent colour as CSS, such as `#3584e4`.
    pub accent: String,
}

/// libadwaita's named colours, which the header bar around the page uses too.
struct Palette {
    window: &'static str,
    sidebar: &'static str,
    popover: &'static str,
    text: &'static str,
    border: &'static str,
}

const LIGHT: Palette = Palette {
    window: "#fafafb",
    sidebar: "#ebebed",
    popover: "#ffffff",
    text: "rgb(0 0 6 / 80%)",
    border: "rgb(0 0 6 / 15%)",
};

const DARK: Palette = Palette {
    window: "#222226",
    sidebar: "#2e2e32",
    popover: "#36363a",
    text: "#ffffff",
    border: "rgb(255 255 255 / 15%)",
};

pub fn css(style: &Style) -> String {
    let font = format!("{}, \"Adwaita Sans\", system-ui, sans-serif", quoted(&style.font));
    let mono = format!("{}, \"Adwaita Mono\", monospace", quoted(&style.mono_font));
    let accent = &style.accent;
    let shared = [
        ("--cds-font-sans", font.as_str()),
        ("--cds-font-sans-display", &font),
        ("--cds-font-voice", &font),
        ("--font-anthropic-sans", &font),
        ("--font-anthropic-sans-display", &font),
        ("--font-anthropic-serif", &font),
        ("--font-ui", &font),
        ("--font-ui-serif", &font),
        ("--font-claude-response", &font),
        ("--cds-font-mono", &mono),
        ("--font-anthropic-mono", &mono),
        ("--font-mono", &mono),
        ("--cds-role-accent-fill", accent),
        ("--cds-fill-accent", accent),
        ("--cds-ring-focus-color", accent),
        ("--cds-radius", "9px"),
        ("--radius-lg", "12px"),
        ("--cds-radius-composer", "15px"),
    ];
    let mut css = rule("", &shared);
    css += &rule("[data-mode=\"light\"]", &colours(&LIGHT));
    css += &rule("[data-mode=\"dark\"]", &colours(&DARK));
    for (scheme, palette) in [("light", &LIGHT), ("dark", &DARK)] {
        css += &format!(
            "@media (prefers-color-scheme: {scheme}) {{\n{}}}\n",
            rule("[data-mode=\"system\"]", &colours(palette))
        );
    }
    css
}

fn colours(p: &Palette) -> [(&'static str, &'static str); 7] {
    [
        ("--cds-page-bg", p.window),
        ("--cds-surface-0", p.sidebar),
        ("--cds-surface-1", p.window),
        ("--cds-surface-sidebar", p.sidebar),
        ("--cds-surface-popover", p.popover),
        ("--cds-text-primary", p.text),
        ("--cds-border", p.border),
    ]
}

fn rule(mode: &str, variables: &[(&str, &str)]) -> String {
    let mut out = format!("html.cds-root{mode} {{\n");
    for (name, value) in variables {
        out += &format!("  {name}: {value} !important;\n");
    }
    out + "}\n"
}

/// A font name as a CSS string. Font names come from the desktop settings, so anything that
/// could end the string is dropped.
fn quoted(name: &str) -> String {
    let safe: String = name.chars().filter(|c| !c.is_control() && !matches!(c, '"' | '\\')).collect();
    format!("\"{safe}\"")
}

/// `#rrggbb` for colour channels from 0 to 1.
pub fn hex(red: f32, green: f32, blue: f32) -> String {
    let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", byte(red), byte(green), byte(blue))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> String {
        css(&Style { font: "Cantarell".into(), mono_font: "Fira Code".into(), accent: "#e66100".into() })
    }

    #[test]
    fn uses_the_fonts_and_accent_of_the_desktop() {
        let css = sample();
        assert!(css.contains("--cds-font-sans: \"Cantarell\", \"Adwaita Sans\", system-ui, sans-serif !important;"));
        assert!(css.contains("--font-mono: \"Fira Code\", \"Adwaita Mono\", monospace !important;"));
        assert!(css.contains("--cds-fill-accent: #e66100 !important;"));
    }

    #[test]
    fn colours_follow_the_mode_of_the_page() {
        let css = sample();
        let light = "html.cds-root[data-mode=\"light\"] {\n  --cds-page-bg: #fafafb !important;";
        let dark = "html.cds-root[data-mode=\"dark\"] {\n  --cds-page-bg: #222226 !important;";
        assert!(css.contains(light));
        assert!(css.contains(dark));
        assert!(css.contains(
            "@media (prefers-color-scheme: dark) {\nhtml.cds-root[data-mode=\"system\"] {\n  --cds-page-bg: #222226"
        ));
        assert_eq!(css.matches('{').count(), css.matches('}').count());
    }

    #[test]
    fn a_font_name_cannot_break_out_of_its_string() {
        assert_eq!(quoted("A\"; } body { x: \\\n"), "\"A; } body { x: \"");
    }

    #[test]
    fn colours_as_hex() {
        assert_eq!(hex(0.0, 0.5, 1.0), "#0080ff");
        assert_eq!(hex(-1.0, 2.0, 0.2), "#00ff33");
    }
}
