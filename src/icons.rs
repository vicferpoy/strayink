//! The icons of the interface, one file each in `assets/icons`. The computer draws them with Rune,
//! and the server hands the same drawings to the tablet page.

use std::collections::BTreeMap;

use rune::Icon;

macro_rules! icons {
    ($($name:ident => $file:literal),* $(,)?) => {
        $(pub static $name: Icon =
            Icon::svg($file, include_str!(concat!("../assets/icons/", $file, ".svg")));)*
        static ALL: &[&Icon] = &[$(&$name),*];
    };
}

icons! {
    // Brushes and tools.
    PEN => "pen",
    FINELINER => "fineliner",
    MARKER => "marker",
    HIGHLIGHTER => "highlighter",
    BRUSH => "brush",
    CALLIGRAPHY => "calligraphy",
    DASHED => "dashed",
    NEON => "neon",
    TEXT => "text",
    SELECT => "select",
    ERASER => "eraser",
    FINGER => "finger",
    DROP => "drop",
    // Shapes.
    LINE => "line",
    ARROW => "arrow",
    DOUBLE_ARROW => "doublearrow",
    ELBOW => "elbow",
    RECTANGLE => "rectangle",
    ROUNDED => "rounded",
    ELLIPSE => "ellipse",
    TRIANGLE => "triangle",
    DIAMOND => "diamond",
    STAR => "star",
    BRACKET => "bracket",
    BUBBLE => "bubble",
    CHECK => "check",
    CROSS => "cross",
    NUMBER => "number",
    // The drawing.
    UNDO => "undo",
    REDO => "redo",
    ERASE => "clear",
    INK_SHOWN => "visibility",
    INK_HIDDEN => "hide",
    COPY => "copy",
    CAMERA => "camera",
    SNAPSHOTS => "snapshots",
    SAVE => "save",
    TRASH => "trash",
    ALERT => "alert",
    // The view and the windows.
    FREEZE => "freeze",
    RESUME => "resume",
    FULL => "full",
    EXIT => "exit",
    FLIP => "flip",
    UP => "up",
    DOWN => "down",
    CLOSE => "close",
    MORE => "more",
    LEFT => "left",
    RIGHT => "right",
    REFRESH => "refresh",
    GRIP => "grip",
    AWAY => "away",
    STOP => "stop",
    // What is shared, and the devices.
    DISPLAY => "display",
    WINDOW => "window",
    REGION => "region",
    OUTLINE => "outline",
    OUTLINE_OFF => "outlineoff",
    TABLET_WAITING => "waiting",
    TABLET_CONNECTED => "connected",
}

/// The tablet page's `icons.js`: what is inside each file's `<svg>`, by the name of the file.
pub fn module() -> String {
    let inner = |svg: &'static str| {
        let (_, rest) = svg.split_once('>').expect("an icon file starts with its svg tag");
        rest.rsplit_once("</svg>").expect("an icon file ends its svg tag").0
    };
    let drawings: BTreeMap<_, _> = ALL.iter().map(|icon| (icon.name, inner(icon.body))).collect();
    format!("export default {};", serde_json::to_string(&drawings).expect("strings always serialize"))
}
