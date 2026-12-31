-- Panel registration only: the PANEL class + vgui.Register.
-- Loaded from ui/main.luau via include("panel.luau") — multi-file project.

local PANEL = {}

function PANEL:Init()
	self:SetPos( 16, 16 )
	self:SetSize( 320, 200 )
end

-- Paint replaces the widget background (GMod semantics): draw.* commands
-- are offset by the widget rect, so no manual translation is needed.
-- The engine calls Paint(widget, w, h); the colon syntax already binds self,
-- so the parameters are just (w, h).
function PANEL:Paint( w, h )
	draw.RoundedBox( 8, 0, 0, w, h, Color( 20, 20, 20, 255 ) )
	draw.Line( 0, 0, w, 0, Color( 90, 90, 90, 255 ) )
end

vgui.Register( "MyFirstPanel", PANEL, "Panel" )

print( "registered MyFirstPanel" )
