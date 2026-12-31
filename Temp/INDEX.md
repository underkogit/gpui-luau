# INDEX — точка входа для следующей сессии

> **Как использовать:** в новой сессии дай путь к этой папке
> `D:/RustroverProjects/gpui-luau/Temp` и скажи: «Прочитай INDEX.md и приступи к работе».
> Сначала читай этот файл, потом канонические файлы по порядку.

---

## Что это за проект (кратко)
UI-библиотека, где **Luau** описывает интерфейс (императивный API в духе GMod VGUI:
`PANEL:Init()`, `Paint(self,w,h)`, `vgui.Create`, `SetSize`, `Dock`, `DoClick`),
а **под капотом** рендерит настоящий Rust GPU-движок.

**ВАЖНО:** проект **НЕ про игры**. Целевая ОС — **Windows**.
Примеры GMod-кода, которые скидывал пользователь, — это образец *эргономики API*, а не игровой код.

---

## Файлы в Temp (канонические — читать в этом порядке)
1. **INDEX.md** (этот файл) — вход, статус, следующие шаги.
2. **01_project.md** — цель, ограничения, архитектура, принципы.
3. **02_research_engines.md** — исследование движков (gpui vs egui/eframe) + Luau-рантаймы, с версиями и источниками.
4. **03_api_design.md** — целевой Luau-API (виджеты, методы, хелперы, модель событий).
5. **04_examples.md** — Luau-примеры (Windows-ориентированные) + система сообщений ОС/событий.
6. **05_open_questions.md** — нерешённые развилки и что нужно от пользователя.
7. **07_task_multiframe.md** — ТЕКУЩАЯ ЗАДАЧА (хэнд-офф для следующего ИИ):
   мulti-window (WinFrame = OS-окно, Frame = окно-в-окне), реестр окон + запуск,
   интроспекция (GetWindows/GetSize/GetPos/ScreenCenter(n)), topmost для MakePopup.
   Читать ПОСЛЕ 01–06; в нём же — план, критерии приёмки и грабли.

> Ранние черновики `notes.md` и `examples.md` тоже лежат тут, но они **заменены**
> структурированными файлами выше (содержание в них включено и расширено).

---

## Реализованный Luau-API (срез на сейчас; 03_api_design.md — ЦЕЛЕВОЙ, есть расхождения)
- `vgui.Create(classname[, parent])` — классы: `Panel/DPanel`, `Frame`, `Button/DButton`,
  `Label/DLabel`, `ProgressBar/DProgressBar`, `Slider/DSlider`, `TextBox/DTextBox`,
  `ComboBox/DComboBox`, `MenuButton`, `DPropertiesSheet` (рендер вкладок — TODO).
- Методы виджетов: `SetSize/GetSize`, `SetPos/GetPos`, `Center`, `SetParent/GetParent`,
  `On(event)`, `Remove`, `Dock`, `MakePopup`, `SetText/GetText`, `SetTitle`,
  `SetTextColor`, `SetBackgroundColor`, `SetPaintBackground`, `SizeToContents`,
  `AddSheet` (для PropertiesSheet).
- Глобалы: `Color(r,g,b[,a])` (0–255), `color_white`/`color_black`, `ScreenSize()`
  → `w, h`, `print`, Dock-константы `FILL/TOP/BOTTOM/LEFT/RIGHT`,
  `draw.RoundedBox(x,y,w,h,radius,color)` / `draw.Line(x1,y1,x2,y2,color)`.
- События/колбэки: `widget:DoClick()` (+ слушатели `"click"`), `Paint(self, w, h)`
  (каждый кадр, если определён), слушатели `"resize"`, `SizeToContents`.
- Модель живёт в Luau-дереве (таблицы + метатаблица методов); идентичность = `_uid`.
- ✅ Задача 07 выполнена: `WinFrame` (алиасы `DFrame`/`Window`) = OS-окно;
  `Frame` = «окно в окне» (виджет: рамка + titlebar + контент);
  `Show()`/`MakePopup()`(=запуск+topmost)/авто-запуск корневого;
  `vgui.GetWindows()`, реальные `GetSize()`/`GetPos()`, `ScreenCenter(n)`, `Center([n])`.

---

## Текущий статус (обновлено: сборка + починка + симуляция)
- ✅ Выбран движок: **egui/eframe 0.38** (immediate-mode 1:1 к `Paint(self,w,h)`);
  Luau-рантайм: **mlua 0.12.3** (feature `luau`).
- ✅ Реализовано ядро `crates/luau_ui`: рантайм (`vgui.Create`, `Color`, `draw.*`,
  `ScreenSize`, Dock-константы, pub/sub `On`), модель в Luau-дереве, egui-рендер
  (layout с Dock/SizeToContents, hit-test кликов, Paint-колбэки), готовое
  eframe-приложение `engine/app.rs` (`luau_ui::run`, `luau_ui::LuauApp`).
- ✅ Демо `crates/luau_ui_app` — чистый (~20 строк): `include_str!` скрипта +
  `luau_ui::run(&src)`. Все обходные пути — в библиотеке, не в демо.
- ✅ Тесты: 6/6 зелёные (дерево, геометрия/Center, защита от циклов, Remove,
  pub/sub, ошибки скриптов). `cargo check` — 0 ошибок/варнингов.
- ✅ Починены два реальных бага (см. ниже «История починки»).
- ✅ Симуляция: приложение запущено, окно `visible=True`, отзывчиво
  (ресайз → WM_SIZE → «Окно изменено» → перерисовка), кадры рендерятся без зависаний.
- ✅ **Мulti-window реализован** (задача `07_task_multiframe.md`): `WinFrame` =
  настоящее OS-окно (egui-вьюпорт; первый созданный = главное окно eframe),
  `Frame` = «окно в окне» (виджет), реестр окон + `Show()`/`MakePopup()`(topmost)/
  авто-запуск корня, `vgui.GetWindows()`, реальные `GetSize()`/`GetPos()`,
  `ScreenCenter(n)`, `Center([n])`, закрытие/ресайз/перемещение вьюпортов
  (`ViewportCommand`), клики в secondary-окнах через pre-compute буфер + events.
  Тесты: **11/11**. Приложение запущено: окно по центру монитора, resize-события живы.
- ⏳ Осталось (следующие майлстоуны): DPropertySheet-рендер (вкладки),
  перетаскивание окон, полная двухуровневая WM_*-диспетчеризация, release-сборка.

---

## История починки (важные факаты — не наступать снова)
1. **Дедлок очереди `draw.*`** (симптом: окно «Не отвечает» + белое): лок
   `Arc<Mutex<Vec<DrawCmd>>>` держался весь `render()`, а `draw.RoundedBox` изнутри
   Lua-`Paint` брал тот же мьютекс на том же потоке → зависание. Правило: лок
   очереди — только на короткие take/push, НИКОГДА через вызовы Lua (зафиксировано
   в `engine/mod.rs` и `Runtime::render`).
2. **Скрытое окно eframe 0.38** (симптом: окна нет на экране): eframe создаёт окно
   скрытым (PR #3631) и показывает после первого кадра; но winit выставляет
   VISIBLE-флаг ещё в WM_CREATE, где ShowWindow на этой машине не показывает окно,
   а повторный `set_visible(true)` = пустой diff = ShowWindow не вызывается.
   Обход (в библиотеке, `engine/app.rs`): форс hide→show через `frame.winit_window()`
   + `ViewportCommand::Visible(true)` из `App::logic`. Демо-костыли удалены.
3. **mlua closures**: `create_function` требует `Fn(&Lua, A)`, где A — весь кортеж
   аргументов: `|_, (widget, w, h): (Table, f64, f64)|`, а не `|widget, w, h|`.
4. **egui 0.38 API**: `Rect::from_min_size` (не `from_origin_size`),
   `rect.width()/height()`, `Id::unique` (не `Id::new` — deprecated),
   `painter.rect_filled(rect, CornerRadius, color)` рисует и скруглённые.
5. **PowerShell 5.1**: не читает UTF-8 без BOM (кириллица в скриптах = кракозябры
   и синтаксические ошибки); Add-Type компилирует старый C# (без `$"..."`-интерполяции).

---

## Ключевые faitы, чтобы не переспрашивать
- Rust toolchain: cargo/rustc **1.100.1**, rustup **1.29.3**. ✅ установлены.
- `../gpui` (path-зависимость из примера пользователя) **локально ОТСУТСТВУЕТ**.
- Локально **нет** интерпретатора Luau (`luau`/`lua` не найдены) — запускать .luau напрямую нельзя.
- Папки `kontur-ui-main` и `Luauty` **НЕ трогать** (пользователь сказал: там ничего нужного).
