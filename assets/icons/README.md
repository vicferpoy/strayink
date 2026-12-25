# Icons

One SVG per icon, drawn on a 24 unit grid for Strayink. The computer and the page draw these same
files; [DESIGN.md](../../DESIGN.md) has the rules of the set.

- `src/icons.rs` lists them. The control window draws them with Rune, and the server hands the drawings
  to the page as `/icons.js`, by file name: `<svg data-icon="pen">`.
- A new icon is a file here and a line in that list.
- Each `<path>` carries its own fill and stroke, in `currentColor`. Don't set either from CSS or from
  the code that draws it.
