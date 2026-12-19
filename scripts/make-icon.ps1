# Renders assets/icon.ico (16-256 px, PNG-compressed entries) and assets/icon-256.png:
# an icy snowflake on a dark rounded square. Re-run after changing the design.
param([string]$OutDir = (Join-Path $PSScriptRoot '..\assets'))
Add-Type -AssemblyName System.Drawing

function New-IconPng([int]$size) {
    $bmp = New-Object System.Drawing.Bitmap $size, $size, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'; $g.PixelOffsetMode = 'HighQuality'
    $g.Clear([System.Drawing.Color]::Transparent)
    $s = $size / 256.0
    # Rounded square background.
    $r = 56 * $s; $pad = 8 * $s; $w = $size - 2 * $pad
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $path.AddArc($pad, $pad, 2*$r, 2*$r, 180, 90)
    $path.AddArc($pad + $w - 2*$r, $pad, 2*$r, 2*$r, 270, 90)
    $path.AddArc($pad + $w - 2*$r, $pad + $w - 2*$r, 2*$r, 2*$r, 0, 90)
    $path.AddArc($pad, $pad + $w - 2*$r, 2*$r, 2*$r, 90, 90)
    $path.CloseFigure()
    $bg = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
        (New-Object System.Drawing.PointF 0, 0), (New-Object System.Drawing.PointF 0, $size),
        [System.Drawing.Color]::FromArgb(255, 39, 39, 46), [System.Drawing.Color]::FromArgb(255, 16, 16, 20))
    $g.FillPath($bg, $path)
    # Snowflake: 6 arms, each with two pairs of branches.
    $c = $size / 2.0
    $width = [Math]::Max(1.5, 14 * $s)
    $pen = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(255, 124, 196, 255)), $width
    $pen.StartCap = 'Round'; $pen.EndCap = 'Round'
    $arm = 78 * $s
    for ($i = 0; $i -lt 6; $i++) {
        $a = [Math]::PI / 3 * $i - [Math]::PI / 2
        $dx = [Math]::Cos($a); $dy = [Math]::Sin($a)
        $g.DrawLine($pen, [float]$c, [float]$c, [float]($c + $dx * $arm), [float]($c + $dy * $arm))
        if ($size -ge 32) {
            foreach ($t in 0.45, 0.75) {
                $bx = $c + $dx * $arm * $t; $by = $c + $dy * $arm * $t
                $len = 26 * $s * (1.15 - $t * 0.5)
                foreach ($sgn in -1, 1) {
                    $b = $a + $sgn * [Math]::PI / 4
                    $g.DrawLine($pen, [float]$bx, [float]$by, [float]($bx + [Math]::Cos($b) * $len), [float]($by + [Math]::Sin($b) * $len))
                }
            }
        }
    }
    $g.Dispose()
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
    return ,$ms.ToArray()
}

New-Item -ItemType Directory -Force $OutDir | Out-Null
$sizes = 16, 24, 32, 48, 64, 128, 256
$pngs = @{}; foreach ($sz in $sizes) { $pngs[$sz] = New-IconPng $sz }
[IO.File]::WriteAllBytes((Join-Path $OutDir 'icon-256.png'), $pngs[256])

# ICO container with PNG-compressed images.
$ms = New-Object System.IO.MemoryStream
$bw = New-Object System.IO.BinaryWriter $ms
$bw.Write([UInt16]0); $bw.Write([UInt16]1); $bw.Write([UInt16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
foreach ($sz in $sizes) {
    $d = if ($sz -ge 256) { 0 } else { $sz }
    $bw.Write([byte]$d); $bw.Write([byte]$d); $bw.Write([byte]0); $bw.Write([byte]0)
    $bw.Write([UInt16]1); $bw.Write([UInt16]32)
    $bw.Write([UInt32]$pngs[$sz].Length); $bw.Write([UInt32]$offset)
    $offset += $pngs[$sz].Length
}
foreach ($sz in $sizes) { $bw.Write($pngs[$sz]) }
$bw.Flush()
[IO.File]::WriteAllBytes((Join-Path $OutDir 'icon.ico'), $ms.ToArray())
Write-Host "Wrote icon.ico and icon-256.png to $OutDir"
