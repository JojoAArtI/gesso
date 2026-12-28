# Installs Gesso and uses it like a person would, on a throwaway Windows machine.
# It installs, force-quits and uninstalls Gesso and restarts Explorer. Don't run it on your own PC.
param([Parameter(Mandatory)][string]$Installer, [string]$Shots = "shots")
$ErrorActionPreference = "Stop"
if (-not $env:CI) { throw "This is for CI machines only" }

Add-Type -AssemblyName System.Drawing, System.Windows.Forms, UIAutomationClient, UIAutomationTypes
Add-Type @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public struct RECT { public int L, T, R, B; }
[StructLayout(LayoutKind.Sequential)]
public struct APPBARDATA { public int cbSize; public IntPtr hWnd; public uint msg, edge; public RECT rc; public IntPtr lParam; }
public static class Win {
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32")] static extern bool EnumWindows(Each f, IntPtr l);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string c, string t);
  public static IntPtr Class(string c) { return FindWindow(c, null); }
  [DllImport("user32")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32")] public static extern bool ShowWindow(IntPtr h, int n);
  [DllImport("user32")] public static extern bool SetProcessDPIAware();
  [DllImport("user32")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32")] public static extern bool SystemParametersInfo(uint a, uint b, out RECT r, uint c);
  [DllImport("user32")] static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
  [DllImport("shell32")] static extern IntPtr SHAppBarMessage(uint m, ref APPBARDATA d);
  [DllImport("user32")] static extern IntPtr WindowFromPoint(long p);
  [DllImport("user32")] static extern IntPtr GetAncestor(IntPtr h, uint f);
  public static IntPtr At(int x, int y) { return GetAncestor(WindowFromPoint(((long)y << 32) | (uint)x), 2); }
  public static bool AutoHide() { var d = new APPBARDATA(); d.cbSize = Marshal.SizeOf(d); return ((long)SHAppBarMessage(4, ref d) & 1) != 0; }
  // PowerShell turns a null string into an empty one, so FindWindow can't look for a title alone.
  public static IntPtr Titled(string t) { var f = IntPtr.Zero; EnumWindows((h, l) => { if (Title(h) == t) f = h; return f == IntPtr.Zero; }, IntPtr.Zero); return f; }
  public static string Title(IntPtr h) { var s = new StringBuilder(300); GetWindowText(h, s, 300); return s.ToString(); }
  public static void Keys(params byte[] k) {
    foreach (var x in k) keybd_event(x, 0, 0, UIntPtr.Zero);
    System.Threading.Thread.Sleep(60);
    Array.Reverse(k); foreach (var x in k) keybd_event(x, 0, 2, UIntPtr.Zero);
  }
  public static string All() {
    var o = new List<string>();
    EnumWindows((h, l) => { if (IsWindowVisible(h)) { var c = new StringBuilder(200); GetClassName(h, c, 200); RECT r; GetWindowRect(h, out r);
      o.Add(String.Format("  [{0}] '{1}' {2},{3} {4}x{5}", c, Title(h), r.L, r.T, r.R - r.L, r.B - r.T)); } return true; }, IntPtr.Zero);
    return String.Join("\n", o);
  }
}
"@
[void][Win]::SetProcessDPIAware()
New-Item -ItemType Directory -Force $Shots | Out-Null
$script:failed = @(); $script:pictures = @(); $script:n = 0

function Shot($name) {
  $script:n++
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $image = [System.Drawing.Bitmap]::new($b.Width, $b.Height)
  $g = [System.Drawing.Graphics]::FromImage($image)
  try { $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size) } catch { Write-Host "  no screenshot: $_" }
  $image.Save((Join-Path (Resolve-Path $Shots) ("{0:d2}-{1}.png" -f $script:n, $name)))
  # A small copy goes in the log too, for whoever can read that but not the attached files.
  $small = [System.Drawing.Bitmap]::new($image, [int]($b.Width * 0.75), [int]($b.Height * 0.75)); $memory = [System.IO.MemoryStream]::new()
  $small.Save($memory, [System.Drawing.Imaging.ImageFormat]::Jpeg)
  $script:pictures += "picture $($script:n)-$name $([Convert]::ToBase64String($memory.ToArray()))"
  $g.Dispose(); $image.Dispose(); $small.Dispose()
}
function Wait-For($seconds, [scriptblock]$test) {
  $until = (Get-Date).AddSeconds($seconds)
  do { if (& $test) { return $true }; Start-Sleep -Milliseconds 250 } while ((Get-Date) -lt $until)
  $false
}
function Check($what, [scriptblock]$test, $seconds = 10) {
  $ok = try { Wait-For $seconds $test } catch { Write-Host "  $_"; $false }
  if ($ok) { Write-Host "ok    $what" } else { Write-Host "FAIL  $what"; $script:failed += $what; Write-Host ([Win]::All()) }
}
function Visible($title) { $h = [Win]::Titled($title); $h -ne 0 -and [Win]::IsWindowVisible($h) }
function Rect($h) { $r = [RECT]::new(); [void][Win]::GetWindowRect($h, [ref]$r); $r }
function WorkArea { $w = [RECT]::new(); [void][Win]::SystemParametersInfo(48, 0, [ref]$w, 0); $w }
function Taskbar { [Win]::IsWindowVisible([Win]::Class("Shell_TrayWnd")) }
function Taskbar-Back { (Taskbar) -and [Win]::AutoHide() -eq $script:autoHideBefore }
# Is a page drawn there, or just an empty window? Counts colours, skipping the title bar and edges.
function Colours($h, $skip = 0) {
  $r = Rect $h; $r.L += $skip; $r.T += $skip; $r.R -= $skip; $r.B -= $skip; $image = [System.Drawing.Bitmap]::new($r.R - $r.L, $r.B - $r.T)
  $g = [System.Drawing.Graphics]::FromImage($image); $g.CopyFromScreen($r.L, $r.T, 0, 0, $image.Size)
  $seen = @{}; for ($x = 0; $x -lt $image.Width; $x += 3) { for ($y = 0; $y -lt $image.Height; $y += 6) { $seen[$image.GetPixel($x, $y).ToArgb()] = 1 } }
  $g.Dispose(); $image.Dispose(); $seen.Count
}
function Start-Gesso {
  $script:run++
  $script:gesso = Start-Process $exe -PassThru -RedirectStandardError "$Shots/gesso-$($script:run).log"
  Check "The bar shows up" { Visible "Gesso bar" } 40
  Check "The Windows taskbar is hidden" { -not (Taskbar) }
  Start-Sleep 4
}
function Click-In($title, $button) {
  $root = [System.Windows.Automation.AutomationElement]::FromHandle([Win]::Titled($title))
  $name = [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::NameProperty, $button)
  $script:found = $null
  if (-not (Wait-For 15 { $script:found = $root.FindFirst("Descendants", $name); $script:found })) { throw "No '$button' in $title" }
  $script:found.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}

Write-Host "Before:`n$([Win]::All())"
if (-not (Taskbar)) { throw "This machine has no taskbar to test with" }
$script:autoHideBefore = [Win]::AutoHide(); $workBefore = WorkArea; $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $script:run = 0
Shot "before"

Start-Process $Installer "/S" -Wait
$exe = "$env:LOCALAPPDATA\Gesso\gesso.exe"
Check "It installs" { Test-Path $exe }

Start-Gesso
$bar = [Win]::Titled("Gesso bar")
Check "The bar has something in it" { (Colours $bar) -gt 12 }
Check "The widgets show up" { Visible "Gesso widgets" }
Shot "started"

# The terminal GitHub runs in is in the way of the pictures.
Get-Process WindowsTerminal -ErrorAction Ignore | ForEach-Object { [void][Win]::ShowWindow($_.MainWindowHandle, 6) }
Start-Sleep 2; Shot "desktop"

Start-Process notepad
Check "Notepad opens" { [Win]::Title([Win]::GetForegroundWindow()) -match "Notepad" }
$notepad = [Win]::GetForegroundWindow(); [void][Win]::ShowWindow($notepad, 3); Start-Sleep 2
Check "The bar sits at the bottom" { (Rect $bar).B -eq $screen.Height } 3
Check "Maximized windows stop at the bar" { (WorkArea).B -eq (Rect $bar).T } 3
Write-Host "  work area ends at $((WorkArea).B), bar is $((Rect $bar).T) to $((Rect $bar).B), Notepad ends at $((Rect $notepad).B)"
Check "Nothing covers the bar" { $at = Rect $bar; [Win]::At(($at.L + 300), ($at.T + 5)) -eq $bar } 3
Check "Notepad still has focus" { [Win]::GetForegroundWindow() -eq $notepad } 2
Shot "maximized"
[void][Win]::ShowWindow($notepad, 6)

[Win]::Keys(0x12, 0x20)
Check "Alt+Space opens the launcher" { Visible "Gesso launcher" }
Start-Sleep 2; Shot "launcher"
Check "The launcher stays open" { Visible "Gesso launcher" } 1
Check "The launcher has focus" { [Win]::Title([Win]::GetForegroundWindow()) -eq "Gesso launcher" } 1
[System.Windows.Forms.SendKeys]::SendWait("character"); Start-Sleep 2; Shot "search"
[Win]::Keys(0x0D)
Check "Typing and Enter opens an app" { Get-Process charmap -ErrorAction Ignore }
Check "The launcher closes" { -not (Visible "Gesso launcher") }
Start-Sleep 2; Shot "opened"

Stop-Process -Name explorer -Force
Check "Explorer comes back" { [Win]::Class("Shell_TrayWnd") -ne 0 } 30
Start-Sleep 5
Check "The taskbar stays hidden after Explorer restarts" { -not (Taskbar) }
Check "The bar still has its space after Explorer restarts" { (WorkArea).B -eq (Rect $bar).T -and (Rect $bar).B -eq $screen.Height }
Shot "explorer-restarted"

taskkill /f /pid $gesso.Id | Out-Host
Check "Force-quitting brings the taskbar back" { Taskbar-Back } 15
Check "Force-quitting gives back the bar's space" { (WorkArea).B -eq $workBefore.B }
Start-Sleep 2; Shot "force-quit"

Start-Gesso
[void][Win]::SendMessage([Win]::Class("GessoWatch"), 0x16, 1, 0)
Check "Shutting down Windows brings the taskbar back" { Taskbar-Back }
taskkill /f /pid $gesso.Id | Out-Host; Start-Sleep 2

Start-Gesso
[Win]::Keys(0x11, 0x12, 0x10, 0x47)
Check "Ctrl+Alt+Shift+G opens the Gesso window" { Visible "Gesso" }
Check "The Gesso window has something in it" { (Colours ([Win]::Titled("Gesso")) 50) -gt 12 } 25
Start-Sleep 1
Shot "manager"
Check "Quit Gesso closes it" { if (-not $script:quit) { $script:quit = $true; Click-In "Gesso" "Quit Gesso" }; $gesso.HasExited } 20
Check "Quitting brings the taskbar back" { Taskbar-Back }
if (-not $gesso.HasExited) { $gesso.Kill(); Start-Sleep 3 }

Start-Gesso
Start-Process "$env:LOCALAPPDATA\Gesso\uninstall.exe" "/S" -Wait
Check "Uninstalling while it runs removes it" { -not (Test-Path $exe) } 30
Check "Uninstalling brings the taskbar back" { Taskbar-Back } 15
Start-Sleep 2; Shot "uninstalled"

Get-ChildItem "$Shots/*.log" | ForEach-Object { Write-Host "== $($_.Name)"; Get-Content $_ | Out-Host }
Write-Host "::group::Small screenshots"; $pictures | Out-Host; Write-Host "::endgroup::"
if ($failed) { Write-Host "`n$($failed.Count) failed:"; $failed | ForEach-Object { Write-Host "  $_" }; exit 1 }
Write-Host "`nAll good."
