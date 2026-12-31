# 06 — Файловая структура проекта gpui-luau

> Структура спроектирована под выбранную архитектуру (см. 01_project.md, 03_api_design.md):
> **Luau = модель/логика**, **Rust GPU-движок = отрисовка**, движок абстрагирован (egui ИЛИ gpui).

## Важное замечание про имя
Папка проекта — `gpui-luau`, но **движок ещё не выбран** (egui vs gpui, развилка №1).
Поэтому имя самой библиотеки лучше сделать **нейтральным** (напр. `luau_ui`), чтобы не
привязываться к «gpui», если выберем egui. Папку проекта при этом можно оставить `gpui-luau`.

## Дерево (Cargo workspace: ядро-библиотека + демо-приложение)

```
gpui-luau/
├── Cargo.toml                      # корень workspace ([workspace] members = crates/*)
├── README.md
├── rust-toolchain.toml             # фиксация версии Rust (1.100.1)
├── .gitignore                      # /target, *.luau-cache и т.п.
├── LICENSE
│
├── crates/
│   ├── luau_ui/                    # ── ЯДРО: сама библиотека ──
│   │   ├── Cargo.toml              # зависимости: движок + mlua
│   │   ├── src/
│   │   │   ├── lib.rs              # публичный API + реэкспорты
│   │   │   │
│   │   │   ├── engine/             # абстракция рендер-бэкенда (КЛЮЧЕВОЕ для egui/gpui)
│   │   │   │   ├── mod.rs          # trait Engine + общие типы (Rect, Color, Viewport)
│   │   │   │   ├── egui.rs         # бэкенд egui/eframe  (рекомендуемый)
│   │   │   │   └── gpui.rs         # бэкенд gpui         (опционально, если выберем его)
│   │   │   │
│   │   │   ├── runtime/            # встраивание Luau-VM
│   │   │   │   ├── mod.rs          # struct Runtime (владеет VM, исполняет скрипты)
│   │   │   │   ├── globals.rs      # регистрация примитивов: vgui.Create, Color, draw, print
│   │   │   │   └── convert.rs      # Color/таблицы: конверт Luau <-> Rust
│   │   │   │
│   │   │   ├── widget/             # модель UI (дерево виджетов)
│   │   │   │   ├── mod.rs
│   │   │   │   ├── kind.rs         # Frame / Button / Label / Panel / PropertySheet
│   │   │   │   └── layout.rs       # SetSize/SetPos/Center/Dock/SizeToContents/GetPos
│   │   │   │
│   │   │   ├── events/             # сообщения ОС -> UI-события
│   │   │   │   ├── mod.rs          # EventBus: On()/Emit() (pub/sub)
│   │   │   │   └── win32.rs        # WM_* -> события (Windows): PAINT/SIZE/CLOSE/MB/KEY
│   │   │   │
│   │   │   └── draw/               # примитивы draw.*
│   │   │       ├── mod.rs          # draw.RoundedBox и другие фигуры
│   │   │       └── color.rs        # Color(r,g,b[,a]), color_white, color_black
│   │   │
│   │   └── tests/
│   │       └── layout.rs           # тесты геометрии (SetSize/Center/Dock)
│   │
│   └── luau_ui_app/                # ── Демо-приложение (бинарь) ──
│       ├── Cargo.toml              # зависимость от luau_ui
│       ├── src/
│       │   └── main.rs             # старт движка + загрузка .luau-скрипта
│       └── ui/
│           ├── window.luau         # порт Temp/Test/window_example.luau
│           └── button.luau
│
├── ui/                             # общие .luau-примеры (для демо и тестов)
│   ├── hello.luau
│   ├── panel.luau
│   └── counter.luau
│
├── docs/
│   └── architecture.md             # краткая документация (можно выжать ключевое из Temp)
│
└── Temp/                           # заметки обсуждения (уже существует)
    ├── INDEX.md                    # точка входа для следующей сессии
    ├── 01_project.md
    ├── 02_research_engines.md
    ├── 03_api_design.md
    ├── 04_examples.md
    ├── 05_open_questions.md
    ├── 06_file_structure.md        # этот файл
    └── Test/
        └── window_example.luau     # рабочая заготовка на чистом Luau
```

## Пояснения по ключевым узлам

### `crates/luau_ui/src/engine/` — самое важное
Заведём **trait `Engine`**, чтобы egui и gpui были взаимозаменяемы. Тогда развилка №1
(какой движок) не переписывает всю библиотеку — меняется только бэкенд:
```rust
trait Engine {
    fn run(&mut self, model: &WidgetTree);   // отрисовать модель
    // + события, размер окна, и т.п.
}
```
- `egui.rs` — immediate-mode: каждый кадр проходит по `WidgetTree` и рисует.
- `gpui.rs` — декларативный: строит дерево элементов из `WidgetTree` (нужен транслятор Paint).

### `crates/luau_ui/src/runtime/` — мост Luau
- `Runtime` владеет Luau-VM (mlua). Однопоточно (на потоке event loop движка).
- `globals.rs` регистрирует в VM глобальные примитивы: `vgui.Create`, `Color`, `draw.*`, `print`.
- `convert.rs` — конвертация `Color(r,g,b,a)` и таблиц Luau <-> Rust-типы.

### `crates/luau_ui/src/widget/` — модель (то, что хранит Lua)
- `kind.rs` — какие виджеты существуют (Frame/Button/Label/Panel/PropertySheet).
- `layout.rs` — геометрия: `SetSize/SetPos/Center/Dock/SizeToContents/GetPos/GetChildren`.
- Это «модель», которую движок рисует каждый кадр.

### `crates/luau_ui/src/events/` — сообщения ОС
- `mod.rs` — pub/sub (`On`/`Emit`), как в `Temp/Test/window_example.luau`.
- `win32.rs` — таблица `WM_*` → UI-события (PAINT/SIZE/CLOSE/ЛКМ/клавиши). Только Windows.

### `crates/luau_ui/src/draw/` — примитивы отрисовки
- `draw.RoundedBox(radius,x,y,w,h,color)` и др. → маппятся в примитивы движка.
- `Color(r,g,b[,a])`, `color_white`, `color_black`.

### `crates/luau_ui_app/` — демо
- `main.rs` — поднимает движок, создаёт `Runtime`, грузит `.luau`, запускает.
- `ui/*.luau` — готовые примеры интерфейсов (порт наших примеров).

### `ui/` — общие скрипты
Каталог с `.luau`-примерами, которые переиспользуются демо-приложением и тестами.

## Связь с открытыми вопросами (05_open_questions.md)
- Структура **engine-агностична** → можно начать каркас даже до финального выбора egui/gpui,
  но **зависимости в Cargo.toml** всё же зависят от Развилки №1.
- Пока движок не выбран — **не создаём** реальные `Cargo.toml` с зависимостями, чтобы не
  зафиксировать выбор преждевременно.

## План создания (когда выберем движок)
1. `cargo init` workspace + `crates/luau_ui` (lib) + `crates/luau_ui_app` (bin).
2. Заполнить `engine/` trait + первый бэкенд.
3. `runtime/` (mlua) + `globals.rs`.
4. `widget/` + `events/` + `draw/`.
5. `luau_ui_app/main.rs` + `ui/*.luau`.
6. Собрать → запустить → скриншот → отчёт.
