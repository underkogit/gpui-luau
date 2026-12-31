# Проект gpui-luau — заметки обсуждения

## Цель
UI-библиотека, где:
- **Luau** — язык описания/управления UI (API в духе GMod VGUI: PANEL, Init, Paint, vgui.Create, Dock и т.п.)
- **gpui.rs** — движок отрисовки под капотом (Rust, GPU)
- **Важно:** проект НЕ связан с играми. Это общий UI-инструмент/фреймворк.

## Позиция пользователя (2025 обсуждение)
- Описывать интерфейс imperative-стилем в Luau (пример с PANEL:Init/Paint, vgui.Create, DFrame, DPropertySheet, Dock(FILL)) — это образец "эргономики" API, а не игровой код.
- Под капотом всё должно исполняться через связку Luau + gpui.

## Ключевые решения на сейчас
1. API: GMod-подобный (Panel, Init, Paint, vgui.Create, SetSize, Center, Dock, MakePopup...) как DSL-обёртка.
2. Архитектура: Luau-VM встраивается в Rust (например, mxluau), Rust регистрирует для Luau функции-примитивы (create_panel, set_size, dock...), а Rust-сторона строит дерево UI и рендерит его через gpui.
3. Альтернатива: парсер/компилятор Luau-кода в декларативное дерево (UI-tree), затем рендер gpui. Обсудить, какой путь выбрать.

## Исследование (2025, по запросу пользователя)

### gpui на crates.io
- `gpui` 0.3.0 (latest, обновлён 2026-12-09), repo: github.com/zed-industries/gpui, edition 2024, Apache-2.0.
  - default features: ["font-kit", "wayland", "x11", "windows-manifest"]
- `gpui_platform` 0.3.0 — «Selects the GPUI platform backend for the current target».
  - features: default ["multithreaded"], wayland, x11, font-kit, screen-capture и т.д.
  - зависимости: gpui_platform_windows / gpui_platform_linux / gpui_platform_macos / gpui_renderer_wgpu.
- ВЫВОД: на Windows gpui_platform выбирает gpui_platform_windows (Win32 + wgpu). Фичи wayland/x11 — Linux-специфичные, на Windows инертны. Для Windows-проекта достаточно default + font-kit.
- Путь `../gpui/crates/gpui` из примера пользователя = структура репозитория zed-industries/gpui. ЛОКАЛЬНО ЕЁ НЕТ. Варианты: (a) клонировать репо, (b) брать с crates.io (рекомендуется).

### Luau-рантаймы для Rust (crates.io)
- `mlua` 0.12.3 — ЗРЕЛЫЙ выбор: 11.4M загрузок, high-level safe API, поддерживает Lua 5.x + LuaJIT + **Luau** (feature `luau`). Рекомендую его.
- `luau` 0.739.0 (luau-rs) — официальный Luau Embedding API, новее, ниже уровень. Альтернатива.
- `rustia` 0.2.0 — чистый Rust-интерпретатор Luau, ранняя стадия. Не берём.
- mluau/mxluau — НЕ существуют (404).

### Разбор примеров gpui (HelloWorld + Counter)
1. Точка входа: `gpui_platform::application()` → `.with_quit_mode(QuitMode::LastWindowClosed)` → `.run(|cx: &mut App| {...})`.
2. Окно: `cx.open_window(WindowOptions{ window_bounds: Some(WindowBounds::Windowed(bounds)), .. }, |_, cx| cx.new(|_| Entity{..}))`.
3. `impl Render for Entity { fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement }` — ДЕКЛАРАТИВНО: каждый вызов строит дерево элементов заново.
4. События: `.on_click(cx.listener(|entity, _, _, cx| { ...mutate...; cx.notify(); }))` — мутация состояния + `cx.notify()` = перерисовка.
5. `.id("...")` — идентификатор интерактивного элемента.
6. Стили: `.bg(rgb(0x...))`, `.rounded_md()`, `.hover(|s| s.bg(...))`, `.cursor_pointer()`, `.px_4()`, `.text_3xl()`, `.text_color()`.
7..Le: `.flex()`, `.flex_col()`, `.gap_4()`, `.justify_center()`, `.items_center()`, `.size_full()`, `.child(...)`.
8. `Bounds::centered(None, size(px(500.0), px(500.0)), cx)` — центрирование окна.

### Вывод для моста Luau↔gpui
- gpui однопоточный на окно (event loop). Luau-VM тоже лучше держать на этом же потоке → mlua-вызовы из render/listeners безопасны.
- Мост: Rust-entity хранит Luau-VM + дерево виджетов; `render()` обходит Lua-дерево и строит gpui-элементы; `on_click(cx.listener(...))` вызывает Lua-колбэк (DoClick/On); `Paint(self,w,h)` транслируем в декларативные div-стилей (draw.RoundedBox → div + rounded + bg).
- Состояние в Lua → при мутации `cx.notify()` → gpui перерисовывает.

## Выбор движка отрисовки (2025, анализ по запросу пользователя)

Проверено на crates.io (актуальные версии):
- gpui 0.3.0 (zed-industries/gpui) — 1.38M загрузок. Декларативная модель (Render trait, div(), cx.listener + cx.notify()). Тяжёлый стек wgpu. Спроектирован как часть Zed, Windows-бэкенд новый.
- egui 0.38.1 / eframe 0.38.1 (emilk/egui) — 39.8M / 31.4M загрузок. Immediate-mode (per-frame отрисовка). Зрелый, standalone, MIT/Apache, Windows через winit + wgpu/glow.

Ключевой вывод: API пользователя императивный (GMod-стиль Paint(self,w,h) + DoClick + retained-панели).
- gpui декларативен → мост императивного Paint() в declarative-элементы = трение, нужен слой трансляции.
- egui immediate-mode → ложится на Paint(self,w,h) почти 1:1 (Lua Paint = per-frame draw callback).

РЕКОМЕНДАЦИЯ ДЕБИЛТупого: для выбранного пользователем императивного API — egui/eframe более естественный движок и зрелее как standalone-библиотека. НО gpui тоже работоспособен, если пользователю важнее «современный нативный» вид и декларативный стиль (тогда пишем слой трансляции Paint()). Финальное решение за пользователем.

## Открытые вопросы
- Как встраивать Luau в Rust: mxluau crate или свой мост?
- gpui требует Windows/macOS/Linux; какой таргет первый?
- Paint-модель (GMod) vs event-based модель gpui — как мостить?

## История
- 2025: пользователь описал идею и показал пример GMod-кода как образец API. Уточнил: игры не при чём.
- 2025: добавлены 2-й и 3-й примеры (DFrame/Button/Label/CloseButton, DPropertySheet). Записаны в Temp/examples.md. Выделен список виджетов/методов/хелперов для поддержки (см. конец examples.md).
- 2025: создан единый пример Temp/Test/window_example.luau (чистый Luau, Windows-ориентированный). Спроектирована двухуровневая система сообщений/событий.
- 2025: добавлены 2-й и 3-й примеры (DFrame/Button/Label/CloseButton, DPropertySheet). Записаны в Temp/examples.md. Выделен список виджетов/методов/хелперов для поддержки (см. конец examples.md).
