# Logo

Two frame corners and a red stroke that escapes them. Red is `#e5484d`.

There are two drawings of it. At 24 physical px or less use the compact one, with straight returns and
wider openings; above that use the main one.

Rune loads only the 32 and 128 px images of `icon.ico` for the app's windows. The smaller ones show where
Windows reads the `.exe`, such as in Explorer.

| File | What it is | Used by |
|---|---|---|
| `mark.svg` | Main drawing | Source of the app icon and the lockups |
| `mark-small.svg` | Compact drawing | Source of the small app icons |
| `lockup-on-light.svg`, `lockup-on-dark.svg` | Mark and name | The README, and the dark one the control window and the tablet page |
| `app-icon-small.svg` | Compact drawing on a tile, 16 px grid | `icon.ico`, the tablet page's favicon |
| `app-icon-20.svg`, `app-icon-24.svg` | The same, snapped to the 20 and 24 px grids | `icon.ico` |
| `app-icon.svg` | Main drawing on a tile | `icon.ico` |
| `icon.ico` | Windows icon | The `.exe`, through `icon.rc` and `build.rs` |
| `app-icon-dock.svg` | Main drawing on a full tile, in the shape and margin of a macOS icon | `icon-dock.png` |
| `icon-dock.png` | 512 px render of it | The Dock on macOS |

## Making the icons again

`icon.ico` holds one image per size, all rendered from the SVG files with a transparent background:

| Size | Source |
|---|---|
| 16 | `app-icon-small.svg` |
| 20 | `app-icon-20.svg` |
| 24 | `app-icon-24.svg` |
| 32, 40, 48, 64, 128, 256 | `app-icon.svg`, with the tile's inset (`x`, `y`) rounded to a whole pixel: `round(size / 48)` px |

Store the images up to 128 px as 32-bit bitmaps and the 256 px one as PNG, as Rune asks in
`set_app_icon_resource`.

The lettering of the lockups is [Manrope](https://github.com/google/fonts/tree/main/ofl/manrope)
converted to paths, under the SIL Open Font License 1.1.
