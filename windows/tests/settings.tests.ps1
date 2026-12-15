#Requires -Version 5.1
# No forms, administrator rights, registry access or changes to the user's profile.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
. (Join-Path (Join-Path (Split-Path $PSScriptRoot) 'scripts') 'settings.ps1')

function Assert-Setting($Condition, [string]$What) {
    if (-not $Condition) { throw "Failed: $What" }
    Write-Output "PASS $What"
}
function Assert-Rejected([scriptblock]$Action, [string]$What) {
    $rejected = $false
    try { & $Action } catch { $rejected = $true }
    Assert-Setting $rejected $What
}

$dir = Join-Path ([IO.Path]::GetTempPath()) ("hoho-settings-" + [guid]::NewGuid().ToString('N'))
$file = Join-Path $dir 'settings.json'
try {
    $draft = Read-HohoDraft $file
    Assert-Setting (-not [IO.Directory]::Exists($dir)) 'opening or skipping writes nothing'
    Assert-Setting ($draft.Values.left_shift -eq 'english' -and $draft.Values.right_shift -eq 'english' -and $draft.Values.punctuation -eq 'auto') 'new user suggestions'
    Save-HohoDraft $draft
    $raw = [IO.File]::ReadAllBytes($file)
    $current = [Text.Encoding]::UTF8.GetString($raw) | ConvertFrom-Json
    Assert-Setting ($raw[0] -eq 123 -and $current.version -eq 2) 'v2 UTF-8 without BOM'
    Assert-Setting ($current.auto_punctuation -and $current.readings.jyutping -and $current.extra_languages.Count -eq 3) 'automatic punctuation and language defaults'

    [IO.File]::WriteAllText($file, '{"version":2,"context_order":false}')
    $contextDraft = Read-HohoDraft $file
    Assert-Setting (-not $contextDraft.Values.japanese_context_order -and -not $contextDraft.Values.english_context_order) 'old shared preference'
    $contextDraft.Values.japanese_context_order = $true
    Save-HohoDraft $contextDraft
    $restored = Read-HohoDraft $file
    Assert-Setting ($restored.Values.japanese_context_order -and -not $restored.Values.english_context_order) 'independent context preferences'

    [IO.File]::WriteAllText($file, '{"version":2,"primary":"quick","learning":false,"no_learning_apps":["示例"],"readings":{"en2zh":false,"quick":true,"japanese":false},"extra_languages":[],"left_shift":"next","shift_cycle":["mixed","pinyin"],"punctuation":"full"}')
    $draft = Read-HohoDraft $file
    Assert-Setting (-not $draft.Values.japanese -and -not $draft.Values.brands -and $draft.Values.punctuation -eq 'full' -and $draft.Values.right_shift -eq 'none') 'existing settings retain engine defaults'
    $draft.Values.quick = $false
    Assert-Rejected { Save-HohoDraft $draft } 'disabled primary rejected'
    $draft.Values.primary = 'pinyin'
    $draft.Values.script = 'taiwan'
    $draft.Values.ko = $true
    $draft.Values.right_shift = 'double_english'
    $draft.Values.punctuation = 'half'
    Save-HohoDraft $draft
    $current = [IO.File]::ReadAllText($file) | ConvertFrom-Json
    Assert-Setting ($current.extra_languages -is [array] -and $current.extra_languages.Count -eq 1 -and $current.extra_languages[0] -eq 'ko') 'single additional language stays an array'
    Assert-Setting (-not $current.learning -and -not $current.readings.en2zh -and $current.no_learning_apps[0] -eq '示例' -and $current.shift_cycle[1] -eq 'pinyin') 'keeps unrelated choices and UTF-8 text'
    $reopened = Read-HohoDraft $file
    Assert-Setting ($reopened.Values.script -eq 'taiwan' -and $reopened.Values.primary -eq 'pinyin' -and $reopened.Values.right_shift -eq 'double_english' -and $reopened.Values.punctuation -eq 'half') 'saved choices reopen'
    $reopened.Values.primary = 'auto'
    foreach ($key in 'quick','cangjie','pinyin','jyutping','english','japanese','de','fr','es','it','ko') {
        $reopened.Values[$key] = $false
    }
    $reopened.Values.places = $true
    Assert-Rejected { Save-HohoDraft $reopened } 'proper names alone cannot be a language'
    $reopened.Values.places = $false
    $reopened.Values.jyutping = $true
    Save-HohoDraft $reopened
    $current = [IO.File]::ReadAllText($file) | ConvertFrom-Json
    Assert-Setting ($current.extra_languages -is [array] -and $current.extra_languages.Count -eq 0) 'disabling all extras writes an empty array'
    [IO.File]::WriteAllText($file, '{"shift_tap_ms":500,"english_space":"shown","learning":false}')
    Save-HohoDraft (Read-HohoDraft $file)
    $v2 = [IO.File]::ReadAllText($file) | ConvertFrom-Json
    Assert-Setting ($v2.version -eq 2 -and -not $v2.learning -and $null -eq $v2.PSObject.Properties['shift_tap_ms'] -and $null -eq $v2.PSObject.Properties['english_space']) 'v1 engine defaults remain implicit'
    $stale = Read-HohoDraft $file
    [IO.File]::WriteAllText($file, '{"version":2,"compact_candidates":false}')
    Assert-Rejected { Save-HohoDraft $stale } 'concurrent edit is not replaced'
    [IO.File]::WriteAllText($file, '{"version":3}')
    Assert-Rejected { Read-HohoDraft $file } 'future format is not replaced'
    [IO.File]::WriteAllText($file, 'not JSON')
    Assert-Rejected { Read-HohoDraft $file } 'corrupt file is not replaced'
    Assert-Setting ([IO.File]::ReadAllText($file) -eq 'not JSON') 'invalid data left untouched'
} finally {
    if ([IO.File]::Exists($file)) { [IO.File]::Delete($file) }
    if ([IO.Directory]::Exists($dir)) { [IO.Directory]::Delete($dir, $false) }
}
