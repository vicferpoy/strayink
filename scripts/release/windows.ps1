param([switch]$SmokeTest, [switch]$UpgradeTest)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$version = (cargo metadata --no-deps --locked --format-version 1 | ConvertFrom-Json).packages[0].version
$out = (New-Item target\packages -ItemType Directory -Force).FullName
$base = "$out\Strayink-v$version-windows-x64"
$wix = "$env:WIX\bin"
& "$wix\candle.exe" -nologo -arch x64 "-dVersion=$version" -out target\windows.wixobj scripts\release\windows.wxs
& "$wix\light.exe" -nologo -spdb -out "$base.msi" target\windows.wixobj
Copy-Item target\release\strayink.exe "$base.exe"
Copy-Item target\NOTICES.txt $out

# Install and remove the app only on a fresh hosted runner.
if (!$SmokeTest) { return }
function Invoke-Installer($action, $msi = "$base.msi") {
    $result = Start-Process msiexec.exe -ArgumentList "$action `"$msi`" /qn /norestart" -PassThru -Wait
    if ($result.ExitCode -ne 0) { throw "Windows Installer failed with code $($result.ExitCode)" }
}

$folder = "$env:LOCALAPPDATA\Programs\Strayink"
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'Strayink.lnk'
function Test-InstalledFiles {
    if (!(Test-Path $shortcut)) { throw 'Start menu shortcut is missing' }
    if ((Get-FileHash "$folder\strayink.exe").Hash -ne (Get-FileHash "$base.exe").Hash) { throw 'Installed binary differs' }
    if ((Get-FileHash "$folder\NOTICES.txt").Hash -ne (Get-FileHash "$out\NOTICES.txt").Hash) { throw 'Installed notices differ' }
}
if ($UpgradeTest) {
    Invoke-Installer /i (Resolve-Path target\previous.msi).Path
    if (!(Test-Path "$folder\strayink.exe")) { throw 'Previous installation is missing' }
    Invoke-Installer /i
    try { Test-InstalledFiles } finally { Invoke-Installer /x }
    if ((Test-Path $shortcut) -or (Test-Path $folder)) { throw 'Uninstall after upgrade left files behind' }
    Write-Host 'Upgrade from the previous release passed.'
}
Invoke-Installer /i
try {
    Test-InstalledFiles
    $app = Start-Process "$folder\strayink.exe" -PassThru
    try {
        $ready = $false
        for ($i = 0; $i -lt 30; $i++) {
            Start-Sleep -Seconds 1
            if ($app.HasExited) { throw "Strayink exited with code $($app.ExitCode)" }
            try { $page = Invoke-WebRequest http://127.0.0.1:7420/ -TimeoutSec 2 -NoProxy }
            catch { continue }
            if ($page.Content -match '<title>Strayink</title>') { $ready = $true; break }
        }
        if (!$ready) { throw 'Strayink did not serve the tablet page' }
    } finally {
        if (!$app.HasExited) { $app.Kill(); $app.WaitForExit() }
    }
} finally {
    Invoke-Installer /x
}
if ((Test-Path $shortcut) -or (Test-Path $folder)) { throw 'Uninstall left files behind' }
Write-Host 'Install, Start menu shortcut, file hashes, tablet page and uninstall passed.'
