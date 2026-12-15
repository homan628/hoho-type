#Requires -Version 5.1
#Requires -RunAsAdministrator
# Run from the extracted, trusted x64 package. Existing installs are never overwritten.
[CmdletBinding()]
param()
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT' -or -not [Environment]::Is64BitProcess -or $env:PROCESSOR_ARCHITECTURE -ne 'AMD64') {
    throw 'Use 64-bit PowerShell on Windows x64.'
}

$root = Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'hoho type'
$class = 'HKLM:\SOFTWARE\Classes\CLSID\{B8209D32-18B9-44FB-9D8A-91F34BAF0383}'
if ((Test-Path -LiteralPath $root) -or (Test-Path -LiteralPath $class)) {
    throw 'An installation already exists. Run its uninstall.ps1 before installing this build.'
}

$files = @('hoho_type.dll', 'settings.ps1', 'uninstall.ps1', 'smoke.ps1', 'notices.json')
$dicts = @(
    'cangjie.dict', 'emoji.dict', 'en2ja.dict', 'en2zh.dict', 'english.dict',
    'input-assist.dict', 'ja2en.dict', 'ja2zh.dict', 'japanese.conn', 'japanese.dict',
    'jyutping.dict', 'languages.dict', 'next.dict', 'pinyin.dict', 'postal.dict', 'quick.dict',
    's2t.dict', 't2hk.dict', 't2s.dict', 'zh2en.dict', 'zh2ja.dict'
)
$files += @($dicts | ForEach-Object { "dict\$_" })
$hashes = [ordered]@{}
foreach ($name in $files) {
    $source = Join-Path $PSScriptRoot $name
    $file = Get-Item -LiteralPath $source -Force
    if ($file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $file.Length -eq 0) {
        throw "Invalid package file: $name"
    }
    $hashes[$name] = (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash
}

$manifest = Join-Path $root 'installed.json'
$server = Join-Path $root 'hoho_type.dll'
$regsvr = Join-Path ([Environment]::SystemDirectory) 'regsvr32.exe'
New-Item -ItemType Directory -Path $root | Out-Null
try {
    New-Item -ItemType Directory -Path (Join-Path $root 'dict') | Out-Null
    foreach ($name in $files) {
        $target = Join-Path $root $name
        [IO.File]::Copy((Join-Path $PSScriptRoot $name), $target, $false)
        if ((Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash -ne $hashes[$name]) {
            throw "Copy did not verify: $name"
        }
    }
    $hashes | ConvertTo-Json | Set-Content -LiteralPath $manifest -Encoding UTF8
    $result = Start-Process -FilePath $regsvr -ArgumentList "/s `"$server`"" -Wait -PassThru
    if ($result.ExitCode -ne 0) {
        throw "TSF registration failed (regsvr32 exit code $($result.ExitCode))."
    }
} catch {
    # Never erase a registered DLL or any unrelated files in this folder.
    if (-not (Test-Path -LiteralPath $class)) {
        foreach ($name in $files + @('installed.json')) {
            $path = Join-Path $root $name
            if ([IO.File]::Exists($path)) { [IO.File]::Delete($path) }
        }
        $folder = Join-Path $root 'dict'
        if ([IO.Directory]::Exists($folder)) { [IO.Directory]::Delete($folder, $false) }
        [IO.Directory]::Delete($root, $false)
    }
    throw
}

Write-Host 'Registered HoHo Type under Chinese (Traditional, Hong Kong SAR).'
Write-Host 'Add it in Windows language options if needed. Use Win+Space to switch keyboards.'
Write-Host "To set up typing, run '$root\settings.ps1' in a non-elevated PowerShell window."
