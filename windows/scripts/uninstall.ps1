#Requires -Version 5.1
#Requires -RunAsAdministrator
# Never touch user profiles, learning files, or other input methods.
[CmdletBinding()]
param()
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT' -or -not [Environment]::Is64BitProcess -or $env:PROCESSOR_ARCHITECTURE -ne 'AMD64') {
    throw 'Use 64-bit PowerShell on Windows x64.'
}

$root = Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'hoho type'
$manifest = Join-Path $root 'installed.json'
$server = Join-Path $root 'hoho_type.dll'
$class = 'HKLM:\SOFTWARE\Classes\CLSID\{B8209D32-18B9-44FB-9D8A-91F34BAF0383}'
if (-not (Test-Path -LiteralPath $root)) {
    if (Test-Path -LiteralPath $class) { throw 'The registered installation is missing. Restore it before uninstalling.' }
    Write-Host 'HoHo Type is not installed.'
    return
}
foreach ($path in @($root, (Join-Path $root 'dict'), $manifest)) {
    if ((Test-Path -LiteralPath $path) -and ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Refusing to follow a linked installation: $path"
    }
}
$hashes = Get-Content -Raw -LiteralPath $manifest -Encoding UTF8 | ConvertFrom-Json
$files = @($hashes.PSObject.Properties.Name)
if ($files -notcontains 'hoho_type.dll' -or $files -notcontains 'uninstall.ps1') {
    throw 'Unrecognized installation manifest.'
}
# Check every path before unregistering. A retry may find files already removed.
foreach ($name in $files) {
    if ($name -notmatch '\A(?:hoho_type\.dll|(?:uninstall|settings|smoke)\.ps1|notices\.json|dict\\[a-z0-9_-]+\.(?:dict|conn))\z') {
        throw 'Unrecognized installation manifest entry.'
    }
    $path = Join-Path $root $name
    if (Test-Path -LiteralPath $path) {
        if (((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $hashes.$name) {
            throw "Installed file changed. Restore it before uninstalling: $name"
        }
    }
}
if (Test-Path -LiteralPath $class) {
    $registered = (Get-Item -LiteralPath "$class\InprocServer32").GetValue('')
    if ($registered -ne $server -or -not [IO.File]::Exists($server)) {
        throw 'This registration does not point to the installed HoHo Type DLL.'
    }
    $regsvr = Join-Path ([Environment]::SystemDirectory) 'regsvr32.exe'
    $result = Start-Process -FilePath $regsvr -ArgumentList "/u /s `"$server`"" -Wait -PassThru
    if ($result.ExitCode -ne 0 -or (Test-Path -LiteralPath $class)) {
        throw "TSF removal failed (regsvr32 exit code $($result.ExitCode)). No files were removed."
    }
}
# Delete the DLL first. If Windows still has it loaded, keep the manifest
# and the uninstall script together so the user can retry after signing out.
try {
    [IO.File]::Delete($server)
    foreach ($name in $files) {
        if ($name -notin @('hoho_type.dll', 'uninstall.ps1')) {
            [IO.File]::Delete((Join-Path $root $name))
        }
    }
    [IO.File]::Delete((Join-Path $root 'uninstall.ps1'))
    [IO.File]::Delete($manifest)
} catch {
    throw 'Registration removed. Close apps using HoHo Type, sign out if necessary, then run uninstall.ps1 again.'
}
foreach ($path in @((Join-Path $root 'dict'), $root)) {
    if ([IO.Directory]::Exists($path) -and -not (Get-ChildItem -LiteralPath $path -Force)) {
        [IO.Directory]::Delete($path, $false)
    }
}
Write-Host 'Removed HoHo Type. User settings and learning data were preserved.'
