param(
    [Parameter(Mandatory = $true)]
    [string]$OutPath,
    [string]$Query = "",
    [int]$WaitMs = 1000
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public class MinCapture {
    public delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdcBlt, uint nFlags);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr hWndParent, EnumProc lpEnumFunc, IntPtr lParam);
    [DllImport("user32.dll", CharSet = CharSet.Auto)] public static extern int GetClassName(IntPtr hWnd, StringBuilder lpClassName, int nMaxCount);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);
    [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr hwnd, int dwAttribute, out RECT pvAttribute, int cbAttribute);
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }
    public const uint WM_CHAR = 0x0102;
    public const uint WM_LBUTTONDOWN = 0x0201;
    public const uint WM_LBUTTONUP = 0x0202;
    public static IntPtr FindVisibleRenderWidget(IntPtr mainHwnd) {
        IntPtr found = IntPtr.Zero;
        EnumChildWindows(mainHwnd, (h, l) => {
            var sb = new StringBuilder(128);
            GetClassName(h, sb, sb.Capacity);
            if (sb.ToString() == "Chrome_RenderWidgetHostHWND" && IsWindowVisible(h)) {
                found = h;
                return false;
            }
            return true;
        }, IntPtr.Zero);
        return found;
    }
    public static IntPtr MakeLParam(int lo, int hi) { return (IntPtr)((hi << 16) | (lo & 0xFFFF)); }
}
"@

$exe = Join-Path (Get-Location) "target\release\min-browser.exe"
if (-not (Test-Path $exe)) {
    throw "Binary not found at $exe. Run cargo build --release --locked first."
}

$p = Start-Process -FilePath $exe -PassThru
try {
    Start-Sleep -Seconds 2
    $p.Refresh()
    $hwnd = $p.MainWindowHandle
    if ($hwnd -eq [IntPtr]::Zero) {
        throw "Could not acquire MainWindowHandle."
    }

    $rect = New-Object MinCapture+RECT
    $res = [MinCapture]::DwmGetWindowAttribute($hwnd, 9, [ref]$rect, [System.Runtime.InteropServices.Marshal]::SizeOf($rect))
    if ($res -ne 0 -or ($rect.Right - $rect.Left) -lt 100) {
        [MinCapture]::GetWindowRect($hwnd, [ref]$rect) | Out-Null
    }
    $w = $rect.Right - $rect.Left
    $h = $rect.Bottom - $rect.Top

    if ($Query.Length -gt 0) {
        $rh = [MinCapture]::FindVisibleRenderWidget($hwnd)
        if ($rh -eq [IntPtr]::Zero) {
            throw "Could not find visible Chrome_RenderWidgetHostHWND."
        }
        $clickX = [int]($w / 2)
        $clickY = [int]($h * 0.18 + 23)
        $lp = [MinCapture]::MakeLParam($clickX, $clickY)
        [MinCapture]::PostMessage($rh, [MinCapture]::WM_LBUTTONDOWN, [IntPtr]1, $lp) | Out-Null
        [MinCapture]::PostMessage($rh, [MinCapture]::WM_LBUTTONUP, [IntPtr]0, $lp) | Out-Null
        Start-Sleep -Milliseconds 120
        foreach ($c in $Query.ToCharArray()) {
            [MinCapture]::PostMessage($rh, [MinCapture]::WM_CHAR, [IntPtr][int]$c, [IntPtr]1) | Out-Null
            Start-Sleep -Milliseconds 35
        }
        Start-Sleep -Milliseconds $WaitMs
    }

    $outDir = Split-Path -Parent $OutPath
    if ($outDir -and -not (Test-Path $outDir)) {
        New-Item -ItemType Directory -Path $outDir -Force | Out-Null
    }

    $bmp = New-Object System.Drawing.Bitmap($w, $h)
    $gfx = [System.Drawing.Graphics]::FromImage($bmp)
    $hdc = $gfx.GetHdc()
    $ok = [MinCapture]::PrintWindow($hwnd, $hdc, 2)
    $gfx.ReleaseHdc($hdc)
    $gfx.Dispose()
    $bmp.Save($OutPath, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()

    Write-Output "Captured ${w}x${h} (PrintWindow ok=$ok) -> $OutPath"
} finally {
    if ($p -and -not $p.HasExited) {
        Stop-Process -Id $p.Id -Force
    }
}
