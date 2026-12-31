# Diagnostics: top-level windows of luau_ui_app process
Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Collections.Generic;
public class WinEnum {
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] static extern int GetWindowText(IntPtr hWnd, System.Text.StringBuilder text, int max);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] static extern int GetClassName(IntPtr hWnd, System.Text.StringBuilder text, int max);
    delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    public struct RECT { public int Left, Top, Right, Bottom; }
    public static List<string> EnumForPid(uint targetPid) {
        var results = new List<string>();
        EnumWindows((h, l) => {
            uint pid; GetWindowThreadProcessId(h, out pid);
            if (pid == targetPid) {
                var sb = new System.Text.StringBuilder(256);
                GetWindowText(h, sb, 256);
                var cb = new System.Text.StringBuilder(256);
                GetClassName(h, cb, 256);
                RECT r; GetWindowRect(h, out r);
                bool vis = IsWindowVisible(h);
                results.Add(string.Format("hwnd=0x{0:X} class=[{1}] title=[{2}] visible={3} rect=({4},{5})-({6},{7})",
                    (ulong)h, cb.ToString(), sb.ToString(), vis, r.Left, r.Top, r.Right, r.Bottom));
            }
            return true;
        }, IntPtr.Zero);
        return results;
    }
}
"@

$p = Get-Process luau_ui_app -ErrorAction SilentlyContinue
if (-not $p) { Write-Host "PROCESS NOT FOUND"; exit }
Write-Host ("PID: " + $p.Id + " MainWindowHandle: " + $p.MainWindowHandle)

$windows = [WinEnum]::EnumForPid([uint32]$p.Id)
if ($windows.Count -eq 0) { Write-Host "NO WINDOWS FOR PROCESS" }
foreach ($w in $windows) { Write-Host $w }