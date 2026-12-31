-- Demo: custom Rust functions called from Luau (extension API).
-- rust_add / extmod.* are registered in Rust (demos/rust_ext/src/main.rs);
-- they survive hot reload: the extensions are re-applied per runtime.

print("rust_add(2, 3) =", rust_add(2, 3))
print("extmod.mul(6, 7) =", extmod.mul(6, 7))
print("extmod.fib(20) =", extmod.fib(20))

-- Window + label fed by a Rust function result.
local frame = vgui.Create("WinFrame")
frame:SetTitle("Rust extensions demo")
frame:SetSize(360, 220)
frame:Center()
frame:Show()

local label = vgui.Create("DLabel", frame)
label:SetText("fib(20) = " .. extmod.fib(20))
label:SetPos(12, 12)
label:SizeToContents()

print("=== rust extensions demo ===")
return frame
