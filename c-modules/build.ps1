<#
  build.ps1 — cross-compile a mod to aarch64, or build the same source on the host for tests.

  Target build (aarch64) is the default; -Target64 asks for it explicitly.
  Mod (default):
    .\build.ps1 -Name font -Src font\font_mod.c -Extra font\atlas.c

  Host test binary (x64, normal libc, assertions live here):
    .\build.ps1 -Name font_test -Src font\test_font.c -Extra font\atlas.c -Host64 -Exe
#>
[CmdletBinding()]
param(
  [Parameter(Mandatory)][string]$Name,
  [Parameter(Mandatory)][string[]]$Src,
  [string[]]$Extra = @(),
  [string[]]$Include = @('include'),
  [string]$LlvmBin = 'C:\Program Files\LLVM\bin',
  [switch]$Host64,
  [switch]$Target64,
  [switch]$Exe,
  [string]$Out = 'out'
)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$llvm = (Resolve-Path -LiteralPath $LlvmBin).Path
foreach ($tool in 'clang.exe', 'ld.lld.exe') {
  if (!(Test-Path -LiteralPath (Join-Path $llvm $tool) -PathType Leaf)) { throw "Missing $tool in $llvm" }
}
New-Item -ItemType Directory -Force -Path (Join-Path $root $Out) | Out-Null
$outPath = Join-Path $root (Join-Path $Out $Name)

$inc = $Include | ForEach-Object { "-I$(Join-Path $root $_)" }

if ($Host64 -and $Target64) {
  throw "build.ps1: -Host64 and -Target64 are mutually exclusive - pick one target."
}
if ($Host64) {
  $argv = @('--target=x86_64-pc-windows-msvc') + $inc
  $argv += @('-std=c11', '-O2', '-Wall', '-Wextra', '-Werror')
  if ($Exe) { $argv += '-o'; $argv += "$outPath.exe" }
  else { $argv += @('-shared', '-o'); $argv += "$outPath.dll" }
  $argv += ($Src | ForEach-Object { Join-Path $root $_ })
  $argv += ($Extra | ForEach-Object { Join-Path $root $_ })
} else {
  $argv = @('--target=aarch64-linux-gnu', '-fuse-ld=lld') + $inc
  $argv += @(
    '-std=c11', '-O2',
    '-ffreestanding', '-fno-builtin', '-fno-stack-protector',
    '-fvisibility=hidden', '-fPIC', '-nostdlib', '-shared',
    "-Wl,--no-undefined,-soname,$Name.so,-z,max-page-size=65536,--hash-style=both",
    '-o', "$outPath.so"
  )
  $argv += ($Src | ForEach-Object { Join-Path $root $_ })
  $argv += ($Extra | ForEach-Object { Join-Path $root $_ })
}

Push-Location -LiteralPath $root
try {
  & "$llvm\clang.exe" @argv
  if ($LASTEXITCODE -ne 0) { throw "clang failed ($LASTEXITCODE)" }
  if (-not $Host64) {
    $sidecar = Join-Path $root ((Join-Path $Out "$Name.json"))
    if (-not (Test-Path -LiteralPath $sidecar)) {
      Write-Host "note: no sidecar at $sidecar" -ForegroundColor DarkYellow
    }
    & "$llvm\llvm-readobj.exe" --file-header --program-headers --dynamic-table --dyn-symbols "$outPath.so" |
      Select-String -Pattern 'Format:|Arch:|Type:|Machine:|PT_INTERP|DT_NEEDED'
  }
  Write-Host "built: $outPath" -ForegroundColor Green
} finally { Pop-Location }
