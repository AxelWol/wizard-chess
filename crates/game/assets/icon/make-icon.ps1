# Draws the Windows icon in every size Windows asks for, from 16 to 256 pixels.
#   .\make-icon.ps1            writes stonewake.ico next to this script
#   .\make-icon.ps1 -Sheet x.png    also saves all sizes in one picture
param([string]$Sheet)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

function New-Shape([single[]]$xy, [single]$tension = 0.25) {
    $pts = for ($i = 0; $i -lt $xy.Count; $i += 2) { [Drawing.PointF]::new($xy[$i], $xy[$i + 1]) }
    $p = [Drawing.Drawing2D.GraphicsPath]::new()
    if ($tension) { $p.AddClosedCurve([Drawing.PointF[]]$pts, $tension) } else { $p.AddPolygon([Drawing.PointF[]]$pts) }
    , $p
}
function New-Paint([string]$from, [string]$to, [single]$angle) {
    $c = [Drawing.ColorTranslator]
    [Drawing.Drawing2D.LinearGradientBrush]::new([Drawing.RectangleF]::new(0, 0, 256, 256), $c::FromHtml($from), $c::FromHtml($to), $angle)
}

# Drawn on a 256 x 256 sheet and scaled down. Small sizes leave out the fine detail.
function New-Picture([int]$size) {
    $over = 4
    $big = [Drawing.Bitmap]::new($size * $over, $size * $over)
    $g = [Drawing.Graphics]::FromImage($big)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'HighQuality'
    $g.ScaleTransform($size * $over / 256, $size * $over / 256)
    $small = $size -lt 40

    $edge = if ($small) { 4 } else { 8 }
    $r = 52
    $tile = [Drawing.Drawing2D.GraphicsPath]::new()
    $f = 256 - $edge - $r
    $tile.AddArc($edge, $edge, $r, $r, 180, 90); $tile.AddArc($f, $edge, $r, $r, 270, 90)
    $tile.AddArc($f, $f, $r, $r, 0, 90); $tile.AddArc($edge, $f, $r, $r, 90, 90); $tile.CloseFigure()
    $g.FillPath((New-Paint '#33466b' '#0d1220' 90), $tile)
    if (-not $small) { $g.DrawPath([Drawing.Pen]::new((New-Paint '#f0cd86' '#7a5426' 60), 8), $tile) }

    $blade = New-Shape @(74, 82, 30, 22, 100, 66) 0
    $neck = New-Shape @(
        122, 48, 136, 26, 148, 54, 178, 74, 204, 116, 212, 170, 208, 226, 84, 226,
        88, 200, 118, 168, 126, 146, 104, 152, 82, 168, 62, 178, 44, 168, 40, 150, 58, 122, 74, 90, 96, 62) 0.2
    $g.FillPath((New-Paint '#ffffff' '#a9a190' 70), $neck)
    if (-not $small) {
        $g.DrawPath([Drawing.Pen]::new([Drawing.Color]::FromArgb(150, 20, 22, 34), 4), $neck)
        # Mane
        $pen = [Drawing.Pen]::new([Drawing.Color]::FromArgb(120, 70, 62, 56), 6)
        $pen.StartCap = $pen.EndCap = 'Round'
        $g.DrawBezier($pen, 146, 78, 172, 100, 186, 136, 188, 196)
        $g.DrawBezier($pen, 132, 88, 154, 110, 166, 142, 164, 196)
        $g.FillEllipse([Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(150, 60, 52, 48)), 53, 148, 10, 8)
    }
    $g.FillPath((New-Paint '#ffe2a0' '#b8762c' 60), $blade)
    $e = if ($small) { 24 } else { 18 }
    $g.FillEllipse([Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml('#1c5f9c')), 100 - $e / 2, 100 - $e / 2, $e, $e)
    if (-not $small) { $g.FillEllipse([Drawing.Brushes]::White, 96, 96, 8, 8) }
    # Bronze collar at the foot
    $g.FillRectangle((New-Paint '#f0cd86' '#a3682a' 0), 72, 204, 146, 24)
    $g.Dispose()

    $out = [Drawing.Bitmap]::new($size, $size, [Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [Drawing.Graphics]::FromImage($out)
    $g.InterpolationMode = 'HighQualityBicubic'; $g.PixelOffsetMode = 'HighQuality'; $g.CompositingMode = 'SourceCopy'
    $wrap = [Drawing.Imaging.ImageAttributes]::new(); $wrap.SetWrapMode('TileFlipXY')
    $g.DrawImage($big, [Drawing.Rectangle]::new(0, 0, $size, $size), 0, 0, $big.Width, $big.Height, 'Pixel', $wrap)
    $g.Dispose(); $big.Dispose()
    , $out
}

# Large pictures are stored as PNG, small ones as plain bitmaps, which every program can read.
function Get-Bytes([Drawing.Bitmap]$b) {
    $m = [IO.MemoryStream]::new()
    if ($b.Width -ge 128) { $b.Save($m, [Drawing.Imaging.ImageFormat]::Png); return , $m.ToArray() }
    $n = $b.Width
    $w = [IO.BinaryWriter]::new($m)
    $w.Write([int]40); $w.Write([int]$n); $w.Write([int]($n * 2)); $w.Write([int16]1); $w.Write([int16]32)
    1..6 | ForEach-Object { $w.Write([int]0) }
    $row = [int][math]::Ceiling($n / 32) * 4
    $mask = [byte[]]::new($row * $n)
    for ($y = $n - 1; $y -ge 0; $y--) {
        for ($x = 0; $x -lt $n; $x++) {
            $c = $b.GetPixel($x, $y)
            $w.Write([byte[]]@($c.B, $c.G, $c.R, $c.A))
            if ($c.A -eq 0) { $i = ($n - 1 - $y) * $row + ($x -shr 3); $mask[$i] = $mask[$i] -bor (128 -shr ($x -band 7)) }
        }
    }
    $w.Write($mask); $w.Flush()
    , $m.ToArray()
}

$sizes = 16, 20, 24, 28, 30, 32, 36, 40, 48, 56, 60, 64, 72, 80, 96, 128, 256
$pictures = foreach ($s in $sizes) { New-Picture $s }
$data = foreach ($p in $pictures) { , (Get-Bytes $p) }
$file = [IO.File]::Create((Join-Path $PSScriptRoot 'stonewake.ico'))
$w = [IO.BinaryWriter]::new($file)
$w.Write([int16]0); $w.Write([int16]1); $w.Write([int16]$sizes.Count)
$at = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $side = [byte]($sizes[$i] % 256)
    $w.Write($side); $w.Write($side); $w.Write([int16]0); $w.Write([int16]1); $w.Write([int16]32)
    $w.Write([int]$data[$i].Length); $w.Write([int]$at)
    $at += $data[$i].Length
}
foreach ($d in $data) { $w.Write([byte[]]$d) }
$w.Close()

if ($Sheet) {
    $b = [Drawing.Bitmap]::new(1180, 270)
    $g = [Drawing.Graphics]::FromImage($b)
    $g.Clear([Drawing.Color]::White); $g.FillRectangle([Drawing.Brushes]::Black, 0, 135, 1180, 135)
    $x = 4
    foreach ($p in $pictures) { $g.DrawImage($p, $x, 4, $p.Width, $p.Height); if ($p.Width -le 128) { $g.DrawImage($p, $x, 139, $p.Width, $p.Height) }; $x += $p.Width + 4 }
    $b.Save($Sheet)
}
