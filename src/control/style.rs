//! Colors, type, icons and the small pieces every screen of the control window shares.

use rune::{
    Color, Cursor, El, Icon, LineCap, Pixels, Shape, Spring, SurfaceFit, TextStyle, canvas, col, el,
    icon, row, text,
};
use rune_kit_core::{Kit, PaletteSeed};

pub const BACKGROUND: u32 = 0x0f1011;
pub const SURFACE: u32 = 0x18191b;
/// The dark backdrop of a thumbnail.
pub const WELL: u32 = 0x0a0a0b;
pub const TEXT: u32 = 0xf3f5f7;
pub const MUTED: u32 = 0xa8acb3;
pub const FAINT: u32 = 0x777b83;
/// Marks what is selected and fills the main button, with `ON_STRONG` on top.
pub const STRONG: u32 = 0xf3f5f7;
pub const ON_STRONG: u32 = 0x181a1d;
/// Only for the logo and the ink.
const RED: u32 = 0xe5484d;
pub const SUCCESS: u32 = 0x3dd68c;
pub const WARNING: u32 = 0xffb224;

/// The only family of the interface. `assets/fonts` says why the file calls it so.
pub const FAMILY: &str = "Studio Latin 09";
pub const FONT: &[u8] = include_bytes!("../../assets/fonts/museo-moderno.ttf");

// Nothing goes below 13 points, where this font's "rn" reads as "m".
pub const TITLE: TextStyle = TextStyle::new(25.0, 650.0);
pub const HEADING: TextStyle = TextStyle::new(16.0, 600.0);
pub const BODY: TextStyle = TextStyle::new(14.0, 550.0).lh(20.0);
pub const LABEL: TextStyle = TextStyle::new(14.0, 600.0).lh(18.0);
pub const SMALL: TextStyle = TextStyle::new(13.0, 550.0).lh(18.0);

macro_rules! icons {
    ($($name:ident => $body:literal),* $(,)?) => {
        $(pub static $name: Icon = Icon {
            name: stringify!($name),
            view: 24.0,
            body: concat!(
                r#"<g fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">"#,
                $body,
                "</g>",
            ),
        };)*
    };
}

icons! {
    DISPLAY => r#"<rect x="3" y="4" width="18" height="12.5" rx="2"/><path d="M8.5 20.5h7M12 16.5v4"/>"#,
    WINDOW => r#"<rect x="3" y="4.5" width="18" height="15" rx="2.5"/><path d="M3 9h18M6.5 6.8h.01M9 6.8h.01"/>"#,
    REGION => r#"<path d="M4 8V6a2 2 0 0 1 2-2h2M11 4h2M16 4h2a2 2 0 0 1 2 2v2M20 11v2M20 16v2a2 2 0 0 1-2 2h-2M13 20h-2M8 20H6a2 2 0 0 1-2-2v-2M4 13v-2"/>"#,
    REFRESH => r#"<path d="M19.5 9.5A8 8 0 0 0 5 8.5M4.5 14.5A8 8 0 0 0 19 15.5M5 4v4.5h4.5M19 20v-4.5h-4.5"/>"#,
    COPY => r#"<rect x="8.5" y="8.5" width="11" height="11" rx="2.5"/><path d="M15.5 8.5v-2a2 2 0 0 0-2-2h-7a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h2"/>"#,
    CHECK => r#"<path d="M5 12.5l4.5 4.5L19 7"/>"#,
    ERASER => r#"<path d="M7 20h12M5.5 16.5l-1-1a2 2 0 0 1 0-2.8l8.2-8.2a2 2 0 0 1 2.8 0l3.5 3.5a2 2 0 0 1 0 2.8L11 18.8a4 4 0 0 1-5.5-2.3zM8.5 9l6.5 6.5"/>"#,
    TABLET => r#"<rect x="4" y="3" width="16" height="18" rx="2.5"/><path d="M11 17.5h2"/>"#,
    ALERT => r#"<path d="M12 4.5l8.5 14.5h-17zM12 10v4M12 16.8h.01"/>"#,
}

/// The mark with the name of the app, as `lockup-on-dark.svg` draws them. This is the drawing for
/// heights above 24 px.
pub fn lockup(height: f32) -> El {
    const SVG: &str = include_str!("../../assets/logo/lockup-on-dark.svg");
    const VIEW: (f32, f32) = (377.0, 96.0);
    // The three paths of the drawing, in order: the corners, the ink and the name.
    let mut paths = SVG.split(r#" d=""#).skip(1).filter_map(|rest| rest.split('"').next());
    let [corners, ink, name] = std::array::from_fn(|_| paths.next().unwrap_or_default());
    let mark = Shape::new()
        // The view box scales the paths but not the width of a stroke.
        .stroke_svg(corners, 10.0 * height / VIEW.1, LineCap::Round, Color::srgb(TEXT))
        .fill_svg(ink, Color::srgb(RED))
        .fill_svg(name, Color::srgb(TEXT))
        .view_box(VIEW.0, VIEW.1);
    canvas(mark).size(height * VIEW.0 / VIEW.1, height).label("Inkpane")
}

pub fn kit() -> Kit {
    let seed = PaletteSeed {
        bg: Color::srgb(BACKGROUND),
        fg: Color::srgb(TEXT),
        accent: Color::srgb(STRONG),
    };
    let mut kit = Kit::from_palette(seed);
    // The labels of the segmented control.
    kit.ty.ui = LABEL;
    kit.c.border_focus = Color::srgb(STRONG);
    // The track of a switch that is on is light, so its knob can't be white.
    kit.c.knob_on = Color::srgb(ON_STRONG);
    kit
}

/// A color of white at `opacity`, for borders and washes on dark surfaces.
pub fn wash(opacity: f32) -> Color {
    Color::WHITE.alpha(opacity)
}

/// Something to press, with its hover, press and keyboard focus looks.
pub fn pressable(element: El, key: impl Into<String>, label: impl Into<String>) -> El {
    element
        .key(key.into())
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .focus_ring(2.0, 2.0, Color::srgb(STRONG))
        .cursor(Cursor::Pointer)
        .hover(wash(0.06))
        .press(Color::BLACK.alpha(0.18))
}

/// How much a button stands out.
#[derive(Clone, Copy, PartialEq)]
pub enum Weight {
    Primary,
    Secondary,
    Quiet,
}

/// The look of a button with a label. Add its handler with `on_press`.
pub fn button(key: &str, label: &str, symbol: Option<&'static Icon>, weight: Weight) -> El {
    let (fill, border, ink) = match weight {
        Weight::Primary => (Color::srgb(STRONG), Color::TRANSPARENT, Color::srgb(ON_STRONG)),
        Weight::Secondary => (wash(0.06), wash(0.09), Color::srgb(TEXT)),
        Weight::Quiet => (Color::TRANSPARENT, Color::TRANSPARENT, Color::srgb(MUTED)),
    };
    let base = row().h(36.0).px(14.0).gap(8.0).center().radius(10.0).fill(fill).border(1.0, border);
    let base = pressable(base, key, label);
    // A light button darkens under the pointer, as a light wash wouldn't show.
    let base = if weight == Weight::Primary { base.hover(Color::BLACK.alpha(0.08)) } else { base };
    base.children(symbol.map(|symbol| icon(symbol, 16.0).color(ink)))
        .child(text(label).font(LABEL).color(ink))
}

/// A thumbnail on its dark backdrop, or `symbol` while there is none.
pub fn thumbnail(pixels: Option<&Pixels>, symbol: &'static Icon, height: f32) -> El {
    let well = el().w_full().h(height).radius(10.0).fill(Color::srgb(WELL)).center();
    match pixels {
        Some(pixels) => well.child(el().w_full().h_full().radius(10.0).pixels_fit(pixels, SurfaceFit::Fit)),
        None => well.child(icon(symbol, 28.0).color(Color::srgb(FAINT))),
    }
}

/// A title with its explanation under it.
pub fn heading(title: &str, detail: &str) -> El {
    titled(title, text(detail).font(BODY).color(Color::srgb(MUTED)).wrap())
}

/// A heading with something else than plain text under its title.
pub fn titled(title: &str, detail: El) -> El {
    col().gap(6.0)
        .child(text(title).font(TITLE).color(Color::srgb(TEXT)).role("heading"))
        .child(detail)
}

/// A rounded surface that groups what belongs together.
pub fn panel() -> El {
    col().radius(14.0).fill(Color::srgb(SURFACE)).border(1.0, wash(0.07))
}

/// A status light. It stays still, so that waiting costs no CPU.
pub fn dot(color: u32) -> El {
    let color = Color::srgb(color);
    el().size(14.0, 14.0)
        .center()
        .radius(7.0)
        .fill(color.alpha(0.18))
        .child(el().size(8.0, 8.0).radius(4.0).fill(color))
}

/// The curve screens and notices arrive on.
pub fn arrival() -> Spring {
    Spring::new(0.45, 0.0)
}
