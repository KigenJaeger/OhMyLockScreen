# Build OhMyLockScreen.exe
# Toolchain lookup order:
#   1. OHMYLS_RUST_BIN / OHMYLS_MINGW_BIN (环境变量，指向包含 cargo.exe / gcc.exe 的目录)
#   2. 已经在 PATH 里的 cargo / gcc
#   3. D:\environment 下的固定目录（本机便携工具链）
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path

$rustFallback = 'D:\environment\cindy-build\rustup\toolchains\stable-x86_64-pc-windows-gnu\bin'
$mingwFallback = 'D:\environment\w64devkit\bin'

function Resolve-Dir([string]$envName, [string]$tool, [string]$fallback) {
    $fromEnv = [Environment]::GetEnvironmentVariable($envName)
    if ($fromEnv) {
        if (Test-Path (Join-Path $fromEnv $tool)) { return (Resolve-Path $fromEnv).Path }
        throw "环境变量 $envName=$fromEnv 里找不到 $tool"
    }
    $cmd = Get-Command $tool -ErrorAction SilentlyContinue
    if ($cmd) { return $null }   # 已经在 PATH 里，不需要额外处理
    if ($fallback -and (Test-Path (Join-Path $fallback $tool))) { return $fallback }
    return $null
}

# --- MinGW（gcc/ld/windres）---
$mingwDir = Resolve-Dir 'OHMYLS_MINGW_BIN' 'gcc.exe' $mingwFallback
if ($mingwDir) {
    $env:Path = "$mingwDir;$env:Path"
    Write-Host "MinGW: $mingwDir"
} elseif (Get-Command gcc -ErrorAction SilentlyContinue) {
    Write-Host "MinGW: 使用 PATH 中的 gcc（$(Get-Command gcc).Source）"
} else {
    throw "找不到 gcc.exe。请安装 MinGW-w64，或设置 OHMYLS_MINGW_BIN 指向包含 gcc.exe 的目录。"
}

# --- Rust（cargo/rustc）---
$rustDir = Resolve-Dir 'OHMYLS_RUST_BIN' 'cargo.exe' $rustFallback
if ($rustDir) {
    $env:Path = "$rustDir;$env:Path"
    $cargo = Join-Path $rustDir 'cargo.exe'
    if (-not (Test-Path $cargo)) { $cargo = Join-Path $rustDir 'cargo' }
} else {
    $cargoCmd = Get-Command cargo -ErrorAction SilentlyContinue
    if ($cargoCmd) {
        $cargo = $cargoCmd.Source
    } else {
        throw "找不到 cargo。请安装 Rust，或设置 OHMYLS_RUST_BIN 指向包含 cargo.exe 的目录。"
    }
}
Write-Host "cargo: $cargo"

Push-Location $root
try {
    & $cargo build --release
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
    Copy-Item (Join-Path $root 'target\release\oh-my-lock-screen.exe') (Join-Path $root 'OhMyLockScreen.exe') -Force
    Write-Host ''
    Write-Host ('OK  ->  ' + (Join-Path $root 'OhMyLockScreen.exe'))
    Write-Host '双击它进入设置界面；加 --lock 参数直接进入伪锁屏。'
} finally {
    Pop-Location
}
