# Logo

Two frame corners and a red stroke that escapes them. Red is `#e5484d`.

There are two drawings of it. At 24 physical px or less use the compact one, with straight returns and
wider openings; above that use the main one. The symbol and the letters are used as they are: scale
each as a whole, and never redraw them or set the name in a font.

The colors are red `#e5484d` for the stroke in both themes, charcoal `#17191c` on light surfaces and
paper `#f6f5f1` on dark ones. Where `H` is the height of the lettering with the tail of the y, a
horizontal lockup has the symbol `1.16 H` high, a gap of `0.28 H` and both centered. Use it at 24 px
high or more, with `0.28 H` clear around it.

Rune loads only the 32 and 128 px images of `icon.ico` for the app's windows. The smaller ones show where
Windows reads the `.exe`, such as in Explorer.

| File | What it is | Used by |
|---|---|---|
| `mark.svg`, `mark-on-dark.svg` | Main drawing | Source of the app icon and the lockups, and the tray icon above 24 px; the dark one is also in the control window |
| `mark-small.svg`, `mark-small-on-dark.svg` | Compact drawing | Source of the small app icons, and the tray icon up to 24 px; the dark one is for dark surfaces, and is the bar's mark |
| `wordmark-on-dark.svg` | The name | The control window, beside the mark |
| `lockup-on-light.svg`, `lockup-on-dark.svg` | Mark and name | Light and dark surfaces. The tablet page uses the dark version. |
| `app-icon-small.svg` | Compact drawing on a tile, 16 px grid | `icon.ico`, the tablet page's favicon |
| `app-icon-20.svg`, `app-icon-24.svg` | The same, snapped to the 20 and 24 px grids | `icon.ico` |
| `app-icon.svg` | Main drawing on a tile, 74% of it wide | `icon.ico` and the Linux `.deb` launcher icon (`app.strayink.svg`) |
| `icon.ico` | Windows icon | The `.exe`, through `icon.rc` and `build.rs` |
| `app-icon-dock.svg` | The same on a full tile, in the shape and margin of a macOS icon | `icon-dock.png` |
| `icon-dock.png` | 512 px render of it | The Dock on macOS |

## Making the icons again

`icon.ico` holds one image per size, all rendered from the SVG files with a transparent background:

| Size | Source |
|---|---|
| 16 | `app-icon-small.svg` |
| 20 | `app-icon-20.svg` |
| 24 | `app-icon-24.svg` |
| 32, 40, 48, 64, 128, 256 | `app-icon.svg`, with the tile's inset rounded to a whole pixel, `round(size / 48)` px, and the drawing following the tile |

Store the images up to 128 px as 32-bit bitmaps and the 256 px one as PNG, as Rune asks in
`set_app_icon_resource`.
