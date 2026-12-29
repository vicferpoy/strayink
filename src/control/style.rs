//! Colors, type, icons, motion and the small pieces every screen of the control window shares.
//! The values are the ones of DESIGN.md.

use std::cell::RefCell;
use std::collections::HashMap;

use rune::{
    Color, Cursor, Curve, Easing, El, HelpLook, Icon, Pixels, Shadow, Shape, Spring, SurfaceFit,
    TextStyle, canvas, canvas_with, el, icon, row, text,
};

pub use crate::icons::*;
use crate::source::{Kind, Source};

pub const GROUND: u32 = 0x17181a;
pub const SURFACE: u32 = 0x222427;
pub const HOVER: u32 = 0x333539;
pub const RULE: u32 = 0x45484d;
/// Text, the selected tab, focus and the main button.
pub const PAPER: u32 = 0xf6f5f1;
pub const SECONDARY: u32 = 0xbcbec2;
/// Says that the ink is hidden on this computer.
pub const HIDDEN_INK: u32 = 0xffcc87;
/// Behind a picture that doesn't fill its box, and in place of one that couldn't be taken.
const PICTURE_GROUND: u32 = 0x101113;
const TRACK_OFF: u32 = 0x858a91;
const PAPER_HOVER: u32 = 0xdededa;

pub fn paint(color: u32) -> Color {
    Color::srgb(color)
}

/// The only family of the interface. `assets/fonts` says why the file calls it so.
pub const FAMILY: &str = "Studio Latin 09";
pub const FONT: &[u8] = include_bytes!("../../assets/fonts/museo-moderno.ttf");

// Nothing goes below 13 points, where this font's "rn" reads as "m".
pub const TAB: TextStyle = TextStyle::new(19.0, 550.0).lh(26.0).tracking(-0.4);
#[cfg(not(target_os = "linux"))]
pub const SOURCE_NAME: TextStyle = TextStyle::new(16.0, 580.0).lh(21.0);
pub const SESSION_NAME: TextStyle = TextStyle::new(18.0, 575.0).lh(24.0).tracking(-0.3);
pub const LEAD: TextStyle = TextStyle::new(17.0, 530.0).lh(26.0);
pub const SETTING: TextStyle = TextStyle::new(16.0, 495.0).lh(21.0);
pub const CONTROL: TextStyle = TextStyle::new(14.0, 530.0).lh(20.0);
pub const PROSE: TextStyle = TextStyle::new(14.0, 480.0).lh(21.0);
pub const SMALL: TextStyle = TextStyle::new(13.0, 460.0).lh(19.0);

// Movement runs on springs, so that an interrupted one keeps its velocity. Rune takes a spring's
// undamped period, which is 2π divided by the design's ω, or the design's time for the rest.
// Fades run on the design's "settle" curve.
const SETTLE: Easing = Easing::cubic(0.2, 0.0, 0.0, 1.0);

pub const PRESS: Spring = Spring::new(0.085, 0.0);
/// The stroke under the tabs, and the contents arriving with it: ω 34.
pub const TAB_TRAVEL: Spring = Spring::new(0.185, 0.0);
/// The contents of the tab that was left: ω 49.
pub const TAB_LEAVE: Spring = Spring::new(0.128, 0.0);
/// A source picture on its way to its place in the next state: ω 28.
pub const SOURCE_TRAVEL: Spring = Spring::new(0.224, 0.0);
pub const THUMB: Spring = Spring::new(0.22, 0.0);
pub const ARRIVE: Spring = Spring::new(0.24, 0.0);
pub const DETAILS_ARRIVE: Spring = Spring::new(0.2, 0.0);

pub const fn fade(seconds: f32) -> Curve {
    Curve::tween(seconds, SETTLE)
}

pub fn glyph(symbol: &'static Icon, size: f32, color: u32) -> El {
    icon(symbol, size).color(paint(color))
}

pub fn label(content: impl Into<String>, style: TextStyle, color: u32) -> El {
    text(content.into()).font(style).color(paint(color))
}

/// The mark beside the name of the app, `height` points high, in the proportions of
/// lockup-on-dark.svg. Each is drawn from its own file, as a shape takes no transform.
pub fn lockup(height: f32) -> El {
    // The mark is 1.16 times as high as the lettering, and the gap 0.28 times.
    let lettering = height / 1.16;
    row()
        .gap(0.28 * lettering)
        .items_center()
        .child(drawing(include_str!("../../assets/logo/mark-on-dark.svg"), height).label("Strayink"))
        .child(drawing(include_str!("../../assets/logo/wordmark-on-dark.svg"), lettering).a11y_hidden())
}

/// A logo file of filled paths, `height` points high.
pub fn drawing(svg: &'static str, height: f32) -> El {
    thread_local! {
        static LOGOS: RefCell<HashMap<&'static str, (El, f32)>> = RefCell::default();
    }
    LOGOS.with_borrow_mut(|logos| {
        let (canvas, aspect) = logos.entry(svg).or_insert_with(|| logo(svg)).clone();
        canvas.size(height * aspect, height)
    })
}

fn logo(svg: &str) -> (El, f32) {
    let values = |attribute| svg.split(attribute).skip(1).filter_map(|rest| rest.split('"').next());
    let mut view = values(r#"viewBox=""#).flat_map(str::split_whitespace).skip(2).filter_map(|side| side.parse().ok());
    let [width, tall]: [f32; 2] = std::array::from_fn(|_| view.next().expect("the logo has a view box"));
    let shape = values(r#" d=""#).zip(values(r##" fill="#"##)).fold(Shape::new(), |shape, (d, fill)| {
        shape.fill_svg(d, paint(u32::from_str_radix(fill, 16).expect("the logo has hex colors")))
    });
    (canvas(shape.view_box(width, tall)), width / tall)
}

/// The stroke under the selected tab, tapered at both ends.
pub fn tab_stroke() -> El {
    canvas_with(|[width, height], _| {
        // Curves of the design's drawing, in a box of 100 by 6: control point, then end.
        const CURVES: [[[f32; 2]; 2]; 4] = [
            [[36.0, 0.5], [99.0, 2.0]],
            [[101.0, 3.0], [98.0, 4.0]],
            [[76.0, 4.0], [2.0, 6.0]],
            [[-1.0, 6.0], [1.0, 3.0]],
        ];
        let mut from = [1.0, 3.0];
        let mut points = Vec::new();
        for [control, to] in CURVES {
            for step in 1..=6 {
                let t = step as f32 / 6.0;
                let at = |axis: usize| {
                    (1.0 - t) * (1.0 - t) * from[axis] + 2.0 * (1.0 - t) * t * control[axis] + t * t * to[axis]
                };
                points.push([at(0) * width / 100.0, at(1) * height / 6.0]);
            }
            from = to;
        }
        Shape::new().fill(points, paint(PAPER))
    })
}

/// How hints look: ink on paper, after a moment over something, or at once with the keyboard.
pub fn help_look() -> HelpLook {
    let shadow = Shadow { y: 2.0, blur: 6.0, color: Color::BLACK.alpha(0.13), ..Shadow::default() };
    HelpLook::system(true)
        .fill(paint(PAPER))
        .ink(paint(GROUND))
        .ring(0.0, Color::TRANSPARENT)
        .radius(5.0)
        .padding(10.0, 6.0)
        .font(TextStyle::new(13.0, 530.0).lh(19.0))
        .max_width(Some(330.0))
        .gap(7.0)
        .margin(6.0)
        .delay(0.48)
        .on_focus(true)
        .fade(0.09, 0.09, 1.0)
        .shadows([shadow])
}

/// Something to press: it takes the keyboard, and shrinks a little while it is held.
pub fn pressable(element: El, key: impl Into<String>, name: impl Into<String>) -> El {
    element
        .key(key.into())
        .role("button")
        .label(name)
        .focusable(true)
        .press_on_return()
        .focus_ring(2.0, 3.0, paint(PAPER))
        .cursor(Cursor::Pointer)
        .press_scale(0.955)
        .press_motion(PRESS, PRESS)
}

/// The looks of a button with a label.
pub enum Weight {
    /// The one thing to do: paper.
    Light,
    /// Beside a source: raised.
    Raised,
    /// An action of the session: a surface.
    Control,
    /// A way to something else: only words.
    Quiet,
    /// The way out of something floating.
    Plain,
}

/// A button with a label. Add its handler with `on_press`.
pub fn button(key: &str, name: &str, content: &str, symbol: Option<(&'static Icon, f32)>, weight: Weight) -> El {
    let (fill, hover, ink, height, pad) = match weight {
        Weight::Light => (paint(PAPER), PAPER_HOVER, GROUND, 40.0, 18.0),
        Weight::Raised => (paint(HOVER), HOVER, PAPER, 36.0, 10.0),
        Weight::Control => (paint(SURFACE), HOVER, PAPER, 40.0, 10.0),
        Weight::Quiet => (Color::TRANSPARENT, HOVER, SECONDARY, 36.0, 10.0),
        Weight::Plain => (Color::TRANSPARENT, HOVER, PAPER, 36.0, 10.0),
    };
    let style = match weight {
        Weight::Light => TextStyle::new(14.0, 610.0).lh(20.0),
        _ => CONTROL,
    };
    let base = row().h(height).px(pad).gap(8.0).center().radius(7.0).fill(fill).hover_fill(paint(hover));
    pressable(base, key, name)
        .children(symbol.map(|(symbol, size)| glyph(symbol, size, ink)))
        .child(label(content, style, ink))
}

pub fn icon_button(key: &str, name: &str, symbol: &'static Icon, size: f32) -> El {
    let base = row().size(36.0, 36.0).center().radius(7.0).hover_fill(paint(HOVER));
    pressable(base, key, name).child(glyph(symbol, size, PAPER))
}

pub fn source_icon(kind: Kind) -> &'static Icon {
    match kind {
        Kind::Screen => &DISPLAY,
        Kind::Window => &WINDOW,
        Kind::Region => &REGION,
    }
}

/// Match the same source in the chooser and the session so its picture travels between them.
pub fn picture(source: Source, pixels: Option<&Pixels>, [width, height]: [f32; 2]) -> El {
    let id = format!("picture-{source:?}");
    let ground = el().size(width, height).radius(5.0).fill(paint(PICTURE_GROUND)).center();
    ground
        .child(match pixels {
            Some(pixels) => el().w_full().h_full().radius(5.0).pixels_fit(pixels, SurfaceFit::Fit),
            None => glyph(source_icon(source.kind()), 28.0, SECONDARY),
        })
        .key(id.clone())
        .matched(id)
        .matched_motion(SOURCE_TRAVEL)
}

/// The two opposite corners that mark a source around its picture, `reach` points outside a box
/// of `[width, height]`. They take no room of their own.
#[cfg(not(target_os = "linux"))]
pub fn corners([width, height]: [f32; 2], reach: f32) -> El {
    let shape = canvas_with(|[width, height], _| {
        let (long, short, radius, line) = (25.0, 13.0, 6.0, 2.0);
        let inset = line / 2.0 + 1.0;
        let corner = |x: f32, y: f32, way: f32| {
            format!(
                "M{x} {}V{}Q{x} {y} {} {y}H{}",
                y + way * short,
                y + way * radius,
                x + way * radius,
                x + way * long,
            )
        };
        Shape::new()
            .stroke_svg(&corner(inset, inset, 1.0), line, rune::LineCap::Butt, paint(PAPER))
            .stroke_svg(&corner(width - inset, height - inset, -1.0), line, rune::LineCap::Butt, paint(PAPER))
    });
    shape.pin(Some(-reach), Some(-reach), None, None).size(width + 2.0 * reach, height + 2.0 * reach)
}

/// The whole row takes the press, but only the thumb moves.
pub fn switch(base: El, key: &str, name: &str, on: bool) -> El {
    pressable(base, key, name)
        .role("switch")
        .checked(on)
        .press_scale(1.0)
        .press_group()
}

pub fn switch_track(on: bool) -> El {
    // While held, the thumb widens towards the middle of the track.
    let widen = if on { -2.5 } else { 2.5 };
    el().size(40.0, 22.0)
        .radius(6.0)
        .fill(paint(TRACK_OFF))
        .child(
            el().key("paper")
                .pin(Some(0.0), Some(0.0), None, None)
                .size(40.0, 22.0)
                .radius(6.0)
                .fill(paint(PAPER))
                .opacity(if on { 1.0 } else { 0.0 })
                .opacity_motion(fade(0.16)),
        )
        .child(
            el().key("thumb")
                .pin(Some(3.0), Some(3.0), None, None)
                .size(16.0, 16.0)
                .offset(if on { 18.0 } else { 0.0 }, 0.0)
                .offset_motion(THUMB)
                .child(
                    el().size(16.0, 16.0)
                        .radius(4.0)
                        .fill(paint(GROUND))
                        .group_press()
                        .press_scale_xy(1.32, 1.0)
                        .press_offset(widen, 0.0)
                        .press_motion(Spring::new(0.08, 0.0), THUMB),
                ),
        )
}
