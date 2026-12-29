# Windows x64. Run from a normal interactive session with a working GPU.
[CmdletBinding()]
param(
    [string] $PackageSource,
    [ValidateRange(1, 6)][int] $Jobs = 2
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$output = Join-Path $root 'target\toolkit-parity'
$variables = @('TOOLKIT_TOOLS','TOOLKIT_FRAMES','TOOLKIT_CASES','TOOLKIT_PHASES','TOOLKIT_THEMES',
               'FLUENT_TOOLKIT_FRAMES','FLUENT_TOOLKIT_REPLAY','FLUENT_ACCEPTANCE_DIR')
$original = @{}
foreach ($key in $variables) {
    $original[$key] = [Environment]::GetEnvironmentVariable($key, 'Process')
}
function Invoke-ParityCommand {
    $program, $arguments = $args
    & $program @arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$program failed with exit code $LASTEXITCODE"
    }
}
function Invoke-GalleryEvidence {
    Invoke-ParityCommand cargo test --workspace --bin fluent-gpui-gallery -j $Jobs render_gallery_evidence '--' --ignored --nocapture
}
Push-Location -LiteralPath $root
try {
    foreach ($key in $variables) {
        [Environment]::SetEnvironmentVariable($key, $null, 'Process')
    }
    $vendor = 'vendor/community-toolkit-windows'
    $version = git -C $vendor rev-parse HEAD
    if ($version -ne '141e405ebd79545e9a8436c87a1069a01db355b1' -or
        !(Test-Path "$vendor/tooling/ProjectHeads/AllComponents/Wasdk/app.manifest")) {
        throw "Initialize the pinned Toolkit checkout with git submodule update --init --recursive $vendor"
    }
    Invoke-ParityCommand python -B -c "import numpy, PIL; from PIL import features; assert features.check('webp_anim')"
    New-Item -ItemType Directory -Force -Path $output | Out-Null
    Push-Location -LiteralPath "$PSScriptRoot\reference"
    try {
        $restore = @()
        if ($PackageSource) { $restore = @('--source', $PackageSource) }
        $common = @('Reference.csproj', '-p:Platform=x64', '-p:EnabledMultiTargets=wasdk')
        Invoke-ParityCommand dotnet restore @common @restore
        Invoke-ParityCommand dotnet build @common --no-restore "-m:$Jobs"
    } finally { Pop-Location }

    $env:TOOLKIT_TOOLS = $PSScriptRoot
    $env:TOOLKIT_FRAMES = Join-Path $output 'native'
    $exe = Join-Path $root 'target\toolkit-reference\bin\x64\Debug\net10.0-windows10.0.26100.0\win-x64\Reference.exe'
    foreach ($name in 'error.txt', 'complete.txt') {
        $path = Join-Path $env:TOOLKIT_FRAMES $name
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path }
    }
    $app = Start-Process -FilePath $exe -WorkingDirectory (Split-Path $exe) -WindowStyle Hidden -Wait -PassThru
    $errorPath = Join-Path $env:TOOLKIT_FRAMES 'error.txt'
    if (Test-Path -LiteralPath $errorPath) { throw (Get-Content -Raw -LiteralPath $errorPath) }
    if ($app.ExitCode -ne 0 -or !(Test-Path "$env:TOOLKIT_FRAMES\complete.txt")) {
        throw 'WinUI capture did not finish'
    }
    Get-Content "$env:TOOLKIT_FRAMES\complete.txt"
    $env:FLUENT_TOOLKIT_FRAMES = Join-Path $output 'gpui'
    Invoke-GalleryEvidence
    Remove-Item Env:\FLUENT_TOOLKIT_FRAMES
    $env:FLUENT_ACCEPTANCE_DIR = Join-Path $output 'replay'
    $env:FLUENT_TOOLKIT_REPLAY = '1'
    Invoke-GalleryEvidence
    Remove-Item Env:\FLUENT_TOOLKIT_REPLAY
    Invoke-ParityCommand python -B "$PSScriptRoot\baseline.py"
    Invoke-ParityCommand python -B "$PSScriptRoot\pack.py" --jobs $Jobs
} finally {
    foreach ($key in $variables) {
        [Environment]::SetEnvironmentVariable($key, $original[$key], 'Process')
    }
    Pop-Location
}
