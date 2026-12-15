#Requires -Version 5.1
# Read-only, non-elevated x64 check. -TypingTest opens three local blank fields.
[CmdletBinding()]
param([switch]$TypingTest)

function Test-HohoFiles([string]$Root) {
    $manifest = Join-Path $Root 'installed.json'
    foreach ($path in @($Root, (Join-Path $Root 'dict'), $manifest)) {
        if ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {
            throw "Refusing to follow a linked installation: $path"
        }
    }
    $hashes = ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($manifest))
    $names = @('hoho_type.dll','notices.json','settings.ps1','uninstall.ps1','smoke.ps1','dict\japanese.conn')
    $names += @('cangjie','emoji','en2ja','en2zh','english','input-assist','ja2en','ja2zh','japanese',
        'jyutping','languages','next','pinyin','postal','quick','s2t','t2hk','t2s','zh2en','zh2ja') |
        ForEach-Object { "dict\$_.dict" }
    if (@($hashes.PSObject.Properties).Count -ne $names.Count) { throw 'Unexpected manifest size.' }
    foreach ($name in $names) {
        $path = Join-Path $Root $name
        $file = Get-Item -LiteralPath $path -Force
        if ($file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            $file.Length -eq 0 -or $hashes.PSObject.Properties.Name -notcontains $name -or
            (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $hashes.$name) {
            throw "Installed file missing or changed: $name"
        }
    }
    $reader = [IO.BinaryReader]::new([IO.File]::OpenRead((Join-Path $Root 'hoho_type.dll')))
    try {
        if ($reader.ReadUInt16() -ne 0x5A4D) { throw 'Invalid DOS header.' }
        $reader.BaseStream.Position = 0x3C
        $reader.BaseStream.Position = $reader.ReadUInt32()
        if ($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne 0x8664) { throw 'Expected x64 PE.' }
        $reader.BaseStream.Position += 16
        if (-not ($reader.ReadUInt16() -band 0x2000)) { throw 'Expected a DLL.' }
    } finally { $reader.Dispose() }
}

function Test-HohoRegistration([string]$Root) {
    $id = [guid]'B8209D32-18B9-44FB-9D8A-91F34BAF0383'
    $cls = 'CLSID\' + $id.ToString('B') + '\InprocServer32'
    $dll = Join-Path $Root 'hoho_type.dll'
    foreach ($prefix in 'HKLM:\SOFTWARE\Classes', 'Registry::HKEY_CLASSES_ROOT') {
        $key = Get-Item -LiteralPath "$prefix\$cls"
        if ($key.GetValue('') -ne $dll -or $key.GetValue('ThreadingModel') -ne 'Apartment') {
            throw 'The registered COM server does not match the installed DLL.'
        }
    }
    # Query the actual HK profile through TSF, without enabling or selecting it.
    if (-not ('HohoProfileCheck' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class HohoProfileCheck {
    [StructLayout(LayoutKind.Sequential)] private struct Profile {
        public uint kind; public ushort language; public Guid service, profile, category;
        public IntPtr substitute; public uint caps; public IntPtr layout; public uint flags;
    }
    [ComImport, Guid("71C6E74C-0F28-11D8-A82A-00065B84435C"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface Profiles {
        // First two ITfInputProcessorProfileMgr slots are never called.
        void ActivateProfile();
        void DeactivateProfile();
        [PreserveSig] int GetProfile(uint kind, ushort language, ref Guid service,
                                    ref Guid profile, IntPtr layout, out Profile result);
    }
    [ComImport, Guid("AA80E7F7-2021-11D2-93E0-0060B067B86E"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface Processor {}
    public static bool Check(Guid service) {
        var manager = new Guid("33C53A50-F456-4884-B049-85FD643ECFED");
        var profile = new Guid("9BA923CF-3BCD-4D38-9F03-678C2877FA89");
        var profiles = (Profiles)Activator.CreateInstance(Type.GetTypeFromCLSID(manager, true));
        Profile p;
        try {
            int hr = profiles.GetProfile(1, 0x0c04, ref service, ref profile, IntPtr.Zero, out p);
            if (hr != 0 || p.kind != 1 || p.language != 0x0c04 || p.service != service || p.profile != profile)
                throw new InvalidOperationException("The Hong Kong TSF profile was not found.");
        } finally { Marshal.ReleaseComObject(profiles); }
        var processor = (Processor)Activator.CreateInstance(Type.GetTypeFromCLSID(service, true));
        Marshal.ReleaseComObject(processor);
        return (p.flags & 2) != 0;
    }
}
'@
    }
    $enabled = [HohoProfileCheck]::Check($id)
    Write-Host 'PASS  COM activation, ITfTextInputProcessor and Hong Kong TSF profile'
    if (-not $enabled) { Write-Warning '此帳戶尚未啟用 HoHo Type。請在 Windows 語言選項加入它。' }
}

function Show-HohoTypingTest {
    Add-Type -AssemblyName System.Windows.Forms
    Add-Type -AssemblyName System.Drawing
    [Windows.Forms.Application]::EnableVisualStyles()
    $form = [Windows.Forms.Form]::new()
    $font = [Drawing.Font]::new('Microsoft JhengHei UI', 10)
    try {
        $form.Text = 'HoHo Type · 手動輸入測試'
        $form.Font = $font
        $form.StartPosition = 'CenterScreen'
        $form.ClientSize = [Drawing.Size]::new(610,300)
        $form.AutoScroll = $true
        $intro = [Windows.Forms.Label]::new()
        $intro.SetBounds(20,15,570,44)
        $intro.Text = '按 Win + 空格選用 HoHo Type。以下使用預設速成、自動標點和單按 Shift。請在每個空格親自輸入，內容只在此視窗比對。'
        $form.Controls.Add($intro)
        $steps = @('輸入 ylicfj 後按一次空格。', '輸入 x.com，句點應保持半形。', '單按 Shift，輸入 hi，再單按 Shift 返回中文。')
        $targets = @('新資料','x.com','hi')
        for ($i = 0; $i -lt $steps.Count; $i++) {
            $y = 70 + $i * 74
            $label = [Windows.Forms.Label]::new()
            $label.SetBounds(20,$y,560,23)
            $label.Text = $steps[$i] + '    預期「' + $targets[$i] + '」'
            $box = [Windows.Forms.TextBox]::new()
            $box.SetBounds(20,($y+26),455,28)
            $status = [Windows.Forms.Label]::new()
            $status.SetBounds(485,($y+29),100,24)
            $status.Text = '待輸入'
            $box.Tag = @{ Target=$targets[$i]; Status=$status }
            $box.add_TextChanged({
                param($sender, $eventArgs)
                $sender.Tag.Status.Text = if ($sender.Text -ceq $sender.Tag.Target) { '符合' }
                    elseif ($sender.Text.Length) { '未符合' } else { '待輸入' }
            })
            $form.Controls.AddRange(@($label,$box,$status))
        }
        [void]$form.ShowDialog()
    } finally { $form.Dispose(); $font.Dispose() }
}

if ($MyInvocation.InvocationName -ne '.') {
    Set-StrictMode -Version Latest
    $ErrorActionPreference = 'Stop'
    if ($env:OS -ne 'Windows_NT' -or -not [Environment]::Is64BitProcess -or $env:PROCESSOR_ARCHITECTURE -ne 'AMD64') {
        throw 'Use 64-bit PowerShell on Windows x64.'
    }
    $root = Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'hoho type'
    Test-HohoFiles $root
    Write-Host 'PASS  x64 DLL, 20 dictionary files, scripts and notices match installed.json'
    Test-HohoRegistration $root
    if ($TypingTest) { Show-HohoTypingTest }
}
