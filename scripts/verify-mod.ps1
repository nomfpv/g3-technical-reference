<#
  verify-mod.ps1 — check a built aarch64 mod against what the backend requires. Read-only.
  Mirrors probe.rs order: regular file -> ELF64 LE AArch64 ET_DYN -> no PT_INTERP ->
  no DT_NEEDED -> defined natartos_mod_init -> sidecar -> backend plugin.validate.
  Usage: -So path\mod_x.so [-Json path\mod_x.json] [-Backend path\gogglesctl-backend.exe]
#>
[CmdletBinding()]
param(
  [Parameter(Mandatory)][string]$So,
  [string]$Json = '',
  [string]$Backend = '',
  [string]$LlvmBin = 'C:\Program Files\LLVM\bin'
)

$ErrorActionPreference = 'Continue'
$script:Total = 0; $script:Failed = 0

function Check([string]$Name, [bool]$Pass, [string]$Detail = '') {
  $script:Total++
  if ($Pass) { Write-Host "PASS  $Name"; return $true }
  $script:Failed++
  Write-Host "FAIL  $Name"
  if ($Detail) { Write-Host "      $Detail" }
  return $false
}
function Want([string]$Expected, [string]$Actual) { "expected: $Expected / actual: $Actual" }
$stem = [System.IO.Path]::GetFileNameWithoutExtension($So)

# --- 1. file exists, regular, non-empty ---------------------------------------
$item = Get-Item -LiteralPath $So -Force -ErrorAction SilentlyContinue
$isFile = ($item -and -not $item.PSIsContainer)
$size = if ($item) { $item.Length } else { 0 }
$null = Check 'file exists, regular, non-zero size' ($isFile -and $size -gt 0) (Want 'regular file, >0 bytes' "regular=$isFile size=$size")
# --- 2. ELF header straight from the bytes ------------------------------------
$head = $null
if ($isFile -and $size -ge 20) {
  $fs = [System.IO.File]::Open($So, 'Open', 'Read', 'ReadWrite')
  try { $head = New-Object byte[] 20; $null = $fs.Read($head, 0, 20) } finally { $fs.Dispose() }
}
$magic = if ($head) { ($head[0..3] | ForEach-Object { '{0:X2}' -f $_ }) -join ' ' } else { 'unreadable' }
$null = Check 'ELF magic 7F 45 4C 46' ($head -and $magic -eq '7F 45 4C 46') (Want '7F 45 4C 46' $magic)
$null = Check 'ELF class 2 (64-bit)' ($head -and $head[4] -eq 2) (Want '2' $(if ($head) { $head[4] } else { 'unreadable' }))
$null = Check 'ELF data 1 (little-endian)' ($head -and $head[5] -eq 1) (Want '1' $(if ($head) { $head[5] } else { 'unreadable' }))

# --- 3. llvm-readobj: arch, type, entry symbol, no NEEDED, no INTERP ----------
$readobj = Join-Path $LlvmBin 'llvm-readobj.exe'
$elf = ''
if (-not (Test-Path -LiteralPath $readobj -PathType Leaf)) {
  $null = Check 'llvm-readobj available' $false (Want $readobj 'not found')
} else {
  $elf = (@(& $readobj --file-header --program-headers --dynamic-table --dyn-symbols $So 2>&1) -join "`n")
  if ($LASTEXITCODE -ne 0) { $null = Check 'llvm-readobj ran' $false "llvm-readobj exited $LASTEXITCODE"; $elf = '' }
}
if ($elf) {
  $machine = if ($elf -match '(?m)^\s+Machine:\s*(\S+)') { $Matches[1] } else { 'absent' }
  $etype = if ($elf -match '(?m)^\s+Type:\s*(\S+)') { $Matches[1] } else { 'absent' }
  $needed = @([regex]::Matches($elf, '(?m)^\s+0x[0-9A-Fa-f]+\s+NEEDED\s+.*$') | ForEach-Object { $_.Value.Trim() })
  $init = $false
  foreach ($m in [regex]::Matches($elf, '(?s)Symbol \{(.*?)\}')) {
    $body = $m.Groups[1].Value
    if ($body -notmatch '(?m)^\s+Name:\s*natartos_mod_init\b') { continue }
    $init = ($body -match '(?m)^\s+Type:\s*Function') -and ($body -notmatch '(?m)^\s+Section:\s*Undefined')
    break
  }
  $interp = $elf -match 'PT_INTERP'
  $null = Check 'machine is AArch64' ($machine -eq 'EM_AARCH64') (Want 'EM_AARCH64' $machine)
  $null = Check 'ELF type is SharedObject' ($etype -eq 'SharedObject') (Want 'SharedObject' $etype)
  $null = Check 'natartos_mod_init present and defined' $init (Want 'defined Function' 'missing, undefined, or not a function')
  $null = Check 'no DT_NEEDED entries' ($needed.Count -eq 0) (Want 'none' $(if ($needed.Count) { $needed -join '; ' } else { 'none' }))
  $null = Check 'no PT_INTERP program header' (-not $interp) (Want 'absent' $(if ($interp) { 'PT_INTERP present' } else { 'absent' }))
}

# --- 4. sidecar descriptor ----------------------------------------------------
$sidecar = if ($Json) { $Json } else { [System.IO.Path]::ChangeExtension($So, '.json') }
$desc = $null
if (Test-Path -LiteralPath $sidecar -PathType Leaf) {
  try { $desc = Get-Content -Raw -LiteralPath $sidecar | ConvertFrom-Json } catch { $desc = $null }
}
if ($Json) {
  $null = Check 'sidecar exists and parses' ([bool]$desc) (Want $sidecar 'missing or invalid JSON')
} else {
  Write-Host ("INFO  sibling sidecar {0}: {1}" -f $sidecar, $(if ($desc) { 'found' } else { 'not found' }))
}
if ($desc) {
  $null = Check 'sidecar id matches [a-z0-9_][a-z0-9_-]*' ([string]$desc.id -match '^[a-z0-9_][a-z0-9_-]*$') (Want 'valid id' "$($desc.id)")
  $null = Check 'sidecar name non-empty' (-not [string]::IsNullOrWhiteSpace([string]$desc.name)) (Want 'non-empty name' "$($desc.name)")
  $null = Check 'sidecar type app|tweak|theme|hook' (@('app', 'tweak', 'theme', 'hook') -contains [string]$desc.type) (Want 'app|tweak|theme|hook' "$($desc.type)")
  $null = Check 'sidecar id equals .so stem' ([string]$desc.id -ceq $stem) (Want $stem "$($desc.id)")
}

# --- 5. backend plugin.validate ----------------------------------------------
if ($Backend) {
  if (-not (Test-Path -LiteralPath $Backend -PathType Leaf)) {
    $null = Check 'backend plugin.validate' $false (Want $Backend 'not found')
  } else {
    # the backend is a windows-subsystem binary: shells do not wait on it, so
    # drive it through redirected stdio files and wait for the process.
    $sha = (Get-FileHash -LiteralPath $So -Algorithm SHA256).Hash.ToLowerInvariant()
    $req = @{ cmd = 'plugin.validate'; path = (Resolve-Path -LiteralPath $So).Path; sha256 = $sha }
    $io = Join-Path $env:TEMP ("verify-mod-{0}" -f $PID)
    $raw = ''
    try {
      Set-Content -LiteralPath "$io.in" -Value ($req | ConvertTo-Json -Compress) -Encoding ascii
      $proc = Start-Process -FilePath $Backend -RedirectStandardInput "$io.in" `
        -RedirectStandardOutput "$io.out" -RedirectStandardError "$io.err" -NoNewWindow -Wait -PassThru
      $raw = (Get-Content -Raw -LiteralPath "$io.out" -ErrorAction SilentlyContinue)
      if (([string]$raw).Trim() -eq '') { $raw = 'process exited {0}: {1}' -f $proc.ExitCode, (Get-Content -Raw -LiteralPath "$io.err" -ErrorAction SilentlyContinue) }
    } finally {
      Remove-Item -LiteralPath "$io.in", "$io.out", "$io.err" -Force -ErrorAction SilentlyContinue
    }
    $resp = $null
    try { $resp = $raw | ConvertFrom-Json } catch { $resp = $null }
    if (-not $resp) {
      $null = Check 'backend plugin.validate' $false (Want 'JSON response' "raw: $raw")
    } else {
      $exports = @($resp.data.exports)
      $null = Check 'backend ok' ([bool]$resp.ok) (Want 'true' "$($resp.ok) $($resp.error.code) $($resp.error.message)")
      $null = Check 'backend valid' ([bool]$resp.data.valid) (Want 'true' "$($resp.data.valid) $($resp.data.reason_code) $($resp.data.reason)")
      $null = Check 'backend id equals .so stem' ([string]$resp.data.id -ceq $stem) (Want $stem "$($resp.data.id)")
      $null = Check 'backend exports natartos_mod_init' ($exports -contains 'natartos_mod_init') (Want 'natartos_mod_init' $(if ($exports.Count) { $exports -join ', ' } else { 'no exports' }))
    }
  }
}

# --- 6. summary ---------------------------------------------------------------
Write-Host ''
Write-Host ("{0} checks, {1} passed, {2} failed" -f $script:Total, ($script:Total - $script:Failed), $script:Failed)
if ($script:Failed -eq 0) { exit 0 }
exit 1
