# Icons

One SVG per icon, drawn on a 24 unit grid for Strayink. The computer and the page draw these same
files; [DESIGN.md](../../DESIGN.md) has the rules of the set.

- `src/icons.rs` lists them. The control window draws them with Rune, and the server hands the drawings
  to the page as `/icons.js`, by file name: `<svg data-icon="pen">`.
- A new icon is a file here and a line in that list.
- `/icons.js` is not a file of `web/`. Whatever serves the page without the app, such as a fake server
  in a browser test, has to answer it with `export default {"pen": "<path …/>", …};`: each file's name,
  and what is inside its `<svg>`.
- Each `<path>` carries its own fill and stroke, in `currentColor`. Don't set either from CSS or from
  the code that draws it.
