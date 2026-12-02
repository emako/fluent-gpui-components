# Build the fluent-gpui-gallery binary from the workspace root.
# Usage:
#   .\build-gallery.ps1            # debug
#   .\build-gallery.ps1 -Release   # release (thin LTO)

param(
    [switch]$Release
)

$ErrorActionPreference = "Stop"
Push-Location $PSScriptRoot
try {
    $cargoArgs = @("build", "-p", "fluent-gpui-gallery")
    if ($Release) {
        $cargoArgs += "--release"
    }

    cargo @cargoArgs
    if ($LASTEXITCODE) { exit $LASTEXITCODE }

    $profile = if ($Release) { "release" } else { "debug" }
    $exe = Join-Path $PSScriptRoot "target\$profile\fluent-gpui-gallery.exe"
    Write-Host "Built $exe"
}
finally {
    Pop-Location
}
