#Requires -Version 5.1
# Run in the user's normal Windows PowerShell session, without elevation.
[CmdletBinding()]
param()

$hohoMethods = [ordered]@{ quick='速成 · hi'; cangjie='倉頡 · hqi'; jyutping='粵拼 · ngo'; pinyin='拼音 · wo' }
$hohoLanguages = [ordered]@{ english='英文'; japanese='日文'; ko='韓文'; de='德文'; fr='法文'; es='西班牙文'; it='意大利文' }
$hohoContextOrder = [ordered]@{ japanese_context_order='日文'; english_context_order='英文' }
$hohoSuggestions = [ordered]@{ brands='品牌'; people='人名'; places='地名'; emoji='Emoji' }
$hohoReadings = @('quick','cangjie','jyutping','pinyin','english','japanese','emoji')
$hohoExtras = @('de','fr','es','it','ko','brands','people','places')
$hohoShifts = [ordered]@{ english='單按切換中英文'; double_english='雙按切換中英文'; none='不切換'; next='單按切換至下一個模式' }
$hohoChoices = [ordered]@{
    primary = [ordered]@{ auto='自動'; quick='速成'; cangjie='倉頡'; jyutping='粵拼'; pinyin='拼音' }
    script = [ordered]@{ traditional='香港繁體'; taiwan='台灣繁體'; simplified='簡體' }
    punctuation = [ordered]@{ auto='自動'; half='半形'; full='全形' }
    left_shift = $hohoShifts
    right_shift = $hohoShifts
}

function ConvertTo-HohoMap($Object) {
    if ($Object -isnot [pscustomobject]) { throw '設定檔格式不正確，已保留原檔。' }
    $map = [ordered]@{}
    foreach ($item in $Object.PSObject.Properties) { $map[$item.Name] = $item.Value }
    return $map
}

function Read-HohoDraft([string]$Path) {
    $data = [ordered]@{}
    $original = $null
    $new = -not [IO.File]::Exists($Path)
    if (-not $new) {
        $original = [IO.File]::ReadAllText($Path, [Text.UTF8Encoding]::new($false, $true))
        if ($original -notmatch '^\s*\{') { throw '設定檔格式不正確，已保留原檔。' }
        $data = ConvertTo-HohoMap (ConvertFrom-Json -InputObject $original -ErrorAction Stop)
        if ($data.Contains('version') -and $data['version'] -notin 1,2) {
            throw '此版本無法讀取現有設定，請更新 HoHo Type。'
        }
        # Match hoho-core Settings::load when upgrading a version 1 file.
        if ($data['version'] -ne 2) {
            if ($data['english_space'] -eq 'shown') { $data.Remove('english_space') }
            if ($data['english_auto_space'] -eq $true) { $data.Remove('english_auto_space') }
            if ($data['shift_tap_ms'] -eq 500) { $data.Remove('shift_tap_ms') }
        }
    }

    $readings = [ordered]@{}
    if ($data.Contains('readings')) { $readings = ConvertTo-HohoMap $data.readings }
    $extras = @('brands','people','places')
    if ($data.Contains('extra_languages')) {
        if ($data.extra_languages -isnot [array]) { throw '語言清單格式不正確，已保留原檔。' }
        $extras = $data.extra_languages
    }
    $values = @{ primary='auto'; script='traditional'; punctuation='half'; left_shift='none'; right_shift='none' }
    foreach ($name in $hohoContextOrder.Keys) {
        $key = if ($data.Contains($name)) { $name } else { 'context_order' }
        $values[$name] = $data[$key] -isnot [bool] -or $data[$key] -eq $true
    }
    foreach ($name in $hohoReadings) {
        $values[$name] = -not $readings.Contains($name) -or $readings[$name] -eq $true
    }
    foreach ($name in $hohoExtras) { $values[$name] = $extras -contains $name }
    if ($new) {
        $values.punctuation = 'auto'
        $values.left_shift = 'english'
        $values.right_shift = 'english'
    }
    foreach ($key in $hohoChoices.Keys) {
        if ($data.Contains($key) -and $data[$key] -cin $hohoChoices[$key].Keys) { $values[$key] = $data[$key] }
    }
    if ($data['auto_punctuation'] -eq $true) { $values.punctuation = 'auto' }
    if ($values.primary -ne 'auto' -and -not $values[$values.primary]) { $values.primary = 'auto' }
    return [pscustomobject]@{
        Path=$Path; Original=$original; Data=$data; Readings=$readings; Values=$values
    }
}

function Save-HohoDraft($Draft) {
    $values = $Draft.Values
    foreach ($key in $hohoChoices.Keys) {
        if ($values[$key] -cnotin $hohoChoices[$key].Keys) { throw '請選擇有效的打字設定。' }
    }
    if ($values.primary -ne 'auto' -and -not $values[$values.primary]) {
        throw '請啟用主要輸入法，或將主要輸入法設為「自動」。'
    }
    if (-not (@($hohoMethods.Keys) + @($hohoLanguages.Keys) | Where-Object { $values[$_] })) {
        throw '請至少選擇一種輸入法或語言。'
    }

    $data = $Draft.Data
    $data['version'] = 2
    $data.Remove('context_order')
    foreach ($key in $hohoContextOrder.Keys) { $data[$key] = [bool]$values[$key] }
    foreach ($key in 'primary','script','left_shift','right_shift') { $data[$key] = $values[$key] }
    $data['auto_punctuation'] = $values.punctuation -eq 'auto'
    if (-not $data.auto_punctuation) { $data['punctuation'] = $values.punctuation }
    foreach ($key in $hohoReadings) { $Draft.Readings[$key] = [bool]$values[$key] }
    $data['readings'] = $Draft.Readings
    $data['extra_languages'] = @($hohoExtras | Where-Object { $values[$_] })
    $json = (ConvertTo-Json -InputObject $data -Depth 100 -ErrorAction Stop) + [Environment]::NewLine

    $path = $Draft.Path
    $directory = [IO.Path]::GetDirectoryName($path)
    [void][IO.Directory]::CreateDirectory($directory)
    $temp = Join-Path $directory ([IO.Path]::GetRandomFileName())
    try {
        [IO.File]::WriteAllText($temp, $json, [Text.UTF8Encoding]::new($false))
        if ($null -eq $Draft.Original) {
            [IO.File]::Move($temp, $path)
        } else {
            if ([IO.File]::ReadAllText($path) -cne $Draft.Original) {
                throw '設定已由其他視窗修改，請重新開啟。'
            }
            [IO.File]::Replace($temp, $path, [System.Management.Automation.Language.NullString]::Value)
        }
        $Draft.Original = $json
    } finally {
        if ([IO.File]::Exists($temp)) { [IO.File]::Delete($temp) }
    }
}

function Show-HohoSettings($Draft) {
    $form = [Windows.Forms.Form]::new()
    $font = [Drawing.Font]::new('Microsoft JhengHei UI', 10)
    $heading = [Drawing.Font]::new($font, [Drawing.FontStyle]::Bold)
    $title = [Drawing.Font]::new($font.FontFamily, 16, [Drawing.FontStyle]::Bold)
    try {
        $form.SuspendLayout()
        $form.Text = 'HoHo Type'
        $form.Font = $font
        $form.StartPosition = 'CenterScreen'
        $form.FormBorderStyle = 'FixedDialog'
        $form.MaximizeBox = $false
        $form.MinimizeBox = $false
        $form.AutoScaleDimensions = [Drawing.SizeF]::new(96,96)
        $form.AutoScaleMode = 'Dpi'
        $form.ClientSize = [Drawing.Size]::new(624,612)
        $form.AutoScroll = $true

        function New-HohoControl($Kind, $Caption, $X, $Y, $Width, $Height) {
            $control = New-Object -TypeName "System.Windows.Forms.$Kind"
            $control.Text = $Caption
            $control.SetBounds($X, $Y, $Width, $Height)
            if ($Kind -eq 'Label') { $control.TextAlign = 'MiddleLeft' }
            $form.Controls.Add($control)
            return $control
        }

        $checks = @{}
        $lists = @{}
        function Add-HohoOptions($Caption, $Map, $Top) {
            $label = New-HohoControl Label $Caption 24 $Top 550 23
            $label.Font = $heading
            $index = 0
            foreach ($name in $Map.Keys) {
                $x = 24 + 144 * ($index % 4)
                $y = $Top + 27 + 30 * [math]::Floor($index / 4)
                $choice = New-HohoControl CheckBox $Map[$name] $x $y 142 26
                $choice.Checked = $Draft.Values[$name]
                $choice.Tag = $name
                $checks[$name] = $choice
                $index++
            }
        }
        function Add-HohoList($Name, $Caption, $Left, $Top) {
            [void](New-HohoControl Label $Caption $Left $Top 82 28)
            $list = New-HohoControl ComboBox '' ($Left + 84) $Top 194 28
            $list.DropDownStyle = 'DropDownList'
            $list.AccessibleName = $Caption
            foreach ($label in $hohoChoices[$Name].Values) { [void]$list.Items.Add($label) }
            $list.SelectedItem = $hohoChoices[$Name][$Draft.Values[$Name]]
            $lists[$Name] = $list
        }

        $question = New-HohoControl Label '你習慣怎樣打字？' 24 14 550 40
        $question.Font = $title
        Add-HohoOptions '中文輸入法（可複選）' $hohoMethods 68
        Add-HohoList primary '主要輸入法' 24 132
        Add-HohoOptions '混打語言' $hohoLanguages 178
        Add-HohoOptions '其他候選' $hohoSuggestions 272
        Add-HohoOptions '連續輸入時優先顯示' $hohoContextOrder 336
        Add-HohoList script '字形' 24 410
        Add-HohoList punctuation '標點符號' 320 410
        Add-HohoList left_shift '左 Shift' 24 454
        Add-HohoList right_shift '右 Shift' 320 454
        [void](New-HohoControl Label '儲存後請重新開啟正在使用的應用程式，讓新設定生效。' 24 502 574 32)

        $lists.primary.add_SelectedIndexChanged({
            $primary = @($hohoChoices.primary.Keys)[$lists.primary.SelectedIndex]
            if ($checks.ContainsKey($primary)) { $checks[$primary].Checked = $true }
        })
        foreach ($method in $hohoMethods.Keys) {
            $checks[$method].add_CheckedChanged({
                param($sender, $eventArgs)
                $primary = @($hohoChoices.primary.Keys)[$lists.primary.SelectedIndex]
                if (-not $sender.Checked -and $primary -eq $sender.Tag) {
                    $lists.primary.SelectedIndex = 0
                }
            })
        }

        $cancelText = if ($null -eq $Draft.Original) { '略過' } else { '取消' }
        $cancel = New-HohoControl Button $cancelText 380 550 102 38
        $cancel.DialogResult = 'Cancel'
        $form.CancelButton = $cancel
        $save = New-HohoControl Button '儲存' 496 550 102 38
        $form.AcceptButton = $save
        $save.add_Click({
            try {
                foreach ($name in $checks.Keys) { $Draft.Values[$name] = $checks[$name].Checked }
                foreach ($name in $lists.Keys) {
                    $Draft.Values[$name] = @($hohoChoices[$name].Keys)[$lists[$name].SelectedIndex]
                }
                Save-HohoDraft $Draft
                $form.DialogResult = 'OK'
            } catch {
                [void][Windows.Forms.MessageBox]::Show($form, $_.Exception.Message, 'HoHo Type', 'OK', 'Warning')
            }
        })
        $form.ResumeLayout($true)
        [void]$form.ShowDialog()
    } finally {
        $form.Dispose()
        $heading.Dispose()
        $title.Dispose()
        $font.Dispose()
    }
}

# Dot-sourcing exposes the profile helpers for non-interactive tests only.
if ($MyInvocation.InvocationName -ne '.') {
    Set-StrictMode -Version Latest
    $ErrorActionPreference = 'Stop'
    if ($env:OS -ne 'Windows_NT') { throw '請在 Windows 執行此設定工具。' }
    Add-Type -AssemblyName System.Windows.Forms
    Add-Type -AssemblyName System.Drawing
    [Windows.Forms.Application]::EnableVisualStyles()
    try {
        if (-not [IO.Path]::IsPathRooted($env:LOCALAPPDATA)) { throw '找不到本機設定資料夾。' }
        $path = Join-Path (Join-Path $env:LOCALAPPDATA 'hoho type') 'settings.json'
        Show-HohoSettings (Read-HohoDraft $path)
    } catch {
        [void][Windows.Forms.MessageBox]::Show($_.Exception.Message, 'HoHo Type', 'OK', 'Error')
        throw
    }
}
