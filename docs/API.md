# gpui-luau — API and architecture documentation

Full description of the `luau_ui` library Luau API: globals, widget classes,
methods, fields, events, draw semantics, engine architecture and limitations.
Short overview and quick start — in [README.md](../README.md).

---

## 1. Architecture

Frame pipeline:

```
.luau script
   │  vgui.Create / widget methods            (mlua, crates/luau_ui/src/runtime)
   ▼
UiModel widget tree (Lua tables: kind, x, y, w, h, bg, children, ...)
   │  window registry (WindowRegistry), DrawCmd queue (Mutex)
   ▼
engine (crates/luau_ui/src/engine)
   │  egui/mod.rs    — frame pass: logic + ui, tree walk
   │  egui/layout.rs — widget geometry (titles, padding, tabs, scroll)
   │  egui/draw.rs   — egui painting (background, Paint, text, checkboxes, tabs)
   │  egui/events.rs — click/resize, mouse wheel (scroll_y)
   │  egui/viewports.rs — secondary windows (WinFrame != main) as egui viewports
   ▼
eframe/winit (OS window)
```

Engine rules:

- **The `draw.*` command queue** is locked under a mutex only for short
  `push`/`take` and never held across Lua callback calls (deadlock protection).
- **Secondary windows** (`WinFrame`, not the main one) are rendered as separate
  egui viewports; their content is pre-computed into `WindowBuf { cmds, hits }`
  during the main pass (eframe viewport closures must be `Send + Sync`).
- **Coordinates** are logical egui points; draw commands from `Paint`/`draw.*`
  are offset by the widget's `rect.left_top()` (the painter only clips, it does
  not translate).

Runtime modules (`crates/luau_ui/src/runtime`):

- `globals.rs` (module directory) — global registration (`print`, `Color`,
  `draw.*`, `vgui.*`), widget factory `vgui.Create`, user classes
  (`vgui.Register`), widget methods table;
- `convert.rs` — color/table conversion between Lua and Rust;
- `mod.rs` — `Runtime`: VM creation, `eval`, window/monitor registry, `render`.

---

## 2. Globals

| Global | Signature | Description |
|---|---|---|
| `print` | `print(...)` | Prints the arguments joined by two spaces (stdout). |
| `ScreenSize` | `ScreenSize() -> w, h` | Client area size of the main window (egui points). |
| `CurTime` | `CurTime() -> seconds` | Process uptime in seconds (monotonic, survives hot reload). |
| `ScreenCenter` | `ScreenCenter(n) -> cx, cy` | Center of monitor #`n` in physical pixels. |
| `gui.MousePos` | `gui.MousePos() -> x, y` | Cursor position in client-area coordinates; `0, 0` when not visible. |
| `input.GetCursorPos` | `input.GetCursorPos() -> x, y` | Same as `gui.MousePos()` (GMod-style alias). |
| `include` | `include(path) -> value` | Reads a .luau file relative to the main script's directory and evaluates it in the same VM (multi-file projects). |
| `Color` | `Color(r, g, b [, a]) -> table` | Color table `{r, g, b, a}` (0..255); `a` defaults to 255. |
| `color_white`, `color_black` | — | Color presets. |
| `FILL`, `TOP`, `BOTTOM`, `LEFT`, `RIGHT` | — | Sides for `Dock(...)`. |
| `draw.RoundedBox` | `draw.RoundedBox(radius, x, y, w, h, color)` | Rounded rectangle (draw-command queue entry). |
| `draw.Line` | `draw.Line(x1, y1, x2, y2, color)` | Line segment. |
| `draw.DrawText` | `draw.DrawText(text, font, x, y, color, xAlign)` | Text command. `font` is accepted for API compatibility (one font is rendered); `xAlign` = `TEXT_ALIGN_LEFT/CENTER/RIGHT` (horizontal; `y` is the vertical center). Outside `Paint` the coordinates are viewport-absolute and the command persists across frames; inside `Paint` they are widget-local. |
| `TEXT_ALIGN_LEFT/CENTER/RIGHT` | — | Alignment constants for `draw.DrawText` (0/1/2). |
| `vgui.Create` | `vgui.Create(class [, parent]) -> widget` | Widget factory (built-in and registered classes). |
| `vgui.Register` | `vgui.Register(class, PANEL [, base])` | Register a user-defined class (see §3.1). |
| `vgui.GetWindows` | `vgui.GetWindows() -> table` | Array (1-based) of running `WinFrame`s. |
| `_roots` | — | Internal table of tree roots; do not use in user code. |

---

## 3. Widget classes

`vgui.Create(class [, parent])` accepts a class name or alias:

| Class | Aliases | Purpose |
|---|---|---|
| `WinFrame` | `DFrame`, `Window` | Real OS window (egui viewport). The first one created = main window. |
| `Frame` | — | "Window inside a window": frame widget in the parent's client area. |
| `DPanel` | `Panel` | Container. |
| `DButton` | `Button` | Button with text. |
| `DLabel` | `Label` | Text/label. |
| `DCheckBox` | `CheckBox` | Toggle (checkbox + text). |
| `DScrollPanel` | `ScrollPanel`, `ScrollView` | Scrollable area (mouse wheel → `scroll_y`). |
| `DPropertySheet` | `PropertySheet` | Tabs (like `vgui_DPropertySheet` in GMod). |

An unknown class name → runtime error.

### 3.1. User-defined classes (`vgui.Register`)

A custom widget is described in a separate .luau file as a `PANEL` table
(GMod style):

```luau
local PANEL = {}

function PANEL:Init()
    self:SetSize( 100, 100 )
    self:Center()
end

function PANEL:Paint( w, h )
    draw.RoundedBox( 0, 0, 0, w, h, color_black )
end

vgui.Register( "MyFirstPanel", PANEL, "Panel" )

-- Button from scratch: behavior (click, text) comes from the Button base,
-- drawing is custom.
local BUTTON = {}
function BUTTON:Init()
    self:SetText( "MyButton" )
    self:SetSize( 120, 40 )
end
function BUTTON:Paint( w, h )
    draw.RoundedBox( 4, 0, 0, w, h, Color( 40, 120, 200 ) )
end
vgui.Register( "MyButton", BUTTON, "Button" )

local btn = vgui.Create( "MyButton", frame )
btn:On( "click", function( self ) print( "click!" ) end )
```

Rules:

- `PANEL` is a plain table with colon-syntax methods; `Paint(self, w, h)` is
  painted before text (the same pipeline as built-in widgets);
- `Init()` is called by the engine on `vgui.Create` (if defined);
- `Think()` — optional hook called every frame while the widget is laid out
  (visible); GMod `Think` semantics. Errors are reported, the frame continues.
- `OnSizeChanged(w, h)` — optional hook called by the engine on every rect
  change (window resize), analogous to `Paint`;
- `base` is a built-in class name (`Panel`, `Button`, `Label`, `CheckBox`,
  `ScrollPanel`, `Sheet`, `WinFrame`, `Frame`) or another registered class;
  `kind` is inherited from the base, so engine behavior (click, text,
  container) comes from the base while drawing is overridden by `Paint`;
- method chain: instance → `PANEL` chain via `base` → built-in methods
  (`SetSize`, `SetPos`, `Center`, `On`, ... available out of the box);
- `Register` overwrites a class with the same name; built-in names take
  priority over registered ones in `Create`.

**Multi-file projects**: keep the class registration in a separate file and
load it from the main script with `include("panel.luau")` (resolved relative
to the main script's directory, the `_script_dir` global). `include` is
re-evaluated on every runtime creation — including hot reload — so both files
stay in sync after a save (the watcher follows the main script). Working
example: `demos/custom_class` (`ui/main.luau` + `ui/panel.luau`).

---

## 4. Widget methods

| Method | Signature | Description |
|---|---|---|
| `SetSize` | `widget:SetSize(w, h)` | Widget size. |
| `GetSize` | `widget:GetSize() -> w, h` | Size; for a running `WinFrame` — the real OS window size. Docked widgets fall back to the last layout rect (fields stay stale before layout). |
| `SetPos` | `widget:SetPos(x, y)` | Position (deferred for a running secondary window). |
| `GetPos` | `widget:GetPos() -> x, y` | Position; same layout fallback as `GetSize` for docked widgets. |
| `Center` | `widget:Center([monitor])` | `WinFrame` — center of the monitor; otherwise center relative to the parent. |
| `SetParent` | `widget:SetParent(parent)` | Parent (`nil` — detach to roots). |
| `GetParent` | `widget:GetParent() -> parent` | Current parent. |
| `SetText` | `widget:SetText(text)` | Button/label/checkbox text. |
| `GetText` | `widget:GetText() -> text` | Text. |
| `SetTitle` | `widget:SetTitle(title)` | `WinFrame`/`Frame` title. |
| `SetTextColor` | `widget:SetTextColor(color)` | Text color. |
| `SetBackgroundColor` | `widget:SetBackgroundColor(color)` | Background color. |
| `SetPaintBackground` | `widget:SetPaintBackground(on)` | Enable/disable the standard background (see §6). |
| `SetChecked` | `widget:SetChecked(on)` | `DCheckBox` state. |
| `GetChecked` | `widget:GetChecked() -> bool` | Checkbox state. |
| `SetScroll` | `widget:SetScroll(y)` | Scroll offset of a `DScrollPanel`. |
| `GetScroll` | `widget:GetScroll() -> y` | Current scroll offset. |
| `SetActiveSheet` | `sheet:SetActiveSheet(n)` | Active tab (1-based). |
| `GetActiveSheet` | `sheet:GetActiveSheet() -> n` | Active tab number. |
| `SetImage` | `img:SetImage(path)` | Image/SVG file; relative paths resolve against the script dir. |
| `Margin` / `GetMargin` | `w:Margin(l,t,r,b)`, `w:GetMargin() -> l,t,r,b` | Content-area inset (children/Dock); Paint stays full-size. |
| `AddSheet` | `sheet:AddSheet(title, panel)` | Add a tab (`DPropertySheet` only). |
| `SizeToContents` | `widget:SizeToContents()` | Resize to contents (layout flag). |
| `Dock` | `widget:Dock(side)` | Dock to a side (`FILL`/`TOP`/`BOTTOM`/`LEFT`/`RIGHT`). |
| `MakePopup` | `widget:MakePopup()` | Popup window (`WinFrame`). |
| `Show` | `widget:Show()` | Launch a `WinFrame` as an OS window. |
| `Remove` | `widget:Remove()` | Detach from parent/window registry. |
| `On` | `widget:On(event, fn)` | Subscribe to an event (`"click"`, `"resize"`). |

---

## 5. Widget fields

A widget is a Lua table; read/write fields directly:

| Field | Type | Meaning |
|---|---|---|
| `kind` | string | Widget class (`"Button"`, `"Label"`, ...). |
| `_uid` | u64 | Unique id (internal). |
| `x`, `y`, `w`, `h` | number | Geometry in logical points. |
| `text`, `title` | string | Text / title. |
| `bg`, `text_color` | table | Colors (`{r,g,b,a}`). |
| `paint_bg` | bool | Paint the standard background or not (see §6). |
| `children` | table | Child widgets (1-based). |
| `parent` | table/nil | Parent. |
| `checked` | bool | Checkbox state. |
| `scroll_y` | number | `ScrollPanel` scroll offset. |
| `sheets` | table | `Sheet` tabs (1-based: `{title, panel}`). |
| `active_sheet` | u64 | Active tab. |
| `_class` | string | User class name (set by `vgui.Register` instances). |
| `Paint` | function | Custom draw callback (see §6). |

---

## 6. Painting: background, `Paint`, text

The frame content area (where children and `Dock(FILL)` live) starts BELOW the
title bar for both `Frame` and `WinFrame`; `Paint(w, h)` receives exactly that
rect, so no manual size corrections are needed.

Per-widget order per frame: **background → `Paint` → text**.

- `SetBackgroundColor(color)` / field `bg` — widget background (dark gray by default).
- `widget.Paint = function(self, w, h) ... end` — custom draw callback
  (GMod semantics). Commands inside (`draw.RoundedBox`, `draw.Line`, ...) are
  in coordinates **relative to the widget's top-left corner**.
- If a widget has `Paint`, the standard background is **not** painted (`Paint`
  replaces it) — this removes the "gray notches" on rounded buttons. The
  background can also be disabled explicitly: `widget:SetPaintBackground(false)`.
- Text (`DLabel`, `DButton`, title) is painted **on top of** `Paint`.

Example:

```luau
local button = vgui.Create("DButton", frame)
button:SetText("OK")
button:SetSize(120, 36)
button.Paint = function(self, w, h)
    draw.RoundedBox(4, 0, 0, w, h, Color(60, 120, 200))
end
```

---

## 7. Events

`widget:On(event, fn)`:

- `"click"` — click on the widget (button, checkbox; the checkbox additionally
  toggles `checked` before the callback);
- `"resize"` — size change: for `WinFrame` on window resize; for any other
  widget when its rect changes (window resize, dock change). The callback
  receives `(self, w, h)`.
- User classes may also define a `PANEL:OnSizeChanged(w, h)` hook (analogous
  to `Paint`): the engine calls it on every rect change, before the listeners.

Callbacks run in the render thread of the frame; move heavy work out yourself.

---

## 8. Tabs (`DPropertySheet`)

```luau
local sheet = vgui.Create("DPropertySheet", frame)
sheet:SetPos(0, 24)
sheet:SetSize(400, 220)

local tab1 = vgui.Create("DPanel", frame)
sheet:AddSheet("Overview", tab1)     -- (title, panel)
local tab2 = vgui.Create("DPanel", frame)
sheet:AddSheet("Logs", tab2)

sheet:SetActiveSheet(2)               -- active tab, 1-based
print(sheet:GetActiveSheet())
```

Rendering: a tab strip (`TAB_H = 24` points) + the active panel's content below
it. Only the active panel is laid out.

---

## 9. Scrolling (`DScrollPanel`)

```luau
local list = vgui.Create("DScrollPanel", frame)
list:SetPos(10, 30)
list:SetSize(200, 200)
for i = 1, 40 do
    local row = vgui.Create("DLabel", list)
    row:SetText("Row " .. i)
    row:SetPos(5, (i - 1) * 20)
end
```

The mouse wheel over the area scrolls `scroll_y` (egui `smooth_scroll_delta`);
`SetScroll(y)` / `GetScroll()` — control/read from the script. Children of the
area are clipped and shifted by `scroll_y`.

---

## 10. Multiple windows

The first `WinFrame` = the main OS window (title/size/position from the
registry, centered on the monitor). Subsequent `WinFrame` + `Show()` are
separate egui viewports (secondary windows); their content is rendered from a
pre-computed buffer. `vgui.GetWindows()` — the list of running windows;
`MakePopup()` — the popup variant.

---

## 11. Hot reload (Debug only)

In Debug builds of the demo apps, `luau_ui::run(script, watch, extensions)` receives the
path of the .luau file:

- a background thread checks the file mtime every 300 ms; after detection it
  reads the whole file;
- the render thread in `App::ui` calls `reload()` on the flag: closes secondary
  viewports, creates a fresh `Runtime`, evaluates the script, swaps the widget
  tree;
- an error in the new script is printed to the console; the old tree keeps
  working;
- `logic()` with hot reload enabled calls `request_repaint()` every frame —
  otherwise the eframe winit loop sleeps without external events and the save
  goes unnoticed.

Release builds have no watching (`watch = None`).

---

## 12. Derma-style widgets: Slider, ColorPalette, ColorCube, Tooltip, Tree

Five more GMod Derma widgets on top of the built-in set. All are interactive:
clicks/drag feed the generic click event (`On("click", fn)`), so `DoClick`
and listeners work the same way as for buttons.

| Class | Aliases | Fields | Methods |
|---|---|---|---|
| `Slider` | `DSlider` | `value` (0..1) | `SetValue(v)`, `GetValue()` |
| `ColorPalette` | `DColorPalette` | `selected` (swatch index) | `GetColor()` |
| `ColorCube` | `DColorCube` | `hue` (0..360) | `GetColor()` |
| `Tooltip` | `DTooltip` | `text` | (none; shows near the cursor while hovered) |
| `Tree` | `DTree` | `nodes`, `selected` | `Add(label [, parent]) -> index`, `GetSelected()` |

Notes:

- `Slider` normalizes the value to `0..1`; clicking or dragging anywhere on
  the track sets it. The knob position follows the value.
- `ColorPalette` is an 8x3 swatch grid (hue rows, like the Derma palette).
  Click selects a swatch; `GetColor()` returns the selected color.
- `ColorCube` paints a hue gradient; clicking sets the hue and moves the
  white marker. `GetColor()` returns the full-saturation hue color.
- `Tooltip` draws a floating text box next to the cursor only while its
  (small) rectangle is hovered — put it on a marker widget, e.g. a label.
- `Tree` nodes are added with `Add(label, parent)`; `parent = 0` (or omitted)
  makes a root node. Clicking a folder row toggles its expansion (children of
  a collapsed folder are hidden); clicking a leaf selects it (`GetSelected()`
  returns the node index, `0` when nothing is selected).
- Remember the usual rule: a panel/widget without `SetSize` or `Dock` is
  `0x0`. Give the container `Dock(FILL)` or an explicit size.

### Image and SVG

`Image` / `DImage` shows a picture from a file:

```lua
local img = vgui.Create("DImage", panel)
img:SetImage("logo.png")   -- relative to the main script's dir (like include)
img:SetSize(64, 64)
```

Supported formats: `.png`, `.jpg`/`.jpeg`, `.bmp` (via the `image` crate) and
`.svg` (rasterized with `resvg`, shapes only — no text). Absolute paths (
leading `/` or a Windows drive letter) are used as-is. Loading goes through an
egui image loader registered once per app; decoded textures are cached per uri.

### Margin

`widget:Margin(left, top, right, bottom)` insets the content area: children
and `Dock` positions are laid out inside the margin (GMod panel margin
semantics), while `Paint(w, h)` still receives the full rect.
`widget:GetMargin()` returns the four values.

## 13. Rust extensions (LuauExt)

Custom Rust functions for the VM are registered through the extension API:

```rust
use std::sync::Arc;
use luau_ui::{mlua::Lua, LuauExt};

let exts: Vec<LuauExt> = vec![Arc::new(|lua: &Lua| {
    // Global function: rust_add(a, b) -> a + b
    lua.globals().set(
        "rust_add",
        lua.create_function(|_, (a, b): (f64, f64)| Ok(a + b))?,
    )?;
    // Module table: extmod.mul(a, b)
    let m = lua.create_table()?;
    m.set("mul", lua.create_function(|_, (a, b): (f64, f64)| Ok(a * b))?)?;
    lua.globals().set("extmod", m)?;
    Ok(())
})];
luau_ui::run(&src, watch.as_deref(), exts)?;
```

- Extensions are applied on **every** runtime creation — including hot reload —
  so the custom functions survive a script save.
- They are applied after the built-in globals: extensions may use them
  (`Color`, `draw.*`, `vgui.*`).
- Closures capture shared state via `Arc`; remember the single-thread rule:
  never capture `&Lua` or non-`Send` values.
- Working example: `demos/rust_ext` (script `ui/ext.luau` calls `rust_add`,
  `extmod.mul`, `extmod.fib`).

---

## 14. Build and tests

```bash
cargo check --workspace
cargo test  -p luau_ui        # 11 unit tests
cargo fmt --check
cargo build --release -p luau_ui_app
```

Dependencies: `mlua` (Luau), `egui`/`eframe` 0.38, `winapi` (monitors/windows).

---

## 15. Limitations and known nuances

- Fixed-width font (`CHAR_W = 7.5`): Cyrillic/Latin share the width; text
  overflow is clipped, not wrapped.
- `DrawCmd` commands from `Paint` work in widget coordinates; text is on top.
- Secondary windows are not independent of the main pass: their buffer is
  rebuilt every frame in the main thread.
- eframe 0.38 creates the window hidden (white-flash fix); the hidden-window
  workaround lives in `engine/app.rs` (force `hide → show` via `winit_window()`).
- Scrolling is manual (`scroll_y` + `smooth_scroll_delta`), without egui
  `ScrollArea`: the model stays in Luau and survives hot reload.
