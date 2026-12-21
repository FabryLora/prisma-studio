param([switch]$Software, [switch]$Vertical)
$ErrorActionPreference = "Stop"
$testPath = Join-Path $env:TEMP "prisma-test"
New-Item -ItemType Directory -Force -Path $testPath | Out-Null
$runPath = Join-Path $testPath ([guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $runPath | Out-Null
$binary = Join-Path $PSScriptRoot "target/release/prisma-studio.exe"
cargo build --release --locked --manifest-path (Join-Path $PSScriptRoot "Cargo.toml")
if ($LASTEXITCODE -ne 0) { throw "Falló la compilación" }
ffmpeg -nostdin -y -loglevel error -f lavfi -i sine=frequency=440:duration=8 -ar 48000 "$testPath/prueba.wav"
if ($LASTEXITCODE -ne 0) { throw "Falló el audio de prueba" }

function Confirm-SharedMedia([string]$runPath){
    # Se extraen los bloques de imagen y audio sin volver a codificar.
    # SRT llega tarde. Su contenido tiene que ser un tramo continuo de RTMP.
    foreach ($name in "29471.flv","srt.ts") {
        ffmpeg -nostdin -y -v error -i "$runPath/$name" -map 0:v -c copy -bsf:v 'h264_mp4toannexb,filter_units=pass_types=1|5' -f h264 "$runPath/$name.h264" -map 0:a -c copy -f adts "$runPath/$name.aac"
        if ($LASTEXITCODE -ne 0) {throw "Error al extraer $name"}
    }
    foreach ($stream in "h264","aac") {
        $encoded = foreach ($name in "29471.flv","srt.ts") {
            $raw=[Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes("$runPath/$name.$stream"))
            if ($stream -eq "h264") { $raw = $raw -replace "\x00{2,}\x01", ([string][char]0+[char]0+[char]1) }
            $raw
        }
        if ($encoded[1].Length -lt 100 -or $encoded[0].IndexOf($encoded[1],[StringComparison]::Ordinal) -lt 0) {
            throw "El contenido $stream de SRT no coincide con RTMP"
        }
    }
}

$receivers = @()
try {
    $ports = @(29471,29472)
    if ($Vertical) { $ports += 29475 }
    foreach ($port in $ports) {
        $receivers += Start-Process -FilePath ffmpeg.exe -WindowStyle Hidden -PassThru -WorkingDirectory $runPath -RedirectStandardError "$runPath/$port.log" -ArgumentList "-nostdin -loglevel error -listen 1 -timeout 15 -i rtmp://127.0.0.1:$port/live/test -c copy $port.flv"
    }
    $receivers += Start-Process -FilePath ffmpeg.exe -WindowStyle Hidden -PassThru -WorkingDirectory $runPath -RedirectStandardError "$runPath/srt.log" -ArgumentList "-nostdin -loglevel error -i srt://127.0.0.1:29474?mode=listener&listen_timeout=15000000 -c copy srt.ts"
    $flags = "--smoke --loopback --failure --srt"
    if ($Vertical) { $flags += " --dual" }
    if ($Software) { $flags += " --software" }
    $studio = Start-Process -FilePath $binary -ArgumentList $flags -WindowStyle Hidden -PassThru -Wait -RedirectStandardOutput "$runPath/motor.log" -RedirectStandardError "$runPath/error.log"
    if ($studio.ExitCode -ne 0) { throw "Falló el motor. Revisá $runPath" }
    foreach ($proc in $receivers) {
        if (-not $proc.WaitForExit(8000)) { throw "El receptor no terminó" }
    }
    $hashes = foreach ($port in 29471,29472) {
        $streams = @(ffmpeg -v error -i "$runPath/$port.flv" -map 0:v -map 0:a -c copy -f streamhash -hash sha256 -)
        if ($LASTEXITCODE -ne 0 -or $streams.Length -ne 2) { throw "Faltan pistas en $port" }
        $streams -join "|"
    }
    if ($hashes[0] -ne $hashes[1]) { throw "Los flujos RTMP difieren" }
    $codecs = ffprobe -v error -show_entries stream=codec_name -of csv=p=0 "$runPath/srt.ts"
    if ($LASTEXITCODE -ne 0 -or "h264" -notin $codecs -or "aac" -notin $codecs) { throw "Faltan pistas SRT" }
    Confirm-SharedMedia $runPath
    $log = Get-Content -LiteralPath "$runPath/motor.log"
    if ($Vertical) {
        $dims = ffprobe -v error -select_streams v:0 -show_entries stream=width,height -of csv=p=0 "$runPath/29475.flv"
        $audio = ffprobe -v error -select_streams a:0 -show_entries stream=codec_name -of csv=p=0 "$runPath/29475.flv"
        if ($dims -ne '720,1280' -or $audio -ne 'aac') { throw "Formato vertical inesperado" }
        if (@($log -match "encoder 'Prisma vertical H264'.*created").Count -ne 1) { throw "Falta el codificador vertical" }
        Write-Output "Vertical simultáneo confirmado a 720 x 1280 con AAC."
    }
    if (-not ($log -match "Fallo previsto")) { throw "No se detectó la desconexión esperada" }
    if (@($log -match "encoder 'Prisma H264'.*created").Count -ne 1) { throw "Revisá el número de codificadores" }
    if (@($log -match "encoder 'Prisma AAC 1'.*created").Count -ne 1) { throw "Revisá el número de codificadores de audio" }
    Write-Output "Ambos RTMP idénticos, H.264 y AAC de SRT coinciden con RTMP, fallo aislado. Resultados en $runPath"
} finally {
    foreach ($proc in $receivers) {
        if (-not $proc.HasExited) { $proc.Kill() }
        $proc.Dispose()
    }
}
