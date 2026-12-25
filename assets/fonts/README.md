# Font

[MuseoModerno](https://github.com/Omnibus-Type/MuseoModerno) by Omnibus-Type, under the
[SIL Open Font License 1.1](OFL.txt). It is the only family of the interface, on the computer and on the
tablet.

Both files are the same Latin subset of the upright variable font, weights 100 to 900: ASCII, Latin-1,
Latin Extended-A and common punctuation and symbols. Anything else falls back to a system font.

| File | Used by | Why this format |
|---|---|---|
| `museo-moderno.ttf` | The desktop app | Rune, as built here, can't read WOFF2 |
| `museo-moderno.woff2` | The tablet page | Less than half the size |

A subset is a modified version, so the family inside the files is called "Studio Latin 09". That keeps
it apart from an installed MuseoModerno. The desktop app asks for that name; the page's `@font-face`
calls it "MuseoModerno".
