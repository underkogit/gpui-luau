-- Button grid panel: a registered user class (GMod style).
-- The grid adapts to the parent size: cells are recomputed in Paint from
-- the panel's own w/h, so the buttons follow window resizing.
-- Clicks are forwarded to the calculator state machine (`on_button`,
-- defined in main.luau before this panel is created).

local COLS = 4

local PANEL = {}

function PANEL:Init()
    -- Button layout (row-major); 5 rows x 4 columns.
    local labels = {
        "C", "←", "%", "/",
        "7", "8", "9", "*",
        "4", "5", "6", "-",
        "1", "2", "3", "+",
        "0", ".", "=", "±",
    }
    self.rows = math.ceil(#labels / COLS)
    self.buttons = {}
    for i = 1, #labels do
        local b = vgui.Create("Button", self)
        b:SetText(labels[i])
        b._col = (i - 1) % COLS
        b._row = math.floor((i - 1) / COLS)
        b:On("click", function() on_button(labels[i]) end)
        self.buttons[i] = b
    end
end

-- Paint draws the panel background and re-lays the buttons when the size
-- changes (window resize). draw.* commands are widget-local (0,0 = top-left).
function PANEL:Paint(w, h)
    draw.RoundedBox(8, 0, 0, w, h, Color(24, 24, 28, 255))
    if self._cw ~= w or self._ch ~= h then
        self._cw = w
        self._ch = h
        local pad = 4
        local cw = (w - pad * (COLS + 1)) / COLS
        local ch = (h - pad * (self.rows + 1)) / self.rows
        for i, b in ipairs(self.buttons) do
            b:SetPos(pad + b._col * (cw + pad), pad + b._row * (ch + pad))
            b:SetSize(cw, ch)
        end
    end
end

vgui.Register("CalcGridPanel", PANEL, "Panel")
