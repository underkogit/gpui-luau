-- Main UI: loads the panel registration file first, then creates the window.
-- include(path) resolves relative to the main script's directory (_script_dir).

include( "panel.luau" )

local frame = vgui.Create( "WinFrame" )
frame:SetTitle( "Custom class demo" )
frame:SetSize( 380, 260 )
frame:Center()
frame:Show()

local panel = vgui.Create( "MyFirstPanel", frame )
panel:SetPos( 16, 16 )
panel:SetSize( 320, 200 )

local label = vgui.Create( "DLabel", frame )
label:SetText( "MyFirstPanel registered" )
label:SetPos( 16, 220 )
label:SizeToContents()

print( "created MyFirstPanel:", panel:GetPos(), panel:GetSize(), panel._class )
print( "=== custom classes ok ===" )
return frame
