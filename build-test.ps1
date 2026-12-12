# 打开 GPUI Gallery、Fluxent 声明式 Gallery、WinUI Gallery 与 Windows Community Toolkit Gallery，便于对照。
# 任一程序打开失败（文件不存在或启动异常）都不报错。
# 用法:
#   .\build-test.ps1

$ErrorActionPreference = "Stop"
$root = $PSScriptRoot

$gpui = Join-Path $root "target\debug\fluent-gpui-gallery.exe"
$flux = Join-Path $root "vendor\fluxent\build\mingw\x86_64\release\fluxent_gallery_decl.exe"
$winui = Join-Path $root "vendor\microsoft-ui-xaml\BuildOutput\WinUIGallery\WinUIGallery.exe"
$toolkit = Join-Path $root "vendor\community-toolkit-windows\tooling\ProjectHeads\AllComponents\Wasdk\bin\x64\Debug\net10.0-windows10.0.26100.0\win-x64\CommunityToolkit.App.Wasdk.exe"

# 松散布局只生成了 SourceAssets 目录，示例 markdown / xaml / 源码不在里面，页面会报找不到文件。
function Copy-AppxSourceAssets([string]$LayoutDir) {
    $recipe = Join-Path $LayoutDir "CommunityToolkit.App.Wasdk.build.appxrecipe"
    if (-not (Test-Path -LiteralPath $recipe)) {
        return
    }
    [xml]$xml = Get-Content -LiteralPath $recipe -Raw
    $nsmgr = New-Object System.Xml.XmlNamespaceManager($xml.NameTable)
    $nsmgr.AddNamespace("msb", "http://schemas.microsoft.com/developer/msbuild/2003")
    foreach ($node in $xml.SelectNodes("//msb:AppxPackagedFile", $nsmgr)) {
        $packagePath = $node.PackagePath
        if ([string]::IsNullOrWhiteSpace($packagePath)) {
            continue
        }
        $packagePath = ($packagePath -replace '/', '\')
        if (-not $packagePath.StartsWith("SourceAssets\")) {
            continue
        }
        $source = $node.Include
        if ([string]::IsNullOrWhiteSpace($source) -or -not (Test-Path -LiteralPath $source)) {
            continue
        }
        $dest = Join-Path $LayoutDir $packagePath
        $destDir = Split-Path -Parent $dest
        if (-not (Test-Path -LiteralPath $destDir)) {
            New-Item -ItemType Directory -Force -Path $destDir | Out-Null
        }
        $sourceInfo = Get-Item -LiteralPath $source
        $destInfo = Get-Item -LiteralPath $dest -ErrorAction SilentlyContinue
        if ($destInfo -and $destInfo.LastWriteTimeUtc -ge $sourceInfo.LastWriteTimeUtc -and $destInfo.Length -eq $sourceInfo.Length) {
            continue
        }
        Copy-Item -LiteralPath $source -Destination $dest -Force
    }
}

Write-Host "已打开:"
foreach ($item in @(
        @{ Name = "fluent-gpui-gallery"; Exe = $gpui },
        @{ Name = "fluxent_gallery_decl"; Exe = $flux },
        @{ Name = "WinUIGallery"; Exe = $winui },
        @{
            Name        = "CommunityToolkit.App.Wasdk"
            Exe         = $toolkit
            # 直接启动 exe 没有包身份，XAML 会以 0x80073D54 崩溃。先登记松散布局，再按应用标识激活。
            PackageName = "CommunityToolkit.Samples.WinAppSdk"
        }
    )) {
    $exe = $item.Exe
    try {
        if (-not (Test-Path -LiteralPath $exe)) {
            continue
        }
        Stop-Process -Name $item.Name -Force -ErrorAction SilentlyContinue
        if ($item.PackageName) {
            $layout = Split-Path -Parent $exe
            Copy-AppxSourceAssets $layout
            $manifest = Join-Path $layout "AppxManifest.xml"
            if (Test-Path -LiteralPath $manifest) {
                try {
                    Add-AppxPackage -Register $manifest -ForceUpdateFromAnyVersion -ErrorAction Stop
                } catch {
                    # 已登记或登记失败时仍尝试按应用标识启动
                }
            }
            $pkg = Get-AppxPackage -Name $item.PackageName
            if (-not $pkg) {
                continue
            }
            Start-Process -FilePath "explorer.exe" -ArgumentList "shell:AppsFolder\$($pkg.PackageFamilyName)!App" -ErrorAction Stop
        } else {
            Start-Process -FilePath $exe -WorkingDirectory (Split-Path -Parent $exe) -ErrorAction Stop
        }
        Write-Host "  $exe"
    } catch {
        # 打开失败不报错
    }
}
