-- ============================================================================
-- Демо luau_ui: WinFrame (реальное окно) + DPropertySheet (вкладки) с
-- DLabel/DButton/DCheckBox внутри и DScrollPanel со списком записей.
-- API — в духе GMod VGUI; целевая ОС — Windows.
-- ============================================================================

local clicks = 0
local secondary = nil

-- ---------------------------------------------------------------------------
-- Главное окно: WinFrame = НАСТОЯЩЕЕ окно Windows (MakePopup = запуск + topmost)
-- ---------------------------------------------------------------------------
local frame = vgui.Create( "WinFrame" )
frame:SetTitle( "luau_ui — демо-окно" )
frame:SetSize( 460, 340 )
frame:Center()
frame:MakePopup()
frame:SetBackgroundColor( Color( 20, 0, 0 ,  20 ) )

-- ---------------------------------------------------------------------------
-- Вкладки: DPropertySheet. Заголовки кликабельны (движок сам переключает
-- active_sheet); в контент-область кладётся ТОЛЬКО активная панель вкладки.
-- ---------------------------------------------------------------------------
local sheet = vgui.Create( "DPropertySheet", frame )
sheet:Dock( FILL )

-- Вкладка 1 «Обзор»: метка-счётчик + кнопка + чекбокс.
local overview = vgui.Create( "DPanel", sheet )
overview:SetParent( sheet )
overview:SetBackgroundColor( color_white )

local countLabel = vgui.Create( "DLabel", overview )
countLabel:SetText( "Кликов: 0" )
countLabel:SetPos( 12, 12 )
countLabel:SizeToContents()
countLabel:SetTextColor( Color( 41, 128, 185, 100 ) )
-- Paint рисует фон метки; текст ложится СВЕРХУ (семантика GMod).
countLabel.Paint = function( self, w, h )
    draw.RoundedBox( 10, 0, 0, w, h, Color( 55, 255, 255, 255 ) )
end


local countLabel2 = vgui.Create( "DLabel", overview )
countLabel2:SetText( "Кликов: 0" )
countLabel2:SetPos( 150, 12 )
countLabel2:SizeToContents()
countLabel2:SetTextColor( Color( 41, 128, 185, 100 ) )
-- Paint рисует фон метки; текст ложится СВЕРХУ (семантика GMod).
countLabel.Paint = function( self, w, h )
    draw.RoundedBox( 10, 0, 0, w, h, Color( 55, 255, 255, 255 ) )
end

local button = vgui.Create( "DButton", overview )
button:SetText( "Click me I'm pretty!" )
button:SetPos( 12, 48 )
button:SetSize( 200, 30 )
button.Paint = function( self, w, h )
    draw.RoundedBox( 4, 0, 0, w, h, Color( 41, 128, 185, 255 ) )
end
button.DoClick = function()
    clicks = clicks + 1
    countLabel:SetText( "Кликов: " .. clicks )
    print( "I was clicked!" )
    -- Secondary-окно (задача 07): создание + запуск через Show().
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

-- DCheckBox: клик переключает состояние (движок сам инвертирует checked,
-- DoClick/слушатели видят уже НОВОЕ состояние).
local hint = vgui.Create( "DCheckBox", overview )
hint:SetText( "Показывать подсказку" )
hint:SetPos( 12, 92 )
hint:SetSize( 220, 20 )
hint:On( "click", function( self )
    print( "Чекбокс 'подсказка':", self:GetChecked() )
end )

-- Вкладка 2 «Логи»: DScrollPanel со списком записей. Колесо мыши над панелью
-- прокручивает содержимое (scroll_y хранится в виджете; GetScroll/SetScroll).
local logs = vgui.Create( "DPanel", sheet )
logs:SetParent( sheet )
logs:SetBackgroundColor( color_white )

local scroll = vgui.Create( "DScrollPanel", logs )
scroll:Dock( FILL )
scroll:SetBackgroundColor( Color( 240, 240, 240 ) )
local y = 4
for i = 1, 40 do
    local row = vgui.Create( "DLabel", scroll )
    row:SetText( "Запись лога №" .. i )
    row:SetPos( 4, y )
    row:SizeToContents()
    row:SetTextColor( Color( 30, 30, 30 ) )
    y = y + 18
end

-- Вкладка 3 «Настройки»: чекбокс + подпись.
local settings = vgui.Create( "DPanel", sheet )
settings:SetParent( sheet )
settings:SetBackgroundColor( color_white )
local theme = vgui.Create( "DCheckBox", settings )
theme:SetText( "Тёмная тема (демо)" )
theme:SetPos( 12, 12 )
theme:SetSize( 220, 20 )
theme:SetChecked( true )
local caption = vgui.Create( "DLabel", settings )
caption:SetText( "Настройки демо-окна" )
caption:SetPos( 12, 48 )
caption:SizeToContents()
caption:SetTextColor( Color( 30, 30, 30 ) )

sheet:AddSheet( "Обзор", overview )
sheet:AddSheet( "Логи", logs )
sheet:AddSheet( "Настройки", settings )

-- ---------------------------------------------------------------------------
-- События ОС → UI (двухуровневая модель, Temp/04_examples.md)
-- ---------------------------------------------------------------------------
frame:On( "resize", function( self, w, h )
    print( "Окно изменено:", w, "x", h )
end )

print( "=== Демо-скрипт выполнен (WinFrame + вкладки + scroll + checkbox) ===" )
return frame
