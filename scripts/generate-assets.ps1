# Generates the Chronos visual identity (logo + icons) using .NET System.Drawing.
# Reproducible: run `powershell -ExecutionPolicy Bypass -File scripts/generate-assets.ps1`
Add-Type -AssemblyName System.Drawing

$root = Split-Path -Parent $PSScriptRoot
$logoDir = Join-Path $root "assets\logo"
$iconDir = Join-Path $root "assets\icons"
$appIconDir = Join-Path $root "assets\app_icons"
New-Item -ItemType Directory -Force -Path $logoDir, $iconDir, $appIconDir | Out-Null

function New-RoundedPath([float]$x, [float]$y, [float]$w, [float]$h, [float]$r) {
    $p = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = $r * 2
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    return $p
}

function New-ChronosBitmap([int]$size) {
    $bmp = New-Object System.Drawing.Bitmap($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)

    $s = $size / 1024.0
    $pad = 24 * $s
    $radius = 210 * $s

    # Dark rounded card with a vertical gradient.
    $bg = New-RoundedPath $pad $pad ($size - 2 * $pad) ($size - 2 * $pad) $radius
    $rect = New-Object System.Drawing.RectangleF(0, 0, $size, $size)
    $brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush($rect,
        [System.Drawing.Color]::FromArgb(255, 30, 34, 43),
        [System.Drawing.Color]::FromArgb(255, 12, 14, 18), 90.0)
    $g.FillPath($brush, $bg)
    $brush.Dispose()

    # Subtle inner rim.
    $rim = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(38, 255, 255, 255), [float](2 * $s))
    $g.DrawPath($rim, $bg)
    $rim.Dispose()

    $cx = $size / 2.0
    $cy = $size / 2.0
    $r = 292 * $s
    $width = 58 * $s

    # Track ring.
    $track = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(255, 38, 44, 56), [float]$width)
    $g.DrawEllipse($track, [float]($cx - $r), [float]($cy - $r), [float](2 * $r), [float](2 * $r))
    $track.Dispose()

    # Progress arc (270 degrees) with teal -> indigo gradient.
    $start = 42.0
    $sweep = 276.0
    $steps = 240
    $c1 = [System.Drawing.Color]::FromArgb(255, 79, 209, 197)
    $c2 = [System.Drawing.Color]::FromArgb(255, 124, 140, 255)
    for ($i = 0; $i -lt $steps; $i++) {
        $t0 = $i / $steps
        $t1 = ($i + 1) / $steps
        $a0 = ($start + $sweep * $t0) * [Math]::PI / 180.0
        $a1 = ($start + $sweep * $t1) * [Math]::PI / 180.0
        $cr = [int]($c1.R + ($c2.R - $c1.R) * $t0)
        $cg = [int]($c1.G + ($c2.G - $c1.G) * $t0)
        $cb = [int]($c1.B + ($c2.B - $c1.B) * $t0)
        $pen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(255, $cr, $cg, $cb), [float]($width + 0.6))
        $pen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
        $pen.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
        $p0 = New-Object System.Drawing.PointF([float]($cx + $r * [Math]::Cos($a0)), [float]($cy + $r * [Math]::Sin($a0)))
        $p1 = New-Object System.Drawing.PointF([float]($cx + $r * [Math]::Cos($a1)), [float]($cy + $r * [Math]::Sin($a1)))
        $g.DrawLine($pen, $p0, $p1)
        $pen.Dispose()
    }

    # Clock hands.
    $handColor = [System.Drawing.Color]::FromArgb(255, 240, 244, 252)
    $pen = New-Object System.Drawing.Pen($handColor, [float](52 * $s))
    $pen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
    $pen.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
    $g.DrawLine($pen, [float]$cx, [float]$cy, [float]$cx, [float]($cy - 148 * $s))
    $pen.Dispose()

    $pen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(255, 124, 140, 255), [float](38 * $s))
    $pen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
    $pen.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
    $g.DrawLine($pen, [float]$cx, [float]$cy, [float]($cx + 118 * $s), [float]($cy + 74 * $s))
    $pen.Dispose()

    $dot = New-Object System.Drawing.SolidBrush($handColor)
    $dr = 34 * $s
    $g.FillEllipse($dot, [float]($cx - $dr), [float]($cy - $dr), [float](2 * $dr), [float](2 * $dr))
    $dot.Dispose()

    $g.Dispose()
    return $bmp
}

function Save-Png($bmp, [string]$path) {
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
}

# Master logo + downscaled exports.
$master = New-ChronosBitmap 1024
Save-Png $master (Join-Path $logoDir "chronos-logo-1024.png")
$master.Dispose()

foreach ($size in @(512, 256, 128, 64, 48, 32, 24, 16)) {
    $bmp = New-ChronosBitmap $size
    Save-Png $bmp (Join-Path $iconDir ("chronos-{0}.png" -f $size))
    $bmp.Dispose()
}

$bmp512 = New-ChronosBitmap 512
Save-Png $bmp512 (Join-Path $logoDir "chronos-logo-512.png")
$bmp512.Dispose()

$bmp256 = New-ChronosBitmap 256
Save-Png $bmp256 (Join-Path $logoDir "chronos-logo.png")
Save-Png $bmp256 (Join-Path $iconDir "icon_256.png")
$bmp256.Dispose()

# Tray icons: dedicated high-contrast variants at small sizes.
foreach ($size in @(32, 24, 20)) {
    $bmp = New-ChronosBitmap $size
    Save-Png $bmp (Join-Path $iconDir ("tray-{0}.png" -f $size))
    if ($size -eq 32) { Save-Png $bmp (Join-Path $iconDir "tray.png") }
    $bmp.Dispose()
}

# Default application placeholder icon.
$bmp = New-ChronosBitmap 64
Save-Png $bmp (Join-Path $appIconDir "default.png")
$bmp.Dispose()

# Multi-resolution ICO built from PNG payloads (supported by Windows Vista+).
function New-Ico([string]$outPath, [int[]]$sizes) {
    $images = @()
    foreach ($s in $sizes) {
        $bmp = New-ChronosBitmap $s
        $ms = New-Object System.IO.MemoryStream
        $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
        $bmp.Dispose()
        $images += ,@($s, $ms.ToArray())
    }
    $fs = [System.IO.File]::Create($outPath)
    $bw = New-Object System.IO.BinaryWriter($fs)
    $bw.Write([UInt16]0)             # reserved
    $bw.Write([UInt16]1)             # type: icon
    $bw.Write([UInt16]$images.Count)
    $offset = 6 + 16 * $images.Count
    foreach ($img in $images) {
        $s = $img[0]
        $bw.Write([Byte]($(if ($s -ge 256) { 0 } else { $s })))
        $bw.Write([Byte]($(if ($s -ge 256) { 0 } else { $s })))
        $bw.Write([Byte]0)           # palette
        $bw.Write([Byte]0)           # reserved
        $bw.Write([UInt16]1)         # color planes
        $bw.Write([UInt16]32)        # bpp
        $bw.Write([UInt32]$img[1].Length)
        $bw.Write([UInt32]$offset)
        $offset += $img[1].Length
    }
    foreach ($img in $images) { $bw.Write($img[1]) }
    $bw.Flush()
    $bw.Close()
}

New-Ico (Join-Path $iconDir "chronos.ico") @(16, 20, 24, 32, 40, 48, 64, 128, 256)
New-Ico (Join-Path $iconDir "tray.ico") @(16, 20, 24, 32)

Write-Host "Chronos assets generated in $root\assets"
