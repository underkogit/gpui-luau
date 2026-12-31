# 07 — ЗАДАЧА: мulti-window (WinFrame) + интроспекция окон

> **СТАТУС: ВЫПОЛНЕНА** (реализация, тесты 11/11, приложение запущено и
> отзывчиво; см. статус в INDEX.md). Файл остаётся как ТЗ-референс:
> принятые решения зафиксированы в §5, грабли — в §2.

> **Для кого:** другой ИИ, continuing-сессия этого проекта.
> **Как работать:** сначала прочитай `Temp/INDEX.md` (статус, факты, история починки),
> потом `01…06`. Этот файл — ТЗ на следующий майлстоун. Не выдумывай версии крейтов
> и не используй несуществующие крейты (`mluau`/`mxluau` — НЕ существуют, 404).

---

## 0. Контекст одной строкой
`gpui-luau` (D:/RustroverProjects/gpui-luau) — UI-библиотека: **Luau** описывает UI
(императивный API в духе GMod VGUI), **Rust** (egui/eframe 0.38 + mlua 0.12.3 с
feature `luau`) рендерит под капотом. Целевая ОС — **Windows**, это НЕ игра.

## 1. Что УЖЕ реализовано и проверено (не переделывать!)
- Workspace: `crates/luau_ui` (ядро) + `crates/luau_ui_app` (демо, ~20 строк).
- `runtime/` — Luau-рантайм: `vgui.Create(classname[, parent])`, методы виджетов
  (SetSize/SetPos/Center/GetSize/GetPos/SetParent/GetParent/On/Remove/Dock/
  MakePopup/SetText/SetTitle/SetTextColor/SetBackgroundColor/SetPaintBackground/
  SizeToContents/AddSheet), глобальные `Color`, `color_white/black`, `draw.RoundedBox`,
  `draw.Line`, `print`, `ScreenSize()`, Dock-константы, `_roots`.
- Дерево виджетов живёт **в Luau** (таблицы + метатаблица методов); идентичность —
  счётчик `_uid`. Rust только читает и рисует.
- `engine/egui.rs` — immediate-mode рендер: layout (Dock/SizeToContents), hit-test
  кликов (`DoClick` + слушатели `"click"`), Paint-колбэки, событие `"resize"`.
- `engine/app.rs` — `LuauApp` + `luau_ui::run(script)`: вся eframe-обвязка и обход
  «скрытого окна» (eframe создаёт окно скрытым; форс hide→show через
  `frame.winit_window()` + `ViewportCommand::Visible(true)` из `App::logic`).
  **Демо-костыли запрещены** — всё в библиотеке.
- Тесты: 6/6 зелёные. `cargo check` — 0 ошибок/варнингов. Приложение запущено и
  отзывчиво (проверено ресайзом через Win32).

## 2. ГЛАВНЫЕ ПОЧИНКИ-ФАКТЫ (не наступать снова)
1. **Дедлок:** лок очереди `draw.*` (`Arc<Mutex<Vec<DrawCmd>>>`) НЕЛЬЗЯ держать
   через вызовы Lua-колбэков (`std::sync::Mutex` не реентерабелен). Правило: лок
   только на короткий take/push. Зафиксировано в `engine/mod.rs` + `Runtime::render`.
2. **Скрытое окно eframe 0.38:** обход уже в `engine/app.rs`. Не дублировать в демо.
3. **mlua closures:** `create_function` требует `Fn(&Lua, A)`, где `A` — ВЕСЬ кортеж
   аргументов: `|_, (widget, w, h): (Table, f64, f64)|`, а не `|widget, w, h|`.
   Zero-аргументные: `|_, widget: Table|`. Возврат: `call::<()>(...)` если тип не выводим.
4. **egui 0.38 API:** `Rect::from_min_size` (НЕ `from_origin_size`), `rect.width()/
   height()` (НЕ `.w()/.h()`), `Id::unique` (НЕ deprecated `Id::new`),
   `painter.rect_filled(rect, CornerRadius, color)` рисует и скруглённые,
   `FontId::default()`, `ui.interact(rect, id, Sense)` для hit-test.
5. **eframe 0.38:** `App::ui(&mut self, ui: &mut egui::Ui, frame)`, `App::logic`
   тикает даже при скрытом окне; `run_native(name, options, creator)`; creator
   возвращает `Result<Box<dyn App>, _>`.
6. **PowerShell 5.1:** не читает UTF-8 без BOM (кириллица ломает скрипты); Add-Type
   компилирует старый C# (без `$"..."`-интерполяции). Диагностика окон:
   `Temp/check_windows.ps1`, ресайз-тест: `Temp/resize_test.ps1`.

---

## 3. ЗАДАЧА (что реализовывать)

### 3.1. Переименовать `DFrame` → `WinFrame` (настоящее OS-окно)
Чтобы семантика была ясна:
- **`WinFrame`** = **настоящее окно Windows** (top-level, egui-вьюпорт).
- **`Frame`** = **«окно внутри окна»**: фрейм-ВИДЖЕТ внутри клиентской области
  другого окна (рисует свою рамку + заголовок + контент; НЕ OS-окно).
- **`Panel`/`DPanel`** = контейнер без рамки/заголовка (как сейчас).
- Алиасы (обратная совместимость со старыми примерами): `"DFrame"` → `WinFrame`,
  `"Window"` → `WinFrame`. `"Frame"` БОЛЬШЕ НЕ алиас WinFrame — теперь виджет.
- Обновить `crates/luau_ui_app/ui/window.luau` под новый API (`WinFrame`).

### 3.2. Реестр окон + запуск (`WindowRegistry` в `Runtime`)
```
vgui.Create("WinFrame")  →  регистрирует спецификацию окна в реестре
                           { uid, title, size, centered/monitor, topmost, launched, subtree }
Show()                   →  запустить окно (создать OS-окно; idempotent)
MakePopup()              →  Show() + topmost (window_level = AlwaysOnTop)
авто-запуск              →  корневой WinFrame запускается после исполнения скрипта
Динамика                 →  Create+Show внутри DoClick/колбэка → запуск в ближайшем кадре
Remove() на WinFrame     →  закрыть OS-окно (viewport close-команда)
```
Реализация запуска: `egui::Context::show_viewport_deferred(id, builder, content)`
(eframe 0.38 поддерживает несколько OS-окон = viewports). `id` — стабильный по
`_uid` (уточнить при реализации конструктор `ViewportId`, напр. `from_hash`).
Рендер каждого окна = обход его subtree в `Ui` этого вьюпорта (та же логика,
что в `engine/egui.rs`, переиспользовать).

### 3.3. Виджет `Frame` («окно в окне»)
- Рисуется внутри родителя: рамка + полоса заголовка + контент-область; дети —
  внутри контент-области (частично уже есть в `layout_widget` для Frame с title —
  разделить логику WinFrame/Frame).
- Не создаёт OS-окно; события/клики — как у обычных виджетов.

### 3.4. Новые функции интроспекции (Luau-глобалы/методы)
```lua
vgui.GetWindows()        -- массив ЗАПУЩЕННЫХ WinFrame (таблицы фреймов; см. §5.2)
win:GetSize()            -- для WinFrame: РЕАЛЬНЫЙ размер OS-окна (w, h),
                         -- не запрошенный SetSize; источник: viewport-info/реестр
win:GetPos()             -- для WinFrame: РЕАЛЬНАЯ позиция OS-окна на экране (x, y)
ScreenCenter(n)          -- центр экрана №n (int, 0 = основной); возвращает x, y
                         -- (единицы — egui-точки, консистентно с SetPos; см. §5.3)
win:Center()             -- центрирование при запуске на экране 0 (дефолт)
win:Center(n)            -- опционально: центрирование на экране №n
```
Список мониторов (для `ScreenCenter(n)`): при старте собрать из winit/Win32
(`EnumDisplayMonitors` через `windows-sys`, cfg(windows), либо из viewport-info).
Если `n` вне диапазона — понятная Luau-ошибка.

### 3.5. Топмоост
`MakePopup()` → запуск + `AlwaysOnTop` (egui `ViewportBuilder::window_level` —
поддерживается ✓; подтверждено пользователем).

---

## 4. План реализации (шагами, каждый шаг компилируется)
1. Разделить kind'ы: `WinFrame` (OS-окно) / `Frame` (виджет) / `Panel`; алиасы.
2. `WindowRegistry` в `Runtime` (+ тесты: регистрация, launch-флаги, remove).
3. Запуск viewports в `engine/egui.rs` (или новый `engine/windows.rs`):
   `show_viewport_deferred` на каждый незапущенный реестр-окно; рендер subtree.
4. `Frame`-виджет: рамка+titlebar+контент в `layout_widget`/отрисовке.
5. Интроспекция: `GetWindows`, реальный `GetSize`/`GetPos` для WinFrame,
   `ScreenCenter(n)` + список мониторов.
6. `MakePopup` = Show+topmost; авто-запуск корневого; `Remove` → close.
7. Обновить демо-скрипт (`ui/window.luau`) под `WinFrame` + добавить пример
   второго окна и `Frame`-виджета.
8. Тесты + `cargo test` + `cargo build` + запуск + проверка видимости/отзывчивости
   (`Temp/check_windows.ps1`, ресайз-тест) + отчёт.

## 5. Открытые вопросы (решения ПО УМОЛЧАНИЮ — поправить можно, но не блокировать)
1. **`GetWindows()`** возвращает таблицы самих фреймов (с методами) + флаг
   `is_window == true`. Отдельные window-объекты НЕ делать.
2. **`ScreenCenter(n)`** — единицы: egui-точки (как `SetPos`). Перевод пикселей
   монитора в точки — через `pixels_per_point` соответствующего окна/монитора.
3. **`SetSize`/`SetPos` после запуска** окна: попробовать viewport-команды ресайза;
   если API не позволит — геометрия фиксируется при запуске (задокументировать).
4. **Позиция вторичных окон (`Center(n)`)**: egui-вьюпорты публично не дают
   задавать позицию — ПРИ РИСК. Проверить при реализации (`ViewportBuilder`/
   `ViewportCommand` на presence position); если нет — окна открываются в дефолтной
   позиции, `Center(n)` ограничивается (задокументировать честно, не эмулировать).
5. **WinFrame и внутренний titlebar**: OS-окно имеет свой chrome — внутренний
   заголовок WinFrame НЕ рисовать (заголовок = заголовок OS-окна из `SetTitle`).
   Виджет `Frame` — рисовать свой titlebar.

## 6. Критерии приёмки
- `vgui.Create("WinFrame")` + `SetTitle/SetSize/Center/MakePopup` → НАСТОЯЩЕЕ
  OS-окно заданного размера, по центру основного экрана, поверх остальных.
- `Frame`-виджет рисуется внутри окна (рамка+заголовок+дети).
- `vgui.GetWindows()` возвращает запущенные окна; `GetSize`/`GetPos` — реальные.
- `ScreenCenter(0)` работает; `ScreenCenter(1)` — на многомониторной системе
  (или понятная ошибка при absence).
- Существующие 6 тестов проходят; добавлены тесты реестра/интроспекции.
- Нет зависаний/дедлоков (окно отзывчиво: ресайз → событие → перерисовка).
- Демо-скрипт обновлён; `cargo check` без warning'ов.

## 7. Команды сборки/проверки
```
cargo test                      # юнит-тесты (сейчас 6/6)
cargo check                     # 0 ошибок/варнингов
cargo build -p luau_ui_app      # демо-бинарь
./target/debug/luau_ui_app.exe  # запуск (окно "luau_ui")
# проверка окна:  powershell -File Temp/check_windows.ps1
# ресайз-тест:    powershell -File Temp/resize_test.ps1  (лог окна должен ответить)
```
Версии (НЕ менять без нужды): mlua 0.12.3 (feature `luau`), eframe 0.38, winit 0.30.13.