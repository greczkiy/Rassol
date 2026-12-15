# Windows x64, PowerShell 7. The game is never started by this script.
[CmdletBinding()]
param([string]$Dxc = $env:DXC, [int]$Jobs = 8, [switch]$Offline, [switch]$SkipTests)
$ErrorActionPreference = 'Stop'
if ($Jobs -lt 1) {throw 'Expected a positive job count'}
if (!$Dxc) {$Dxc = (Get-Command dxc.exe -ErrorAction Stop).Source}
if (!(Test-Path -LiteralPath $Dxc -PathType Leaf)) {throw 'Provide a path to dxc.exe'}
$Source = $PSScriptRoot
$Output = Join-Path $Source 'dist\Rassol'
if (Test-Path -LiteralPath $Output) {throw 'Choose a clean source directory. The output folder already exists.'}
$Target = 'x86_64-pc-windows-msvc'
$TargetDir = Join-Path $Source 'target\win64'
$Cargo = (Get-Command cargo.exe).Source
$PNPM = (Get-Command pnpm).Source
$Options = @('--locked')
$Install = @('install','--frozen-lockfile')
if ($Offline) {$Options += '--offline'; $Install += '--offline'}
function Invoke-RassolTool {
    param([string]$Program,[string[]]$Arguments)
    & $Program @Arguments
    if ($LASTEXITCODE) {throw "Tool failed ($LASTEXITCODE) $Program"}
}
$previous = @{}
Get-ChildItem Env: | ForEach-Object {$previous[$_.Name] = $_.Value}
Push-Location -LiteralPath $Source
try {
    foreach ($key in $previous.Keys) {
        if ($key -match '^(VODKA_|LARP_|RASSOL_|CARGO_PROFILE_|CARGO_ENCODED_RUSTFLAGS|RUSTFLAGS)') {
            [Environment]::SetEnvironmentVariable($key,$null,'Process')
        }
    }
    $env:DXC = $Dxc
    $env:VODKA_BUILD_ID = 'rassol-0.1.9-rc.4-x64-v073-8ae22b02f19c-p075-926b76c'
    $env:VODKA_SOURCE_COMMIT = '8ae22b02f19c'
    $env:CARGO_BUILD_JOBS = "$Jobs"
    $env:RAYON_NUM_THREADS = "$Jobs"
    $env:CARGO_PROFILE_TEST_DEBUG = '0'
    $env:CARGO_PROFILE_RELEASE_DEBUG = '0'
    $env:CARGO_PROFILE_RELEASE_LTO = 'thin'
    $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '8'
    $env:CARGO_TARGET_DIR = Join-Path $TargetDir 'core'
    $env:LARP_OPUS_SRC = '../../third-party/opus-1.5.2'
    $maps = @("--remap-path-prefix=$Source=rassol", "--remap-path-prefix=$HOME=home")
    if ($env:CARGO_HOME) {$maps += "--remap-path-prefix=$env:CARGO_HOME=tools"}
    $env:CARGO_ENCODED_RUSTFLAGS = ($maps + @('-C','target-cpu=x86-64')) -join [char]31
    Invoke-RassolTool $Cargo (@('build','--release') + $Options + @('--target',$Target,'-p','larp'))
    if (!$SkipTests) {
        Invoke-RassolTool $Cargo (@('test') + $Options + @('--target',$Target,'-p','larp-gpu','-p','larp-hle','-p','larp-game','-p','larp-core','--lib'))
    }
    $Core = Join-Path $env:CARGO_TARGET_DIR "$Target\release\vodka.exe"
    Set-Location -LiteralPath (Join-Path $Source 'launcher')
    Invoke-RassolTool $PNPM $Install
    if (!$SkipTests) {Invoke-RassolTool $PNPM @('run','test')}
    Invoke-RassolTool $PNPM @('run','build')
    Set-Location -LiteralPath (Join-Path $Source 'launcher\src-tauri')
    $env:CARGO_TARGET_DIR = Join-Path $TargetDir 'ui'
    $env:CARGO_ENCODED_RUSTFLAGS = $maps -join [char]31
    $env:CARGO_PROFILE_RELEASE_LTO = 'false'
    $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '16'
    $env:CARGO_PROFILE_RELEASE_OPT_LEVEL = '1'
    if (!$SkipTests) {Invoke-RassolTool $Cargo (@('test') + $Options)}
    Invoke-RassolTool $Cargo (@('build','--release') + $Options)
    $Launcher = Join-Path $env:CARGO_TARGET_DIR 'release\larp-launcher.exe'
    New-Item -ItemType Directory -Path $Output | Out-Null
    Copy-Item -LiteralPath $Launcher -Destination (Join-Path $Output 'Rassol.exe')
    [IO.Directory]::CreateDirectory((Join-Path $Output 'engine\mods\our-radio\music')) | Out-Null
    Copy-Item -LiteralPath $Core -Destination (Join-Path $Output 'engine\RassolCore.exe')
    foreach ($entry in Get-Content -LiteralPath (Join-Path $Source 'packaging\files.txt')) {
        if ($entry -notmatch '^(?!.*\.\.)[a-zA-Z0-9._/-]+$' -or $entry.StartsWith('/')) {throw 'Invalid package path'}
        $sourceDir = if ($entry.StartsWith('shader-replace/')) {Join-Path $Source 'target'} else {Join-Path $Source 'packaging'}
        $to = Join-Path $Output $entry
        [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($to)) | Out-Null
        Copy-Item -LiteralPath (Join-Path $sourceDir $entry) -Destination $to
    }
    Invoke-RassolTool (Get-Command python.exe).Source @('-B',(Join-Path $Source 'packaging\audit.py'),'--source',$Source,'--package',$Output)
    Write-Output $Output
} finally {
    Pop-Location
    foreach ($key in [Environment]::GetEnvironmentVariables('Process').Keys) {
        if ($key -match '^(VODKA_|LARP_|RASSOL_|CARGO_PROFILE_|CARGO_ENCODED_RUSTFLAGS|RUSTFLAGS|RAYON_NUM_THREADS|CARGO_BUILD_JOBS|CARGO_TARGET_DIR|DXC)') {
            [Environment]::SetEnvironmentVariable($key,$previous[$key],'Process')
        }
    }
    foreach ($key in $previous.Keys) {
        if ($key -match '^(VODKA_|LARP_|RASSOL_|CARGO_PROFILE_|CARGO_ENCODED_RUSTFLAGS|RUSTFLAGS)') {
            [Environment]::SetEnvironmentVariable($key,$previous[$key],'Process')
        }
    }
}
