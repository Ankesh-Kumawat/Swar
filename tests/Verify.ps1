[CmdletBinding()]
param([switch]$Speech,[switch]$UI)

$ErrorActionPreference='Stop'
Push-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
try {
    $options = @()
    if ($Speech) {
        New-Item -ItemType Directory -Path 'target\testdata' -Force | Out-Null
        $dir = (Resolve-Path 'target\testdata').Path
        $env:SWARLIPI_TEST_PCM = Join-Path $dir 'english.pcm'
        $env:SWARLIPI_HINDI_PCM = Join-Path $dir 'hindi.pcm'
        $wav = Join-Path $dir 'english.wav'
        Add-Type -AssemblyName System.Speech
        $voice = New-Object System.Speech.Synthesis.SpeechSynthesizer
        try {
            $voice.SetOutputToWaveFile($wav)
            $voice.Speak('Good morning. This is a simple test of live dictation. Please write these words correctly on my computer.')
        }
        finally { $voice.Dispose() }
        ffmpeg -v error -y -i $wav -ac 1 -ar 16000 -f s16le $env:SWARLIPI_TEST_PCM
        if ($LASTEXITCODE -ne 0) { throw 'Failed to create the English test speech' }
        python tests/hindi_fixture.py
        if ($LASTEXITCODE -ne 0) { throw 'Check the optional Piper test requirements in README.md' }
        $options = @('--include-ignored','--test-threads=1','--nocapture')
    }
    cargo test --locked --release -- @options
    if ($LASTEXITCODE -ne 0) { throw 'Native tests failed' }
    if ($UI) {
        python tests/ui.py
        if ($LASTEXITCODE -ne 0) { throw 'UI tests failed' }
    }
}
finally {
    Pop-Location
}
