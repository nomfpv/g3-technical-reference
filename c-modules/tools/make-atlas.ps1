<#
  make-atlas.ps1 - render an installed Windows font into an NTA1 coverage atlas.

    .\tools\make-atlas.ps1 -FontName "Cascadia Mono" -Size 12 -First 32 -Count 95 -Out out\font.atlas
    .\tools\make-atlas.ps1 -FontName "Consolas" -Size 16 -First 32 -Count 64 -FloatWidths -Out out\font.atlas

  Layout written (docs/FORMATS.md section 1): magic "NTA1", six little-endian u16 fields
  (width, height, cell_w, cell_h, first, glyph_count), then height * width coverage bytes,
  row-major, one byte per pixel. Glyphs sit in a single row: width = cell_w * count,
  height = cell_h, glyph i at x = i * cell_w. NTA1 itself also permits multi-row grids
  (glyphs wrap at width / cell_w, see docs/FORMATS.md); this generator only writes the
  single-row form, which is the rows == 1 special case.

  -Size is the em height in pixels (GraphicsUnit.Pixel), so the result does not depend on
  the screen DPI.

  Cells: cell_w = widest measured advance over the range, cell_h = font line height, both
  rounded up. NTA1 has no per-glyph advance: every glyph occupies, and advances by, one
  full cell. -FloatWidths therefore changes only the reported width (the unrounded widest
  advance is printed); the bytes written are identical with or without it.

  Rendering: GDI+ cannot draw into an 8bpp indexed bitmap, so glyphs are drawn white on
  black with greyscale anti-aliasing into a 32bpp bitmap, each clipped to its own cell, and
  the green channel (R = G = B for greyscale AA) becomes the 8-bit coverage byte.

  Uses only System.Drawing, which ships with Windows. Nothing is downloaded.
#>
[CmdletBinding()]
param(
  [Parameter(Mandatory)][string]$FontName,
  [Parameter(Mandatory)][single]$Size,
  [Parameter(Mandatory)][int]$First,
  [Parameter(Mandatory)][int]$Count,
  [switch]$FloatWidths,
  [Parameter(Mandatory)][string]$Out
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

# Limits. The module copies the whole file into a 64 KiB static buffer
# (FONT_MOD_ATLAS_MAX in font\font_mod.c); NTA1 header fields are u16.
$ModuleBufferLimit = 64 * 1024
$U16Max = 0xFFFF

if ($Count -le 0) { throw "make-atlas: -Count must be > 0 (got $Count)." }
if ($First -lt 0) { throw "make-atlas: -First must be >= 0 (got $First)." }
if ($First + $Count -gt $U16Max) {
  throw "make-atlas: First + Count = $($First + $Count) exceeds 0xFFFF; NTA1 codepoints are u16."
}
if (-not ($Size -gt 0)) { throw "make-atlas: -Size must be > 0 (got $Size)." }

# FontFamily's constructor throws for a name that is not installed, whereas
# new Font(name, ...) silently substitutes Microsoft Sans Serif.
try { $family = New-Object System.Drawing.FontFamily($FontName) }
catch { throw "make-atlas: font '$FontName' does not resolve to an installed font family." }
if (-not $family.IsStyleAvailable([System.Drawing.FontStyle]::Regular)) {
  throw "make-atlas: font family '$($family.Name)' has no regular style."
}

$font = New-Object System.Drawing.Font($family, $Size, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
$fmt = [System.Drawing.StringFormat]::GenericTypographic.Clone()
$fmt.FormatFlags = $fmt.FormatFlags -bor [System.Drawing.StringFormatFlags]::MeasureTrailingSpaces -bor [System.Drawing.StringFormatFlags]::NoWrap

$bmp = $null; $g = $null
try {
  # measure
  $probe = New-Object System.Drawing.Bitmap(1, 1, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
  $pg = [System.Drawing.Graphics]::FromImage($probe)
  $pg.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
  $maxAdvance = [single]0
  for ($i = 0; $i -lt $Count; $i++) {
    $s = [string][char]($First + $i)
    $w = $pg.MeasureString($s, $font, [System.Drawing.PointF]::Empty, $fmt).Width
    if ($w -gt $maxAdvance) { $maxAdvance = $w }
  }
  $lineHeight = $font.GetHeight($pg)
  $pg.Dispose(); $probe.Dispose()

  $cellW = [int][math]::Ceiling($maxAdvance)
  $cellH = [int][math]::Ceiling($lineHeight)
  if ($cellW -lt 1) { throw "make-atlas: every glyph in [$First, $($First + $Count)) measured 0 wide." }
  if ($cellH -lt 1) { throw "make-atlas: font line height measured 0." }

  $width = [long]$cellW * $Count
  $height = [long]$cellH
  $total = 16 + $width * $height
  if ($width -gt $U16Max -or $height -gt $U16Max) {
    throw "make-atlas: atlas ${width}x${height} does not fit NTA1's u16 width/height."
  }
  if ($total -gt $ModuleBufferLimit) {
    throw "make-atlas: atlas would be $total bytes (${width}x${height} + 16), over the module's 64 KiB ($ModuleBufferLimit B) static buffer limit. Lower -Size or -Count."
  }

  # render
  $bmp = New-Object System.Drawing.Bitmap([int]$width, [int]$height, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.Clear([System.Drawing.Color]::Black)
  $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
  $brush = [System.Drawing.Brushes]::White
  for ($i = 0; $i -lt $Count; $i++) {
    $x = $i * $cellW
    $g.SetClip((New-Object System.Drawing.Rectangle($x, 0, $cellW, $cellH)))
    $g.DrawString([string][char]($First + $i), $font, $brush, [single]$x, [single]0, $fmt)
  }
  $g.ResetClip()
  $g.Flush()

  # 32bpp -> 1 byte coverage per pixel
  $rect = New-Object System.Drawing.Rectangle(0, 0, [int]$width, [int]$height)
  $data = $bmp.LockBits($rect, [System.Drawing.Imaging.ImageLockMode]::ReadOnly, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
  try {
    $stride = $data.Stride
    $raw = New-Object byte[] ($stride * [int]$height)
    [System.Runtime.InteropServices.Marshal]::Copy($data.Scan0, $raw, 0, $raw.Length)
  } finally { $bmp.UnlockBits($data) }

  $file = New-Object byte[] ([int]$total)
  $file[0] = 0x4E; $file[1] = 0x54; $file[2] = 0x41; $file[3] = 0x31   # "NTA1"
  $fields = @($width, $height, $cellW, $cellH, $First, $Count)
  for ($f = 0; $f -lt 6; $f++) {
    $file[4 + 2 * $f] = [byte]($fields[$f] -band 0xFF)
    $file[5 + 2 * $f] = [byte](($fields[$f] -shr 8) -band 0xFF)
  }
  $o = 16
  for ($y = 0; $y -lt $height; $y++) {
    $row = $y * $stride
    for ($x = 0; $x -lt $width; $x++) {
      $file[$o] = $raw[$row + 4 * $x + 1]   # BGRA in memory: +1 is green
      $o++
    }
  }

  if ($o -ne $total -or $file.Length -ne 16 + $width * $height) {
    throw "make-atlas: internal length mismatch: wrote $o, buffer $($file.Length), expected $(16 + $width * $height)."
  }

  $outPath = $PSCmdlet.GetUnresolvedProviderPathFromPSPath($Out)
  $outDir = Split-Path -Parent $outPath
  if ($outDir -and -not (Test-Path -LiteralPath $outDir)) { New-Item -ItemType Directory -Path $outDir | Out-Null }
  [System.IO.File]::WriteAllBytes($outPath, $file)
} finally {
  if ($g) { $g.Dispose() }
  if ($bmp) { $bmp.Dispose() }
  $font.Dispose()
  $family.Dispose()
}

$advance = if ($FloatWidths) {
  [string]::Format([System.Globalization.CultureInfo]::InvariantCulture, '{0:0.###} px (float; cell stays {1})', $maxAdvance, $cellW)
} else { "$cellW px" }
Write-Output "NTA1 atlas: $outPath"
Write-Output "font: $FontName, $Size px"
@(
  [pscustomobject]@{ Off = 4;  Field = 'width';       Value = $width }
  [pscustomobject]@{ Off = 6;  Field = 'height';      Value = $height }
  [pscustomobject]@{ Off = 8;  Field = 'cell_w';      Value = $cellW }
  [pscustomobject]@{ Off = 10; Field = 'cell_h';      Value = $cellH }
  [pscustomobject]@{ Off = 12; Field = 'first';       Value = $First }
  [pscustomobject]@{ Off = 14; Field = 'glyph_count'; Value = $Count }
) | Format-Table -AutoSize | Out-String -Stream | Where-Object { $_ }
Write-Output "widest advance: $advance"
Write-Output ("header bytes: " + (($file[0..15] | ForEach-Object { $_.ToString('X2') }) -join ' '))
Write-Output "length: $($file.Length) bytes (16 + $width * $height)"
