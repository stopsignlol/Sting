# Sting Browser · Track B1 · Documents + B2 · Layout + B3 · Software Rasterizer + B4 · Typography, Flex & Hit-Testing

> **Honest scope:** B1 is an offline local HTML **document client** (parsing,
> bounded DOM, CSS selector matching, link/form/accessible-name extraction,
> deterministic DOM snapshots). B2 adds a **pure-Sting CSS block box-model
> layout engine** and layout dump. B3 adds **`#id`/`.class`/compound stylesheet
> selectors with specificity**, **CSS colors**, **color inheritance**, and a
> **pure-Sting RGB24 software rasterizer** (backgrounds, 4-sided borders, clipped
> nested rectangles, 5×7 bitmap ASCII font, binary PPM P6 & 24-bit BMP export).
> B4 adds **`font-size` integer glyph scaling (1×/2×/3×)**, **`line-height`**,
> **inherited `text-align` (`left`/`center`/`right`)**, **`display: flex`
> (`row`/`column` + `gap`)**, **`display: inline-block`**, and **clip-aware
> interactive hit-testing & link inspection** (`layout_hit_test`,
> `layout_link_at`, `sting-dom hit`).
> There is still **no grid/table/positioned/float layout**, **no TrueType/
> Unicode fonts**, **no alpha blending/gradients/images/rounded corners**,
> **no descendant/combinator selectors inside `<style>` sheets**,
> **no JavaScript engine**, **no network/HTTP/TLS transport**, and **zero
> Chromium or WebView dependencies**.

Implemented **100% in Sting** (`browser/*.sting`), linked solely against `libc`.

## Files

| File | Role |
|---|---|
| `browser/dom.sting` | Bounded, checked DOM arena stored in 3 `Buf` handles (`nodes`, `attrs`, `pool`) with hard ceilings on node count, attribute count, nesting depth, and string pool bytes. Deterministic cleanup via `dom_free`. |
| `browser/html_parse.sting` | Checked HTML5-subset tokenizer & tree builder with entity decoding, comments, void elements, inert raw-text `<script>`/`<style>` handling, duplicate-attribute skipping, and unclosed/stray tag recovery. |
| `browser/selector.sting` | CSS selector parser & iterative matcher (`*`, tag, `#id`, `.class`, `[attr]`, `[attr=val]`, chained compound selectors, descendant combinator, comma lists), plus link extraction, form extraction, accessible-name extraction, and deterministic DOM snapshot serialization. |
| `browser/cli.sting` | Standalone local HTML CLI (`sting-dom`) using `arg_count()` / `arg_get(i)`. Reads local files up to 65,536 bytes. |
| `browser/doc_test.sting` | Self-checking test suite (`fn main() -> i32`, exits `0` on full pass) covering 12 test groups including limit enforcement, `<script>` isolation, malformed recovery, golden snapshots, and an 80-cycle `Buf` slot leak check (`STING_BUF_MAX = 64`). |
| `browser/layout.sting` | B2/B3/B4 CSS declaration parser (inline `style` + `<style>` sheets with `*`/`tag`/`.class`/`#id`/compound selectors & specificity), CSS colors (`#RGB`, `#RRGGBB`, 20 named colors), block / flex (`row`/`column` + `gap`) / `inline-block` layout engine, typography (`font-size` 8..48 → 1×/2×/3×, `line-height`, `text-align`), parallel style records (12 LE u27 fields), `layout_compute_styled`, `layout_hit_test`, `layout_link_at`, and `serialize_layout_dump`. |
| `browser/layout_test.sting` | B2 self-checking test suite (`fn main() -> i32`, exits `0` on full pass): 14 test groups covering stacking, box model, percentages, wrapping, cascade/inline override, `display:none`, skipped tags, root resolution, errors, golden dump, custom metrics, and a 100-cycle `Buf` leak check. |
| `browser/layout_demo.html` | B2 CLI fixture (`<style>` sheet + inline styles + nested blocks + wrapping footer + `display:none`). |
| `browser/render.sting` | B3/B4 pure-Sting RGB24 software rasterizer (`1..1024 × 1..1024`, checked `≤ 4 MiB`), background fills, 4-sided borders, clipped nested rectangles, base32 5×7 bitmap font (ASCII `0x20..=0x7E`) with integer 1×/2×/3× scaling (`draw_glyph_scaled_clipped`) and `text-align` (`left`/`center`/`right`), PPM (P6) & 24-bit bottom-up BMP encoders. |
| `browser/render_test.sting` | B3 self-checking test suite (`fn main() -> i32`, exits `0` on full pass): 11 test groups covering color parsing, specificity & source order, inheritance & borders, exact pixel checks, clipping, 5×7 glyph coverage, PPM P6, BMP header/row-padding/BGR, bounds errors, determinism, and a 50-cycle `Buf` leak check (`STING_BUF_MAX = 64`). |
| `browser/render_demo.html` | B3 CLI fixture exercising `#id`/`.class`/compound specificity, hex & named colors, color inheritance, inline overrides, borders, clipped nested box, and 5×7 bitmap text. |
| `browser/b4_test.sting` | B4 self-checking test suite (`fn main() -> i32`, exits `0` on full pass): 11 test groups covering `font-size` clamping/inheritance/scaling, 2×/3× pixel-doubled glyph ratios, `text-align` placement, `line-height`, `flex-direction: row`/`column` + `gap`, `inline-block` shrink-to-fit & wrapping, clip-aware `layout_hit_test`, `layout_link_at` ancestor walk, render determinism, and a 50-cycle `Buf` leak check. |
| `browser/b4_demo.html` | B4 dashboard/article fixture exercising scaled `h1` (`24px`/3×) & `h2` (`16px`/2×), centered header, horizontal flex navbar (`<a>` links + `gap`), side-by-side flex cards, `inline-block` badges, right-aligned footer, `line-height`, borders, colors, and `display:none`. |

## Safety & Resource Model

- **Offline only:** Zero sockets, HTTP calls, or external fetches.
- **No script execution:** `<script>` and `<style>` bodies are captured verbatim as inert `NODE_TEXT` nodes (never parsed as HTML, never entity-decoded, never executed) and excluded from accessible names and text content.
- **Hard ceilings (defaults in `dom.sting`, configurable via `dom_new_with_limits`):**
  - `DEFAULT_MAX_NODES = 4096` (`ERR_NODE_LIMIT = -2`)
  - `DEFAULT_MAX_ATTRS = 8192` (`ERR_ATTR_LIMIT = -3`)
  - `DEFAULT_MAX_DEPTH = 64` (`ERR_DEPTH_LIMIT = -4`)
  - `DEFAULT_MAX_POOL = 65536` (`ERR_POOL_LIMIT = -5`)
  - CLI input cap: `65536` bytes; CLI output cap: `131072` bytes.
- **Zero unchecked indexing / zero `Buf` leaks:** Every node/attr/pool access goes through checked `Buf` helpers. Each `Dom` owns exactly 3 `Buf` handles freed by `dom_free`; temporary parser/selector scratch `Buf`s are freed before every return path.
- **Error codes:**
  - `dom.sting`: `0` ok, `-1` invalid arg/handle, `-2` node limit, `-3` attr limit, `-4` depth limit, `-5` pool limit, `-6` OOB, `-7` alloc failure.
  - `selector.sting`: `-10` syntax error, `-11` complexity limit exceeded.
  - `layout.sting`: `0` ok, `-1` invalid arg/DOM/metrics, `-2` limit (box count or coordinate field > 10,000,000 px), `-3` allocation failure, `-4` invalid viewport (`viewport_w <= 0` or `viewport_h <= 0`).
  - `render.sting`: `0` ok, `-1` invalid arg/canvas/DOM, `-2` limit (`> 4 MiB` buffer cap), `-3` allocation failure, `-4` invalid viewport (outside `1..1024 × 1..1024`), `-5` I/O failure.

## Implemented Subset & Explicit Limitations

### HTML (`html_parse.sting`)
- **Supported:** `<!DOCTYPE ...>`, declarations `<!...>` / `<?...?>` (skipped), comments `<!-- ... -->` (unclosed comments run safely to EOF), start/end/self-closing tags (tag and attribute names ASCII-lowercased), double-quoted / single-quoted / unquoted / boolean attributes, duplicate attribute keeps first, void elements (`area`, `base`, `br`, `col`, `embed`, `hr`, `img`, `input`, `link`, `meta`, `param`, `source`, `track`, `wbr`), raw-text `<script>`/`<style>`, entities (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&#39;`, `&apos;`, `&nbsp;`, decimal `&#NNN;`, hex `&#xHHH;`), bare `<` preserved as text, stray closing tags ignored, unclosed tags recovered on ancestor close or EOF, implied auto-close for `p`, `li`, `dt`, `dd`, `td`, `th`, `tr`, `option`.
- **Not implemented:** Full HTML5 adoption-agency / foster-parenting / block-inside-`<p>` tree builder rules, full WHATWG named-entity table (only the core subset above), namespace-aware SVG/MathML parsing, streaming incremental parsing.

### Selectors & Extractors (`selector.sting`)
- **Supported:** `*`, `tag`, `#id`, `.class` (whitespace-separated token match), `[attr]`, `[attr=val]` / `[attr="val"]` / `[attr='val']`, chained compound selectors (`a.nav#home[href]`), descendant combinator (`div p`), selector lists (`h1, h2`). Max 32 compound steps, 64 filters, 2048 selector pool bytes.
- **Not implemented:** Child (`>`), adjacent/general sibling (`+`, `~`), pseudo-classes/elements (`:nth-child`, `:hover`), substring attribute operators (`^=`, `$=`, `*=`).
- **Links:** Every `<a href="...">` emitted as `LINK\t<href>\t<accessible_name>\n`.
- **Forms:** Every `<form>` emitted as `FORM\t<method_lower>\t<action>\n` followed by descendant `<input>` lines `  INPUT\t<name>\t<type_lower>\t<value>\n` (nested `<form>` skipped). Form *submission* over HTTP is out of scope for B1 (no network transport).
- **Accessible name precedence:** `aria-label` > `alt` > collapsed text content (skipping `<script>`/`<style>`) > descendant `<img alt>` > `placeholder` > `value` (for `input` type `submit`/`button`/`reset`) > `title`.
- **Snapshots:** Deterministic indented tree (`document`, `elem <tag> k="v"`, `text "..."`, `comment "..."`); pure-whitespace text nodes are omitted from snapshot output.

### Layout Engine, Rasterizer & Hit-Testing — Track B2 / B3 / B4 (`layout.sting`, `render.sting`)

- **CSS input (updated in B3/B4):** every `<style>` element's first text child is parsed as a stylesheet (with `/* ... */` comments skipped both inside and outside `{ ... }`). Supported selectors: `*`, `tag`, `.class`, `#id`, compound selectors (`div.card#hero`), and comma-separated lists, sorted by CSS specificity (`#id` = 10,000, `.class` = 100, `tag` = 1, `*` = 0) with source-order tie-breaking. Inline `style="..."` attributes override all stylesheet rules. Each sheet/inline style is capped at `MAX_CSS_BYTES = 16384` bytes; up to 256 matched rules per element are sorted via insertion sort.
- **Supported properties:** `display` (`block` | `flex` | `inline-block` | `none`), `flex-direction` (`row` | `column`, default `row`), `gap` (`px`/`%`), `width`, `height`, `margin`, `padding` (1–4 value shorthands), `margin-top|right|bottom|left`, `padding-top|right|bottom|left`, `border` (first px length = width, first valid color = border color), `border-top|right|bottom|left` (px length + optional color), `border-color`, `background-color`, `background` (first color token or `transparent`), `color` (inherited; default `#000000`), `font-size` (`px`, clamped `8..48`, inherited; mapped to integer scale `1` for `8..15`, `2` for `16..23`, `3` for `24..48`), `line-height` (`px` or `normal`, inherited), `text-align` (`left` | `center` | `right`, inherited). Units: `px`/unitless; `%` for width/height/margin/padding/gap; `auto` for width/height. Colors: `#RGB`, `#RRGGBB`, `transparent`, and 20 named colors (`black`, `white`, `red`, `green`, `blue`, `gray`/`grey`, `yellow`, `cyan`/`aqua`, `magenta`/`fuchsia`, `orange`, `navy`, `silver`, `maroon`, `purple`, `teal`, `olive`, `lime`).
- **Box model & layout modes:**
  - Explicit `width`/`height` are **border-box** dimensions. `width:auto` in block flow fills containing content width minus margins/borders/padding. Vertical margins **never collapse**.
  - **`display: flex; flex-direction: row; gap: G`:** element children placed left-to-right separated by `gap`; explicit `width` items keep exact width, `width:auto` items split remaining width evenly (with `+1px` remainder distribution across the first `rem % n_auto` items). Container auto height = `max(mt + bh + mb)`. Implemented in two zero-allocation passes over direct children.
  - **`display: flex; flex-direction: column; gap: G`:** vertical block stacking with `gap` between consecutive visible element children.
  - **`display: inline-block`:** explicit width or shrink-to-fit width from direct text content (clamped to containing width), placed horizontally with line wrapping when a sibling overflows `cw`.
  - `%` widths/margins/padding/gap resolve against containing block content width; `%` heights resolve when containing height is definite, else `auto`. Integer px geometry, clamped `>= 0`, capped at `10,000,000` px.
- **Text:** each text byte (spaces included) advances `font_w * font_scale` px (base `font_w` default `8`); wrapping is greedy at byte granularity (not word-aware); each line contributes `eff_line_h` px (explicit `line-height`, else `base_line_h * font_scale`, base default `16`). Leading whitespace on a line is ignored; trailing whitespace on a line does not skew `center`/`right` alignment; whitespace-only text nodes have zero height.
- **Root & skipped tags:** `<head>`, `<script>`, and `<style>` are never laid out. The root container is the first `<html>` element, else the first `<body>` element, else the document node. Its element children are stacked against the viewport arguments; the root container itself is not emitted as a box — so an `<html>` document emits `<body>` as its top-level box, while a bare fragment emits its top-level elements. There are no UA default margins/heights for `<html>`/`<body>`/headings/paragraphs.
- **Box & style records (appended API):** `layout_compute(&d, vw, vh, boxes_out)` / `layout_compute_ex(&d, vw, vh, boxes_out, font_w, line_h)` clear `boxes_out` and append 12 little-endian u27 fields (48 bytes) per box: `node, parent+1, depth, x, y, w, h, content_x, rel_y, content_w, content_h, content_y`. `layout_compute_styled` / `layout_compute_styled_ex` additionally populate a parallel `styles_out` buffer (12 LE u27 fields = 48 bytes per box: `flags, bg_rgb, fg_rgb, border_rgb, bt, br, bb, bl, font_size, font_scale, text_align, eff_line_h`), read via `layout_style_*`.
- **Hit-testing & link inspection (B4):**
  - `layout_hit_test(&d, boxes, x, y) -> i32`: computes parent-clipped border-box rects matching `render.sting` painter's order and scans in reverse paint order, returning the deepest painted box's DOM node index at `(x, y)`, or `-1` on miss/invalid/negative coordinates.
  - `layout_link_at(&d, boxes, x, y, out_href) -> i32`: clears `out_href`, hit-tests `(x, y)`, and walks DOM ancestors for the enclosing `<a href="...">`. If found, writes the `href` into `out_href` and returns the `<a>` DOM node index (`>= 0`); else returns `-1`.
- **Layout dump:** `serialize_layout_dump(&d, boxes, out)` appends one line per box in pre-order: `2*depth spaces + <tag> + " " + x + " " + y + " " + w + " " + h + "\n"` (tags lowercased). It appends to `out`; callers clear `out` if reusing it. `append_i32(out, v)` is also public.
- **Software rasterizer (`render.sting`):**
  - Viewport capped at `1..1024 × 1..1024` with checked `≤ 4,194,304` byte cap on RGB24 canvas and BMP output.
  - Painter's order DFS pass on top of a white (`#FFFFFF`) background: background fill, 4-sided borders (using `border_rgb`, defaulting to `fg_rgb`), and direct text nodes placed in flow order with per-box `font_scale`, `eff_line_h`, and `text-align`.
  - **Clipping:** every box clips its background, borders, text, and descendants against the intersection of the viewport and its parent's clipped border-box rectangle.
  - **5×7 bitmap font:** 95 printable ASCII glyphs (`0x20..=0x7E`) stored as a compact 665-byte base32 string literal (zero external font files). Drawn as crisp `scale × scale` pixel blocks (`1×`, `2×`, or `3×`) vertically centered inside each `(font_w * scale) × eff_line_h` cell via `draw_glyph_scaled_clipped` (`draw_glyph_clipped` kept as a `1×` wrapper).
  - **Exports:** binary PPM (`P6\n<w> <h>\n255\n` + RGB24) via `encode_ppm`, and uncompressed 24-bit bottom-up BMP (`BITMAPINFOHEADER`, BGR order, 4-byte row padding) via `encode_bmp`.
- **Not implemented (honest limits):** no `flex-wrap`/`justify-content`/`align-items`/`flex-grow`, no word-boundary line breaking, no margin collapsing, no floats/`position`/z-index, no grid/table layout, no `box-sizing` (always border-box), no `min/max` sizes, no `overflow: scroll` or selectable clip modes (nested boxes always clip to parent border-box), no border styles (`dashed`/`dotted`), no attribute/combinator/pseudo selectors in `<style>` stylesheets, no `@media`/CSS variables/`!important`, no `rgb()`/`hsl()`/alpha colors, no images/gradients/anti-aliasing/rounded corners/non-ASCII glyphs, no script execution.

## CLI Usage

```sh
sting-dom <file.html>                 # deterministic DOM snapshot
sting-dom <file.html> snapshot        # deterministic DOM snapshot
sting-dom <file.html> links           # extract <a href="..."> links
sting-dom <file.html> forms           # extract <form> and <input> fields
sting-dom <file.html> '<selector>'    # match CSS selector & print accessible names
sting-dom <file.html> --select '<sel>'
sting-dom <file.html> layout [w h]             # B2 block layout dump (viewport defaults to 800 600)
sting-dom <file.html> --layout [w h]           # same as `layout`
sting-dom <file.html> render [w h] <out>       # B3/B4 render to .bmp or .ppm (viewport default 800 600, max 1024x1024)
sting-dom <file.html> --render [w h] <out>     # same as `render`
sting-dom <file.html> hit <w> <h> <x> <y>      # B4 hit-test viewport coordinate -> HIT <tag> [#id] [class="..."] [href="..."] | MISS
sting-dom <file.html> --hit <w> <h> <x> <y>    # same as `hit`
```

`layout` accepts an optional positive integer `width height` pair (1..1000000). `render` accepts an optional `width height` pair in `1..1024` and requires an output filename ending in `.bmp` or `.ppm` (case-insensitive). `hit` requires positive `w h` (`1..1000000`) and signed integer `x y` (`-1000000..1000000`), returning exit `0` for both `HIT` and `MISS`. Exit codes for layout/render/hit modes: `0` ok, `2` usage error / invalid viewport / invalid coord / unsupported extension, `1` file/parse/layout/render/write failure.

## Verified Build & Test Commands (`trace-node`, Linux x86_64)

```sh
cd /tmp/sting-s5/browser
/home/trace/sting/compiler/target/release/sting check doc_test.sting
/home/trace/sting/compiler/target/release/sting check cli.sting
/home/trace/sting/compiler/target/release/sting doc_test.sting -o /tmp/sting-s5/doc_test
/home/trace/sting/compiler/target/release/sting cli.sting -o /tmp/sting-s5/sting-dom
/tmp/sting-s5/doc_test
```

Observed results:
- `doc_test` (119 KB): exited `0`, **12 / 12 tests passed**.
- `sting-dom` (106 KB): linked only to `libc.so.6` / `ld-linux-x86-64.so.2`; verified snapshot, links, forms, direct selector, `--select`, negative `#evil` script-isolation query, invalid selector error (exit `2`), missing file error (exit `1`), and no-args usage (exit `2`).

### B2 verified commands (`trace-node`, `/home/trace/sting/browser`)

```sh
cd /home/trace/sting/browser
STING=/home/trace/sting/compiler/target/release/sting
$STING check layout_test.sting
$STING check cli.sting
$STING layout_test.sting -o /tmp/layout_test && /tmp/layout_test; echo "layout_test_rc=$?"
$STING cli.sting -o /tmp/sting-dom && /tmp/sting-dom layout_demo.html layout; echo "demo_rc=$?"
$STING doc_test.sting -o /tmp/doc_test && /tmp/doc_test; echo "doc_test_rc=$?"
```

Observed results:
- `layout_test`: exited `0`, **14 / 14 tests passed**, `0 failed`.
- `cli.sting`: builds; `layout_demo.html layout` exits `0` with the deterministic 8-line dump (`body 8 8 784 172` ... `footer 8 132 80 48`); `--layout 800 600` and `--layout 1024 768` respond to the viewport args; bad arg count / non-numeric / zero viewport exit `2`; `snapshot`, `links`, `forms`, `--select` and `--help` unchanged.
- `doc_test`: exited `0`, **12 / 12 B1 tests passed** (no regression).

### B3 verified commands (`sting-node`, `/tmp/sting-browser/browser`)

```sh
cd /tmp/sting-browser/browser
STING=/home/trace/sting/compiler/target/release/sting
$STING check doc_test.sting layout_test.sting render_test.sting cli.sting
$STING doc_test.sting -o /tmp/sting-browser/doc_test && /tmp/sting-browser/doc_test
$STING layout_test.sting -o /tmp/sting-browser/layout_test && /tmp/sting-browser/layout_test
$STING render_test.sting -o /tmp/sting-browser/render_test && /tmp/sting-browser/render_test
$STING cli.sting -o /tmp/sting-browser/sting-dom
/tmp/sting-browser/sting-dom render_demo.html render 640 360 /tmp/sting-browser/demo.bmp
/tmp/sting-browser/sting-dom render_demo.html render 640 360 /tmp/sting-browser/demo.ppm
/tmp/sting-browser/sting-dom render_demo.html render 321 17 /tmp/sting-browser/odd.bmp
/tmp/sting-browser/sting-dom render_demo.html --render /tmp/sting-browser/default.bmp
```

Observed results (release compiler `/home/trace/sting/compiler/target/release/sting`, linked solely against `libc.so.6` / `ld-linux-x86-64.so.2`):
- `doc_test` (**60 KB**): exited `0`, **12 / 12 passed**.
- `layout_test` (**73 KB**): exited `0`, **14 / 14 passed**, `0 failed`.
- `render_test` (**77 KB**): exited `0`, **11 / 11 passed**, `0 failed` (including 50-cycle `Buf` leak check under `STING_BUF_MAX = 64`).
- `sting-dom` (**78 KB**):
  - `render_demo.html render 640 360 demo.bmp`: exited `0`, valid BMP `640×360`, `691,254` bytes, stride `1920`, pad `0`.
  - `render_demo.html render 640 360 demo.ppm`: exited `0`, valid PPM P6 `640×360`, `691,215` bytes.
  - Python cross-check: **pixel-perfect match across all 230,400 pixels** between `demo.bmp` and `demo.ppm`, **17 distinct colors**, readable 5×7 glyph header text (`Sting Browser B3`).
  - `render_demo.html render 321 17 odd.bmp`: exited `0`, valid BMP `321×17`, `16,442` bytes, stride `964`, pad `1`.
  - `render_demo.html --render default.bmp`: exited `0`, valid BMP `800×600`, `1,440,054` bytes.
  - `layout_demo.html layout`: exited `0`, exact 8-line B2 layout dump unchanged.
  - Error paths (`0 100`, `1025 100`, `.png`, bad arg count): all exited `2`.

### B4 verified commands (`sting-node`, `/tmp/sting-browser-b4/browser`)

```sh
cd /tmp/sting-browser-b4/browser
STING=/home/trace/sting/compiler/target/release/sting
$STING check doc_test.sting layout_test.sting render_test.sting b4_test.sting cli.sting
$STING doc_test.sting -o /tmp/sting-browser-b4/doc_test && /tmp/sting-browser-b4/doc_test
$STING layout_test.sting -o /tmp/sting-browser-b4/layout_test && /tmp/sting-browser-b4/layout_test
$STING render_test.sting -o /tmp/sting-browser-b4/render_test && /tmp/sting-browser-b4/render_test
$STING b4_test.sting -o /tmp/sting-browser-b4/b4_test && /tmp/sting-browser-b4/b4_test
$STING cli.sting -o /tmp/sting-browser-b4/sting-dom
/tmp/sting-browser-b4/sting-dom b4_demo.html layout 640 480
/tmp/sting-browser-b4/sting-dom b4_demo.html render 640 480 /tmp/sting-browser-b4/b4_demo.bmp
/tmp/sting-browser-b4/sting-dom b4_demo.html render 640 480 /tmp/sting-browser-b4/b4_demo.ppm
/tmp/sting-browser-b4/sting-dom b4_demo.html hit 640 480 60 135
```

Observed results (release compiler `/home/trace/sting/compiler/target/release/sting`, linked solely against `libc.so.6` / `ld-linux-x86-64.so.2`):
- `doc_test` (**61,176 bytes** / 60 KB): exited `0`, **12 / 12 passed**.
- `layout_test` (**78,216 bytes** / 77 KB): exited `0`, **14 / 14 passed**, `0 failed`.
- `render_test` (**82,912 bytes** / 81 KB): exited `0`, **11 / 11 passed**, `0 failed`.
- `b4_test` (**83,016 bytes** / 82 KB): exited `0`, **11 / 11 passed** (including 50-cycle `Buf` leak check under `STING_BUF_MAX = 64`).
- `sting-dom` (**89,032 bytes** / 87 KB):
  - `b4_demo.html layout 640 480`: exited `0`, verified exact flex-row widths (`143/143/142/142` nav links, `198/197/197` cards), `inline-block` badges (`72/80/80`), scaled heading heights (`44`, `30`, `28`), and `display:none` omission.
  - `b4_demo.html render 640 480 b4_demo.bmp` (**921,654 bytes**) & `b4_demo.ppm` (**921,615 bytes**): exited `0`; Python cross-check confirmed **pixel-perfect match across all 307,200 pixels**, **19 distinct colors**, **0 magenta pixels** (`display:none` un-painted), centered 3× `STING B4` header glyph block, and right-aligned footer.
  - `b4_demo.html hit 640 480 ...`: verified `HIT a #nav-home class="nav-link active" href="index.html"`, gap `HIT nav`, `HIT a #nav-docs`/`#nav-bench`/`#nav-about`, `HIT h2`, `HIT p class="article-body"`, `HIT div class="article"`, `MISS` on empty space / negative / out-of-bounds, and exit `2` on bad arg count / `0` width / non-integer coord.
  - `layout_demo.html layout`: exited `0`, exact 8-line B2 layout dump unchanged.
  - `render_demo.html render 640 360`: exited `0`, exact B3 sizes (`691,254` byte BMP, `691,215` byte PPM).
