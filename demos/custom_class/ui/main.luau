-- Main UI: loads the panel registration file first, then creates the window.
-- include(path) resolves relative to the main script's directory (_script_dir).

include( "panel.luau" )

local frame = vgui.Create( "WinFrame" )
frame:SetTitle( "Custom class demo" )
frame:SetSize( 400, 400 )
frame:Center()
frame:Show()

-- A panel without SetSize or Dock is 0x0 (GMod semantics). Dock(FILL) fills
-- the frame content area minus sibling dock strips — no manual SetSize needed.
local panel = vgui.Create( "MyFirstPanel", frame )
panel:Dock( FILL )
panel.Paint = function( self, w, h )
    draw.RoundedBox( 4, 0, 0, w, h, Color( 33, 255, 0, 255 ) )
end

-- Child docks: a RIGHT strip on the right, a BOTTOM strip at the bottom.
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

-- Think runs every frame while the panel is laid out (visible); CurTime() is
-- the process uptime in seconds. Printed every ~2 seconds to keep the log sane.
local ticks = 0
panel.Think = function( self )
    ticks = ticks + 1
    if ticks % 120 == 0 then
        print( "Think tick", ticks, string.format( "uptime %.1fs", CurTime() ) )
    end
end

print( "=== custom classes ok ===" )
return frame
