-- Calculator demo: WinFrame + display (DLabel, Dock TOP) + button grid
-- (registered class CalcGridPanel from buttons.luau, Dock FILL).
-- The buttons adapt to the window size: the grid recomputes its cells in
-- Paint from its own rect, so resizing the window re-lays the grid.

include("buttons.luau")

local frame = vgui.Create("WinFrame")
frame:SetTitle("Calculator")
frame:SetSize(320, 420)
frame:Center()
frame:Show()

-- Display: a single line docked to the top. The height is set explicitly:
-- Dock(TOP) reserves the widget's own h, and DLabel's default h is 0.
local display = vgui.Create("DLabel", frame)
display:SetSize(320, 44)
display:Dock(TOP)
display:SetText("0")

-- Calculator state machine, called from the button click listeners.
local acc = nil     -- accumulated value
local op = nil      -- pending operation
local input = "0"   -- current entry
local reset = true  -- the next digit replaces the input

local function apply_op(a, b, o)
    if o == "+" then return a + b
    elseif o == "-" then return a - b
    elseif o == "*" then return a * b
    elseif o == "/" then return a / b
    end
    return b
end

function on_button(text)
    if (text >= "0" and text <= "9") or text == "." then
        -- Digit / dot: append, or replace the input after a reset.
        if reset then
            input = text
            reset = false
        else
            input = input .. text
        end
    elseif text == "C" then
        acc, op, input, reset = nil, nil, "0", true
    elseif text == "←" then
        input = input:sub(1, -2)
        if input == "" then input = "0"; reset = true end
    elseif text == "±" then
        input = tostring(-tonumber(input))
    elseif text == "%" then
        local v = tonumber(input) / 100
        if acc then v = v * acc end
        input = tostring(v)
    else
        -- An operation or "=".
        local cur = tonumber(input)
        if op and acc then
            acc = apply_op(acc, cur, op)
        else
            acc = cur
        end
        if text == "=" then
            op = nil
            reset = true
            input = tostring(acc)
        else
            op = text
            reset = true
        end
    end
    display:SetText(input)
end

local grid = vgui.Create("CalcGridPanel", frame)
grid:Dock(FILL)

print("=== calculator demo ===")
return frame
