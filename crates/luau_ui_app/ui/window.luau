-- ============================================================================
-- Демо luau_ui (задача 07): WinFrame = НАСТОЯЩЕЕ окно Windows,
-- Frame = «окно внутри окна» (виджет), secondary-окно по клику.
-- API — в духе GMod VGUI, но это НЕ игра: целевая ОС — Windows.
-- ============================================================================

local clicks = 0
local secondary = nil

-- ---------------------------------------------------------------------------
-- Главное окно: WinFrame (реальное OS-окно; MakePopup = запуск + topmost)
-- ---------------------------------------------------------------------------
local frame = vgui.Create( "WinFrame" )
frame:SetTitle( "luau_ui — демо-окно" )
frame:SetSize( 420, 300 )
frame:Center()
frame:MakePopup()
frame:SetBackgroundColor( Color( 38, 70, 96 ) )
 

-- ---------------------------------------------------------------------------
-- Метка-счётчик (состояние меняется в DoClick — следующий кадр рисует новое)
-- ---------------------------------------------------------------------------
local countLabel = vgui.Create( "DLabel", frame )
countLabel:SetText( "Кликов: 0" )
countLabel:SetPos( 1, 1 )
countLabel:SizeToContents()
countLabel:SetTextColor( Color( 41, 128, 185, 100 ) )
-- countLabel.Paint = function( self, w, h )
--     draw.RoundedBox( 4, 0, 0, w, h, Color( 55, 255, 255, 255 ) )
-- end
-- ---------------------------------------------------------------------------
-- Кнопка: клик + создание secondary-окна (регистрация + Show)
-- ---------------------------------------------------------------------------
local button = vgui.Create( "DButton", frame )
button:SetText( "Click me I'm pretty!" )
button:SetTextColor( Color( 255, 255, 255 ) )
button:SetPos( 60, 180 )
button:SetSize( 200, 34 )
button.Paint = function( self, w, h )
    draw.RoundedBox( 4, 0, 0, w, h, Color( 41, 128, 185, 255 ) )
end
button.DoClick = function()
    clicks = clicks + 1
    countLabel:SetText( "Кликов: " .. clicks )
    print( "I was clicked!" )
    -- Secondary-окно (задача 07): создание + запуск через Show():
    if not secondary then
        secondary = vgui.Create( "WinFrame" )
        secondary:SetTitle( "Дополнительное окно" )
        secondary:SetSize( 260, 160 )
        secondary:SetBackgroundColor( Color( 52, 110, 140 ) )
        local info = vgui.Create( "DLabel", secondary )
        info:SetText( "Привет из второго окна!" )
        info:SetPos( 12, 12 )
        info:SizeToContents()
        info:SetTextColor( color_white )
        secondary:Show()
        print( "Secondary-окно запущено:", #vgui.GetWindows() )
    end
end

button:On( "click", function()
    print( "Событие click → слушатель сработал" )
end )

-- ---------------------------------------------------------------------------
-- Кнопка "Close Me": закрыть secondary-окно (Remove → вьюпорт закрывается)
-- ---------------------------------------------------------------------------
local closeBtn = vgui.Create( "DButton", frame )
closeBtn:SetText( "Close Me" )
closeBtn:SetSize( 100, 30 )
closeBtn:SetPos( 300, 260 )
closeBtn:SetBackgroundColor( Color( 170, 50, 50 ) )
closeBtn.Paint = function( self, w, h )
    draw.RoundedBox( 4, 0, 0, w, h, Color( 170, 50, 50, 255 ) )
end
closeBtn.DoClick = function()
    if secondary then
        secondary:Remove()
        secondary = nil
        print( "Secondary-окно закрыто:", #vgui.GetWindows() )
    else
        print( "Нет дополнительного окна для закрытия" )
    end
end

-- ---------------------------------------------------------------------------
-- События ОС → UI (двухуровневая модель, Temp/04_examples.md)
-- ---------------------------------------------------------------------------
frame:On( "resize", function( self, w, h )
    print( "Окно изменено:", w, "x", h )
end )

print( "=== Демо-скрипт выполнен (WinFrame + Frame + secondary) ===" )
return frame