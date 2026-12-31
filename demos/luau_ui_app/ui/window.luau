-- ============================================================================
-- luau_ui demo: WinFrame (real window) + DPropertySheet (tabs) with
-- DLabel/DButton/DCheckBox inside and a DScrollPanel record list.
-- API in the spirit of GMod VGUI; target OS — Windows.
-- ============================================================================

local clicks = 0
local secondary = nil

-- ---------------------------------------------------------------------------
-- Main window: WinFrame = a REAL Windows window (MakePopup = launch + topmost)
-- ---------------------------------------------------------------------------
local frame = vgui.Create( "WinFrame" )
frame:SetTitle( "luau_ui — demo window" )
frame:SetSize( 460, 340 )
frame:Center()
frame:MakePopup()
frame:SetBackgroundColor( Color( 255, 255, 255 ,  20 ) )

-- ---------------------------------------------------------------------------
-- Tabs: DPropertySheet. Titles are clickable (the engine switches
-- active_sheet itself); only the active tab's panel goes into the content area.
-- ---------------------------------------------------------------------------
local sheet = vgui.Create( "DPropertySheet", frame )
sheet:Dock( FILL )

-- Tab 1 "Overview": counter label + button + checkbox.
local overview = vgui.Create( "DPanel", sheet )
overview:SetParent( sheet )
overview:SetBackgroundColor( color_white )

local countLabel = vgui.Create( "DLabel", overview )
countLabel:SetText( "Clicks: 0" )
countLabel:SetPos( 12, 12 )
countLabel:SizeToContents()
countLabel:SetTextColor( Color( 41, 128, 185, 100 ) )
-- Paint draws the label background; text is painted ON TOP (GMod semantics).
countLabel.Paint = function( self, w, h )
    draw.RoundedBox( 10, 0, 0, w, h, Color( 55, 255, 255, 255 ) )
end


local countLabel2 = vgui.Create( "DLabel", overview )
countLabel2:SetText( "Clicks: 0" )
countLabel2:SetPos( 150, 12 )
countLabel2:SizeToContents()
countLabel2:SetTextColor( Color( 41, 128, 185, 100 ) )
-- Paint draws the label background; text is painted ON TOP (GMod semantics).
countLabel.Paint = function( self, w, h )
    draw.RoundedBox( 10, 0, 0, w, h, Color( 55, 255, 255, 255 ) )
end

local button = vgui.Create( "DButton", overview )
button:SetText( "Hello world" )
button:SetPos( 12, 48 )
button:SetSize( 200, 30 )
button.Paint = function( self, w, h )
    draw.RoundedBox( 4, 0, 0, w, h, Color( 41, 128, 185, 255 ) )
end
button.DoClick = function()
    clicks = clicks + 1
    countLabel:SetText( "Clicks: " .. clicks )
    print( "I was clicked!" )
    -- Secondary window (task 07): create + launch via Show().
    if not secondary then
        secondary = vgui.Create( "WinFrame" )
        secondary:SetTitle( "Secondary window" )
        secondary:SetSize( 260, 160 )
        secondary:SetBackgroundColor( Color( 255, 255, 140 ) )
        local info = vgui.Create( "DLabel", secondary )
        info:SetText( "Hello from the second window!" )
        info:SetPos( 12, 12 )
        info:SizeToContents()
        info:SetTextColor( color_white )
        secondary:Show()
        print( "Secondary window launched:", #vgui.GetWindows() )
    end
end

-- DCheckBox: a click toggles the state (the engine inverts checked itself;
-- DoClick/listeners see the NEW state).
local hint = vgui.Create( "DCheckBox", overview )
hint:SetText( "Show hint" )
hint:SetPos( 12, 92 )
hint:SetSize( 220, 20 )
hint:On( "click", function( self )
    print( "Checkbox 'hint':", self:GetChecked() )
end )

-- Tab 2 "Logs": DScrollPanel with a record list. The mouse wheel over the
-- panel scrolls the content (scroll_y is stored in the widget; GetScroll/SetScroll).
local logs = vgui.Create( "DPanel", sheet )
logs:SetParent( sheet )
logs:SetBackgroundColor( color_white )

local scroll = vgui.Create( "DScrollPanel", logs )
scroll:Dock( FILL )
scroll:SetBackgroundColor( Color( 240, 240, 240 ) )
local y = 4
for i = 1, 40 do
    local row = vgui.Create( "DLabel", scroll )
    row:SetText( "Log entry #" .. i )
    row:SetPos( 4, y )
    row:SizeToContents()
    row:SetTextColor( Color( 30, 30, 30 ) )
    y = y + 18
end

-- Tab 3 "Settings": checkbox + caption.
local settings = vgui.Create( "DPanel", sheet )
settings:SetParent( sheet )
settings:SetBackgroundColor( color_white )
local theme = vgui.Create( "DCheckBox", settings )
theme:SetText( "Dark theme (demo)" )
theme:SetPos( 12, 12 )
theme:SetSize( 220, 20 )
theme:SetChecked( true )
local caption = vgui.Create( "DLabel", settings )
caption:SetText( "Demo window settings" )
caption:SetPos( 12, 48 )
caption:SizeToContents()
caption:SetTextColor( Color( 30, 30, 30 ) )

sheet:AddSheet( "Overview", overview )
sheet:AddSheet( "Logs", logs )
sheet:AddSheet( "Settings", settings )

-- Tab 4 "Widgets": Slider / ColorPalette / ColorCube / Tooltip / Tree +
-- draw.DrawText + gui.MousePos showcase.
local widgets = vgui.Create( "DPanel", sheet )
widgets:SetParent( sheet )
widgets:SetBackgroundColor( color_white )
widgets:Dock( FILL )  -- panel without size = 0x0; FILL fills the tab content area

local slider = vgui.Create( "DSlider", widgets )
slider:SetPos( 12, 8 )
slider:SetSize( 420, 24 )
local sliderLabel = vgui.Create( "DLabel", widgets )
sliderLabel:SetText( "Slider: 0.00" )
sliderLabel:SetPos( 12, 34 )
sliderLabel:SizeToContents()
sliderLabel:SetTextColor( Color( 30, 30, 30 ) )
slider:On( "click", function( self )
    local x, y = gui.MousePos()
    sliderLabel:SetText( "Slider: " .. string.format( "%.2f", self:GetValue() )
        .. "  cursor: " .. math.floor( x ) .. "," .. math.floor( y ) )
    print( "Slider value:", self:GetValue() )
end )

local palette = vgui.Create( "DColorPalette", widgets )
palette:SetPos( 12, 60 )
palette:SetSize( 200, 90 )
palette:On( "click", function( self )
    local c = self:GetColor()
    print( "Palette color:", c.r, c.g, c.b )
end )

local cube = vgui.Create( "DColorCube", widgets )
cube:SetPos( 230, 60 )
cube:SetSize( 200, 90 )
cube:On( "click", function( self )
    local c = self:GetColor()
    print( "Cube color:", c.r, c.g, c.b )
end )

local tree = vgui.Create( "DTree", widgets )
tree:SetPos( 12, 160 )
tree:SetSize( 200, 100 )
local root1 = tree:Add( "Your Spawnlists", 0 )
local leaf1 = tree:Add( "Construction Props", root1 )
local root2 = tree:Add( "Models", 0 )
local leaf2 = tree:Add( "props.mdl", root2 )
local leaf3 = tree:Add( "materials.mdl", root2 )
tree:On( "click", function( self )
    print( "Tree selected:", self:GetSelected() )
end )

local tooltip = vgui.Create( "DTooltip", widgets )
tooltip:SetText( "Hover me for tooltip" )
tooltip:SetPos( 230, 160 )
tooltip:SetSize( 90, 16 )

-- Image / SVG: SetImage resolves relative paths against the script dir.
local img_png = vgui.Create( "DImage", widgets )
img_png:SetImage( "logo.png" )
img_png:SetPos( 320, 180 )
img_png:SetSize( 60, 60 )
local img_svg = vgui.Create( "DImage", widgets )
img_svg:SetImage( "logo.svg" )
img_svg:SetPos( 230, 190 )
img_svg:SetSize( 60, 60 )

-- Margin: content inset for children (GMod Panel margin semantics).
widgets:Margin( 8, 8, 8, 8 )

-- draw.DrawText demo: painted every frame by the panel Paint (widget-local).
widgets.Paint = function( self, w, h )
    draw.RoundedBox( 4, 0, 0, w, h, Color( 240, 240, 240, 255 ) )
    draw.DrawText( "draw.DrawText + TEXT_ALIGN_CENTER", "DermaDefault",
        w / 2, h - 14, Color( 41, 128, 185, 255 ), TEXT_ALIGN_CENTER )
end
sheet:AddSheet( "Widgets", widgets )

-- ---------------------------------------------------------------------------
-- OS events → UI (two-level model, Temp/04_examples.md)
-- ---------------------------------------------------------------------------
frame:On( "resize", function( self, w, h )
    print( "Window resized:", w, "x", h )
end )

print( "=== demo script executed (WinFrame + tabs + scroll + checkbox) ===" )
return frame
