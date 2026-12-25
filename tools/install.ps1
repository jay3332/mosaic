# Installs the command `mosaic` for Windows, or replaces it with the newest version:
#
#   irm https://raw.githubusercontent.com/jay3332/mosaic/main/tools/install.ps1 | iex
#
# It writes the command, `%LOCALAPPDATA%\Programs\mosaic\mosaic.exe`, with what it links native programs with in `lib` beside it, and adds this
# folder to the `Path` of the user. It needs no administrator.
#
#   $env:MOSAIC_BIN = "folder"    another folder for the command, which isn't added to `Path`
#   $env:MOSAIC_FROM = "place"    an address or a folder with the archives and SHA256SUMS, instead of the newest release

& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue' # it makes downloads many times slower
    $from = if ($env:MOSAIC_FROM) { $env:MOSAIC_FROM } else { 'https://github.com/jay3332/mosaic/releases/latest/download' }
    $bin = if ($env:MOSAIC_BIN) { $env:MOSAIC_BIN } else { Join-Path $env:LOCALAPPDATA 'Programs\mosaic' }
    $command = Join-Path $bin 'mosaic.exe'
    # Windows on Arm runs programs for x64.
    $archive = 'mosaic-windows-x64.zip'

    # Another program could have this name.
    $before = ''
    if (Test-Path $command) {
        $before = try { "$(& $command --version)" } catch { '' }
        if ($before -notmatch '^mosaic \d') {
            throw "mosaic is not installed: $command is another program. `$env:MOSAIC_BIN takes another folder"
        }
    }

    $work = Join-Path ([IO.Path]::GetTempPath()) "mosaic-$([Guid]::NewGuid())"
    New-Item -ItemType Directory $work | Out-Null
    try {
        Write-Host "Getting $archive from $from"
        foreach ($file in $archive, 'SHA256SUMS') {
            try {
                if ($from -match '^https?://') {
                    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
                    Invoke-WebRequest "$from/$file" -OutFile (Join-Path $work $file) -UseBasicParsing
                } else {
                    Copy-Item (Join-Path $from $file) $work
                }
            } catch {
                if ($env:MOSAIC_FROM) { throw "mosaic is not installed: $from has no $file, or it can't be reached" }
                throw "mosaic is not installed: $file can't be loaded. There may be no release yet. With Rust, this builds the command:`n  cargo install --git https://github.com/jay3332/mosaic mosaic_cli"
            }
        }
        $line = Get-Content (Join-Path $work 'SHA256SUMS') | Where-Object { ($_ -split '\s+\*?')[1] -eq $archive } | Select-Object -First 1
        if (-not $line) { throw "mosaic is not installed: SHA256SUMS has no line for $archive" }
        $wanted = ($line -split '\s+')[0]
        $given = (Get-FileHash (Join-Path $work $archive) -Algorithm SHA256).Hash
        if ($given -ne $wanted) { throw "mosaic is not installed: $archive isn't the file that it should be: its SHA-256 is $given, and not $wanted" }
        Write-Host 'Its checksum is right'

        Expand-Archive (Join-Path $work $archive) (Join-Path $work 'out')
        $new = Join-Path $work 'out\mosaic.exe'
        $now = "$(& $new --version)"
        if ($LASTEXITCODE -ne 0) { throw "mosaic is not installed: it doesn't start on this system" }

        New-Item -ItemType Directory $bin -Force | Out-Null
        # A program that runs can't be replaced, but it can get another name.
        $old = "$command.old"
        if (Test-Path $old) { Remove-Item $old -ErrorAction SilentlyContinue }
        if ($before) { Move-Item $command $old -Force }
        try {
            Copy-Item $new $command
        } catch {
            if ($before) { Move-Item $old $command -Force }
            throw
        }
        if ($before) { Remove-Item $old -ErrorAction SilentlyContinue }
        # Those of another version don't fit.
        $library = Join-Path $bin 'lib\mosaic'
        if (Test-Path $library) { Remove-Item $library -Recurse -Force }
        New-Item -ItemType Directory (Join-Path $bin 'lib') -Force | Out-Null
        Copy-Item (Join-Path $work 'out\lib\mosaic') $library -Recurse
        if ($before) { Write-Host "Replaced $before with $now in $command" } else { Write-Host "Installed $now as $command" }
    } finally {
        Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
    }

    $known = [Environment]::GetEnvironmentVariable('Path', 'User')
    if (-not $env:MOSAIC_BIN -and ($known -split ';') -notcontains $bin) {
        [Environment]::SetEnvironmentVariable('Path', (@($known, $bin) | Where-Object { $_ }) -join ';', 'User')
        $env:Path = "$env:Path;$bin"
        Write-Host "Added $bin to your Path. Programs that are open already see it when they start again"
    }
    Write-Host 'Begin with: mosaic new hello'
}
