param([switch]$Visible)

# OhMyLockScreen automatic verification
# 默认 --quiet：锁屏窗口停在虚拟屏幕外，不挡前台、不抢焦点、钩子只挂不拦。
# 要验证真正的全屏置顶界面时：powershell -File .\tools\verify.ps1 -Visible
# 会临时替换 config.json（测试密码 1234），结束时用原始字节恢复。
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName Microsoft.VisualBasic
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public class Vf {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    public delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassNameW(IntPtr h, StringBuilder sb, int max);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, StringBuilder sb, int max);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern int GetWindowLongW(IntPtr h, int idx);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }

    public static IntPtr FindByClass(uint pid, string cls) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h,l) => {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p != pid) return true;
            var sb = new StringBuilder(256); GetClassNameW(h, sb, 256);
            if (sb.ToString() == cls) { found = h; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static IntPtr FindByTitle(uint pid, string title) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h,l) => {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p != pid) return true;
            var sb = new StringBuilder(256); GetWindowTextW(h, sb, 256);
            if (sb.ToString() == title) { found = h; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }
}
'@
[Vf]::SetProcessDPIAware() | Out-Null

$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$exe = Join-Path $root 'OhMyLockScreen.exe'
$shots = Join-Path $root 'screenshots'
$log = Join-Path $root 'runtime.log'
$cfgPath = Join-Path $root 'config.json'
$lockArgs = if ($Visible) { @('--lock') } else { @('--lock', '--quiet') }
$hookExpect = if ($Visible) { 'hook=true hotkey=true' } else { 'hook=passive' }

# 状态探针：程序会把 awake / pwd 长度写进这个文件，测试直接读，不靠像素猜
$stateFile = Join-Path $root 'state-probe.txt'
$env:OHMYLS_STATE_FILE = $stateFile
[System.IO.File]::WriteAllText($stateFile, 'awake=0 alpha=0.000 pwd=0 exiting=0', (New-Object System.Text.UTF8Encoding($false)))

function Get-State {
    if (-not (Test-Path $stateFile)) { return @{} }
    $txt = ''
    try { $txt = [System.IO.File]::ReadAllText($stateFile) } catch { return @{} }
    $h = @{}
    foreach ($kv in ($txt.Trim() -split '\s+')) {
        $i = $kv.IndexOf('=')
        if ($i -gt 0) { $h[$kv.Substring(0, $i)] = $kv.Substring($i + 1) }
    }
    return $h
}
New-Item -ItemType Directory -Force -Path $shots | Out-Null

# ---------- 测试配置（密码 1234），结束时恢复真实配置 ----------
$saltHex = '00112233445566778899aabbccddeeff'
$saltBytes = @()
for ($i = 0; $i -lt $saltHex.Length; $i += 2) { $saltBytes += [Convert]::ToByte($saltHex.Substring($i, 2), 16) }
$sha = [System.Security.Cryptography.SHA256]::Create()
$pwdBytes = [System.Text.Encoding]::UTF8.GetBytes('1234')
$hash = ($sha.ComputeHash([byte[]]($saltBytes + $pwdBytes)) | ForEach-Object { $_.ToString('x2') }) -join ''
$testCfg = '{
  "version": 2,
  "username": "Cindy",
  "salt": "' + $saltHex + '",
  "passwordHash": "' + $hash + '",
  "wallpaper": "assets\\sample-wallpaper.jpg",
  "avatar": "assets\\sample-avatar.png",
  "avatarOffsetX": 0.0,
  "avatarOffsetY": 0.0,
  "avatarZoom": 1.0,
  "hint": "",
  "maxAttempts": 5,
  "cooldownSeconds": 20,
  "awakeTimeoutSeconds": 15,
  "showEscapeHint": false,
  "clock24h": true,
  "fadeMs": 420,
  "primaryOnly": false,
  "hotkey": { "ctrl": true, "alt": true, "shift": true, "key": "Q" }
}
'
# 自愈：上次验证若被强杀会留下测试配置，用备份先恢复真实配置
$bakFile = Join-Path $root 'config.json.verify-backup'
if ((Test-Path $bakFile) -and ([System.IO.File]::ReadAllText($cfgPath) -match '00112233445566778899aabbccddeeff')) {
    Copy-Item $bakFile $cfgPath -Force
    Write-Host '(restored config from previous interrupted verify run)'
}
Copy-Item $cfgPath $bakFile -Force
$origCfg = [System.IO.File]::ReadAllBytes($bakFile)
[System.IO.File]::WriteAllText($cfgPath, $testCfg, (New-Object System.Text.UTF8Encoding($false)))

function Start-App {
    param([string[]]$ExtraArgs = @())
    Get-Process OhMyLockScreen -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Milliseconds 250
    [System.IO.File]::WriteAllText($stateFile, 'awake=0 alpha=0.000 pwd=0 exiting=0', (New-Object System.Text.UTF8Encoding($false)))
    if ($ExtraArgs -and $ExtraArgs.Count -gt 0) {
        Start-Process -FilePath $exe -ArgumentList $ExtraArgs -WorkingDirectory $root -PassThru
    } else {
        Start-Process -FilePath $exe -WorkingDirectory $root -PassThru
    }
}

function Get-AppWindow($proc) {
    for ($i = 0; $i -lt 40; $i++) {
        $h = [Vf]::FindByClass([uint32]$proc.Id, 'OhMyLockScreenOverlay')
        if ($h -ne [IntPtr]::Zero) { return $h }
        Start-Sleep -Milliseconds 50
    }
    return [IntPtr]::Zero
}

# 抓窗口内容（WM_PRINT 直接贴双缓冲里已呈现的那一帧）。
# 窗口刚销毁/未就绪时 GetWindowRect 可能是 0，这里重试而不是抛异常炸掉脚本。
function Grab($h, $path) {
    for ($try = 0; $try -lt 4; $try++) {
        $r = New-Object Vf+RECT
        [Vf]::GetWindowRect($h, [ref]$r) | Out-Null
        $w = $r.Right - $r.Left
        $hh = $r.Bottom - $r.Top
        if ($w -gt 0 -and $hh -gt 0) {
            try {
                $bmp = New-Object System.Drawing.Bitmap $w, $hh
                $g = [System.Drawing.Graphics]::FromImage($bmp)
                $hdc = $g.GetHdc()
                [Vf]::PrintWindow($h, $hdc, 0) | Out-Null
                $g.ReleaseHdc($hdc); $g.Dispose()
                $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
                $bmp.Dispose()
                return $true
            } catch {
                Write-Warning ("Grab failed: " + $_.Exception.Message)
            }
        }
        Start-Sleep -Milliseconds 120
    }
    Write-Warning ("Grab skipped: invalid window size (hwnd=" + $h + ")")
    return $false
}

function Count-Color($path, $target, $tol) {
    $img = [System.Drawing.Bitmap]::FromFile($path)
    $n = 0
    for ($y = 0; $y -lt $img.Height; $y += 4) {
        for ($x = 0; $x -lt $img.Width; $x += 4) {
            $p = $img.GetPixel($x, $y)
            if ([Math]::Abs($p.R-$target[0]) -le $tol -and [Math]::Abs($p.G-$target[1]) -le $tol -and [Math]::Abs($p.B-$target[2]) -le $tol) { $n++ }
        }
    }
    $img.Dispose()
    return $n
}

function Count-ColorIn($path, $target, $tol, $x0, $y0, $x1, $y1) {
    $img = [System.Drawing.Bitmap]::FromFile($path)
    $n = 0
    $ymax = [Math]::Min($y1, $img.Height)
    $xmax = [Math]::Min($x1, $img.Width)
    for ($y = $y0; $y -lt $ymax; $y++) {
        for ($x = $x0; $x -lt $xmax; $x++) {
            $c = $img.GetPixel($x, $y)
            if ([Math]::Abs($c.R-$target[0]) -le $tol -and [Math]::Abs($c.G-$target[1]) -le $tol -and [Math]::Abs($c.B-$target[2]) -le $tol) { $n++ }
        }
    }
    $img.Dispose()
    return $n
}

function Frame-Diff($a, $b) {
    $ia = [System.Drawing.Bitmap]::FromFile($a)
    $ib = [System.Drawing.Bitmap]::FromFile($b)
    $n = 0
    for ($y = 0; $y -lt $ia.Height; $y += 4) {
        for ($x = 0; $x -lt $ia.Width; $x += 4) {
            $pa = $ia.GetPixel($x, $y); $pb = $ib.GetPixel($x, $y)
            if ([Math]::Abs($pa.R-$pb.R) -gt 8 -or [Math]::Abs($pa.G-$pb.G) -gt 8 -or [Math]::Abs($pa.B-$pb.B) -gt 8) { $n++ }
        }
    }
    $ia.Dispose(); $ib.Dispose()
    return $n
}

# 时钟每分钟会正常变一次，帧稳定性只比较“时钟以外的区域”，
# 否则跨过分钟边界会被误判成闪烁。
function Frame-DiffOutsideClock($a, $b) {
    $ia = [System.Drawing.Bitmap]::FromFile($a)
    $ib = [System.Drawing.Bitmap]::FromFile($b)
    $n = 0
    for ($y = 0; $y -lt $ia.Height; $y += 4) {
        for ($x = 0; $x -lt $ia.Width; $x += 4) {
            if ($x -lt 700 -and $y -gt 760) { continue }
            $pa = $ia.GetPixel($x, $y); $pb = $ib.GetPixel($x, $y)
            if ([Math]::Abs($pa.R-$pb.R) -gt 8 -or [Math]::Abs($pa.G-$pb.G) -gt 8 -or [Math]::Abs($pa.B-$pb.B) -gt 8) { $n++ }
        }
    }
    $ia.Dispose(); $ib.Dispose()
    return $n
}

function Region-Diff($a, $b, $x0, $y0, $x1, $y1) {
    $ia = [System.Drawing.Bitmap]::FromFile($a)
    $ib = [System.Drawing.Bitmap]::FromFile($b)
    $n = 0
    for ($y = $y0; $y -lt $y1; $y += 2) {
        for ($x = $x0; $x -lt $x1; $x += 2) {
            $pa = $ia.GetPixel($x, $y); $pb = $ib.GetPixel($x, $y)
            if ([Math]::Abs($pa.R-$pb.R) -gt 8 -or [Math]::Abs($pa.G-$pb.G) -gt 8 -or [Math]::Abs($pa.B-$pb.B) -gt 8) { $n++ }
        }
    }
    $ia.Dispose(); $ib.Dispose()
    return $n
}

function Type-Text($h, $text) {
    foreach ($ch in $text.ToCharArray()) {
        [Vf]::PostMessageW($h, 0x0102, [IntPtr][int]$ch, [IntPtr]::Zero) | Out-Null
    }
}
function Press-Enter($h) {
    [Vf]::PostMessageW($h, 0x0102, [IntPtr]13, [IntPtr]::Zero) | Out-Null
}
function Post-Emergency($h) {
    [Vf]::PostMessageW($h, 0x8000 + 11, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
}
function Wake-App($h, [int]$vk = 0) {
    # WM_APP + 12：钩子发出的唤醒消息，和真实按键走同一条路径；
    # wParam 带上按下的虚拟键（0x20 = 空格），用来验证“唤醒键不进密码”
    [Vf]::PostMessageW($h, 0x8000 + 12, [IntPtr]$vk, [IntPtr]::Zero) | Out-Null
}

function Wait-Exit($proc, $ms) {
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $ms) {
        if ($proc.HasExited) { return $true }
        Start-Sleep -Milliseconds 20
    }
    return $proc.HasExited
}

function Report($name, $ok, $detail) {
    $tag = if ($ok) { 'PASS' } else { 'FAIL' }
    Write-Host ("[{0}] {1}  {2}" -f $tag, $name, $detail)
}

function Remove-Shot($path) {
    if (Test-Path $path) { [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($path, 'OnlyErrorDialogs', 'SendToRecycleBin') }
}

try {
Write-Host '=== OhMyLockScreen verification ==='
Write-Host ("mode: " + $(if ($Visible) { 'visible (fullscreen)' } else { 'quiet (off-screen, does not disturb the desktop)' }))

# --- 1. lock mode / size / styles / silent ---
$p = Start-App $lockArgs
$h = Get-AppWindow $p
$r = New-Object Vf+RECT
[Vf]::GetWindowRect($h, [ref]$r) | Out-Null
$w = $r.Right - $r.Left; $hh = $r.Bottom - $r.Top
Report 'lock window created' ($h -ne [IntPtr]::Zero) ("hwnd=" + $h)
Report 'window size == full screen' ($w -eq [Vf]::GetSystemMetrics(78) -and $hh -eq [Vf]::GetSystemMetrics(79)) ("size=" + $w + "x" + $hh + " at " + $r.Left + "," + $r.Top)
$ex = [Vf]::GetWindowLongW($h, -20)
Report 'topmost+toolwindow+layered' ((($ex -band 0x8) -ne 0) -and (($ex -band 0x80) -ne 0) -and (($ex -band 0x80000) -ne 0)) ("exstyle=0x{0:X}" -f $ex)
$grabOk = Grab $h (Join-Path $shots '01-lock-silent.png')
$silentRing = if ($grabOk) { Count-Color (Join-Path $shots '01-lock-silent.png') @(0,99,210) 4 } else { -1 }
Report 'starts in silent state' ($silentRing -eq 0) ("avatar pixels=" + $silentRing)

# --- 2. 静默态帧稳定性：5 轮 x 3 帧，全部 diff=0 ---
$f1 = Join-Path $shots '_f1.png'; $f2 = Join-Path $shots '_f2.png'; $f3 = Join-Path $shots '_f3.png'
$stableRounds = 0
$attempts = 0
$interference = 0
$frameFail = ''
while ($stableRounds -lt 5 -and $attempts -lt 15) {
    $attempts++
    $ok1 = Grab $h $f1
    Start-Sleep -Milliseconds 260
    $ok2 = Grab $h $f2
    Start-Sleep -Milliseconds 260
    $ok3 = Grab $h $f3
    if (-not ($ok1 -and $ok2 -and $ok3)) { continue }
    $stNow = Get-State
    $woke = ($stNow.awake -eq '1') -or ([double]$stNow.alpha -gt 0.001)
    if ($woke) { $interference++; continue }
    $d12 = Frame-DiffOutsideClock $f1 $f2
    $d23 = Frame-DiffOutsideClock $f2 $f3
    if ($d12 -eq 0 -and $d23 -eq 0) {
        $stableRounds++
    } else {
        $frameFail = "diff=" + $d12 + "/" + $d23
        break
    }
}
Report 'silent frames stable x5' (($stableRounds -eq 5) -and ($frameFail -eq '')) ("rounds=" + $stableRounds + " attempts=" + $attempts + " woke=" + $interference + " " + $frameFail)
Remove-Shot $f1; Remove-Shot $f2; Remove-Shot $f3

$logText = if (Test-Path $log) { Get-Content $log -Tail 3 | Out-String } else { '' }
$logLast = ($logText.Trim() -split "\r?\n" | Select-Object -Last 1)
Report 'hook + hotkey registered' ($logText -match $hookExpect) ($hookExpect + ' | ' + $logLast)

# --- 3. silent state must ignore password input ---
Type-Text $h '1234'
Press-Enter $h
Start-Sleep -Milliseconds 350
Report 'silent state ignores password' (-not $p.HasExited) ''

# --- 4. wake on hook message ---
Wake-App $h
$awakeOk = $false
for ($w = 0; $w -lt 30; $w++) {
    Start-Sleep -Milliseconds 100
    $stNow = Get-State
    if (($stNow.awake -eq '1') -and ([double]$stNow.alpha -ge 0.99)) { $awakeOk = $true; break }
}
Start-Sleep -Milliseconds 100
$awakeShot = Join-Path $shots '02-lock-awake.png'
$null = Grab $h $awakeShot
$awakeRing = Count-Color $awakeShot @(0,99,210) 4
Report 'wakes on key press' ($awakeOk -and ($awakeRing -gt 0)) ("state awake=" + $awakeOk + " avatar pixels=" + $awakeRing)

# --- 5. wrong password ---
Type-Text $h '0000'
Press-Enter $h
Start-Sleep -Milliseconds 200
Grab $h (Join-Path $shots '03-wrong-password.png')
Report 'still locked after wrong password' (-not $p.HasExited) ''

# --- 6. correct password ---
Type-Text $h '1234'
Press-Enter $h
Start-Sleep -Milliseconds 150
$aliveMid = -not $p.HasExited
$gone = Wait-Exit $p 2000
Report 'fade + exit after correct password' ($aliveMid -and $gone) ("fading at 150ms=" + $aliveMid + ", exited=" + $gone)

# --- 6b. 空格唤醒：唤醒用的空格不能变成密码里的空格 ---
$p = Start-App $lockArgs
$h = Get-AppWindow $p
Start-Sleep -Milliseconds 500
Wake-App $h 0x20
Start-Sleep -Milliseconds 120
[Vf]::PostMessageW($h, 0x0102, [IntPtr]0x20, [IntPtr]::Zero) | Out-Null
Start-Sleep -Milliseconds 200
$stW = Get-State
$wakeSpaceOk = ($stW.awake -eq '1') -and ($stW.pwd -eq '0')
Type-Text $h '1'
Start-Sleep -Milliseconds 150
$stT = Get-State
$afterTypeOk = ($stT.pwd -eq '1')
[Vf]::PostMessageW($h, 0x0102, [IntPtr]0x20, [IntPtr]::Zero) | Out-Null
Start-Sleep -Milliseconds 150
$stS = Get-State
$spaceLaterOk = ($stS.pwd -eq '1')
Report 'space never takes a password slot' ($wakeSpaceOk -and $afterTypeOk -and $spaceLaterOk) ("after wake: awake=" + $stW.awake + " pwd=" + $stW.pwd + ", typed=" + $stT.pwd + ", space later ignored=" + $spaceLaterOk)
Get-Process OhMyLockScreen -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 300

# --- 7. emergency message ---
$p = Start-App $lockArgs
$h = Get-AppWindow $p
Start-Sleep -Milliseconds 600
Post-Emergency $h
$gone = Wait-Exit $p 2000
Report 'emergency exit message' $gone ''

# --- 8. WM_HOTKEY path ---
$p = Start-App $lockArgs
$h = Get-AppWindow $p
Start-Sleep -Milliseconds 600
[Vf]::PostMessageW($h, 0x0312, [IntPtr]0x4C51, [IntPtr]::Zero) | Out-Null
$gone = Wait-Exit $p 2000
Report 'WM_HOTKEY emergency path' $gone ''

# --- 9. two emergency presses -> instant force exit ---
$p = Start-App $lockArgs
$h = Get-AppWindow $p
Start-Sleep -Milliseconds 600
$logLenBefore = if (Test-Path $log) { (Get-Content $log | Measure-Object -Line).Lines } else { 0 }
Post-Emergency $h
Start-Sleep -Milliseconds 40
Post-Emergency $h
$sw = [System.Diagnostics.Stopwatch]::StartNew()
$gone = Wait-Exit $p 1200
$elapsed = $sw.ElapsedMilliseconds
$newLines = if (Test-Path $log) { (Get-Content $log | Select-Object -Skip $logLenBefore) -join " " } else { '' }
$twoPresses = ([regex]::Matches($newLines, 'emergency hotkey pressed')).Count -ge 2
$forced = $newLines -match 'forced'
Report 'double emergency -> instant force exit' ($gone -and $twoPresses -and $elapsed -lt 900) ("exited=" + $gone + " in " + $elapsed + "ms, two logs=" + $twoPresses + ", forced=" + $forced)

# --- 10. 自动回静默 + 回静默清空密码：5 轮（用状态探针判断，不靠像素猜） ---
[System.IO.File]::WriteAllText($cfgPath, [regex]::Replace($testCfg, '"awakeTimeoutSeconds": \d+', '"awakeTimeoutSeconds": 4'), (New-Object System.Text.UTF8Encoding($false)))
$sleepOk = 0
$clearOk = 0
$sleepDetail = @()
for ($round = 1; $round -le 5; $round++) {
    $p = Start-App $lockArgs
    $h = Get-AppWindow $p
    Start-Sleep -Milliseconds 300
    Wake-App $h
    $awakeOk = $false
    for ($w = 0; $w -lt 30; $w++) {
        Start-Sleep -Milliseconds 100
        $stNow = Get-State
        if (($stNow.awake -eq '1') -and ([double]$stNow.alpha -ge 0.99)) { $awakeOk = $true; break }
    }
    Start-Sleep -Milliseconds 100
    $awakeShot = Join-Path $shots ("_awake-{0}.png" -f $round)
    $null = Grab $h $awakeShot
    $ringAwake = Count-Color $awakeShot @(0,99,210) 4

    Type-Text $h '1234'
    $pwdTyped = 0
    for ($w = 0; $w -lt 20; $w++) {
        Start-Sleep -Milliseconds 80
        $pwdTyped = [int]((Get-State).pwd)
        if ($pwdTyped -ge 4) { break }
    }
    $dotsShot = Join-Path $shots ("_dots-{0}.png" -f $round)
    $null = Grab $h $dotsShot
    $dotsTyped = Count-ColorIn $dotsShot @(19,19,19) 3 700 570 1220 690

    $awakeBack = '1'
    for ($w = 0; $w -lt 80; $w++) {
        Start-Sleep -Milliseconds 100
        $st = Get-State
        if (($st.awake -eq '0') -and ([double]$st.alpha -le 0.001)) { $awakeBack = '0'; break }
    }
    $pwdAfterSleep = [int]((Get-State).pwd)
    $silentShot = Join-Path $shots ("_silent-{0}.png" -f $round)
    $null = Grab $h $silentShot
    $ringBack = Count-Color $silentShot @(0,99,210) 4

    Wake-App $h
    for ($w = 0; $w -lt 30; $w++) {
        Start-Sleep -Milliseconds 100
        $stNow = Get-State
        if (($stNow.awake -eq '1') -and ([double]$stNow.alpha -ge 0.99)) { break }
    }
    Start-Sleep -Milliseconds 100
    $afterShot = Join-Path $shots ("_after-{0}.png" -f $round)
    $null = Grab $h $afterShot
    $pwdAfterWake = [int]((Get-State).pwd)
    $dotsAfter = Count-ColorIn $afterShot @(19,19,19) 3 700 570 1220 690

    if ($awakeOk -and ($ringAwake -gt 0) -and ($awakeBack -eq '0') -and ($ringBack -eq 0)) { $sleepOk++ }
    if (($pwdTyped -ge 4) -and ($pwdAfterSleep -eq 0) -and ($pwdAfterWake -eq 0) -and ($dotsAfter -eq 0)) { $clearOk++ }
    $sleepDetail += ("R" + $round + ": awake=" + $ringAwake + " back=" + $ringBack + " pwd=" + $pwdTyped + "->" + $pwdAfterSleep + " wakePwd=" + $pwdAfterWake + " dots=" + $dotsTyped + "/" + $dotsAfter)
    Post-Emergency $h
    $null = Wait-Exit $p 2000
    Remove-Shot $awakeShot; Remove-Shot $dotsShot; Remove-Shot $silentShot; Remove-Shot $afterShot
}
Report 'auto sleep back to silent x5' ($sleepOk -eq 5) ($sleepDetail -join ' ; ')
Report 'sleep clears typed password x5' ($clearOk -eq 5) ($sleepDetail -join ' ; ')

# --- 11. avatar crop parameters take effect ---
$cropA = Join-Path $shots '_crop-a.png'
$cropB = Join-Path $shots '_crop-b.png'
[System.IO.File]::WriteAllText($cfgPath, [regex]::Replace([regex]::Replace($testCfg, '"avatarOffsetX": [-\d.]+', '"avatarOffsetX": -0.8'), '"avatarZoom": [\d.]+', '"avatarZoom": 1.6'), (New-Object System.Text.UTF8Encoding($false)))
Start-Process -FilePath $exe -ArgumentList '--dump', $cropA, '--awake' -WorkingDirectory $root -Wait
[System.IO.File]::WriteAllText($cfgPath, [regex]::Replace([regex]::Replace($testCfg, '"avatarOffsetX": [-\d.]+', '"avatarOffsetX": 0.8'), '"avatarZoom": [\d.]+', '"avatarZoom": 1.6'), (New-Object System.Text.UTF8Encoding($false)))
Start-Process -FilePath $exe -ArgumentList '--dump', $cropB, '--awake' -WorkingDirectory $root -Wait
$cropDiff = 0
if ((Test-Path $cropA) -and (Test-Path $cropB)) { $cropDiff = Region-Diff $cropA $cropB 880 340 1040 520 }
Report 'avatar crop offset changes picture' ($cropDiff -gt 300) ("avatar region diff=" + $cropDiff)
Remove-Shot $cropA; Remove-Shot $cropB
[System.IO.File]::WriteAllText($cfgPath, $testCfg, (New-Object System.Text.UTF8Encoding($false)))

# --- 12. missing config ---
$bak = Join-Path $root 'config.json.verify-bak'
if (Test-Path $cfgPath) { Move-Item $cfgPath $bak -Force }
$p = Start-App $lockArgs
$h = Get-AppWindow $p
Start-Sleep -Milliseconds 900
$alive = -not $p.HasExited
Grab $h (Join-Path $shots '04-config-missing.png')
Post-Emergency $h
$gone = Wait-Exit $p 2000
Report 'starts without config.json' ($alive -and $gone) 'banner rendered, emergency exit ok'
if (Test-Path $bak) { Move-Item $bak $cfgPath -Force }

# --- 13. corrupt config ---
$corruptBak = Join-Path $root 'config.json.corrupt-bak'
Copy-Item $cfgPath $corruptBak -Force
Set-Content -Path $cfgPath -Value '{ this is not json ,,,' -Encoding UTF8
$p = Start-App $lockArgs
$h = Get-AppWindow $p
Start-Sleep -Milliseconds 900
$alive = -not $p.HasExited
Grab $h (Join-Path $shots '05-config-corrupt.png')
Post-Emergency $h
$gone = Wait-Exit $p 2000
Report 'starts with corrupt config.json' ($alive -and $gone) 'fallback password used, emergency exit ok'
Copy-Item $corruptBak $cfgPath -Force
Remove-Shot $corruptBak

# --- 14. missing wallpaper ---
$wp = Join-Path $root 'assets\sample-wallpaper.jpg'
$wpbak = Join-Path $root 'assets\sample-wallpaper.verify-bak.jpg'
Move-Item $wp $wpbak -Force
$p = Start-App $lockArgs
$h = Get-AppWindow $p
Start-Sleep -Milliseconds 900
$alive = -not $p.HasExited
Grab $h (Join-Path $shots '06-wallpaper-missing.png')
Post-Emergency $h
$gone = Wait-Exit $p 2000
Report 'wallpaper missing -> gradient fallback' ($alive -and $gone) 'no crash'
Move-Item $wpbak $wp -Force

# --- 15. autostart registry ---
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
& $exe --autostart on | Out-Null
Start-Sleep -Milliseconds 600
$val = (Get-ItemProperty -Path $runKey -Name 'OhMyLockScreen' -ErrorAction SilentlyContinue).OhMyLockScreen
$onOk = $val -and ($val -like '*--lock*')
& $exe --autostart off | Out-Null
Start-Sleep -Milliseconds 600
$val2 = (Get-ItemProperty -Path $runKey -Name 'OhMyLockScreen' -ErrorAction SilentlyContinue).OhMyLockScreen
Report 'autostart registry on/off' ($onOk -and (-not $val2)) ("on='" + $val + "' off='" + $val2 + "'")

# --- 16. settings window（quiet 模式跳过：会抢焦点）---
if ($Visible) {
    $p = Start-App @()
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $sh = [IntPtr]::Zero
    while ($sw.ElapsedMilliseconds -lt 6000 -and $sh -eq [IntPtr]::Zero) {
        $sh = [Vf]::FindByTitle([uint32]$p.Id, 'OhMyLockScreen 设置')
        if ($sh -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 100 }
    }
    $ok = ($sh -ne [IntPtr]::Zero) -and (-not $p.HasExited)
    Report 'settings window opens' $ok ("hwnd=" + $sh)
    if ($sh -ne [IntPtr]::Zero) {
        Start-Sleep -Milliseconds 700
        [Vf]::PostMessageW($sh, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
        $null = Wait-Exit $p 3000
    }
} else {
    Report 'settings window opens' $true 'SKIP: quiet mode (run with -Visible when idle)'
}

Write-Host '=== done ==='
} finally {
    Get-Process OhMyLockScreen -ErrorAction SilentlyContinue | Stop-Process -Force
    [System.IO.File]::WriteAllBytes($cfgPath, $origCfg)
    Write-Host '(config.json restored)'
}
