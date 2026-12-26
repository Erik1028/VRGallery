# target\release\vrgallery.exe -> dist\VRGallerySetup.exe, the installer in one file (Setup.cs with the
# app zipped inside), and dist\VRGallery.exe, the same app to run without installing.
# Setup.cs is compiled with the C# compiler inside Windows, so this needs nothing extra.
param([string]$App = "target\release\vrgallery.exe", [string]$Out = "dist")
$ErrorActionPreference = "Stop"
$here = $PSScriptRoot
$root = Split-Path $here
Set-Location $root
if (-not (Test-Path $App)) { Write-Host "$App is not there: cargo build --release first"; exit 1 }
$ver = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "(\d+\.\d+\.\d+)').Groups[1].Value
$is = (Get-Item $App).VersionInfo.ProductVersion
if (-not $ver -or -not "$is".StartsWith($ver)) { Write-Host "Cargo.toml says $ver, the app says $is"; exit 1 }

New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$work = Join-Path $Out "_setup"
if (Test-Path $work) { Remove-Item $work -Recurse -Force }
$files = Join-Path $work "app"
New-Item -ItemType Directory -Force $files | Out-Null
@"
using System.Reflection;
[assembly: AssemblyTitle("VR Gallery Setup")]
[assembly: AssemblyProduct("VR Gallery")]
[assembly: AssemblyDescription("VR Gallery installer")]
[assembly: AssemblyVersion("$ver.0")]
[assembly: AssemblyFileVersion("$ver.0")]
"@ | Out-File (Join-Path $work "Version.cs") -Encoding utf8

$csc = Join-Path $env:WINDIR "Microsoft.NET\Framework64\v4.0.30319\csc.exe"
function Compile($exe, $extra) {
    & $csc /nologo /optimize+ /target:winexe /platform:anycpu "/out:$exe" `
        "/win32manifest:$here\Setup.manifest" "/win32icon:$root\app\icons\icon.ico" `
        "/resource:$(Split-Path $root)\assets\VRGallery-mark.png,logo.png" "/resource:$root\app\icons\icon.ico,app.ico" $extra `
        /r:System.dll /r:System.Core.dll /r:Microsoft.CSharp.dll /r:System.Drawing.dll /r:System.Windows.Forms.dll `
        /r:System.IO.Compression.dll "$here\Setup.cs" "$work\Version.cs"
    if ($LASTEXITCODE -ne 0) { Write-Host "Setup.cs did not compile"; exit 1 }
}

# the uninstaller first (the same program without a payload): it goes in with the app
Copy-Item $App (Join-Path $files "VRGallery.exe")
Compile (Join-Path $files "Uninstall VR Gallery.exe") @()
Add-Type -AssemblyName System.IO.Compression.FileSystem
$payload = Join-Path $work "payload.zip"
[IO.Compression.ZipFile]::CreateFromDirectory($files, $payload, [IO.Compression.CompressionLevel]::Optimal, $false)
Compile (Join-Path $Out "VRGallerySetup.exe") @("/resource:$payload,payload.zip")
Copy-Item $App (Join-Path $Out "VRGallery.exe") -Force
Remove-Item $work -Recurse -Force
foreach ($f in "VRGallerySetup.exe", "VRGallery.exe") {
    Write-Host ("OK: {0} ({1:N1} MB)" -f $f, ((Get-Item (Join-Path $Out $f)).Length / 1MB))
}
exit 0
