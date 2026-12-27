# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only

#requires -Version 7.0
<#
.SYNOPSIS
Compare native-size HUD captures without registration or rescaling.
.DESCRIPTION
ReferenceDir must contain alamo-expanded.png and alamo-bar-closed.png.
AtomicDir must contain soviet.ppm/soviet-collapsed.ppm (or matching PNGs).
The four inputs must be original 1160 x 620 frames. Outputs are written only
under OutputDir. Run the same script and reference with each Atomic capture
folder to compare successive builds under identical coordinates and metrics.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$ReferenceDir,
    [Parameter(Mandatory)][string]$AtomicDir,
    [Parameter(Mandatory)][string]$OutputDir
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName PresentationCore, WindowsBase
if (-not ('AtomicHudPixelComparison' -as [type])) {
    Add-Type -TypeDefinition @"
public static class AtomicHudPixelComparison
{
    public static double[] Compare(byte[] a, byte[] b, byte[] heat)
    {
        int exact = 0, near = 0, large = 0;
        long sum = 0;
        for (int i = 0; i < a.Length; i += 3)
        {
            int r = System.Math.Abs(a[i] - b[i]);
            int g = System.Math.Abs(a[i + 1] - b[i + 1]);
            int blue = System.Math.Abs(a[i + 2] - b[i + 2]);
            int max = System.Math.Max(r, System.Math.Max(g, blue));
            if (max == 0) exact++;
            if (max <= 4) near++;
            if (max >= 16) large++;
            sum += r + g + blue;
            heat[i] = (byte)System.Math.Min(255, max * 4);
            heat[i + 1] = (byte)System.Math.Min(255, System.Math.Max(0, (max - 32) * 3));
            heat[i + 2] = 0;
        }
        return new double[] { a.Length / 3, exact, near, large, (double)sum / a.Length };
    }
}
"@
}

$reference = (Resolve-Path -LiteralPath $ReferenceDir).Path
$atomic = (Resolve-Path -LiteralPath $AtomicDir).Path
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
$destination = (Resolve-Path -LiteralPath $OutputDir).Path

function Save-Png($bitmap, [string]$path) {
    $encoder = [Windows.Media.Imaging.PngBitmapEncoder]::new()
    $encoder.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($bitmap))
    $stream = [IO.File]::Create($path)
    try { $encoder.Save($stream) } finally { $stream.Dispose() }
}
function Read-Png([string]$path) {
    $image = [Windows.Media.Imaging.BitmapDecoder]::Create(
        [Uri]::new($path), [Windows.Media.Imaging.BitmapCreateOptions]::PreservePixelFormat,
        [Windows.Media.Imaging.BitmapCacheOption]::OnLoad).Frames[0]
    [Windows.Media.Imaging.FormatConvertedBitmap]::new($image, [Windows.Media.PixelFormats]::Rgb24, $null, 0)
}
function Read-Ppm([string]$path) {
    $bytes = [IO.File]::ReadAllBytes($path)
    $first = [Array]::IndexOf($bytes, [byte]10)
    $second = [Array]::IndexOf($bytes, [byte]10, $first + 1)
    $third = [Array]::IndexOf($bytes, [byte]10, $second + 1)
    if ($first -lt 0 -or $second -lt 0 -or $third -lt 0) { throw "Invalid PPM header: $path" }
    $magic = [Text.Encoding]::ASCII.GetString($bytes, 0, $first).Trim()
    $dimensions = [Text.Encoding]::ASCII.GetString($bytes, $first + 1, $second - $first - 1).Trim().Split(' ', [StringSplitOptions]::RemoveEmptyEntries)
    $range = [Text.Encoding]::ASCII.GetString($bytes, $second + 1, $third - $second - 1).Trim()
    if ($magic -ne 'P6' -or $dimensions.Count -ne 2 -or $range -ne '255') { throw "Expected RGB P6 PPM: $path" }
    $w = [int]$dimensions[0]; $h = [int]$dimensions[1]
    if ($w -ne 1160 -or $h -ne 620 -or $bytes.Length -ne $third + 1 + $w * $h * 3) { throw "Expected 1160 x 620 PPM: $path" }
    $rgb = [byte[]]::new($w * $h * 3)
    [Array]::Copy($bytes, $third + 1, $rgb, 0, $rgb.Length)
    [Windows.Media.Imaging.BitmapSource]::Create($w, $h, 96, 96, [Windows.Media.PixelFormats]::Rgb24, $null, $rgb, $w * 3)
}
function Read-Atomic([string]$stem) {
    $path = Join-Path $atomic $stem
    if (Test-Path -LiteralPath ($path + '.ppm')) { return Read-Ppm ($path + '.ppm') }
    Read-Png ($path + '.png')
}
$ve = Read-Png (Join-Path $reference 'alamo-expanded.png')
$vc = Read-Png (Join-Path $reference 'alamo-bar-closed.png')
$ae = Read-Atomic 'soviet'
$ac = Read-Atomic 'soviet-collapsed'
foreach ($frame in @($ve, $vc, $ae, $ac)) {
    if ($frame.PixelWidth -ne 1160 -or $frame.PixelHeight -ne 620) { throw 'Expected four original 1160 x 620 screenshots' }
}
$rows = [Collections.Generic.List[object]]::new()
function Compare-Region([string]$name, $ref, $actual, [int]$x, [int]$y, [int]$w, [int]$h) {
    $rect = [Windows.Int32Rect]::new($x, $y, $w, $h)
    $a = [byte[]]::new($w * $h * 3)
    $b = [byte[]]::new($a.Length)
    $heat = [byte[]]::new($a.Length)
    $ref.CopyPixels($rect, $a, $w * 3, 0)
    $actual.CopyPixels($rect, $b, $w * 3, 0)
    $m = [AtomicHudPixelComparison]::Compare($a, $b, $heat)
    $rows.Add([pscustomobject]@{
        region = $name; x = $x; y = $y; width = $w; height = $h
        pixels = [int]$m[0]; exact_rgb_pixels = [int]$m[1]
        exact_pct = [math]::Round(100 * $m[1] / $m[0], 2)
        delta_le_4_pct = [math]::Round(100 * $m[2] / $m[0], 2)
        any_channel_delta_16_pct = [math]::Round(100 * $m[3] / $m[0], 2)
        mean_absolute_channel_delta = [math]::Round($m[4], 2)
    })
    [Windows.Media.Imaging.BitmapSource]::Create($w, $h, 96, 96, [Windows.Media.PixelFormats]::Rgb24, $null, $heat, $w * 3)
}
$sideHeat = Compare-Region 'Right HUD' $ve $ae 992 0 168 620
$openHeat = Compare-Region 'Bottom expanded' $ve $ae 0 588 992 32
$closedHeat = Compare-Region 'Bottom collapsed' $vc $ac 0 588 992 32
foreach ($part in @(
    @('Funds / upper chrome', 0, 46), @('Offline radar', 46, 120),
    @('Repair / sell', 166, 36), @('Production tabs', 202, 33),
    @('Production grid', 235, 339), @('Footer / arrows', 574, 46)
)) { $null = Compare-Region $part[0] $ve $ae 992 $part[1] 168 $part[2] }
$rows | Export-Csv -LiteralPath (Join-Path $destination 'hud-pixel-metrics.csv') -NoTypeInformation
$rows | Format-Table region, pixels, exact_pct, delta_le_4_pct, any_channel_delta_16_pct, mean_absolute_channel_delta -AutoSize

$culture = [Globalization.CultureInfo]::InvariantCulture
$font = [Windows.Media.Typeface]::new('Segoe UI')
function Label($draw, [string]$text, [double]$x, [double]$y, [double]$size = 18) {
    $label = [Windows.Media.FormattedText]::new($text, $culture, [Windows.FlowDirection]::LeftToRight, $font, $size, [Windows.Media.Brushes]::WhiteSmoke, 1)
    $draw.DrawText($label, [Windows.Point]::new($x, $y))
}
function Draw-Bitmap($draw, $bitmap, [double]$x, [double]$y) {
    $draw.DrawImage($bitmap, [Windows.Rect]::new($x, $y, $bitmap.PixelWidth, $bitmap.PixelHeight))
}
function Crop($frame, [int]$x, [int]$y, [int]$w, [int]$h) {
    [Windows.Media.Imaging.CroppedBitmap]::new($frame, [Windows.Int32Rect]::new($x, $y, $w, $h))
}
function Begin-Image([int]$width, [int]$height) {
    $visual = [Windows.Media.DrawingVisual]::new()
    [Windows.Media.RenderOptions]::SetBitmapScalingMode($visual, [Windows.Media.BitmapScalingMode]::NearestNeighbor)
    $draw = $visual.RenderOpen()
    $draw.DrawRectangle([Windows.Media.Brushes]::Black, $null, [Windows.Rect]::new(0, 0, $width, $height))
    return @($visual, $draw)
}
function Finish-Image($visual, $draw, [int]$width, [int]$height, [string]$file) {
    $draw.Close()
    $image = [Windows.Media.Imaging.RenderTargetBitmap]::new($width, $height, 96, 96, [Windows.Media.PixelFormats]::Pbgra32)
    $image.Render($visual)
    Save-Png $image (Join-Path $destination $file)
}
$visual, $draw = Begin-Image 1030 1000
Label $draw 'The Alamo  |  1160 x 620  |  RGB delta, unregistered' 18 10 21
Label $draw 'Right HUD: reference / Atomic / difference' 18 45
Draw-Bitmap $draw (Crop $ve 992 0 168 620) 18 75
Draw-Bitmap $draw (Crop $ae 992 0 168 620) 220 75
Draw-Bitmap $draw $sideHeat 422 75
Label $draw 'Bottom bar: reference / Atomic / difference' 18 708
Draw-Bitmap $draw (Crop $ve 0 588 992 32) 18 740
Draw-Bitmap $draw (Crop $ae 0 588 992 32) 18 790
Draw-Bitmap $draw $openHeat 18 840
Label $draw '1:1 crops; world rows 585–587 are excluded.' 18 895 16
Finish-Image $visual $draw 1030 1000 'hud-pixel-diff.png'
$visual, $draw = Begin-Image 1030 205
Label $draw 'Collapsed bottom bar: reference / Atomic / difference' 18 8
Draw-Bitmap $draw (Crop $vc 0 588 992 32) 18 42
Draw-Bitmap $draw (Crop $ac 0 588 992 32) 18 94
Draw-Bitmap $draw $closedHeat 18 146
Finish-Image $visual $draw 1030 205 'hud-collapsed-pixel-diff.png'
$visual, $draw = Begin-Image 2365 1383
Label $draw 'The Alamo  |  original unregistered screenshots' 15 8 23
Label $draw 'Reference: expanded' 15 48 20
Label $draw 'Atomic: expanded' 1190 48 20
Draw-Bitmap $draw $ve 15 80
Draw-Bitmap $draw $ae 1190 80
Label $draw 'Reference: collapsed' 15 714 20
Label $draw 'Atomic: collapsed' 1190 714 20
Draw-Bitmap $draw $vc 15 746
Draw-Bitmap $draw $ac 1190 746
Finish-Image $visual $draw 2365 1383 'alamo-vera20k-atomic.png'
