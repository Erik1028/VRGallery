# Installs, updates, breaks and uninstalls dist\VRGallerySetup.exe in a throw-away folder.
# Shortcuts and Settings > Apps are left alone (--no-shortcuts --no-register), so the copy
# you use is not touched. About half a minute.
#
# -Full also does one install the way a person gets it, with shortcuts and the line in
# Settings > Apps. Shortcuts that were there are put back afterwards; it refuses to run
# where VR Gallery is already registered as installed.
param([switch]$Full)
$ErrorActionPreference = "Stop"
$key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\VRGallery"
if ($Full -and (Test-Path $key)) { Write-Host "VR Gallery is installed here: run this without -Full"; exit 1 }
$root = Split-Path $PSScriptRoot
$setup = Join-Path $root "dist\VRGallerySetup.exe"
$box = Join-Path ([IO.Path]::GetTempPath()) ("vrg-setup-test-" + $PID)
$dir = Join-Path $box "VRGallery"
$script:bad = 0

function Check($what, $ok) {
    Write-Host ("{0}  {1}" -f $(if ($ok) { "ok  " } else { "FAIL" }), $what)
    if (-not $ok) { $script:bad++ }
}
function Run($exe, $opts) {
    $p = Start-Process $exe -ArgumentList $opts -PassThru
    if (-not $p.WaitForExit(90000)) { $p.Kill(); return -1 }
    return $p.ExitCode
}
$q = "--quiet --no-shortcuts --no-register"
New-Item -ItemType Directory -Force $box | Out-Null
try {
    # a clean install carries exactly what build.ps1 made, plus the uninstaller
    $code = Run $setup "$q --dir `"$dir`""
    $src = Join-Path $root "dist\VRGallery"
    $want = (Get-ChildItem $src -Recurse -File | ForEach-Object { $_.FullName.Substring($src.Length) + "|" + $_.Length } | Sort-Object) -join "`n"
    $got = (Get-ChildItem $dir -Recurse -File | Where-Object Name -ne "Uninstall VR Gallery.exe" | ForEach-Object { $_.FullName.Substring($dir.Length) + "|" + $_.Length } | Sort-Object) -join "`n"
    Check "installs, exit code 0" ($code -eq 0)
    Check "every file is there, same names and sizes" ($want -eq $got -and $want.Length -gt 1000)
    Check "the uninstaller is there" (Test-Path "$dir\Uninstall VR Gallery.exe")
    Check "no working folders left behind" (-not (Get-ChildItem $dir -Force | Where-Object { $_.Name -like ".new-*" -or $_.Name -like ".old-*" }))

    # the installed app starts: its window picture, on an empty library of its own
    $p = Start-Process "$dir\VRGallery.exe" -ArgumentList "--data-dir `"$box\lib`" --no-index --shot `"$box\app.png`" --page home --wait 1500" -PassThru
    $done = $p.WaitForExit(60000)
    Check "the installed app starts and draws itself" ($done -and (Test-Path "$box\app.png"))

    # an update replaces a stale app, keeps a file of yours, and drops the old .cmd uninstaller
    Set-Content "$dir\mine.txt" "keep me"
    Set-Content "$dir\Uninstall VR Gallery.cmd" "old"
    Set-Content "$dir\_internal\stale.dll" "from an older version"
    $code = Run $setup "$q --dir `"$dir`""
    Check "updates over itself" ($code -eq 0 -and (Test-Path "$dir\VRGallery.exe"))
    Check "nothing of the old version stays" (-not (Test-Path "$dir\_internal\stale.dll") -and -not (Test-Path "$dir\Uninstall VR Gallery.cmd"))
    Check "a file it did not put there is left alone" (Test-Path "$dir\mine.txt")

    # a file held open: the update fails, and the old version is whole again
    $held = [IO.File]::Open("$dir\_internal\base_library.zip", "Open", "Read", "None")
    $code = Run $setup "$q --dir `"$dir`""
    $held.Close()
    $n = (Get-ChildItem "$dir\_internal" -Recurse -File).Count
    Check "a locked file makes the update fail" ($code -eq 1)
    Check "...and leaves the installed version complete" ((Test-Path "$dir\VRGallery.exe") -and $n -eq (Get-ChildItem "$src\_internal" -Recurse -File).Count)

    # the photo library's folder is refused
    $lib = Join-Path $box "library"
    New-Item -ItemType Directory $lib | Out-Null
    Set-Content "$lib\vrgallery.db" "precious"
    $code = Run $setup "$q --dir `"$lib`""
    Check "a library folder is refused and untouched" ($code -eq 1 -and (Get-ChildItem $lib).Count -eq 1)
    $code = Run $setup "$q --dir `"$env:LOCALAPPDATA\VRGallery`""
    Check "so is this PC's own library folder" ($code -eq 1 -and -not (Test-Path "$env:LOCALAPPDATA\VRGallery\VRGallery.exe"))

    # uninstall: it goes on from a temp copy, so wait for the folder rather than the process
    Run "$dir\Uninstall VR Gallery.exe" $q | Out-Null
    for ($i = 0; $i -lt 60 -and (Test-Path "$dir\Uninstall VR Gallery.exe"); $i++) { Start-Sleep -Milliseconds 250 }
    Check "uninstalls everything it installed" (-not (Test-Path "$dir\VRGallery.exe") -and -not (Test-Path "$dir\_internal") -and -not (Test-Path "$dir\Uninstall VR Gallery.exe"))
    Check "...and keeps the folder, because your file is in it" (Test-Path "$dir\mine.txt")

    if ($Full) {
        $links = "Desktop", "Programs" | ForEach-Object { Join-Path ([Environment]::GetFolderPath($_)) "VR Gallery.lnk" }
        $kept = @{}
        foreach ($l in $links) { if (Test-Path $l) { $kept[$l] = [IO.File]::ReadAllBytes($l) } }
        $real = Join-Path $box "Real one"
        try {
            $code = Run $setup "--quiet --dir `"$real`""
            $ws = New-Object -ComObject WScript.Shell
            $to = @($links | Where-Object { Test-Path $_ } | ForEach-Object { $ws.CreateShortcut($_).TargetPath })
            # short and long spellings of the temp folder are the same place
            $exe = (Get-Item "$real\VRGallery.exe").FullName
            Check "full install: both shortcuts open it" ($code -eq 0 -and $to.Count -eq 2 -and -not ($to | Where-Object { (Get-Item $_).FullName -ne $exe }))
            $k = Get-ItemProperty $key
            $ver = (Get-Item $setup).VersionInfo.FileVersion -replace "\.0$", ""
            Check "full install: Settings > Apps has it, version $ver" ($k.DisplayName -eq "VR Gallery" -and $k.DisplayVersion -eq $ver -and $k.EstimatedSize -gt 50000)
            Check "full install: its uninstall command is a real file" (Test-Path $k.UninstallString.Trim('"'))
            Run $k.UninstallString.Trim('"') "--quiet" | Out-Null
            for ($i = 0; $i -lt 60 -and (Test-Path $real); $i++) { Start-Sleep -Milliseconds 250 }
            Check "full uninstall: folder, shortcuts and the Apps line are gone" (-not (Test-Path $real) -and -not (Test-Path $key) -and -not ($links | Where-Object { Test-Path $_ }))
        }
        finally {
            foreach ($l in $kept.Keys) { [IO.File]::WriteAllBytes($l, $kept[$l]) }
        }
    }
}
finally {
    Remove-Item $box -Recurse -Force -ErrorAction SilentlyContinue
    Get-ChildItem ([IO.Path]::GetTempPath()) -Filter "VRGallery-uninstall-*.exe" -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
}
if ($script:bad) { Write-Host "$($script:bad) failed"; exit 1 }
Write-Host "all good"
exit 0
