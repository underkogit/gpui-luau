# 04 — Luau-примеры (Windows-ориентированные) + система сообщений ОС

> Эти примеры — адаптированная версия GMod-кода пользователя под **Windows-приложение**.
> Полная рабочая заготовка лежит в `Temp/Test/window_example.luau` (чистый Luau).

## Пример 1 — Окно + кнопка + Paint + DoClick
```luau
local Frame = vgui.Create( "DFrame" )
Frame:SetTitle( "Test panel" )
Frame:SetSize( 300, 300 )
Frame:Center()
Frame:MakePopup()
Frame.Paint = function( self, w, h )
    -- Windows-версия: рисуем фон окна (вместо игрового RoundedBox)
    draw.RoundedBox( 0, 0, 0, w, h, Color( 231, 76, 60, 150 ) )
end

local Button = vgui.Create( "DButton", Frame )
Button:SetText( "Click me I'm pretty!" )
Button:SetTextColor( Color( 255, 255, 255 ) )
Button:SetPos( 100, 100 )
Button:SetSize( 100, 30 )
Button.Paint = function( self, w, h )
    draw.RoundedBox( 0, 0, 0, w, h, Color( 41, 128, 185, 250 ) )
end
Button.DoClick = function()
    print( "I was clicked!" )
end
```

## Пример 2 — Базовая панель + Label + CloseButton (Remove)
```luau
local myBasePanel = vgui.Create( "DPanel" )
myBasePanel:SetSize( 300, 150 )
myBasePanel:Center()
myBasePanel:SetPaintBackground( true )
myBasePanel:SetBackgroundColor( Color( 0, 0, 255, 255 ) )
myBasePanel:MakePopup()  -- окно поверх + захват ввода

local myTitleLabel = vgui.Create( "DLabel", myBasePanel )  -- второй аргумент = родитель
myTitleLabel:SetText( "My Awesome Panel" )
myTitleLabel:SetPos( 10, 10 )          -- позиция относительно родителя
myTitleLabel:SizeToContents()          -- авто-ширина под текст
myTitleLabel:SetTextColor( color_white )

local myCloseButton = vgui.Create( "DButton", myBasePanel )
myCloseButton:SetText( "Close Me" )
myCloseButton:SetSize( 100, 30 )
local panelW, panelH = myBasePanel:GetSize()
myCloseButton:SetPos( panelW - 110, panelH - 40 )  -- отступ 10px справа/снизу

myCloseButton.DoClick = function( theButton )
    print( "Close button clicked!" )
    myBasePanel:Remove()
end
```

## Пример 3 — Табличное меню (адаптация, НЕ игровое)
```luau
-- В Windows-версии DPropertySheet = вкладки/секции, а не игровое табло.
local menu = vgui.Create( "DFrame" )
menu:SetSize( 1000, 550 )
menu:Center()
menu:MakePopup()

local sheet = vgui.Create( "DPropertySheet", menu )
sheet:Dock( FILL )
-- вкладки добавляем явно (без spawnmenu):
-- sheet:AddSheet( "Tab1", panel1, icon1 )
```

## Система сообщений ОС / событий (дизайн моста)
```
ОС (Windows) → Win32 сообщения (WM_*) → Rust-мост → UI-события → Lua-колбэки
```

### Сырые сообщения (словарь WM)
| Сообщение | id | UI-событие |
|---|---|---|
| WM_PAINT | 0x000F | вызов `Paint(self,w,h)` |
| WM_SIZE | 0x0002 | `"resize"` |
| WM_CLOSE | 0x0010 | `"close"` |
| WM_LBUTTONDOWN | 0x0201 | `"mousedown"` |
| WM_LBUTTONUP | 0x0202 | `"mouseup"` |
| WM_MOUSEMOVE | 0x0200 | `"mousemove"` |
| WM_KEYDOWN | 0x0100 | `"keydown"` |
| WM_CHAR | 0x0102 | `"char"` |

### Точка входа сообщений
`Window:DispatchOsMessage( msg, wParam, lParam )` — сюда Rust-мост передаёт сообщения из ОС
и превращает их в UI-события через `Events:Emit( name, ... )`.

### Подписка на события (pub/sub)
```luau
win:On( "resize", function( self, w, h ) print( "resize", w, h ) end )
win:On( "close",  function( self ) self:Remove() end )
btn:On( "click",  function( self ) print( "clicked" ) end )
```

> Полная реализация всех этих кусков в одном файле — `Temp/Test/window_example.luau`.
