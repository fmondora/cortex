# T30a (docs/impl/T30-windows-release-updates.md §1): the NSIS installer installs Cortex per user and leaves the data
# alone. CI only (windows-latest, release.yml `build-windows` / `bundle-windows`); never run on a real PC.
#
#   windows-install-check.ps1 -Installer <path to the -setup.exe>
#
# 1. A fixture data folder %APPDATA%\Cortex with one file (Cortex's data folder on Windows, T27d).
# 2. Silent install (/S): exit 0, exactly one new per-user uninstall entry (HKCU), its folder under
#    %LOCALAPPDATA%, no new key under HKLM\Software or the HKLM uninstall lists, no new folder in Program Files,
#    Program Files (x86) or ProgramData, Cortex not started.
# 3. Silent uninstall (/S): the program folder and the HKCU entry are gone; HKLM and Program Files unchanged;
#    %APPDATA%\Cortex has the same files with the same hashes.
# Prints one line per stage; exits 1 on the first failure.
param([Parameter(Mandatory = $true)][string]$Installer)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Fail([string]$m) { Write-Output "install check: FAILED: $m"; exit 1 }
function Names([string]$path) {
  if (Test-Path -LiteralPath $path) { @(Get-ChildItem -LiteralPath $path | ForEach-Object { $_.PSChildName } | Sort-Object) } else { @() }
}
function Dirs([string]$path) {
  if ($path -and (Test-Path -LiteralPath $path)) { @(Get-ChildItem -Force -LiteralPath $path | ForEach-Object { $_.Name } | Sort-Object) } else { @() }
}
function Machine() {
  $keys = @('HKLM:\Software', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall',
    'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall')
  $folders = @($env:ProgramFiles, ${env:ProgramFiles(x86)}, $env:ProgramData)
  (@($keys | ForEach-Object { "$_ :: " + ((Names $_) -join '|') }) + @($folders | ForEach-Object { "$_ :: " + ((Dirs $_) -join '|') })) -join "`n"
}
function DataState([string]$dir) {
  (@(Get-ChildItem -Force -Recurse -File -LiteralPath $dir | Sort-Object FullName |
      ForEach-Object { $_.FullName + ' ' + (Get-FileHash -Algorithm SHA256 -LiteralPath $_.FullName).Hash })) -join "`n"
}

if (-not (Test-Path -LiteralPath $Installer)) { Fail "no installer at $Installer" }
$hkcu = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
$machineBefore = Machine
$userBefore = Names $hkcu

$data = Join-Path $env:APPDATA 'Cortex'
New-Item -ItemType Directory -Force -Path $data | Out-Null
Set-Content -NoNewline -LiteralPath (Join-Path $data 'fixture-t30.txt') -Value 'Cortex data fixture (T30a install check)'
$dataBefore = DataState $data

$p = Start-Process -FilePath $Installer -ArgumentList '/S' -Wait -PassThru
if ($p.ExitCode -ne 0) { Fail "the silent install exited $($p.ExitCode)" }
$new = @(Names $hkcu | Where-Object { $userBefore -notcontains $_ })
if ($new.Count -ne 1) { Fail "expected one new per-user uninstall entry, found $($new.Count)" }
$entry = Get-ItemProperty -LiteralPath (Join-Path $hkcu $new[0])
$uninstaller = ($entry.UninstallString -replace '^\s*"([^"]+)".*$', '$1')
$dir = Split-Path -Parent $uninstaller
$local = [IO.Path]::GetFullPath($env:LOCALAPPDATA).TrimEnd('\') + '\'
if (-not ([IO.Path]::GetFullPath($dir) + '\').StartsWith($local, [StringComparison]::OrdinalIgnoreCase)) { Fail "installed in $dir, not under %LOCALAPPDATA%" }
if (-not (Test-Path -LiteralPath $uninstaller)) { Fail "no uninstaller at $uninstaller" }
if (@(Get-ChildItem -LiteralPath $dir -Filter '*.exe' | Where-Object { $_.FullName -ne $uninstaller }).Count -lt 1) { Fail "no program in $dir" }
if ((Machine) -ne $machineBefore) { Fail 'the install changed HKLM or Program Files / ProgramData' }
$running = @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($dir, [StringComparison]::OrdinalIgnoreCase) })
if ($running.Count -gt 0) { Fail 'the silent install started Cortex' }
if ((DataState $data) -ne $dataBefore) { Fail 'the install changed %APPDATA%\Cortex' }
Write-Output "install check: per-user install in $dir (HKCU entry $($new[0])); HKLM and Program Files untouched"

# The NSIS uninstaller copies itself to %TEMP% and returns at once: wait for the folder and the entry to go.
$u = Start-Process -FilePath $uninstaller -ArgumentList '/S' -Wait -PassThru
if ($u.ExitCode -ne 0) { Fail "the silent uninstall exited $($u.ExitCode)" }
$deadline = (Get-Date).AddSeconds(120)
while ((Test-Path -LiteralPath $uninstaller) -or (Test-Path -LiteralPath (Join-Path $hkcu $new[0]))) {
  if ((Get-Date) -gt $deadline) { Fail 'the uninstall did not finish in 120 s' }
  Start-Sleep -Milliseconds 500
}
if ((Machine) -ne $machineBefore) { Fail 'the uninstall changed HKLM or Program Files / ProgramData' }
if (-not (Test-Path -LiteralPath $data)) { Fail 'the uninstall removed %APPDATA%\Cortex' }
if ((DataState $data) -ne $dataBefore) { Fail 'the uninstall changed %APPDATA%\Cortex' }
Write-Output 'install check: silent uninstall done; %APPDATA%\Cortex untouched'
Write-Output 'install check: ok'
