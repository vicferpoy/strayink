//! Colors, type, icons, motion and the small pieces every screen of the control window shares.
//! The values are the ones of DESIGN.md.

use rune::{
    Color, Cursor, Curve, Easing, El, HelpLook, Icon, Pixels, Shadow, Shape, Spring, SurfaceFit,
    TextStyle, canvas, canvas_with, el, icon, row, text,
};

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

macro_rules! icons {
    ($($name:ident => $body:literal),* $(,)?) => {
        $(pub static $name: Icon = Icon {
            name: stringify!($name),
            view: 24.0,
            body: concat!(
                r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">"#,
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
    CLOSE => r#"<path d="M6 6l12 12M18 6 6 18"/>"#,
    SNAPSHOTS => r#"<path d="M4 16l-1-11 13-1v2M8 9h13v11H8ZM9 18l4-4 3 3 2-2 3 3M17 12h.2"/>"#,
    REFRESH => r#"<path d="M20 9a8 8 0 1 0 0 6M20 4v5h-5"/>"#,
    CHECK => r#"<path d="M3 13l6 6L21 5"/>"#,
    COPY => r#"<path d="M9 10q0-2 2-2h8q2 0 2 2v9q0 2-2 2h-8q-2 0-2-2ZM15 8V5q0-2-2-2H5q-2 0-2 2v8q0 2 2 2h4"/>"#,
    ERASE => r#"<path d="M3 16Q2 15 3 14L13 4Q14 3 15 4L21 10Q22 11 21 12L13 20H7ZM7 10L16 19M13 20H22"/>"#,
    STOP => r#"<path fill="currentColor" d="M6 4h12q2 0 2 2v12q0 2-2 2H6q-2 0-2-2V6Q4 4 6 4Z"/>"#,
    HIDDEN => r#"<path d="m3 3 18 18M9 5q8-2 13 7l-3 4M6 7l-4 5q6 9 14 6m-7-9a4 4 0 0 0 6 6"/>"#,
    TABLET_WAITING => r#"<path d="M2 12V7Q2 4 5 4H13M22 12V17Q22 20 19 20H11M17 4H19Q22 4 22 7V8M7 20H5Q2 20 2 17V16"/>"#,
    TABLET_CONNECTED => r#"<rect x="2" y="4" width="20" height="16" rx="3"/><path d="M5.5 14Q10 7 11 11T18.5 9" stroke-width="2.1"/>"#,
    INK_SHOWN => r#"<path d="M2 7q0-3 3-3h14q3 0 3 3v10q0 3-3 3H5q-3 0-3-3ZM5 12q7-10 14 0-7 10-14 0ZM13.6 12a1.6 1.6 0 1 1-3.2 0 1.6 1.6 0 1 1 3.2 0"/>"#,
    INK_HIDDEN => r#"<path d="M3 2l18 20M9 4h10q3 0 3 3v9M2 8v9q0 3 3 3h10M6 11l-1 1q4 6 9 4m-3-8q4-1 8 4l-1 1"/>"#,
    SWAP => r#"<path d="M4 8h16l-4-4M20 16H4l4 4"/>"#,
    GRIP => r#"<path stroke-width="3" d="M9 6v.4M9 12v.4M9 18v.4M15 6v.4M15 12v.4M15 18v.4"/>"#,
    AWAY => r#"<path stroke-width="2.2" d="M5 12h14"/>"#,
    CHEVRON => r#"<path d="M5 9l7 7 7-7"/>"#,
    LEFT => r#"<path d="M15 5l-7 7 7 7"/>"#,
    RIGHT => r#"<path d="M9 5l7 7-7 7"/>"#,
    SAVE => r#"<path d="M12 3v12m-5-5l5 5 5-5M4 15v5h16v-5"/>"#,
    TRASH => r#"<path d="M3 6h18M9 6V3h6v3M5 6l1 15h12l1-15M10 10v7M14 10v7"/>"#,
    UNDO => r#"<path d="M8 4L3 9l5 5M3 9h12a5 5 0 0 1 0 10h-4"/>"#,
    ALERT => r#"<path d="M12 4l9 16H3zM12 10v4M12 17.2v.1"/>"#,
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
pub fn drawing(svg: &str, height: f32) -> El {
    let values = |attribute| svg.split(attribute).skip(1).filter_map(|rest| rest.split('"').next());
    let mut view = values(r#"viewBox=""#).flat_map(str::split_whitespace).skip(2).filter_map(|side| side.parse().ok());
    let [width, tall]: [f32; 2] = std::array::from_fn(|_| view.next().expect("the logo has a view box"));
    let shape = values(r#" d=""#).zip(values(r##" fill="#"##)).fold(Shape::new(), |shape, (d, fill)| {
        shape.fill_svg(d, paint(u32::from_str_radix(fill, 16).expect("the logo has hex colors")))
    });
    canvas(shape.view_box(width, tall)).size(height * width / tall, height)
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
#[derive(Clone, Copy, PartialEq)]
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

/// A button that is only an icon, with its name as its hint.
pub fn icon_button(key: &str, name: &str, symbol: &'static Icon, size: f32) -> El {
    let base = row().size(36.0, 36.0).center().radius(7.0).hover_fill(paint(HOVER));
    pressable(base, key, name).child(glyph(symbol, size, PAPER))
}

/// A picture of a source in a box of `[width, height]`, fitted whole, or `symbol` when there is none.
pub fn picture(pixels: Option<&Pixels>, symbol: &'static Icon, [width, height]: [f32; 2]) -> El {
    let ground = el().size(width, height).radius(5.0).fill(paint(PICTURE_GROUND)).center();
    ground.child(match pixels {
        Some(pixels) => el().w_full().h_full().radius(5.0).pixels_fit(pixels, SurfaceFit::Fit),
        None => glyph(symbol, 28.0, SECONDARY),
    })
}

/// The two opposite corners that mark a source around its picture, `reach` points outside a box
/// of `[width, height]`. They take no room of their own.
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

/// The track and thumb of a switch. The row around it takes the press, as a `press_group`.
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
