#Requires -Version 5.1
<#
.SYNOPSIS
    Read-only proof of the install pipeline's promise: the device receives exactly the
    bytes the build shipped.

.DESCRIPTION
    Two independent sections, one row each, no writes anywhere.

    1. payload   For every file under the shipped payload (references\natartos-offline,
                 which package-release.ps1 copies wholesale into runtime\natartos-dist):
                 its sha256, whether manifest.json names it, and whether the hash
                 manifest.json declares matches the bytes on disk. A file the manifest
                 declares but that is missing from disk is a FAIL, because prepare()
                 rejects the package in that case (src\package.rs:265).

    2. pinned    For every entry of PINNED_referenceS in src\package.rs, compare the
                 digest of the bytes the source compiles in (`include_bytes!`) against
                 the bytes on disk for that device path. This is the chain pin_for()
                 enforces at install time (src\package.rs:250): manifest hash == compiled
                 bytes. Where the include target and the manifest's file are the same
                 file the comparison is equal by construction - the row earns its keep
                 when a second copy, a moved payload or a re-pointed manifest makes them
                 diverge, which is exactly how drift reaches a release.

.VERDICTS
    PASS      every hash that was asserted matched.
    FAIL      an asserted hash did not match, or declared bytes were absent. Exits 1.
    UNKNOWN   a file was absent or the source could not be parsed. Never PASS, never a
              failure on its own - nothing was disproved, nothing was proven either.

.PARAMETER Root
    Payload directory to inspect. Defaults to references\natartos-offline. Point it at a
    scratch copy to test the checker itself; nothing under the real payload is touched.

.PARAMETER Source
    src\package.rs, the file PINNED_referenceS is parsed out of.

.PARAMETER FromSource
    A text file of device paths, one per line, used instead of parsing the Rust source.
    For checking a payload whose source tree is not present.

.PARAMETER Json
    Emit one JSON document instead of the two tables.

.EXAMPLE
    .\payload-check.ps1
.EXAMPLE
    .\payload-check.ps1 -Root C:\scratch\natartos-offline -Json
#>
[CmdletBinding()]
param(
    [string]$Root = '',
    [string]$Source = '',
    [string]$FromSource = '',
    [switch]$Json
)

$ErrorActionPreference = 'Continue'

$repo = [System.IO.Path]::GetFullPath((Join-Path -Path $PSScriptRoot -ChildPath '..'))
$backend = Join-Path -Path $repo -ChildPath 'reference\goggles-backend'
if (-not $Root) { $Root = Join-Path -Path $backend -ChildPath 'references\natartos-offline' }
if (-not $Source) { $Source = Join-Path -Path $backend -ChildPath 'src\package.rs' }

$root = [System.IO.Path]::GetFullPath($Root)
$rootLen = $root.TrimEnd('\', '/').Length

function Get-Sha256Hex {
    param([Parameter(Mandatory = $true)][string]$Path)
    $stream = [System.IO.File]::Open($Path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
    try {
        $sha = [System.Security.Cryptography.SHA256]::Create()
        try {
            $bytes = $sha.ComputeHash($stream)
            return (($bytes | ForEach-Object { '{0:x2}' -f $_ }) -join '')
        }
        finally { $sha.Dispose() }
    }
    finally { $stream.Dispose() }
}

function Get-RelPath {
    param([string]$Full)
    if ($Full.Length -le $rootLen) { return '.' }
    return $Full.Substring($rootLen).TrimStart('\', '/').Replace('\', '/')
}

# --- the manifest the payload is described by --------------------------------
$rows = New-Object System.Collections.ArrayList
$manifestPath = Join-Path -Path $root -ChildPath 'manifest.json'
$manifest = $null
$manifestError = ''
if (Test-Path -LiteralPath $manifestPath -PathType Leaf) {
    try { $manifest = Get-Content -Raw -LiteralPath $manifestPath | ConvertFrom-Json }
    catch { $manifestError = $_.Exception.Message }
}
else { $manifestError = "manifest.json not found at $manifestPath" }

# file -> declared reference, and device_path -> declared reference. prepare() walks
# loader + files + mods in that order (src\package.rs:221), so the same set is used here.
$declaredByFile = @{}
$declaredByDevice = @{}
if ($manifest) {
    foreach ($art in @(@($manifest.loader) + @($manifest.files) + @($manifest.mods))) {
        if ($null -eq $art) { continue }
        if ($art.file) { $declaredByFile[[string]$art.file] = $art }
        if ($art.device_path) { $declaredByDevice[[string]$art.device_path] = $art }
    }
}
# prepare() also stages each mod's `<stem>.json` descriptor and adds it to the
# normalized manifest (src\package.rs:282-308). The source manifest carries no hash for
# those, so they are carried-but-not-hash-asserted rather than undeclared.
$descriptorFiles = @{}
foreach ($mod in @($manifest.mods)) {
    if ($null -eq $mod -or -not $mod.file) { continue }
    $descriptorFiles[([System.IO.Path]::GetFileNameWithoutExtension([string]$mod.file) + '.json')] = $true
}

# --- section 1: payload inventory --------------------------------------------
$onDisk = @()
if (Test-Path -LiteralPath $root -PathType Container) {
    $onDisk = @(Get-ChildItem -LiteralPath $root -Recurse -File -ErrorAction SilentlyContinue |
        Sort-Object -Property FullName)
}

$seenDeclared = @{}
foreach ($file in $onDisk) {
    $rel = Get-RelPath $file.FullName
    $hash = $null
    try { $hash = Get-Sha256Hex -Path $file.FullName } catch { $hash = $null }
    $declared = $declaredByFile[$rel]
    $inManifest = 'no'
    $matchesDeclared = 'n/a'
    $verdict = 'PASS'
    if ($declared) {
        $inManifest = 'yes'
        $seenDeclared[$rel] = $true
        if (-not $hash) { $matchesDeclared = 'unreadable'; $verdict = 'UNKNOWN' }
        elseif ([string]$declared.sha256 -eq $hash) { $matchesDeclared = 'yes' }
        else { $matchesDeclared = 'NO'; $verdict = 'FAIL' }
    }
    elseif ($descriptorFiles.ContainsKey($rel)) {
        $inManifest = 'descriptor'
    }
    [void]$rows.Add([pscustomobject]@{
        Path = $rel
        Sha256 = $(if ($hash) { $hash } else { '-' })
        InManifest = $inManifest
        DeclaredMatches = $matchesDeclared
        Verdict = $verdict
    })
}
# A declared reference with no bytes is a FAIL: prepare() cannot canonicalise it and
# rejects the whole package (src\package.rs:265).
foreach ($rel in ($declaredByFile.Keys | Sort-Object)) {
    if ($seenDeclared.ContainsKey($rel)) { continue }
    [void]$rows.Add([pscustomobject]@{
        Path = $rel
        Sha256 = '-'
        InManifest = 'yes'
        DeclaredMatches = 'NO'
        Verdict = 'FAIL'
        Note = 'declared but absent from disk'
    })
}

# --- section 2: PINNED_referenceS vs the compiled-in bytes ---------------------
# Each entry is (device path, include_bytes!("..\references\..."), message). The device
# path is either a quoted literal or one of the two path constants above the table.
$pinned = New-Object System.Collections.ArrayList
$parseError = ''
if ($FromSource) {
    $listPath = [System.IO.Path]::GetFullPath($FromSource)
    if (-not (Test-Path -LiteralPath $listPath -PathType Leaf)) {
        $parseError = "pinned list not found at $listPath"
    }
    else {
        foreach ($line in (Get-Content -LiteralPath $listPath)) {
            $t = $line.Trim()
            if ($t -and -not $t.StartsWith('#')) {
                [void]$pinned.Add([pscustomobject]@{ DevicePath = $t; IncludePath = '' })
            }
        }
    }
}
else {
    $sourcePath = [System.IO.Path]::GetFullPath($Source)
    $text = $null
    if (-not (Test-Path -LiteralPath $sourcePath -PathType Leaf)) {
        $parseError = "source not found at $sourcePath"
    }
    else {
        try { $text = Get-Content -Raw -LiteralPath $sourcePath }
        catch { $parseError = $_.Exception.Message }
    }
    if ($text) {
        # the two path constants the table references by name
        $consts = @{}
        foreach ($m in [regex]::Matches($text, 'pub\s+const\s+([A-Z_]+)\s*:\s*&str\s*=\s*"([^"]*)"')) {
            $consts[$m.Groups[1].Value] = $m.Groups[2].Value
        }
        $block = [regex]::Match($text, '(?s)const\s+PINNED_referenceS\s*:[^=]*=\s*&\[(.*?)\n\s*\];')
        if (-not $block.Success) {
            $parseError = 'PINNED_referenceS block not found in source'
        }
        else {
            $pairPattern = '(?s)\(\s*(?:"([^"]*)"|([A-Za-z_][A-Za-z0-9_]*))\s*,\s*include_bytes!\(\s*"([^"]+)"\s*\)'
            foreach ($m in [regex]::Matches($block.Groups[1].Value, $pairPattern)) {
                $devicePath = $m.Groups[1].Value
                if (-not $devicePath) {
                    $name = $m.Groups[2].Value
                    if ($consts.ContainsKey($name)) { $devicePath = $consts[$name] }
                    else { $devicePath = "<unresolved:$name>" }
                }
                [void]$pinned.Add([pscustomobject]@{
                    DevicePath = $devicePath
                    IncludePath = $m.Groups[3].Value
                })
            }
            if ($pinned.Count -eq 0) { $parseError = 'PINNED_referenceS block parsed but held no entries' }
        }
    }
}

# A packaged copy, if one exists, is the most independent witness available: it is what
# a release actually carried, not what the source tree says. Informational only - a
# stale dist\ must not colour the gate red.
$distRoot = Join-Path -Path $backend -ChildPath 'dist\Goggles 3 Control\runtime\natartos-dist'

$pinRows = New-Object System.Collections.ArrayList
if ($parseError) {
    [void]$pinRows.Add([pscustomobject]@{
        DevicePath = '-' ; EmbeddedFrom = '-' ; EmbeddedSha256 = '-' ; DiskSha256 = '-'
        PackagedCopy = '-' ; Verdict = 'UNKNOWN' ; Note = $parseError
    })
}
else {
    $sourceDir = Split-Path -Parent ([System.IO.Path]::GetFullPath($Source))
    foreach ($pin in $pinned) {
        $embeddedHash = '-'; $diskHash = '-'; $packaged = '-'; $note = ''
        $embeddedFrom = $pin.IncludePath

        # 1. the bytes the source compiles in
        if ($pin.IncludePath) {
            $incFull = [System.IO.Path]::GetFullPath((Join-Path -Path $sourceDir -ChildPath ($pin.IncludePath -replace '/', '\')))
            if (Test-Path -LiteralPath $incFull -PathType Leaf) {
                try { $embeddedHash = Get-Sha256Hex -Path $incFull } catch { $note = 'unreadable include target' }
            }
            else { $note = 'include target absent' }
        }
        else { $note = 'no include path given' }

        # 2. the bytes on disk for that device path, via the manifest's own mapping
        $declared = $declaredByDevice[$pin.DevicePath]
        if (-not $declared) { $note = (@($note, 'device path not in manifest') | Where-Object { $_ }) -join '; ' }
        else {
            $diskPath = Join-Path -Path $root -ChildPath ([string]$declared.file)
            if (Test-Path -LiteralPath $diskPath -PathType Leaf) {
                try { $diskHash = Get-Sha256Hex -Path $diskPath } catch { $note = 'unreadable payload file' }
            }
            else { $note = (@($note, 'payload file absent') | Where-Object { $_ }) -join '; ' }

            $pkgPath = Join-Path -Path $distRoot -ChildPath ([string]$declared.file)
            if (Test-Path -LiteralPath $pkgPath -PathType Leaf) {
                try { $packaged = Get-Sha256Hex -Path $pkgPath } catch { $packaged = '-' }
            }
        }

        $verdict = 'UNKNOWN'
        if ($embeddedHash -ne '-' -and $diskHash -ne '-') {
            if ($embeddedHash -eq $diskHash) { $verdict = 'PASS' }
            else { $verdict = 'FAIL'; $note = (@($note, 'compiled-in bytes differ from payload') | Where-Object { $_ }) -join '; ' }
        }
        if ($verdict -eq 'UNKNOWN' -and -not $note) { $note = 'bytes unavailable' }

        [void]$pinRows.Add([pscustomobject]@{
            DevicePath = $pin.DevicePath
            EmbeddedFrom = $embeddedFrom
            EmbeddedSha256 = $embeddedHash
            DiskSha256 = $diskHash
            PackagedCopy = $packaged
            Verdict = $verdict
            Note = $note
        })
    }
}

# --- verdict ----------------------------------------------------------------
$allRows = @($rows) + @($pinRows)
$failCount = @($allRows | Where-Object { $_.Verdict -eq 'FAIL' }).Count
$unknownCount = @($allRows | Where-Object { $_.Verdict -eq 'UNKNOWN' }).Count
$overall = if ($failCount -gt 0) { 'FAIL' } elseif ($unknownCount -gt 0) { 'UNKNOWN' } else { 'PASS' }

if ($Json) {
    [pscustomobject]@{
        generated = (Get-Date).ToString('o')
        payloadRoot = $root
        source = $(if ($FromSource) { [System.IO.Path]::GetFullPath($FromSource) } else { [System.IO.Path]::GetFullPath($Source) })
        manifestError = $manifestError
        payload = @($rows)
        pinned = @($pinRows)
        summary = [pscustomobject]@{
            payloadFiles = @($rows).Count
            pinnedPaths = @($pinRows).Count
            failed = $failCount
            unknown = $unknownCount
        }
        verdict = $overall
    } | ConvertTo-Json -Depth 6
}
else {
    function Write-Table {
        param([string]$Title, [object[]]$Items, [string[]]$Columns)
        Write-Output ''
        Write-Output ("== {0} ==" -f $Title)
        if ($Items.Count -eq 0) { Write-Output '(no rows)'; return }
        $w = @{}
        foreach ($c in $Columns) {
            $w[$c] = $c.Length
            foreach ($i in $Items) {
                $len = ([string]$i.$c).Length
                if ($len -gt $w[$c]) { $w[$c] = $len }
            }
        }
        $header = (@($Columns | ForEach-Object { $_.PadRight($w[$_]) }) -join '  ')
        Write-Output $header
        Write-Output ((@($Columns | ForEach-Object { '-' * $w[$_] }) -join '  '))
        foreach ($i in $Items) {
            Write-Output ((@($Columns | ForEach-Object { ([string]$i.$_).PadRight($w[$_]) }) -join '  '))
        }
    }

    Write-Output ("payload: {0}" -f $root)
    if ($manifestError) { Write-Output ("manifest: UNREADABLE - {0}" -f $manifestError) }
    else { Write-Output ("manifest: {0} - schema {1}, version {2}" -f $manifestPath, $manifest.schema, $manifest.natartos_version) }

    Write-Table -Title 'section 1: payload files' -Items @($rows) `
        -Columns @('Path', 'Sha256', 'InManifest', 'DeclaredMatches', 'Verdict')

    Write-Table -Title 'section 2: pinned references vs compiled-in bytes' -Items @($pinRows) `
        -Columns @('DevicePath', 'EmbeddedSha256', 'DiskSha256', 'PackagedCopy', 'Verdict')

    # the notes column only earns space when something needs explaining
    $noted = @($rows | Where-Object { $_.PSObject.Properties['Note'] -and $_.Note }) +
             @($pinRows | Where-Object { $_.Note })
    if ($noted.Count -gt 0) {
        Write-Output ''
        Write-Output '== notes =='
        foreach ($n in $noted) {
            $key = if ($n.PSObject.Properties['DevicePath']) { $n.DevicePath } else { $n.Path }
            Write-Output ("{0}: {1}" -f $key, $n.Note)
        }
    }

    Write-Output ''
    Write-Output ("{0} payload row(s), {1} pinned row(s), {2} failed, {3} unknown -> {4}" -f `
            @($rows).Count, @($pinRows).Count, $failCount, $unknownCount, $overall)
}

if ($failCount -gt 0) { exit 1 }
exit 0
