# Примеры UI-кода на Luau (целевой API) — GMod VGUI-стиль, но НЕ игровой проект

## Пример 1: Панель с Paint и свойством DoClick
local Frame = vgui.Create( "DFrame" )
Frame:SetTitle( "Test panel" )
Frame:SetSize( 300,300 )
Frame:Center()
Frame:MakePopup()
Frame.Paint = function( self, w, h ) -- 'function Frame:Paint( w, h )' works too
    draw.RoundedBox( 0, 0, 0, w, h, Color( 231, 76, 60, 150 ) ) -- Draw a red box instead of the frame
end

local Button = vgui.Create("DButton", Frame)
Button:SetText( "Click me I'm pretty!" )
Button:SetTextColor( Color(255,255,255) )
Button:SetPos( 100, 100 )
Button:SetSize( 100, 30 )
Button.Paint = function( self, w, h )
    draw.RoundedBox( 0, 0, 0, w, h, Color( 41, 128, 185, 250 ) ) -- Draw a blue button
end
Button.DoClick = function()
    print( "I was clicked!" )
end

## Пример 2: Базовая панель + Label + CloseButton (Remove)
local myBasePanel = vgui.Create( "DPanel" )
myBasePanel:SetSize( 300, 150 )
myBasePanel:Center()
myBasePanel:SetPaintBackground( true )
myBasePanel:SetBackgroundColor( Color( 0, 0, 255, 255 ) )
myBasePanel:MakePopup() -- Make it stay on top and release the mouse for to capture clicks.

local myTitleLabel = vgui.Create( "DLabel", myBasePanel ) -- Using the second arg to parent it
myTitleLabel:SetText( "My Awesome Panel" )
myTitleLabel:SetPos( 10, 10 ) -- Position *relative* to parent's top-left
myTitleLabel:SizeToContents() -- Auto-adjust width to fit text
myTitleLabel:SetTextColor( color_white )

local myCloseButton = vgui.Create( "DButton", myBasePanel )
myCloseButton:SetText( "Close Me" )
myCloseButton:SetSize( 100, 30 )
local panelW, panelH = myBasePanel:GetSize()
myCloseButton:SetPos( panelW - 110, panelH - 40 ) -- 10px padding from right/bottom

myCloseButton.DoClick = function( theButton )
  print( "Close button clicked!" )
  myBasePanel:Remove()
end

## Пример 3: Табличное меню (DPropertySheet + spawnmenu-like tabs)
local menu = vgui.Create( "DFrame" )
menu:SetSize( 1000, 550 )
menu:Center()
menu:MakePopup()

local sheet = vgui.Create( "DPropertySheet", menu )
sheet:Dock( FILL )

for k, v in SortedPairsByMemberValue( spawnmenu.GetCreationTabs(), "Order" ) do
    local panel = v.Function()
    panel:SetParent( sheet )
    sheet:AddSheet( k, panel, v.Icon )
end

## Выводы для API-дизайна (что нужно поддержать в первую очередь)
### Виджеты:
- DFrame (SetTitle, MakePopup, ShowCloseButton, SetDraggable, SetVisible)
- DPanel, DButton, DLabel, DPropertySheet, Panel (базовый)

### Методы/свойства:
- vgui.Create( classname [, parent] )
- SetSize( w, h ), GetSize(), SetPos( x, y ), Center(), SetParent()
- SetText(), SetTextColor(), SetTitle(), SizeToContents()
- SetPaintBackground( bool ), SetBackgroundColor( color )
- Dock( FILL ), MakePopup(), Remove(), AddSheet( title, panel, icon )
- Paint( self, w, h ) — присваивание свойством или function Panel:Paint(w,h)
- DoClick = function() / DoClick = function( self )

### Хелперы (глобальные):
- Color( r, g, b [, a] ), color_white, color_black
- draw.RoundedBox( radius, x, y, w, h, color )
- SortedPairsByMemberValue( table, field ), print()

### Модель:
- Импративная, событийная (DoClick), с иерархией родителей и позициями относительно родителя.
