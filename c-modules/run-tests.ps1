<#
  run-tests.ps1 - build and run every module's host test binary.
  .\run-tests.ps1                    capture output, print the table
  .\run-tests.ps1 -Verbose           stream every clang invocation and test run
  .\run-tests.ps1 -GenerateAtlas     run tools\make-atlas.ps1 first if out\font.atlas
                                     is absent (font\atlas_generated_test.c needs it)
#>
param([switch]$Verbose, [switch]$GenerateAtlas)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$buildScript = Join-Path $root 'build.ps1'
if (-not (Test-Path -LiteralPath $buildScript -PathType Leaf)) {
  throw "run-tests: build.ps1 not found at '$buildScript' - run this from the workspace root."
}
$outDir = Join-Path $root 'out'
# build.ps1 joins its -Src/-Extra/-Include arguments onto its own root.
function Get-RelPath([string]$Full) { $Full.Substring($root.Length).TrimStart('\', '/') }

# A test may span modules rather than sit inside one: mod_badge/menu_art.c includes
# atlas.h, color.h and compositor.h from three sibling directories. Every module
# directory therefore goes on the include path (basenames are unique across modules), so
# the sweep can build a cross-module test without a per-test special case.
$incDirs = @(Get-ChildItem -LiteralPath $root -Directory |
  Where-Object { $_.Name -ne 'out' } |
  ForEach-Object { Get-RelPath $_.FullName })

# font\atlas_generated_test.c reads out\font.atlas, which tools\make-atlas.ps1 writes.
# It is a real failure when that file is absent, not a skip, so the sweep stays honest -
# -GenerateAtlas is the opt-in that produces the artefact instead of failing on it.
$atlasFile = Join-Path $outDir 'font.atlas'
$atlasGen = Join-Path $root 'tools\make-atlas.ps1'
$atlasArgs = @{ FontName = 'Segoe UI'; Size = 12; First = 32; Count = 95; Out = $atlasFile }
$atlasCmd = 'tools\make-atlas.ps1 -FontName "Segoe UI" -Size 12 -First 32 -Count 95 -Out out\font.atlas'
if ($GenerateAtlas -and -not (Test-Path -LiteralPath $atlasFile -PathType Leaf)) {
  if (-not (Test-Path -LiteralPath $atlasGen -PathType Leaf)) {
    throw "run-tests: -GenerateAtlas given but the generator is missing at '$atlasGen'."
  }
  Write-Output "generating '$atlasFile': $atlasCmd"
  try {
    if ($Verbose) { & $atlasGen @atlasArgs } else { $null = & $atlasGen @atlasArgs *>&1 }
  } catch {
    throw "run-tests: make-atlas.ps1 failed: $($_.Exception.Message) (run it by hand: $atlasCmd)"
  }
  if (-not (Test-Path -LiteralPath $atlasFile -PathType Leaf)) {
    throw "run-tests: make-atlas.ps1 finished but '$atlasFile' does not exist."
  }
}

$tests = @(Get-ChildItem -LiteralPath $root -Recurse -Depth 1 -Filter '*_test.c' -File |
  Where-Object { $_.DirectoryName -ne $outDir } | Sort-Object -Property FullName)
if ($tests.Count -eq 0) {
  Write-Output "run-tests: no *_test.c found one directory deep under '$root'. Nothing to build."
  exit 0
}

$rows = New-Object System.Collections.ArrayList
foreach ($test in $tests) {
  $dirRel = Get-RelPath $test.Directory.FullName
  $stem = [System.IO.Path]::GetFileNameWithoutExtension($test.Name)   # atlas_test
  $module = $stem -replace '_test$', ''                               # atlas
  $siblings = @(Get-ChildItem -LiteralPath $test.Directory.FullName -Filter '*.c' -File |
    Where-Object { $_.Name -notlike '*_test.c' } | Sort-Object -Property Name)
  # A test that links modules outside its own directory declares them in its header:
  #   /* NT_TEST_DEPS: font/atlas.c pip/compositor.c color/color.c */
  # One line, root-relative paths, opt-in - a test without the line behaves as before.
  $deps = @()
  foreach ($line in (Get-Content -LiteralPath $test.FullName -TotalCount 40)) {
    if ($line -match 'NT_TEST_DEPS:\s*([^*]+)') {
      $deps += @($matches[1] -split '[\s,]+' | Where-Object { $_ -ne '' })
    }
  }
  $extraSrc = @(@($siblings | ForEach-Object { Get-RelPath $_.FullName }) + $deps |
    Where-Object { $_ } | Select-Object -Unique)
  if ($siblings.Count -eq 0) {
    [void]$rows.Add([pscustomobject]@{ Module = $module; Build = 'SKIP'; Run = '-'; Exit = '-' })
    Write-Output "skip: '$dirRel' holds no non-test .c file - '$($test.Name)' has nothing to link against."
    continue
  }
  $buildOk = $false
  try {
    $buildArgs = @{ Name = $stem; Src = (Get-RelPath $test.FullName); Host64 = $true; Exe = $true
      Extra = $extraSrc; Include = $incDirs }
    if ($Verbose) { & $buildScript @buildArgs } else { $null = & $buildScript @buildArgs *>&1 }
    $buildOk = ($LASTEXITCODE -eq 0)
  } catch {
    if ($Verbose) { Write-Output "build failed: $($_.Exception.Message)" }
  }
  $runOk = $false; $exitCode = '-'; $lastLine = ''
  if ($buildOk -and (Test-Path -LiteralPath (Join-Path $outDir "$stem.exe") -PathType Leaf)) {
    Push-Location -LiteralPath $outDir
    try {
      if ($Verbose) { & ".\$stem.exe"; $exitCode = $LASTEXITCODE }
      else {
        $lines = @(& ".\$stem.exe" 2>&1 | ForEach-Object { "$_" })
        $exitCode = $LASTEXITCODE
        if ($lines.Count -gt 0) { $lastLine = "$($lines[-1])".Trim() }
      }
    } finally { Pop-Location }
    $runOk = ($exitCode -eq 0)
    if (-not $runOk -and $lastLine) { Write-Output "last line of '$stem': $lastLine" }
  }
  [void]$rows.Add([pscustomobject]@{ Module = $module
    Build = $(if ($buildOk) { 'PASS' } else { 'FAIL' })
    Run = $(if (-not $buildOk) { '-' } elseif ($runOk) { 'PASS' } else { 'FAIL' })
    Exit = $exitCode })
}

$w = 6
foreach ($r in $rows) { if ($r.Module.Length -gt $w) { $w = $r.Module.Length } }
$fmt = "{0,-$w}  {1,-5}  {2,-5}  {3,4}"
Write-Output ($fmt -f 'Module', 'Build', 'Run', 'Exit')
Write-Output ($fmt -f ('-' * $w), '-----', '-----', '----')
foreach ($r in $rows) { Write-Output ($fmt -f $r.Module, $r.Build, $r.Run, $r.Exit) }
$clean = @($rows | Where-Object { $_.Build -eq 'PASS' -and $_.Run -eq 'PASS' })
$skips = @($rows | Where-Object { $_.Build -eq 'SKIP' })
Write-Output ("$($rows.Count) module(s): $($clean.Count) clean, $($rows.Count - $clean.Count - $skips.Count) failed, $($skips.Count) skipped.")
if ($clean.Count -eq $rows.Count) { exit 0 } else { exit 1 }
