# Capture the additional controls without rebuilding the historical baseline.
[CmdletBinding()]
param([int]$Jobs = 3)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$frames = Join-Path $root 'target\extra-controls'
$original = @{}
$variables = 'TOOLKIT_CASES','TOOLKIT_THEMES','TOOLKIT_PHASES','TOOLKIT_TOOLS','TOOLKIT_FRAMES',
             'FLUENT_EXTRA_CONTROLS','FLUENT_TOOLKIT_FRAMES',
             'FLUENT_ACCEPTANCE_DIR','FLUENT_TOOLKIT_REPLAY','FLUENT_REPLAY_THEME'
function Invoke-ControlTest {
    $program, $arguments = $args
    & $program @arguments
    if ($LASTEXITCODE -ne 0) { throw "$program exited with $LASTEXITCODE" }
}
function Invoke-GalleryCapture {
    Invoke-ControlTest cargo test --workspace --bin fluent-gpui-gallery -j $Jobs render_gallery_evidence '--' --ignored --nocapture
}
Push-Location $root
try {
    foreach ($key in $variables) {
        $original[$key] = [Environment]::GetEnvironmentVariable($key, 'Process')
        [Environment]::SetEnvironmentVariable($key, $null, 'Process')
    }
    Invoke-ControlTest python -B -c "import numpy; from PIL import features; assert features.check('webp_anim')"
    Push-Location "$PSScriptRoot\reference"
    try {
        Invoke-ControlTest dotnet build Reference.csproj -p:Platform=x64 -p:EnabledMultiTargets=wasdk "-m:$Jobs"
    } finally { Pop-Location }
    $env:FLUENT_EXTRA_CONTROLS = '1'
    $env:TOOLKIT_TOOLS = $PSScriptRoot
    $env:TOOLKIT_FRAMES = Join-Path $frames 'native'
    foreach ($file in 'complete.txt','error.txt') {
        $path = Join-Path $env:TOOLKIT_FRAMES $file
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path }
    }
    $exe = Join-Path $root 'target\toolkit-reference\bin\x64\Debug\net10.0-windows10.0.26100.0\win-x64\Reference.exe'
    $reference = Start-Process -FilePath $exe -WorkingDirectory (Split-Path $exe) -WindowStyle Hidden -Wait -PassThru
    if (Test-Path "$env:TOOLKIT_FRAMES\error.txt") { throw (Get-Content -Raw "$env:TOOLKIT_FRAMES\error.txt") }
    if ($reference.ExitCode -ne 0 -or !(Test-Path "$env:TOOLKIT_FRAMES\complete.txt")) { throw 'Reference failed' }
    $env:FLUENT_TOOLKIT_FRAMES = Join-Path $frames 'gpui'
    Invoke-GalleryCapture
    Remove-Item Env:\FLUENT_TOOLKIT_FRAMES
    $env:FLUENT_TOOLKIT_REPLAY = '1'
    foreach ($mode in 'light','dark') {
        $env:FLUENT_REPLAY_THEME = $mode
        $dir = if ($mode -eq 'dark') { 'replay-dark' } else { 'replay' }
        $env:FLUENT_ACCEPTANCE_DIR = Join-Path $frames $dir
        Invoke-GalleryCapture
    }
    Invoke-ControlTest python -B "$PSScriptRoot\extra.py"
} finally {
    foreach ($key in $original.Keys) {
        [Environment]::SetEnvironmentVariable($key, $original[$key], 'Process')
    }
    Pop-Location
}
