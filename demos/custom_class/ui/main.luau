-- Main UI: loads the panel registration file first, then creates the window.
-- include(path) resolves relative to the main script's directory (_script_dir).

include( "panel.luau" )

local frame = vgui.Create( "WinFrame" )
frame:SetTitle( "Custom class demo" )
frame:SetSize( 400, 400 )
frame:Center()
frame:Show()

-- Dock(FILL): the panel fills the frame client area (below the title bar).
-- Paint receives the exact content rect (w, h) — no "+20" hack needed:
-- the engine keeps the frame content area in sync with the window.
local panel = vgui.Create( "MyFirstPanel", frame )
panel:Dock( FILL )
panel.Paint = function( self, w, h )
    draw.RoundedBox( 4, 0, 0, w, h, Color( 33, 255, 0, 255 ) )
end

-- Child docks take strips INSIDE the panel (GMod semantics): panel2 paints
-- its own background on the right strip, the label on the bottom strip.
-- They are drawn ON TOP of the panel background, which stays full-size.
local panel2 = vgui.Create( "MyFirstPanel", panel )
panel2:SetSize( 100, 0 )
panel2:Dock( RIGHT )
panel2.Paint = function( self, w, h )
    draw.RoundedBox( 4, 0, 0, w, h, Color( 240, 240, 240, 255 ) )
end

local label = vgui.Create( "DLabel", panel )
label:SetText( "MyFirstPanel registered" )
label:Dock( BOTTOM )
label:SizeToContents()
label:SetTextColor( color_white )

print( "=== custom classes ok ===" )
return frame
