[CmdletBinding()]
param([switch]$Portable)

$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
    if (!(Test-Path -LiteralPath 'tinyasr\Cargo.toml') -or !(Test-Path -LiteralPath 'tinyasr\models\tinylid.bin.gz')) {
        git submodule update --init --depth 1 -- tinyasr
        if ($LASTEXITCODE -ne 0) { throw 'Could not fetch the pinned TinyASR submodule. Use a Git clone with submodules enabled.' }
    }
    cargo build --locked --release
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed' }
    $executable = Join-Path $PSScriptRoot 'SwarLipi.exe'
    Copy-Item -LiteralPath 'target\release\swarlipi.exe' -Destination $executable -Force
    $check = Start-Process -FilePath $executable -ArgumentList '--smoke-test' -Wait -PassThru -WindowStyle Hidden
    if ($check.ExitCode -ne 0) { throw "SwarLipi startup check failed with code $($check.ExitCode)" }
    Write-Output "Ready at $executable"
    if ($Portable) {
        $folder = Join-Path $PSScriptRoot 'dist\SwarLipi'
        $models = Join-Path $folder 'models'
        New-Item -ItemType Directory -Path $models -Force | Out-Null
        Copy-Item -LiteralPath $executable -Destination $folder -Force
        Copy-Item -LiteralPath 'tinyasr\LICENSE' -Destination (Join-Path $folder 'TinyASR-LICENSE.txt') -Force
        Copy-Item -LiteralPath 'tinyasr\README.md' -Destination (Join-Path $folder 'TinyASR-README.md') -Force
        Copy-Item -LiteralPath 'README.md' -Destination $folder -Force
        Copy-Item -Path 'tinyasr\models\*.gz' -Destination $models -Force
        Write-Output "Portable folder ready at $folder"
    }
}
finally {
    Pop-Location
}
