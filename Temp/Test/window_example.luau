--!strict
-- ============================================================================
-- gpui-luau : Windows UI на Luau (единый пример)
-- ----------------------------------------------------------------------------
-- Цель: показать, как ОДИН .luau-файл описывает окно Windows,
-- панель, кнопку, метку — и как всё это связано с системой сообщений ОС
-- и событий. Здесь ТОЛЬКО Luau (пример API), без Rust-обвязки.
--
-- Отличия от GMod-примеров:
--   * Это НЕ игра. Целевая ОС — Windows (окна, WM_* сообщения, курсор, клавиши).
--   * Убрано игровое (spawnmenu, RoundedBox как "игра"). Вместо него —
--     оконные примитивы (draw.*, Color) и событийная модель Windows.
-- ============================================================================

-- ---------------------------------------------------------------------------
-- 1. ГЛОБАЛЬНЫЕ ХЕЛПЕРЫ (маппятся на Rust/gpui под капотом)
-- ---------------------------------------------------------------------------
local Color = {}
Color.__index = Color

function Color.new( r: number, g: number, b: number, a: number? ): any
    return setmetatable( { r = r, g = g, b = b, a = a or 255 }, Color )
end

-- Готовые цвета Windows
local color_white  = Color.new( 255, 255, 255, 255 )
local color_black  = Color.new(   0,   0,   0, 255 )
local color_blue   = Color.new(  41, 128, 185, 255 )
local color_red    = Color.new( 231,  76,  60, 150 )

-- ---------------------------------------------------------------------------
-- 2. МОДЕЛЬ СОБЫТИЙ И СООБЩЕНИЙ ОС
-- ---------------------------------------------------------------------------
-- Два уровня:
--   (a) ОСУ-уровень  : сырые Win32-сообщения (WM_*) — приходят из Rust-моста.
--   (b) UI-уровень   : понятные события (click, resize, paint, close) —
--                      порождаются интерпретатором из сырых сообщений.
--
-- Подписка: widget:On( eventName, handler )  /  widget:RemoveListener( ... )
--
local Events = {}
Events.__index = Events

function Events.new(): any
    return setmetatable( { listeners = {} }, Events )
end

function Events:On( name: string, handler: any ): any
    local list = self.listeners[ name ]
    if not list then list = {}; self.listeners[ name ] = list end
    table.insert( list, handler )
    return self
end

function Events:Emit( name: string, ... ): any
    local list = self.listeners[ name ]
    if not list then return end
    for _, handler in list do
        handler( ... )
    end
end

-- Сырые сообщения Windows (то, что шлёт ОС -> Rust -> Luau)
-- Приводим к "словарю" Win32 message ids:
local WM = {
    PAINT      = 0x000F,  -- перерисовать
    SIZE       = 0x0002,  -- изменился размер окна
    CLOSE      = 0x0010,  -- закрыть окно
    DESTROY    = 0x0002,  -- уничтожить
    LBUTTONDOWN = 0x0201, -- ЛКМ нажата
    LBUTTONUP   = 0x0202, -- ЛКМ отпущена
    MOUSEMOVE   = 0x0200, -- движение мыши
    KEYDOWN     = 0x0100, -- клавиша нажата
    CHAR        = 0x0102, -- символ введён
}

-- ---------------------------------------------------------------------------
-- 3. БАЗОВЫЙ ВИДЖЕТ (корень всей иерархии UI)
-- ---------------------------------------------------------------------------
local Widget = {}
Widget.__index = Widget

function Widget.new( kind: string ): any
    local self = setmetatable( {
        kind     = kind,
        x        = 0,
        y        = 0,
        w        = 0,
        h        = 0,
        parent   = nil,
        events   = Events.new(),
        paint    = nil,   -- функция отрисовки (self, w, h)
        title    = nil,
        text     = nil,
        children = {},
    }, Widget )
    return self
end

-- Геометрия
function Widget:SetSize( w: number, h: number )
    self.w = w; self.h = h
    self.events:Emit( "size", self, w, h )
end

function Widget:GetSize(): (number, number)
    return self.w, self.h
end

function Widget:SetPos( x: number, y: number )
    self.x = x; self.y = y
end

function Widget:GetPos(): (number, number)
    return self.x, self.y
end

function Widget:Center()
    -- центр относительно родителя (или экрана, если родителя нет)
    local rw, rh = self.parent and self.parent:GetSize() or (400), (300)
    self:SetPos( (rw - self.w) / 2, (rh - self.h) / 2 )
end

function Widget:SetParent( parent: any )
    self.parent = parent
    table.insert( parent.children, self )
end

-- События
function Widget:On( name: string, handler: any )
    return self.events:On( name, handler )
end

-- Отрисовка: вызывается движком (gpui) на каждом кадре/invalidation
function Widget:Paint( w: number, h: number )
    if self.paint then self.paint( self, w, h ) end
end

-- Удаление
function Widget:Remove()
    local p = self.parent
    if p then
        for i, c in p.children do
            if c == self then table.remove( p.children, i ); break end
        end
    end
    self.events = nil
end

-- ---------------------------------------------------------------------------
-- 4. КОНКРЕТНЫЕ ВИДЖЕТЫ (Windows-специфичные)
-- ---------------------------------------------------------------------------

-- Окно (DFrame-аналог, но это НАСТОЯЩЕЕ окно Windows)
local Window = {}
Window.__index = Window

function Window.new( title: string ): any
    local self = setmetatable( Widget.new( "Window" ), Window )
    self.title = title
    return self
end

function Window:SetTitle( t: string ) self.title = t end

-- Движок передаёт сюда сырое Win32-сообщение.
-- Мы превращаем его в понятные UI-события.
function Window:DispatchOsMessage( msg: number, wParam: number, lParam: number )
    if msg == WM.PAINT then
        self:Paint( self.w, self.h )
    elseif msg == WM.SIZE then
        self.events:Emit( "resize", self, lParam, wParam )
    elseif msg == WM.CLOSE then
        self.events:Emit( "close", self )
    elseif msg == WM.LBUTTONDOWN then
        self.events:Emit( "mousedown", self, lParam, wParam )
    elseif msg == WM.LBUTTONUP then
        self.events:Emit( "mouseup", self, lParam, wParam )
    elseif msg == WM.MOUSEMOVE then
        self.events:Emit( "mousemove", self, lParam, wParam )
    elseif msg == WM.KEYDOWN then
        self.events:Emit( "keydown", self, wParam )
    elseif msg == WM.CHAR then
        self.events:Emit( "char", self, wParam )
    end
end

function Window:MakePopup()
    self.events:Emit( "popup", self )
end

-- Кнопка
local Button = {}
Button.__index = Button

function Button.new(): any
    local self = setmetatable( Widget.new( "Button" ), Button )
    self.text = ""
    self.textColor = color_black
    return self
end

function Button:SetText( t: string ) self.text = t end
function Button:SetTextColor( c: any ) self.textColor = c end

function Button:DoClick()
    self.events:Emit( "click", self )
end

-- Метка (статичный текст)
local Label = {}
Label.__index = Label

function Label.new(): any
    local self = setmetatable( Widget.new( "Label" ), Label )
    self.text = ""
    self.textColor = color_black
    return self
end

function Label:SetText( t: string ) self.text = t end
function Label:SetTextColor( c: any ) self.textColor = c end
function Label:SizeToContents() end -- авто-размер под текст (делает Rust)

-- Панель (контейнер)
local Panel = {}
Panel.__index = Panel

function Panel.new(): any
    return setmetatable( Widget.new( "Panel" ), Panel )
end

-- ---------------------------------------------------------------------------
-- 5. ФАБРИКА vgui.Create (аналог, но Windows)
-- ---------------------------------------------------------------------------
local vgui = {}
local registry = {
    Window  = Window.new,
    Button  = Button.new,
    Label   = Label.new,
    Panel   = Panel.new,
}

function vgui.Create( classname: string, parent: any? ): any
    local factory = registry[ classname ]
    if not factory then error( "Неизвестный виджет: " .. classname, 2 ) end
    local widget = factory()
    if parent then widget:SetParent( parent ) end
    return widget
end

-- ---------------------------------------------------------------------------
-- 6. ПРИМЕР: строим окно и подписываемся на события
-- ---------------------------------------------------------------------------
local win = vgui.Create( "Window" )
win:SetTitle( "Test panel" )
win:SetSize( 300, 300 )
win:Center()
win:MakePopup()

-- Отрисовка окна: красная рамка (аналог RoundedBox из примера)
win.Paint = function( self, w, h )
    -- draw.RoundedBox( 0, 0, 0, w, h, color_red )
    print( "Paint window", w, "x", h )
end

-- Кнопка
local btn = vgui.Create( "Button", win )
btn:SetText( "Click me I'm pretty!" )
btn:SetTextColor( color_white )
btn:SetPos( 100, 100 )
btn:SetSize( 100, 30 )
btn.Paint = function( self, w, h )
    print( "Paint button", w, "x", h )
end
btn:On( "click", function( theButton )
    print( "I was clicked!" )
end )

-- Метка
local lbl = vgui.Create( "Label", win )
lbl:SetText( "My Awesome Panel" )
lbl:SetPos( 10, 10 )
lbl:SizeToContents()
lbl:SetTextColor( color_white )

-- Кнопка "Закрыть"
local closeBtn = vgui.Create( "Button", win )
closeBtn:SetText( "Close Me" )
closeBtn:SetSize( 100, 30 )
local pw, ph = win:GetSize()
closeBtn:SetPos( pw - 110, ph - 40 )
closeBtn:On( "click", function()
    print( "Close button clicked!" )
    win:Remove()
end )

-- ---------------------------------------------------------------------------
-- 7. Обработка сырых сообщений ОС (демо)
-- ---------------------------------------------------------------------------
win:On( "resize", function( self, w, h )
    print( "Окно изменено:", w, "x", h )
end )

win:On( "close", function( self )
    print( "Получено WM_CLOSE — закрываем окно" )
    self:Remove()
end )

-- Имитация того, как Rust-мост шлёт сообщения в окно:
win:DispatchOsMessage( WM.LBUTTONDOWN, 0, 0 )   -- нажали ЛКМ
btn:DoClick()                                    -- кнопка сработала
win:DispatchOsMessage( WM.CLOSE, 0, 0 )          -- ОС просит закрыть

print( "=== Пример окна Windows на Luau выполнен ===" )
return win
