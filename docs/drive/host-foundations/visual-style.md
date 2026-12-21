# The host's visual style: a blueprint with a reviewer's pencil

Chosen part by part with the developer over nine rounds of mockups. Dark mode is settled; the
light version (the same drawing printed blue on white) comes next.

## Idea

The page is an engineering drawing. Structure is drawn with the conventions of technical
drawings (measure lines, title blocks, break lines, revision triangles, scale bars). What a
person should look at, and what they can press, is marked by hand with a pencil: lines that
wobble a little and cross at the corners. Colour always means something.

## Colour (dark)

| Token | Value | Use |
|---|---|---|
| page | `#0A2347` | the drawing, with a 20px grid at 5.5% white |
| band | `#051530` | the menu band, card title strips, title block cells, table headers |
| sheet | `#10305C` | cards |
| sheet2 | `#163A6B` | a card inside a card, picture plates |
| ink | `#F2F7FF` | text, buttons |
| soft | `#A9C4E8` | secondary text, quiet marks, drawing conventions |
| pen | `#FF8CBE` | what needs a person (marks) |
| chalk | `#FFE27A` | code, keys, section numbers, revision triangles, keyboard focus |
| ok | `#7DE3B1` | proven, live, a ticked box |

The grid never shows behind text: the menu sits on a solid band and text sits on sheets. Any
run of text longer than a label (a description, an agent's message, a timeline) sits on a
sheet; text on the grid is visual noise.

## Colour (light: the whiteprint)

The same drawing printed blue on white. Chosen over a violet diazo print and a light page with
the dark band kept.

| Token | Value |
|---|---|
| page | `#EEF3FA`, grid at 7% of ink |
| band | `#DCE6F4`, its text `#12357A`, quiet text `#4D689E` |
| sheet | `#FFFFFF` |
| sheet2 | `#F1F5FB` |
| ink | `#12357A` |
| soft | `#4D689E` |
| pen | `#D11F68`, white words on its fill |
| chalk (focus) | `#C98A00`; code is `#9A5B00`, since yellow is unreadable on white |
| key | `#8A5000`, keys and section numbers, 5.2:1 on the band and 6.5:1 on a sheet (chalk is 2.3:1 on the band) |
| ok | `#137A4B` |
| hatched margin | 13% of ink |

## Type

Atkinson Hyperlegible Next for everything, its mono for branches, commands and keys. Durations
are written without a space (`42s`, `15m`, `1h`).

## Cards, by attention

- **Most:** a sheet with a pencil frame whose lines cross at the corners. "Needs you" only.
- **Normal:** a sheet with a title strip (the heading on the band colour).
- **Less:** a sheet inside a hatched margin, like a section cut. Quiet things.
- **Inside a card:** a plain sheet2, no marks.
- Square corners everywhere. No stacked sheets, no crop marks.

## Marks, by attention

Snug to the words, with room before what follows.

- **Quiet:** corner ticks in soft.
- **Normal:** a sketched pen box, corners cross a little.
- **Strongest:** a pen fill with the box drawn over it, corners crossing far, the words on top
  in a dark ink.

- **Good news:** the strongest mark filled in ok green for an outcome worth seeing (passed);
  what is fine but not important (running, steady) takes the quiet mark. A status
  label is always a mark, never a hand made filled box and never a plain word in its place.

Marks are pink (or ok green for good news) and never show a key; buttons are white and show their key, so the two never
look alike.

## Buttons

- **Filled:** the pencil box filled with ink, dark words.
- **Outline:** the pencil box.
- **Text:** a word; an underline draws in on hover.
- **Hover:** the button is shaded in stroke by stroke (on a filled button the shading is dark,
  drawn over the fill), and lets go quickly.
- **Pressed:** the shading turns solid and the button shrinks to 95%, then both ease back
  (in 70ms, out 220 to 300ms), so a quick click never blinks. Nothing moves sideways.
- **Focus:** a chalk pencil box around it.
- **Disabled:** a dashed box, like a hidden line.
- The words always sit above every drawn layer.
- **Icons over words** for actions an icon says plainly (close is an X, search a magnifier);
  the word stays as the accessible name, and the tap target is at least 44px.
- **An input reads as an input:** a white field (sheet in dark) with a quiet frame and, for
  search, a magnifier.
- **Floating sheets** (the palette) keep a thin, quiet frame so they stand off the page; the
  strong crossing frame stays for "needs you". On a phone they open as a full screen sheet
  from the bottom with a close X and swipe down to close.

## Menu

The current page has the pencil box with shading. Hover draws the box in (340ms) and the
shading quickly (90ms per stroke, 9ms apart); leaving takes 140 to 180ms. Hovering the current
page shades it once more from the other direction.

## Loading

Each placeholder's outline is sketched, then shaded with one continuous pencil zigzag, then the
shading is rubbed out in the same direction and the outline fades. 2.6s per loop, rows 70ms
apart.

## Drawing conventions in use

- **Measure line** for an age or duration under a headline ("since 4 min").
- **Title block** cells with gaps for counts, and as the footer of every page (space, updated,
  sheet, live).
- **Break line**, drawn by hand, where a long list is folded ("9 more working").
- **Scale bar** on timelines.
- **Revision triangle**, drawn by hand, for how many rounds a session or proof took.
- **Revision table**: a session's or proof's history as a real table (header on the band
  colour, ruled rows, its own sheet).
- **Tolerance**: a timing is shown and marked only when it falls outside its usual range.
- **Approval stamp**: a double pencil box, tilted, for a proof a person signed off.
- **Drawn check boxes** with a pencil tick.
- **Change mark** on a picture: a sketched box whose lines cross at the corners; no written
  note beside it.

Dropped: balloon numbers, leaders with a dot, detail markers.

## How lines are drawn

- The wobble is baked into each path once (a line is split into short pieces, each bent a
  little). Never an SVG filter on anything that animates; it made the page crawl.
- A drawable stroke uses `pathLength="1"`, `stroke-dasharray: 1 1.2` and is hidden at
  `stroke-dashoffset: 1.1`, so a hidden stroke leaves no dot; strokes under 3px are skipped.
- Each stroke that should draw in after another is its own path, or one continuous path
  (browsers restart dashes at every subpath).
- Fills are set through `style`, since CSS beats SVG presentation attributes.
- Motion answers a person or shows something arriving; reduced motion turns it all off.
