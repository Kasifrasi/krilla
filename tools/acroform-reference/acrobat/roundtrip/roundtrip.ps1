param([Parameter(Mandatory)][string]$PdfBox, [string]$Snapshots)
$ErrorActionPreference = 'Stop'
if ($Snapshots) { $Snapshots = (Resolve-Path -LiteralPath $Snapshots).Path }
$jar = (Resolve-Path -LiteralPath $PdfBox).Path
$repo = (Resolve-Path "$PSScriptRoot/../../../..").Path
$dest = Join-Path $repo ("target/acrobat/roundtrip-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $dest | Out-Null
Write-Output "Results in $dest"
function Invoke-CheckedProgram {
    param([string]$Program, [string[]]$Arguments)
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program exited with $LASTEXITCODE" }
}
Push-Location $repo
try {
    Invoke-CheckedProgram cargo @('build','--locked','-p','krilla','--example','mixed_choice','--example','repeated_choice')
    Set-Location $dest
    $java = @("-Dpdfbox.fontcache=$dest",'-cp',$jar)
    Invoke-CheckedProgram java ($java + "$PSScriptRoot/Blank.java")
    foreach ($example in 'mixed_choice','repeated_choice') {
        Invoke-CheckedProgram "$repo/target/debug/examples/$example.exe" @()
    }
    foreach ($script in 'run.js','reference.vbs','compare.js') {
        Invoke-CheckedProgram cscript.exe @('//nologo',"$PSScriptRoot/$script") | Tee-Object "$script.log"
    }
    $files = @('events_saved.pdf','fields_saved.pdf','currency_saved.pdf','mixed_choice_saved.pdf','repeated_choice_saved.pdf','adobe_reference_saved.pdf')
    Invoke-CheckedProgram java ($java + "$PSScriptRoot/CheckSaved.java" + $files) | Tee-Object verification.log
    foreach ($case in 'Advanced','Layout','Actions') {
        $pdf = $case.ToLowerInvariant() + '_saved.pdf'
        Invoke-CheckedProgram java ($java + "$PSScriptRoot/Check$case.java" + $pdf) | Tee-Object -Append verification.log
    }
    Invoke-CheckedProgram java ($java + "$PSScriptRoot/StaleControl.java")
    $control = & java @java "$PSScriptRoot/CheckSaved.java" stale.pdf 2>&1
    if ($LASTEXITCODE -eq 0 -or ($control -join ' ') -notmatch 'currency widget 13 /AP/N expected MZN, got EUR') {
        throw "Unexpected negative control result $control"
    }
    $control | Set-Content negative.log
    $snapshotCount = 0
    if ($Snapshots) {
        & cscript.exe //nologo "$PSScriptRoot/snapshots.js" $Snapshots | Tee-Object snapshots.log
        $snapshotExit = $LASTEXITCODE
        $snapshotCount = @(Select-String ' PASS ' snapshots.log).Count
        Invoke-CheckedProgram java ($java + "$PSScriptRoot/InheritanceControls.java")
        Invoke-CheckedProgram cscript.exe @('//nologo',"$PSScriptRoot/inheritance.js") | Tee-Object inheritance.log
        $copies = @('embedded_font_pdf17_edited.pdf','embedded_font_pdf20_edited.pdf','input_formats_edited.pdf')
        Invoke-CheckedProgram java ($java + "$PSScriptRoot/CheckSaved.java" + $copies) | Tee-Object -Append verification.log
        $selection = @('edited','selection_edited.pdf','selection_separate_edited.pdf')
        Invoke-CheckedProgram java ($java + "$PSScriptRoot/../../VerifyChoiceIndices.java" + $selection) | Tee-Object -Append verification.log
    }
    $live = @(Select-String ' PASS ' run.js.log).Count
    $comparison = @(Select-String ' PASS' compare.js.log).Count
    if ($live -ne 152 -or $comparison -ne 16) { throw 'Unexpected assertion count' }
    $report = [ordered]@{
        revision = (git rev-parse HEAD)
        adobe = $live
        comparison = $comparison
        krillaSnapshots = $snapshotCount
        snapshotFindings = @(if ($Snapshots) { Select-String ' FAIL |^ERROR' snapshots.log | ForEach-Object { $_.Line } })
        snapshotComplete = [bool]($Snapshots -and (Select-String '^TOTAL 108 FAILURES ' snapshots.log))
        pdfbox = @(Get-Content verification.log)
        staleWidgetDetected = $true
        files = @(Get-ChildItem *.pdf | ForEach-Object {
            @{name=$_.Name; sha256=(Get-FileHash $_.FullName).Hash}
        })
    }
    $report | ConvertTo-Json -Depth 4 | Set-Content report.json
    Write-Output "$live Adobe and $comparison comparison checks passed. Negative control detected."
    if ($Snapshots -and ($snapshotExit -ne 0 -or $snapshotCount -ne 108)) {
        throw "Snapshot findings or incomplete run. See $dest/report.json"
    }
} finally { Pop-Location }
