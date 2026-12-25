# Tries `install.ps1` with a folder of archives: tools/test-install.ps1 all pwsh
param([string] $all, [string] $shell)
$ErrorActionPreference = 'Stop'
$script = Join-Path $PSScriptRoot 'install.ps1'
$work = Join-Path ([IO.Path]::GetTempPath()) "try-$([Guid]::NewGuid())"
New-Item -ItemType Directory $work | Out-Null
$env:MOSAIC_FROM = $all
$env:LOCALAPPDATA = $work

function Wants([string] $text, [bool] $fails = $false) {
    # What another program writes as an error would end this one in Windows PowerShell.
    $ErrorActionPreference = 'Continue'
    # In a process of its own, as `irm … | iex` runs it.
    $said = (& $shell -NoProfile -ExecutionPolicy Bypass -Command "Get-Content -Raw '$script' | Invoke-Expression" 2>&1 | Out-String) -replace '\s+', ' '
    Write-Host "$said`n-> $LASTEXITCODE`n"
    if (-not $said.Contains($text)) { throw "that doesn't say '$text'" }
    if ($fails -ne ($LASTEXITCODE -ne 0)) { throw "it ended with $LASTEXITCODE" }
}

$path = [Environment]::GetEnvironmentVariable('Path', 'User')
try {
    Wants 'Installed mosaic '
    Wants 'Replaced mosaic '
    $bin = Join-Path $work 'Programs\mosaic'
    if ("$(Get-ChildItem $bin -Name)" -ne 'lib mosaic.exe') { throw "there is more than the command: $(Get-ChildItem $bin -Name)" }
    $new = [Environment]::GetEnvironmentVariable('Path', 'User') -split ';'
    if (@($new | Where-Object { $_ -eq $bin }).Count -ne 1) { throw "the folder isn't in the Path once: $new" }
} finally {
    [Environment]::SetEnvironmentVariable('Path', $path, 'User')
}
Set-Location $work
& "$bin\mosaic.exe" new hello
& "$bin\mosaic.exe" check hello
if ($LASTEXITCODE -ne 0) { throw 'the new project has problems' }
# Linked with what came along. Nothing builds it from the source, because Rust can't be found.
$all_places = $env:Path
$env:Path = ($all_places -split ';' | Where-Object { -not ($_ -and (Test-Path (Join-Path $_ 'cargo.exe'))) }) -join ';'
foreach ($target in 'terminal', 'windows') {
    & "$bin\mosaic.exe" build hello --target $target --out "in-$target"
    if ($LASTEXITCODE -ne 0) { throw "there is no program for $target" }
}
# One with the renderer for graphics cards, which is a library of its own.
@('renderer = "gpu"') + (Get-Content hello\mosaic.toml) | Set-Content hello\mosaic.toml
& "$bin\mosaic.exe" build hello --target windows --out in-windows-with-renderer
if ($LASTEXITCODE -ne 0) { throw 'there is no program with the renderer for graphics cards' }
$env:Path = $all_places

$env:MOSAIC_BIN = Join-Path $work 'other'
New-Item -ItemType Directory $env:MOSAIC_BIN | Out-Null
Copy-Item "$env:SystemRoot\System32\where.exe" (Join-Path $env:MOSAIC_BIN 'mosaic.exe')
Wants 'is another program' $true
$env:MOSAIC_BIN = Join-Path $work 'new'
$env:MOSAIC_FROM = Join-Path $work 'damaged'
Copy-Item $all $env:MOSAIC_FROM -Recurse
Add-Content (Join-Path $env:MOSAIC_FROM 'mosaic-windows-x64.zip') 'more'
Wants "isn't the file that it should be" $true
Remove-Item (Join-Path $env:MOSAIC_FROM 'SHA256SUMS')
Wants 'has no SHA256SUMS' $true
if (Test-Path $env:MOSAIC_BIN) { throw 'something was written' }
Remove-Item Env:MOSAIC_BIN
Set-Location $PSScriptRoot
Remove-Item $work -Recurse -Force
Write-Host 'install.ps1 works'
# The last command had to fail.
exit 0
