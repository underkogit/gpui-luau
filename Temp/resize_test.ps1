# Find luau_ui demo window, resize it, verify app is pumping messages
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class Win {
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumWindowsProc f, IntPtr l);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern int GetWindowText(IntPtr h, System.Text.StringBuilder t, int m);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    delegate bool EnumWindowsProc(IntPtr h, IntPtr l);
    public struct RECT { public int L, T, R, B; }
    public static IntPtr Find() {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h, l) => {
            uint pid; GetWindowThreadProcessId(h, out pid);
            var sb = new System.Text.StringBuilder(256);
            GetWindowText(h, sb, 256);
            if (sb.ToString() == "luau_ui" && pid > 0) { found = h; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }
    public static void Run() {
        IntPtr h = Find();
        if (h == IntPtr.Zero) { Console.WriteLine("WINDOW NOT FOUND"); return; }
        RECT r; GetWindowRect(h, out r);
        bool vis = IsWindowVisible(h);
        Console.WriteLine("found hwnd=0x" + h.ToString("X") + " visible=" + vis + " rect=(" + r.L + "," + r.T + ")-(" + r.R + "," + r.B + ")");
        bool ok = SetWindowPos(h, IntPtr.Zero, r.L, r.T, (r.R - r.L) - 100, (r.B - r.T) - 100, 0x0004);
        Console.WriteLine("SetWindowPos ok=" + ok);
    }
}
"@
[Win]::Run()