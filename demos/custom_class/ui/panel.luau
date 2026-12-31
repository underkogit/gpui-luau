-- User class demo (GMod style): PANEL table + vgui.Register.
-- Init is called by the engine on vgui.Create; Paint draws the background before text.

local PANEL = {}

function PANEL:Init()
    self:SetSize( 100, 100 )
    self:Center()
end

function PANEL:Paint( w, h )
    draw.RoundedBox( 0, 0, 0, w, h, color_black )
end

vgui.Register( "MyFirstPanel", PANEL, "Panel" )

-- Container window and an instance of the registered class.
local frame = vgui.Create( "WinFrame" )
frame:SetTitle( "MyFirstPanel demo" )
frame:SetSize( 300, 250 )
frame:Center()
frame:Show()

local panel = vgui.Create( "MyFirstPanel", frame )
print( "MyFirstPanel created:", panel.w, panel.h, panel.kind )

print( "=== custom class demo ===" )
