# 打开 GPUI Gallery、Fluxent 声明式 Gallery 与 WinUI Gallery，便于对照。
# 任一程序打开失败（文件不存在或启动异常）都不报错。
# 用法:
#   .\build-test.ps1

$ErrorActionPreference = "Stop"
$root = $PSScriptRoot

$gpui = Join-Path $root "target\debug\fluent-gpui-gallery.exe"
$flux = Join-Path $root "vendor\fluxent\build\mingw\x86_64\release\fluxent_gallery_decl.exe"
$winui = Join-Path $root "vendor\microsoft-ui-xaml\BuildOutput\obj\amd64\Samples\WinUIGallery\WinUIGallery\net9.0-windows10.0.22621.0\win-x64\publish\WinUIGallery.exe"

Write-Host "已打开:"
foreach ($item in @(
        @{ Name = "fluent-gpui-gallery"; Exe = $gpui },
        @{ Name = "fluxent_gallery_decl"; Exe = $flux },
        @{ Name = "WinUIGallery"; Exe = $winui }
    )) {
    $exe = $item.Exe
    try {
        if (-not (Test-Path -LiteralPath $exe)) {
            continue
        }
        Stop-Process -Name $item.Name -Force -ErrorAction SilentlyContinue
        Start-Process -FilePath $exe -WorkingDirectory (Split-Path -Parent $exe) -ErrorAction Stop
        Write-Host "  $exe"
    } catch {
        # 打开失败不报错
    }
}
