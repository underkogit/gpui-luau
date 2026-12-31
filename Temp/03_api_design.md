# 03 — Целевой Luau-API (дизайн)

> Источник: примеры, которые скидывал пользователь (GMod VGUI-стиль), адаптированные под Windows.
> Это **образец эргономики**, а не игровой код.

## 1. Виджеты (что должно существовать)
| Виджет | Назначение | Ключевые методы |
|---|---|---|
| `Panel` / `DPanel` | Базовый контейнер/панель | SetSize, SetPos, Paint, SetPaintBackground, SetBackgroundColor |
| `DFrame` | Окно (реальное окно Windows) | SetTitle, SetSize, Center, MakePopup, ShowCloseButton, SetDraggable, SetVisible |
| `DButton` | Кнопка | SetText, SetTextColor, SetPos, SetSize, Paint, **DoClick** |
| `DLabel` | Метка (статичный текст) | SetText, SetTextColor, SetPos, SizeToContents |
| `DPropertySheet` | Табличное меню (вкладки) | AddSheet(title, panel, icon), Dock(FILL) |

## 2. Ядро API (методы/свойства)
- `vgui.Create( classname [, parent] )` — создание виджета (второй аргумент = родитель).
- Геометрия: `SetSize(w,h)`, `GetSize()`, `SetPos(x,y)`, `Center()`, `SetParent()`, `SizeToContents()`, `Dock(FILL)`.
- Текст: `SetText()`, `SetTextColor()`, `SetTitle()`.
- Фон: `SetPaintBackground(bool)`, `SetBackgroundColor(color)`.
- Поведение: `MakePopup()`, `Remove()`, `AddSheet()`.
- Отрисовка: `Paint( self, w, h )` — присваивается свойством **или** `function Panel:Paint(w,h)`.
- События: `DoClick = function()` / `DoClick = function(self)`.

## 3. Глобальные хелперы
- `Color( r, g, b [, a] )` — цвет (маппится в цвет движка: egui `Color32` / gpui `Rgba`).
- Готовые цвета: `color_white`, `color_black` (и др.).
- `draw.RoundedBox( radius, x, y, w, h, color )` — примитив отрисовки (→ в egui: styled-widget/painter;
  в gpui: `div().rounded().bg()`).
- `print()` — вывод.
- `SortedPairsByMemberValue( table, field )` — итерация (из игровых примеров; для Windows-версии,
  возможно, не нужна — уточнить).

## 4. Модель событий (двухуровневая — ключевой дизайн)
```
ОС (Windows)  →  сырые Win32-сообщения (WM_*)  →  Rust-мост  →  UI-события  →  Lua-колбэки
```
**Уровень (a) — сырые сообщения ОС** (то, что шлёт Windows):
`WM_PAINT`, `WM_SIZE`, `WM_CLOSE`, `WM_LBUTTONDOWN`, `WM_LBUTTONUP`, `WM_MOUSEMOVE`,
`WM_KEYDOWN`, `WM_CHAR` и т.п.

**Уровень (b) — понятные UI-события** (порождаются мостом из сырых):
- `WM_SIZE` → `"resize"`
- `WM_CLOSE` → `"close"`
- `WM_LBUTTONDOWN/UP` → `"mousedown"/"mouseup"`
- `WM_MOUSEMOVE` → `"mousemove"`
- `WM_KEYDOWN` → `"keydown"`, `WM_CHAR` → `"char"`
- `WM_PAINT` → вызов `Paint(self, w, h)`
- клик по виджету → `"click"` / `DoClick`

**Подписка:** `widget:On( eventName, handler )` / снятие через `RemoveListener`.
Реализация — лёгкий pub/sub (список слушателей + `Emit`), без внешних зависимостей.

## 5. Как это ложится на движок (egui — рекомендация)
- **Lua-сторона** хранит модель виджетов (позиции, размеры, текст, цвета, обработчики).
- **Движок** каждый кадр проходит по модели и рисует (immediate-mode = 1:1 с `Paint`).
- `Paint(self,w,h)` из Lua → per-frame draw-колбэк в Rust.
- `DoClick` / `On("click")` → Rust-обработчик события вызывает Lua-колбэк.
- Мутация состояния в Lua → следующий кадр рисует обновлённое (в immediate-mode перерисовка
  естественна, `notify()` не нужен как в gpui).

## 6. Что убрать из игровых примеров (адаптация под Windows)
- `spawnmenu.*` — игровое, убираем.
- `DPropertySheet` как игровое табло — можно оставить как «вкладки», но не игровое.
- Игровой контекст `MakePopup` («всплывающее меню игры») → здесь `MakePopup` = реальное окно
  поверх + захват мыши/ввода.

## 7. Система родителя (SetParent / GetParent) — ОБЯЗАТЕЛЬНА

**Вердикт: да, реализуется, и это не опция, а фундамент.** Родительская система — то, на чём
держится позиционирование, Dock, попадание клика и отрисовка. Это тот же паттерн, что в
GMod Derma (DPanel/DFrame), т.е. проверенное решение.

### Где живёт дерево
По нашей архитектуре (01_project.md) **дерево виджетов хранится в Luau** (таблицы).
Значит `parent` — просто ссылка на таблицу, и `SetParent/GetParent` тривиальны в Lua-слое.
Rust-движок только читает дерево и рисует (parent-ссылки Rust-стороне не нужны).

### Минимальная реализация (Luau)
```luau
-- виджет = таблица: { parent, children, x, y, w, h, ... }

function Widget:SetParent( p )
    -- отцепляемся от старого родителя
    if self.parent ~= nil then
        local i = table.find( self.parent.children, self )
        if i ~= nil then table.remove( self.parent.children, i ) end
    end
    -- защита от цикла (сам себе родитель)
    if p == self then return end
    self.parent = p
    if p ~= nil then table.insert( p.children, self ) end
end

function Widget:GetParent()
    return self.parent
end
```

### Что открывает родительская система (кейс — пример пользователя)
1. **Относительное позиционирование:** `SetPos(10,10)` — относительно родителя.
   Абсолютная позиция = сумма смещений по цепочке `GetParent()`.
2. **Dock:** `titleBar:Dock(TOP)` / `content:Dock(FILL)` требует `GetParent():GetSize()`.
3. **Попадание клика (hit-testing):** ОС даёт абсолютные координаты; чтобы понять, какой
   виджет под курсором, идём по дереву и сравниваем с абсолютными rect каждого виджета.
   Нужен `GetParent()` + обход `children`.
4. **Перетаскивание (пример пользователя):** `gui.MousePos()`/`CursorPos()` — абсолютные;
   `frame:SetPos(x - DragOffsetX, ...)` — требует согласованных пространств координат.
5. **Отрисовка/обрезка:** дети рисуются поверх родителя, клип по границам родителя.
6. **Жизненный цикл:** `Remove()` родителя должен убирать и детей.
7. **Всплытие событий:** мышь/клавиша могут всплывать к родителю.

### Честные сложности (не Links, а именно геометрия)
- Сами **ссылки parent/children тривиальны**. Сложность — в **трансформации координат и
  hit-testing**: относительные позиции надо composing-ом свести к абсолютным.
- **Защита от циклов:** нельзя допустить `panel:SetParent(panel)` или цикл A→B→A
  (иначе бесконечный обход). Нужен guard.
- **Отцепление при смене родителя:** удалять из старого `children`.
- **Rust-сторона:** если hit-testing/геометрия захочется в Rust, нужно зеркало дерева;
  тогда parent/children = циклические ссылки → решается индексами/ареной или Rc/Weak.
  Для первого прохода: дерево в Lua, Lua считает геометрию и hit-testing, Rust только рисует.

### Вывод
`SetParent`/`GetParent` — **да, реализуемо** (тривиально в Luau-слое). Но настоящая работа —
это геометрия (абсолютные координаты, Dock, hit-testing, drag), которая на этой системе
и держится. Пример пользователя (title bar + Dock + перетаскивание) — идеальный тест-кейс
для проверки, что родительская система работает.
