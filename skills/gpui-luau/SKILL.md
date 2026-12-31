---
name: gpui-luau
description: Write UI projects on the luau_ui library (gpui-luau repo): Luau widget scripts (windows, panels, buttons, tabs, scroll), user classes via vgui.Register, demo project layout, build and run. Use when the user asks for an interface/window/panel/button in Luau or a demo project on this library.
---

# gpui-luau — writing UI projects in Luau (egui/eframe)

Repository layout (workspace root): `crates/luau_ui` (the library: runtime +
render engine), `demos/` (demo projects), `docs/API.md` (the source of truth
for the API — read it when exact signatures matter).

The UI is described by a Luau script (GMod semantics: `vgui.Create`, `DButton`,
`Paint`, `On`); the Rust engine renders it with egui/eframe 0.38.

## When to apply

- "make a window/panel/button/checkbox/tabs in Luau";
- "new demo project on luau_ui";
- edits to existing .luau widget scripts.

## Project layout

```
crates/luau_ui/        -- library (runtime/ + engine/); do not touch without a task
demos/                 -- demo projects (all text projects live here)
  luau_ui_app/         -- widgets demo (ui/window.luau)
  custom_class/        -- vgui.Register demo (ui/panel.luau)
docs/API.md            -- API source of truth
```

A new demo project = a new folder under `demos/`:

1. `demos/<name>/Cargo.toml`:
```toml
[package]
name = "<name>_demo"
version.workspace = true
edition.workspace = true
license.workspace = true

[dependencies]
luau_ui = { path = "../../crates/luau_ui" }
```
2. `demos/<name>/src/main.rs` — copy the pattern from
   `demos/custom_class/src/main.rs`: Debug reads the script from file and
   watches it (hot reload), Release uses `include_str!`/argument; finish with
   `luau_ui::run(&src, watch.as_deref(), extensions)` (`extensions: Vec<LuauExt>`,
   `vec![]` for plain demos).
3. `demos/<name>/ui/<name>.luau` — the UI itself.
4. Add the path to `members` in the root `Cargo.toml`.

**Rust extensions (custom functions for Luau):** `pub type LuauExt =
Arc<dyn Fn(&Lua) -> mlua::Result<()> + Send + Sync>;` (re-exported as
`luau_ui::LuauExt`; mlua types via `luau_ui::mlua`). Pass a `Vec<LuauExt>` to
`run(...)`; they are applied on every runtime creation, including hot reload.
Working example: `demos/rust_ext`.
5. Checks: `cargo check --workspace`, `cargo fmt`, `cargo test -p luau_ui`,
   `cargo run -p <name>_demo` (smoke), then kill the process before
   rebuilding (`taskkill //F //IM <name>_demo.exe`), otherwise the exe is
   locked on Windows.

## Luau API cheat sheet

Globals: `print(...)`, `ScreenSize()`, `ScreenCenter(n)`, `CurTime()` (uptime, s),
`Color(r,g,b[,a])`,
`gui.MousePos()` / `input.GetCursorPos()` (cursor in client coords),
`include(path)` (multi-file projects: evaluates another .luau relative to the
main script's directory),
`color_white`, `color_black`, `FILL/TOP/BOTTOM/LEFT/RIGHT`,
`draw.RoundedBox(radius,x,y,w,h,color)`, `draw.Line(x1,y1,x2,y2,color)`,
`draw.DrawText(text,font,x,y,color,xAlign)` + `TEXT_ALIGN_LEFT/CENTER/RIGHT`,
`vgui.Create(class [, parent])`, `vgui.GetWindows()`,
`vgui.Register(class, PANEL [, base])`.

Classes (aliases): `WinFrame`/`DFrame`/`Window` (real OS window), `Frame`
(window inside a window), `DPanel`/`Panel`, `DButton`/`Button`,
`DLabel`/`Label`, `DCheckBox`/`CheckBox`, `DScrollPanel`/`ScrollPanel`/
`ScrollView`, `DPropertySheet`/`PropertySheet`, `DSlider`/`Slider`,
`DColorPalette`/`ColorPalette`, `DColorCube`/`ColorCube`, `DTooltip`/
`Tooltip`, `DTree`/`Tree`, `DImage`/`Image` (png/jpg/bmp/svg via
`SetImage(path)`) + user classes via `vgui.Register`.

Methods: `SetSize(w,h)`, `GetSize()`, `SetPos(x,y)`, `GetPos()`,
`Center([monitor])`, `SetParent(p)`, `GetParent()`, `SetText(s)`, `GetText()`,
`SetTitle(s)`, `SetTextColor(c)`, `SetBackgroundColor(c)`,
`SetPaintBackground(on)`, `SetChecked(on)`/`GetChecked()`,
`SetScroll(y)`/`GetScroll()`, `SetActiveSheet(n)`/`GetActiveSheet()`,
`AddSheet(title, panel)`, `SizeToContents()`, `Dock(side)`, `MakePopup()`,
`Show()`, `Remove()`, `On(event, fn)`, `SetValue(v)`/`GetValue()` (slider),
`GetColor()` (palette/cube), `tree:Add(label [, parent])`,
`tree:GetSelected()`, `img:SetImage(path)`, `w:Margin(l,t,r,b)`,
`w:GetMargin()`.

Fields: `kind`, `x`, `y`, `w`, `h`, `text`, `title`, `bg`, `text_color`,
`paint_bg`, `children`, `parent`, `checked`, `scroll_y`, `sheets`,
`active_sheet`, `value` (slider 0..1), `hue` (cube), `selected`
(palette/tree), `nodes` (tree), `Paint`, `OnSizeChanged`.

Events: `On("click", fn)`, `On("resize", fn)` (callback gets `(self, w, h)`);
`widget.Think = function(self) ... end` runs every frame while visible.

`widget.Paint = function(self, w, h) ... end` — custom drawing; commands inside
are in widget-relative coordinates; text is painted ON TOP of Paint; having
Paint disables the widget's standard background.

## Examples

Window with a button:

```luau
local frame = vgui.Create("WinFrame")
frame:SetTitle("Example")
frame:SetSize(400, 250)
frame:Center()
frame:Show()

local button = vgui.Create("DButton", frame)
button:SetText("Click me")
button:SetPos(20, 20)
button:SetSize(120, 40)
button.Paint = function(self, w, h)
    draw.RoundedBox(4, 0, 0, w, h, Color(40, 120, 200))
end
button:On("click", function(self) print("clicked") end)
```

User class (GMod style):

```luau
local PANEL = {}
function PANEL:Init()               -- called on vgui.Create
    self:SetSize(100, 100)
    self:Center()
end
function PANEL:Paint(w, h)
    draw.RoundedBox(0, 0, 0, w, h, color_black)
end
vgui.Register("MyFirstPanel", PANEL, "Panel")
local p = vgui.Create("MyFirstPanel", frame)   -- frame required for visibility
```

`base` is a built-in class (`Panel`, `Button`, ...) or another registered
class: `kind` is inherited from the base (click/text/container come from the
engine), drawing is custom. Method chain: instance → PANEL chain → built-ins.

Tabs and scroll:

```luau
local sheet = vgui.Create("DPropertySheet", frame)
sheet:AddSheet("Overview", tab1)      -- (title, panel), 1-based
local list = vgui.Create("DScrollPanel", frame)  -- mouse wheel scrolls scroll_y
```

## Rules and pitfalls

- All comments and docs in the repository are in **English**; keep new code
  comments in English too.
- The first `WinFrame` is the main window; subsequent ones + `Show()` are
  secondary egui viewports.
- Only the active sheet tab is laid out; ScrollPanel children are clipped.
- Hot reload works only in Debug demo builds (watcher thread + `request_repaint`);
  in Release the script is embedded in the exe (`include_str!`) or read from
  the argument.
- Do not add new dependencies to the workspace.
- After edits always: `cargo check --workspace` + `cargo fmt` +
  `cargo test -p luau_ui`; kill the running exe before rebuilding (otherwise
  "access denied" on Windows).
- For visual verification use the AIWin utility (see the aiwin-utility skill);
  bring the window to the foreground (SetForegroundWindow) before capturing.
