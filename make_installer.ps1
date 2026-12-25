# Package dist\VRGallery (run build.ps1 first) into what a release carries:
#   dist\VRGallerySetup.exe    the installer, one file (installer\Setup.cs with the app zipped inside)
#   dist\VRGallery-Setup.zip   the same app as a folder, for running it without installing
# Setup.cs is compiled with the C# compiler inside Windows, so this needs nothing extra.
$ErrorActionPreference = "Stop"
$root = $PSScriptRoot
$name = "VRGallery"
$dist = Join-Path $root "dist\$name"
if (-not (Test-Path (Join-Path $dist "$name.exe"))) {
    Write-Host "dist\$name\$name.exe not found - run build.ps1 first."
    exit 1
}
$csc = Join-Path $env:WINDIR "Microsoft.NET\Framework64\v4.0.30319\csc.exe"
$src = Join-Path $root "installer"
$work = Join-Path $root "dist\_setup"
if (Test-Path $work) { Remove-Item $work -Recurse -Force }
New-Item -ItemType Directory -Force $work | Out-Null

# the version the app itself says it is
$ver = [regex]::Match((Get-Content (Join-Path $root "vrgallery\paths.py") -Raw), 'APP_VERSION = "(\d+\.\d+\.\d+)"').Groups[1].Value
if (-not $ver) { Write-Host "no APP_VERSION in vrgallery\paths.py"; exit 1 }
@"
using System.Reflection;
[assembly: AssemblyTitle("VR Gallery Setup")]
[assembly: AssemblyProduct("VR Gallery")]
[assembly: AssemblyDescription("VR Gallery installer")]
[assembly: AssemblyVersion("$ver.0")]
[assembly: AssemblyFileVersion("$ver.0")]
"@ | Out-File (Join-Path $work "Version.cs") -Encoding utf8

function Compile($out, $extra) {
    & $csc /nologo /optimize+ /target:winexe /platform:anycpu "/out:$out" `
        "/win32manifest:$src\Setup.manifest" "/win32icon:$root\assets\VRGallery.ico" `
        "/resource:$root\assets\VRGallery-mark.png,logo.png" "/resource:$root\assets\VRGallery.ico,app.ico" $extra `
        /r:System.dll /r:System.Core.dll /r:Microsoft.CSharp.dll /r:System.Drawing.dll /r:System.Windows.Forms.dll `
        /r:System.IO.Compression.dll "$src\Setup.cs" "$work\Version.cs"
    if ($LASTEXITCODE -ne 0) { Write-Host "Setup.cs did not compile"; exit 1 }
}

# the uninstaller first (the same program without a payload): it goes inside the app folder
$app = Join-Path $work $name
Copy-Item $dist $app -Recurse
Compile (Join-Path $app "Uninstall VR Gallery.exe") @()

Add-Type -AssemblyName System.IO.Compression.FileSystem
$payload = Join-Path $work "payload.zip"
[IO.Compression.ZipFile]::CreateFromDirectory($app, $payload, [IO.Compression.CompressionLevel]::Optimal, $false)
$exe = Join-Path $root "dist\${name}Setup.exe"
Compile $exe @("/resource:$payload,payload.zip")

# the folder version: no installer in it, so no uninstaller either
$stage = Join-Path $work "zip"
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item $dist (Join-Path $stage $name) -Recurse
Copy-Item (Join-Path $src "Install VR Gallery.cmd") $stage
Copy-Item (Join-Path $src "README.txt") $stage
Copy-Item (Join-Path $src "Uninstall VR Gallery.cmd") (Join-Path $stage $name)
$zip = Join-Path $root "dist\$name-Setup.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zip -CompressionLevel Optimal
Remove-Item $work -Recurse -Force

foreach ($f in $exe, $zip) {
    $mb = [math]::Round((Get-Item $f).Length / 1MB, 1)
    Write-Host "OK: $f ($mb MB)"
}
exit 0
