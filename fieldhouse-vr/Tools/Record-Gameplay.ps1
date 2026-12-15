<#
.SYNOPSIS
  Records a gameplay session: the screen (gdigrab + NVENC), the webcam with its mic, and the game's own audio,
  then builds game.mp4, camera.mp4 and combined.mp4 (gameplay with a webcam inset).

.DESCRIPTION
  Made for a hybrid-GPU Windows laptop playing PC VR over Quest Link:
  - Power check first: refuses to start off the charger or under -MinBattery %, warns every 30 s while recording.
  - Screen: gdigrab (ddagrab fails on hybrid GPUs with "Selected output not supported"), 60 fps, no cursor, h264_nvenc.
  - Webcam: a separate ffmpeg (dshow, MJPEG 1280x720@30, libx264) with the webcam's own mic; restarted if it dies.
    "Meta Quest" virtual cameras are skipped.
  - Crash safety: both write 30 s MKV segments. ffmpeg is stopped with 'q' on stdin (killed only after 10 s).
    If the screen capture dies it restarts with a new run prefix and the gap is logged.
  - Game audio: Link sends the game's sound to the headset and there's no loopback device, so the game writes its own
    mix to a WAV (-AudioArg, e.g. -captureAudio) with the UTC time of the first sample in <wav>.start.txt. The audio is
    lined up against the screen-capture start (+250 ms for gdigrab's first frame) with real silence (adelay), not an
    MP4 edit list, so it plays in sync everywhere.
  - If the game is already running, that copy is recorded (a second launch would close the first in the headset).
  - Recording stops when the game exits, when <session>\STOP appears, or after -MaxSeconds.
  - A power log (nvidia-smi + battery) runs alongside until the game exits: <session>\power.csv.

  Output: <OutRoot>\session_<yyyy-MM-dd_HH-mm-ss>\ game.mp4, camera.mp4, combined.mp4, power.csv, recorder.log,
  session.json, game-player.log, game.wav.

.EXAMPLE
  .\Record-Gameplay.ps1                      # Fieldhouse: launch full screen (or attach) and record until it exits
.EXAMPLE
  .\Record-Gameplay.ps1 -MaxSeconds 40 -GameArgs '-venue','2'   # a short test
#>
[CmdletBinding()]
param(
    [string]$Game = 'Fieldhouse',
    # default: ..\Build\Win\Fieldhouse.exe next to this script
    [string]$Exe = '',
    [string]$ProcessName = 'Fieldhouse',
    # the game's own audio hook; empty if the game has none
    [string]$AudioArg = '-captureAudio',
    [string[]]$GameArgs = @(),
    [string]$GameLog = (Join-Path $env:USERPROFILE 'AppData\LocalLow\Fieldhouse\Fieldhouse VR\Player.log'),
    [string]$OutRoot = '',
    [string]$Ffmpeg = 'c:\ffmpeg\bin\ffmpeg.exe',
    [int]$MinBattery = 30,
    [int]$WarnBattery = 15,
    [int]$MaxSeconds = 0,
    [switch]$NoCamera,
    [switch]$KeepParts
)

$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
if (-not $Exe) { $Exe = [IO.Path]::GetFullPath((Join-Path $here '..\Build\Win\Fieldhouse.exe')) }
if (-not $OutRoot) { $OutRoot = Join-Path $env:USERPROFILE "Videos\$Game" }
$Ffprobe = Join-Path (Split-Path $Ffmpeg) 'ffprobe.exe'
$script:LogFile = $null

function Log([string]$msg, [switch]$Warn) {
    $line = '[{0:HH:mm:ss}] {1}{2}' -f (Get-Date), $(if ($Warn) { 'WARNING: ' } else { '' }), $msg
    Write-Host $line
    if ($script:LogFile) {
        # another program (indexer, antivirus, sync) may hold the file for a moment: retry, never fail the recording
        for ($i = 0; $i -lt 5; $i++) {
            try { [IO.File]::AppendAllText($script:LogFile, $line + "`r`n", [Text.Encoding]::UTF8); break } catch { Start-Sleep -Milliseconds 200 }
        }
    }
    if ($Warn) { try { [console]::Beep(880, 250) } catch {} }
}

# Run a console tool and return stdout+stderr as text, without PowerShell 5.1 turning stderr into errors.
function Invoke-Text([string]$file, [string]$arguments) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $file; $psi.Arguments = $arguments
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    $p = [System.Diagnostics.Process]::Start($psi)
    $errTask = $p.StandardError.ReadToEndAsync()
    $out = $p.StandardOutput.ReadToEnd()
    $p.WaitForExit()
    [pscustomobject]@{ Code = $p.ExitCode; Text = $out + $errTask.Result }
}

# ------------------------------------------------------------------ power

function Get-Power {
    $b = Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue | Select-Object -First 1
    $s = Get-CimInstance -Namespace root\wmi -ClassName BatteryStatus -ErrorAction SilentlyContinue | Select-Object -First 1
    $pct = if ($b) { [int]$b.EstimatedChargeRemaining } else { $null }
    $online = if ($s) { [bool]$s.PowerOnline } elseif ($b) { $b.BatteryStatus -eq 2 } else { $true }
    [pscustomobject]@{ HasBattery = [bool]$b; Percent = $pct; Online = $online; Charging = $(if ($s) { [bool]$s.Charging } else { $null }) }
}

$pw = Get-Power
if ($pw.HasBattery) {
    Log ("Power: battery {0}%, charger {1}" -f $pw.Percent, $(if ($pw.Online) { 'connected' } else { 'NOT connected' }))
    if (-not $pw.Online) { Log 'Refusing to record: plug in the charger first (the GPU throttles hard on battery).' -Warn; exit 2 }
    if ($pw.Percent -lt $MinBattery) { Log "Refusing to record: battery is under $MinBattery%. Let it charge first." -Warn; exit 2 }
}

if (-not (Test-Path $Ffmpeg)) { Log "ffmpeg not found at $Ffmpeg" -Warn; exit 3 }

# ------------------------------------------------------------------ session folder

$session = Join-Path $OutRoot ('session_' + (Get-Date -Format 'yyyy-MM-dd_HH-mm-ss'))
$parts = Join-Path $session 'parts'
New-Item -ItemType Directory -Force -Path $parts | Out-Null
$script:LogFile = Join-Path $session 'recorder.log'
$stopFile = Join-Path $session 'STOP'
Log "Session: $session"

# ------------------------------------------------------------------ the game: attach or launch

$wav = $null
$launched = $false
$gameProc = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Select-Object -First 1
if ($gameProc) {
    Log "$Game is already running (pid $($gameProc.Id)): recording that copy, not launching another."
    $cmd = (Get-CimInstance Win32_Process -Filter "ProcessId=$($gameProc.Id)").CommandLine
    if ($AudioArg -and $cmd -match ([regex]::Escape($AudioArg) + '\s+("([^"]+)"|(\S+))')) {
        $wav = if ($Matches[2]) { $Matches[2] } else { $Matches[3] }
        Log "Game audio: the running copy is writing $wav"
    }
    else {
        Log "The running copy wasn't started with $AudioArg, so there will be NO game audio. Close it and run this again to launch it with audio." -Warn
    }
}
else {
    if (-not (Test-Path $Exe)) { Log "Game not found: $Exe" -Warn; exit 3 }
    # (PowerShell variable names ignore case: don't reuse $Game / $GameArgs for locals)
    $launchArgs = @('-screen-fullscreen', '1', '-window-mode', 'borderless')
    if ($AudioArg) { $wav = Join-Path $session 'game.wav'; $launchArgs += @($AudioArg, "`"$wav`"") }
    else { Log "This game has no audio hook: game.mp4 will have no game sound." -Warn }
    $launchArgs += $GameArgs
    $gameProc = Start-Process -FilePath $Exe -ArgumentList $launchArgs -PassThru
    $launched = $true
    Log "Launched $Game full screen (pid $($gameProc.Id))."
    $t0 = Get-Date
    while ($gameProc.MainWindowHandle -eq 0 -and ((Get-Date) - $t0).TotalSeconds -lt 60 -and -not $gameProc.HasExited) { Start-Sleep -Milliseconds 250; $gameProc.Refresh() }
    Start-Sleep -Seconds 1
}
$gamePid = $gameProc.Id

# ------------------------------------------------------------------ ffmpeg processes

function Start-Ff([string]$arguments, [string]$report) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Ffmpeg
    $psi.Arguments = $arguments
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardInput = $true   # 'q' here stops it cleanly
    # FFREPORT keeps a log per process; ':' in the path must be escaped as '\:'
    $psi.EnvironmentVariables['FFREPORT'] = 'file=' + (($report -replace '\\', '/') -replace ':', '\:') + ':level=24'
    [System.Diagnostics.Process]::Start($psi)
}

function Stop-Ff($p, [string]$name) {
    if (-not $p -or $p.HasExited) { return }
    try { $p.StandardInput.Write('q'); $p.StandardInput.Flush() } catch {}
    if (-not $p.WaitForExit(10000)) {
        Log "$name didn't stop within 10 s of 'q'; killing it." -Warn
        try { $p.Kill(); $p.WaitForExit(3000) | Out-Null } catch {}
    }
}

$screenRuns = New-Object System.Collections.ArrayList
function Start-Screen {
    $run = $screenRuns.Count + 1
    $out = Join-Path $parts ("screen_r{0}_%04d.mkv" -f $run)
    $a = '-hide_banner -nostats -loglevel error -f gdigrab -framerate 60 -draw_mouse 0 -i desktop ' +
         '-vf "crop=trunc(iw/2)*2:trunc(ih/2)*2" -c:v h264_nvenc -preset p4 -rc vbr -cq 21 -b:v 0 -pix_fmt yuv420p ' +
         '-force_key_frames "expr:gte(t,n_forced*30)" -forced-idr 1 ' +
         "-f segment -segment_time 30 -reset_timestamps 1 -segment_format matroska `"$out`""
    $started = [DateTime]::UtcNow
    $p = Start-Ff $a (Join-Path $parts ("ffmpeg_screen_r{0}.log" -f $run))
    [void]$screenRuns.Add([pscustomobject]@{ Run = $run; Proc = $p; StartUtc = $started.AddMilliseconds(250); EndUtc = $null })
    Log ("Screen capture run {0} started (gdigrab 60 fps, h264_nvenc)." -f $run)
}

# webcam devices: first real camera (skip the Meta Quest virtual ones) and its own microphone
$camVideo = $null; $camAudio = $null
if (-not $NoCamera) {
    $list = (Invoke-Text $Ffmpeg '-hide_banner -list_devices true -f dshow -i dummy').Text -split "`r?`n"
    $videos = @($list | Where-Object { $_ -match '"([^"]+)" \(video\)' } | ForEach-Object { $Matches[1] } | Where-Object { $_ -notmatch 'Meta Quest' })
    $audios = @($list | Where-Object { $_ -match '"([^"]+)" \(audio\)' } | ForEach-Object { $Matches[1] })
    if ($videos.Count -gt 0) {
        $camVideo = $videos[0]
        $key = ($camVideo -replace '\s*(HD\s*)?(Web\s*Cam(era)?)\s*$', '').Trim()
        $camAudio = $audios | Where-Object { $_ -like "*$camVideo*" } | Select-Object -First 1
        if (-not $camAudio -and $key) { $camAudio = $audios | Where-Object { $_ -like "*$key*" } | Select-Object -First 1 }
        Log ("Webcam: '{0}', mic: {1}" -f $camVideo, $(if ($camAudio) { "'$camAudio'" } else { 'none found (video only)' }))
    }
    else { Log 'No webcam found (other than Meta Quest virtual cameras): recording without it.' -Warn }
}

$camRuns = New-Object System.Collections.ArrayList
function Start-Camera {
    $run = $camRuns.Count + 1
    $out = Join-Path $parts ("camera_r{0}_%04d.mkv" -f $run)
    $dsIn = "video=`"$camVideo`"" + $(if ($camAudio) { ":audio=`"$camAudio`"" } else { '' })
    $a = "-hide_banner -nostats -loglevel error -f dshow -rtbufsize 512M -vcodec mjpeg -video_size 1280x720 -framerate 30 -i $dsIn " +
         '-c:v libx264 -preset veryfast -crf 22 -pix_fmt yuv420p -fps_mode passthrough ' + $(if ($camAudio) { '-c:a aac -b:a 128k ' } else { '' }) +
         "-f segment -segment_time 30 -reset_timestamps 1 -segment_format matroska `"$out`""
    $started = [DateTime]::UtcNow
    $p = Start-Ff $a (Join-Path $parts ("ffmpeg_camera_r{0}.log" -f $run))
    [void]$camRuns.Add([pscustomobject]@{ Run = $run; Proc = $p; StartUtc = $started; EndUtc = $null })
    Log ("Webcam run {0} started." -f $run)
}

# ------------------------------------------------------------------ record

$stopReason = 'script error'
try {
Start-Screen
if ($camVideo) { Start-Camera }

$powerArgs = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$(Join-Path $here 'Log-Power.ps1')`"",
               '-Csv', "`"$(Join-Path $session 'power.csv')`"", '-GamePid', $gamePid, '-StopFile', "`"$stopFile`"")
$powerLog = Start-Process powershell -ArgumentList $powerArgs -WindowStyle Hidden -PassThru
Log "Power log running (pid $($powerLog.Id)) -> power.csv"
Log "Recording. It stops when $Game exits$(if ($MaxSeconds -gt 0) { " or after $MaxSeconds s" }) (or create $stopFile)."

$recStart = Get-Date
$nextPower = (Get-Date).AddSeconds(30)
$gaps = New-Object System.Collections.ArrayList
while ($true) {
    Start-Sleep -Milliseconds 1000
    if (-not (Get-Process -Id $gamePid -ErrorAction SilentlyContinue)) { $stopReason = "$Game exited"; break }
    if (Test-Path $stopFile) { $stopReason = 'STOP file'; break }
    if ($MaxSeconds -gt 0 -and ((Get-Date) - $recStart).TotalSeconds -ge $MaxSeconds) { $stopReason = "time limit ($MaxSeconds s)"; break }

    $cur = $screenRuns[$screenRuns.Count - 1]
    if ($cur.Proc.HasExited) {
        $cur.EndUtc = [DateTime]::UtcNow
        Log ("Screen capture run {0} died (exit code {1}). Restarting: there will be a GAP in the gameplay video here." -f $cur.Run, $cur.Proc.ExitCode) -Warn
        Start-Screen
        [void]$gaps.Add([pscustomobject]@{ AfterRun = $cur.Run; FromUtc = $cur.EndUtc.ToString('o'); ToUtc = $screenRuns[$screenRuns.Count - 1].StartUtc.ToString('o') })
    }
    if ($camVideo) {
        $cc = $camRuns[$camRuns.Count - 1]
        if ($cc.Proc.HasExited) {
            $cc.EndUtc = [DateTime]::UtcNow
            Log ("Webcam capture run {0} died (exit code {1}); restarting it." -f $cc.Run, $cc.Proc.ExitCode) -Warn
            Start-Sleep -Seconds 2
            Start-Camera
        }
    }
    if ((Get-Date) -ge $nextPower) {
        $nextPower = (Get-Date).AddSeconds(30)
        $pw = Get-Power
        if ($pw.HasBattery -and -not $pw.Online) { Log ("Charger is UNPLUGGED (battery {0}%)." -f $pw.Percent) -Warn }
        if ($pw.HasBattery -and $pw.Percent -lt $WarnBattery) { Log ("Battery is low: {0}%." -f $pw.Percent) -Warn }
    }
}
}
finally {
    # always stop the captures this script started, even if something above threw (or Ctrl+C)
    Log "Stopping: $stopReason."
    foreach ($r in @($screenRuns) + @($camRuns)) {
        if ($r.Proc -and -not $r.Proc.HasExited) { Stop-Ff $r.Proc ("{0} run {1}" -f $(if ($screenRuns -contains $r) { 'Screen capture' } else { 'Webcam capture' }), $r.Run) }
        if (-not $r.EndUtc) { $r.EndUtc = [DateTime]::UtcNow }
    }
}
if ($stopReason -eq 'script error') { Log 'The recorder hit an error; joining whatever was recorded.' -Warn }
if (-not $gaps) { $gaps = New-Object System.Collections.ArrayList }

# the game's log: copy it once the game has exited (Unity rewrites Player.log on the next launch)
if (-not (Get-Process -Id $gamePid -ErrorAction SilentlyContinue) -and (Test-Path $GameLog)) { Copy-Item $GameLog (Join-Path $session 'game-player.log') }

# ------------------------------------------------------------------ join and mux

function Write-ConcatList([string]$pattern, [string]$listPath) {
    $files = Get-ChildItem -Path $parts -Filter $pattern | Where-Object { $_.Length -ge 4KB } |
             Sort-Object { [int]($_.BaseName -replace '^.*_r(\d+)_\d+$', '$1') }, Name
    $skipped = @(Get-ChildItem -Path $parts -Filter $pattern | Where-Object { $_.Length -lt 4KB }).Count
    if ($skipped -gt 0) { Log "Skipped $skipped segment(s) under 4 KB ($pattern)." }
    $lines = $files | ForEach-Object { "file '" + (($_.FullName -replace '\\', '/') -replace "'", "'\''") + "'" }
    [IO.File]::WriteAllLines($listPath, [string[]]$lines)
    return $files.Count
}

function Run-Ff([string]$arguments, [string]$what) {
    $r = Invoke-Text $Ffmpeg ('-hide_banner -loglevel error -y ' + $arguments)
    if ($r.Code -ne 0) { Log "$what failed: $($r.Text.Trim())" -Warn; return $false }
    return $true
}

$screenStart = $screenRuns[0].StartUtc
$gameMp4 = Join-Path $session 'game.mp4'
$camMp4 = Join-Path $session 'camera.mp4'
$combMp4 = Join-Path $session 'combined.mp4'
$ok = $true

$screenList = Join-Path $parts 'screen_list.txt'
$n = Write-ConcatList 'screen_r*.mkv' $screenList
$audioOffsetMs = $null
if ($n -eq 0) { Log 'No screen segments were recorded.' -Warn; $ok = $false }
else {
    $wavInSession = $null
    if ($wav -and (Test-Path $wav)) {
        $wavInSession = Join-Path $session 'game.wav'
        if ((Resolve-Path $wav).Path -ne $wavInSession) { Copy-Item $wav $wavInSession -Force; if (Test-Path "$wav.start.txt") { Copy-Item "$wav.start.txt" "$wavInSession.start.txt" -Force } }
        elseif (Get-Process -Id $gamePid -ErrorAction SilentlyContinue) {
            # still being written (stopped early): mux a snapshot
            $snap = Join-Path $parts 'game_snapshot.wav'; Copy-Item $wav $snap -Force; $wavInSession = $snap
            Copy-Item "$wav.start.txt" "$snap.start.txt" -Force -ErrorAction SilentlyContinue
        }
    }
    if ($wavInSession -and (Test-Path "$wavInSession.start.txt")) {
        $audioStart = [DateTime]::Parse((Get-Content "$wavInSession.start.txt" -Raw).Trim(), $null, [Globalization.DateTimeStyles]::RoundtripKind).ToUniversalTime()
        $audioOffsetMs = [int][math]::Round(($audioStart - $screenStart).TotalMilliseconds)
        if ($audioOffsetMs -ge 0) { $af = "[1:a]adelay=${audioOffsetMs}:all=1,apad[a]"; Log "Game audio starts $audioOffsetMs ms after the video: padding with silence." }
        else { $af = "[1:a]atrim=start=$((-$audioOffsetMs) / 1000.0),asetpts=PTS-STARTPTS,apad[a]"; Log "Game audio started $(-$audioOffsetMs) ms before the video: trimming its start." }
        if ($gaps.Count -gt 0) { Log 'The screen capture had a gap, so game audio after the gap will run ahead of the picture by the gap length.' -Warn }
        $ok = (Run-Ff "-f concat -safe 0 -i `"$screenList`" -i `"$wavInSession`" -filter_complex `"$af`" -map 0:v -map `"[a]`" -c:v copy -c:a aac -b:a 192k -shortest -movflags +faststart `"$gameMp4`"" 'game.mp4') -and $ok
    }
    else {
        if ($wav) { Log 'Game audio file or its start time is missing: game.mp4 has no sound.' -Warn }
        $ok = (Run-Ff "-f concat -safe 0 -i `"$screenList`" -c copy -movflags +faststart `"$gameMp4`"" 'game.mp4') -and $ok
    }
}

$camOffset = $null
if ($camVideo) {
    $camList = Join-Path $parts 'camera_list.txt'
    $nc = Write-ConcatList 'camera_r*.mkv' $camList
    if ($nc -eq 0) { Log 'No webcam segments were recorded.' -Warn; $ok = $false }
    else {
        $ok = (Run-Ff "-f concat -safe 0 -i `"$camList`" -c copy -movflags +faststart `"$camMp4`"" 'camera.mp4') -and $ok
        if ($camRuns.Count -gt 1) { Log "The webcam restarted $($camRuns.Count - 1) time(s): its inset loses sync after the first restart." -Warn }
    }
}

if ((Test-Path $gameMp4) -and (Test-Path $camMp4)) {
    $camOffset = ($camRuns[0].StartUtc - $screenStart).TotalSeconds
    $place = if ($camOffset -ge 0) { "setpts=PTS-STARTPTS+$([math]::Round($camOffset, 3))/TB" } else { "trim=start=$([math]::Round(-$camOffset, 3)),setpts=PTS-STARTPTS" }
    $fc = "[1:v]$place,eq=brightness=0.05:gamma=1.5,scale=512:288,pad=516:292:2:2:color=white[cam];" +
          "[0:v][cam]overlay=W-w-24:H-h-24:eof_action=pass,fps=60,format=yuv420p[v]"
    $audioMap = if ($audioOffsetMs -ne $null) { '-map 0:a -c:a copy' } else { '' }
    $ok = (Run-Ff "-i `"$gameMp4`" -i `"$camMp4`" -filter_complex `"$fc`" -map `"[v]`" $audioMap -c:v h264_nvenc -preset p4 -rc vbr -cq 21 -b:v 0 -r 60 -movflags +faststart `"$combMp4`"" 'combined.mp4') -and $ok
}

# ------------------------------------------------------------------ summary

$summary = [ordered]@{
    game = $Game; launched = $launched; game_pid = $gamePid; stop_reason = $stopReason
    screen_start_utc = $screenStart.ToString('o'); screen_runs = $screenRuns.Count; gaps = @($gaps)
    webcam = $camVideo; webcam_mic = $camAudio; webcam_start_utc = $(if ($camRuns.Count) { $camRuns[0].StartUtc.ToString('o') } else { $null })
    webcam_runs = $camRuns.Count; webcam_offset_s = $camOffset
    game_audio = $wav; game_audio_offset_ms = $audioOffsetMs
    outputs_ok = $ok
}
$summary | ConvertTo-Json -Depth 4 | Set-Content (Join-Path $session 'session.json') -Encoding UTF8

if ($ok -and -not $KeepParts) {
    Get-ChildItem $parts -Filter '*.mkv' | Remove-Item
    Log 'Joined; removed the 30 s segments (use -KeepParts to keep them).'
}
foreach ($f in @($gameMp4, $camMp4, $combMp4)) {
    if (Test-Path $f) { Log ("{0,-13} {1,8:N1} MB" -f (Split-Path $f -Leaf), ((Get-Item $f).Length / 1MB)) }
}
Log "Done: $session"
