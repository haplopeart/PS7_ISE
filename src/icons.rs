//! SVG glyphs for the toolbar, drawn here instead of shipped as files — the way
//! v1 drew its pictures with GDI+, so the build needs no image assets.
//!
//! Single-path glyphs are painted with a `#000` placeholder and re-tinted by
//! the toolbar with the theme's text colour (`tinted` below). The shield is
//! the exception: it keeps the blue-and-yellow split the shell uses for
//! elevation everywhere else, so it contains no placeholder at all.

pub const NEW: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="#000" fill-rule="evenodd" d="M9 1H3.5v14h9V6zM9 2.7v2.8h2.8z"/></svg>"##;

pub const OPEN: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="#000" d="M1.5 3h4.7l1.6 2h6.7v8.5h-13z"/></svg>"##;

pub const SAVE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="#000" fill-rule="evenodd" d="M2 2h9.5L14 4.5V14H2zm2.6 0v3.6h6.4V2zM4.6 9h6.8v5H4.6z"/></svg>"##;

pub const RUN: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="#000" d="M4.5 2.2 13.5 8l-9 5.8z"/></svg>"##;

pub const RUN_SELECTION: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="#000" d="M2 3h7v1.6H2zm0 3.2h7v1.6H2zm0 3.2h4.6v1.6H2zM10.2 5.4l5.2 3.6-5.2 3.6z"/></svg>"##;

pub const STOP: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="#000" d="M3.2 3.2h9.6v9.6H3.2z"/></svg>"##;

pub const BREAKPOINT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="#c0303f" d="M8 2.2a5.8 5.8 0 1 0 0 11.6 5.8 5.8 0 0 0 0-11.6z"/></svg>"##;

pub const PANEL: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="#000" fill-rule="evenodd" d="M1.5 2.5h13v11h-13zm1.6 1.6v7.8h4.4V4.1zm6 0v7.8h4.4V4.1z"/></svg>"##;

pub const COMMANDS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="#000" d="M1.5 3h6v1.7h-6zm0 3.4h9v1.7h-9zm0 3.4h6v1.7h-6zm9.6-3.5 3.9 2.9-3.9 2.9z"/></svg>"##;

/// Windows' own elevation split: blue right half, yellow left, over a thin
/// dark outline.
pub const SHIELD: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="#2a56c6" d="M8 1.5 13.5 3.4v4.3c0 3.3-2.2 5.6-5.5 6.8z"/><path fill="#e8b62c" d="M8 1.5 2.5 3.4v4.3c0 3.3 2.2 5.6 5.5 6.8z"/><path fill="#3a3f4b" fill-rule="evenodd" d="M8 1.5 2.5 3.4v4.3c0 3.3 2.2 5.6 5.5 6.8 3.3-1.2 5.5-3.5 5.5-6.8V3.4zm0 1.4 4.3 1.4v3.4c0 2.6-1.7 4.5-4.3 5.6-2.6-1.1-4.3-3-4.3-5.6V4.3z"/></svg>"##;

pub const SUN: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="#000" fill-rule="evenodd" d="M8 4.8a3.2 3.2 0 1 0 0 6.4 3.2 3.2 0 0 0 0-6.4zM7.3.8h1.4v2.1H7.3zm0 12.3h1.4v2.1H7.3zM.8 7.3h2.1v1.4H.8zm12.3 0h2.1v1.4h-2.1zm-9.8-5 .9-.9 1.6 1.5-.9.9zm10.1 10.1.9-.9 1.5 1.6-.9.9zm-.8-11 .9.9-1.5 1.6-.9-.9zM4 11.5l.9.9-1.6 1.5-.9-.9z"/></svg>"##;

pub const MOON: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="#000" d="M10.4 1.6a6.4 6.4 0 1 0 4 12 7 7 0 0 1-8.4-9.5 6.5 6.5 0 0 1 4.4-2.5zM6.9 3a5.2 5.2 0 1 0 6.6 6.5A6.4 6.4 0 0 1 6.9 3z"/></svg>"##;

/// Swaps the `#000` placeholder for the tint; everything else is untouched.
fn tinted(markup: &str, tint: Option<iced::Color>) -> std::borrow::Cow<'_, str> {
    match tint {
        Some(c) => std::borrow::Cow::Owned(markup.replace("#000", &hex(c))),
        None => std::borrow::Cow::Borrowed(markup),
    }
}

pub fn handle(markup: &str, tint: Option<iced::Color>) -> iced::widget::svg::Handle {
    iced::widget::svg::Handle::from_memory(tinted(markup, tint).into_owned().into_bytes())
}

fn hex(c: iced::Color) -> String {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", q(c.r), q(c.g), q(c.b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tint_replaces_the_placeholder_and_nothing_else() {
        let markup = tinted(RUN, Some(iced::Color::from_rgb8(0x11, 0x22, 0x33)));
        assert!(
            markup.contains("fill=\"#112233\""),
            "tint must land: {markup}"
        );
        assert!(!markup.contains("#000"), "placeholder must be gone: {markup}");
    }

    #[test]
    fn other_fills_survive_the_tint() {
        let markup = tinted(BREAKPOINT, Some(iced::Color::from_rgb8(0x11, 0x22, 0x33)));
        assert!(
            markup.contains("#c0303f"),
            "the breakpoint red is not the placeholder: {markup}"
        );
    }

    #[test]
    fn shield_keeps_its_own_colours_under_a_tint() {
        // The shield carries no placeholder, so a tint leaves the elevation
        // split exactly as Windows draws it everywhere else.
        let markup = tinted(SHIELD, Some(iced::Color::from_rgb8(0xff, 0x00, 0x00)));
        assert!(markup.contains("#2a56c6") && markup.contains("#e8b62c"));
        assert!(!markup.contains("#ff0000"));
    }
}
