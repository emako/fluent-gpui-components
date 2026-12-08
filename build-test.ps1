# 打开 GPUI Gallery 与 Fluxent 声明式 Gallery，便于对照。
# 用法:
#   .\build-test.ps1

$ErrorActionPreference = "Stop"
$root = $PSScriptRoot

$gpui = Join-Path $root "target\debug\fluent-gpui-gallery.exe"
$flux = Join-Path $root "vendor\fluxent\build\mingw\x86_64\release\fluxent_gallery_decl.exe"

foreach ($exe in @($gpui, $flux)) {
    if (-not (Test-Path -LiteralPath $exe)) {
        throw "找不到可执行文件: $exe"
    }
}

Stop-Process -Name "fluent-gpui-gallery" -Force -ErrorAction SilentlyContinue
Stop-Process -Name "fluxent_gallery_decl" -Force -ErrorAction SilentlyContinue

Start-Process -FilePath $gpui -WorkingDirectory (Split-Path -Parent $gpui)
Start-Process -FilePath $flux -WorkingDirectory (Split-Path -Parent $flux)

Write-Host "已打开:"
Write-Host "  $gpui"
Write-Host "  $flux"
