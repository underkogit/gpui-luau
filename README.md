# gpui-luau

A VGUI-style UI library for **Luau** on Rust: the interface is described by a
Luau script (GMod semantics: `vgui.Create`, `DButton`, `Paint`, events), while
the rendering is done by a Rust engine on top of **egui/eframe**.

```
┌──────────────┐   Lua script      ┌─────────────────┐   DrawCmd    ┌─────────────┐
│  .luau (UI)  │ ───────────────► │  luau_ui runtime │ ───────────► │ egui/eframe │
│  vgui.Create │                  │  (mlua + registry)│  command queue│  renderer   │
└──────────────┘                  └─────────────────┘               └─────────────┘
```

## Features

- **Widgets**: `WinFrame` (real OS window), `Frame` (window inside a window),
  `DPanel`, `DButton`, `DLabel`, `DCheckBox`, `DScrollPanel`, `DPropertySheet`
  (tabs) — with GMod-style aliases (`Button`, `Label`, `CheckBox`, ...).
- **Colors and custom drawing**: `Color(r, g, b [, a])`, the `color_white` /
  `color_black` presets, `draw.RoundedBox(...)`, `draw.Line(...)`, and the
  per-widget `Paint(self, w, h)` callback (background is painted before text,
  as in GMod).
- **Events**: `widget:On("click", fn)`, `widget:On("resize", fn)`.
- **Multiple windows**: a `WinFrame` becomes a separate egui viewport;
  `vgui.GetWindows()` returns the list of running windows.
- **Scrolling and tabs**: `DScrollPanel` (mouse wheel), `DPropertySheet` with
  `AddSheet` / `SetActiveSheet` / `GetActiveSheet`.
- **User-defined classes (GMod style)**: `vgui.Register(class, PANEL, base)` —
  a custom widget in a separate .luau file: a `PANEL` table with `Init()` /
  `Paint(self, w, h)`, inheriting from built-in classes (`Panel`, `Button`, ...)
  or from other registered classes; example — in [docs/API.md](docs/API.md) (§3.1).
- **Rust extensions**: custom Rust functions callable from Luau — `LuauExt`
  closures receive the VM and register globals/tables; applied on every
  runtime creation (including hot reload); example — in
  [docs/API.md](docs/API.md) (§12) and `demos/rust_ext`.
- **Hot reload (Debug builds only)**: the script is read from a file and watched —
  saving the file re-runs it and redraws the widget tree in the same window
  without restarting the process.

## Quick start

Requires a Rust (stable) toolchain. From the repository root:

```bash
cargo run -p luau_ui_app                # widgets demo (demos/luau_ui_app/ui/window.luau)
cargo run -p luau_ui_app -- path/to/ui.luau   # your own .luau script
cargo run -p custom_class_demo          # user classes demo (demos/custom_class/ui/panel.luau)
cargo run -p rust_ext_demo              # custom Rust functions demo (demos/rust_ext/ui/ext.luau)
cargo run -p calculator_demo            # calculator demo (demos/calculator/ui/main.luau)
```

**Hot reload in Debug:** the demo projects read their script from a file
(`demos/*/ui/*.luau`) and watch it — save the file and the window updates live
(the console prints `[luau_ui] hot reload: script re-executed`). On a script
error the old tree keeps working and the error is printed to the console.
**Release** builds have no watching: the script is embedded (`include_str!`)
or taken from the command line argument.

## Minimal example

```luau
local frame = vgui.Create("WinFrame")
frame:SetTitle("Example")
frame:SetSize(400, 250)
frame:SetBackgroundColor(Color(30, 30, 30))

local label = vgui.Create("DLabel", frame)
label:SetText("Hello, Luau!")
label:SetPos(20, 20)

local button = vgui.Create("DButton", frame)
button:SetText("Click me")
button:SetPos(20, 60)
button:SetSize(120, 40)
button.On("click", function(self)
    print("button clicked")
end)

frame:Show()   -- a WinFrame becomes an OS window; other widgets render inside it
```

## Project layout

```
crates/
  luau_ui/          -- library: Luau runtime + render engine
    src/runtime/    -- mlua runtime, vgui/draw globals, widget factory
    src/engine/     -- eframe/egui backend
      egui/         -- layout.rs, draw.rs, events.rs, viewports.rs, mod.rs
    src/engine/app.rs -- eframe application + hot reload (Debug)
demos/              -- demo projects (all text projects live here)
  luau_ui_app/      -- widgets demo (tabs, scroll, checkbox)
    ui/window.luau  -- demo script
    src/main.rs     -- entry point; Debug reads the script from file, Release embeds it
  custom_class/     -- user classes demo (vgui.Register)
    ui/panel.luau   -- PANEL + Init/Paint + vgui.Register("MyFirstPanel", ...)
    src/main.rs     -- entry point (same cfg pattern as luau_ui_app)
  rust_ext/         -- custom Rust functions demo (extension API)
    ui/ext.luau     -- demo script calling rust_add / extmod.*
    src/main.rs     -- entry point; registers LuauExt closures
  calculator/       -- calculator demo (registered button grid panel)
    ui/main.luau    -- window + display + state machine
    ui/buttons.luau -- CalcGridPanel class (adapts to window size)
    src/main.rs     -- entry point (same cfg pattern as luau_ui_app)
docs/
  API.md            -- full API and architecture description
skills/
  gpui-luau/        -- AI skill for working with this library (SKILL.md)
Temp/               -- working notes / design docs (git-ignored)
```

## Documentation

The full Luau API description (globals, classes, methods, fields, events), the
engine architecture, examples and limitations lives in a separate file:
**[docs/API.md](docs/API.md)**.

## Tests and build

```bash
cargo check --workspace     # quick type check
cargo test  -p luau_ui      # library unit tests
cargo fmt --check           # formatting
cargo build --release -p luau_ui_app   # release build of the demo
```
