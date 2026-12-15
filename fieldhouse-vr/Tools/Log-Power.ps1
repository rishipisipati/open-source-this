<#
.SYNOPSIS
  Appends GPU power/clocks/temperature (nvidia-smi) and battery %/charger state to a CSV every few seconds,
  until the given game process exits (or a STOP file appears). Started by Record-Gameplay.ps1.
#>
param(
    [Parameter(Mandatory)] [string]$Csv,
    [Parameter(Mandatory)] [int]$GamePid,
    [string]$StopFile = "",
    [int]$IntervalSeconds = 3
)

$ErrorActionPreference = 'Continue'
if (-not (Test-Path $Csv)) {
    Set-Content -Path $Csv -Value 'time_utc,gpu_power_w,gpu_clock_mhz,sm_clock_mhz,mem_clock_mhz,gpu_temp_c,pstate,gpu_util_pct,battery_pct,charger,charging' -Encoding ASCII
}
$smi = (Get-Command nvidia-smi -ErrorAction SilentlyContinue).Source

while ($true) {
    if (-not (Get-Process -Id $GamePid -ErrorAction SilentlyContinue)) { break }
    if ($StopFile -and (Test-Path $StopFile)) { break }

    $gpu = ',,,,,,'
    if ($smi) {
        $q = & $smi --query-gpu=power.draw,clocks.gr,clocks.sm,clocks.mem,temperature.gpu,pstate,utilization.gpu --format=csv,noheader,nounits 2>$null | Select-Object -First 1
        if ($q) { $gpu = ($q -split ',\s*' | ForEach-Object { $_.Trim() -replace '\[N/A\]', '' }) -join ',' }
    }
    $b = Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue | Select-Object -First 1
    $s = Get-CimInstance -Namespace root\wmi -ClassName BatteryStatus -ErrorAction SilentlyContinue | Select-Object -First 1
    $pct = if ($b) { $b.EstimatedChargeRemaining } else { '' }
    $online = if ($s) { $s.PowerOnline } elseif ($b) { $b.BatteryStatus -eq 2 } else { '' }
    $charging = if ($s) { $s.Charging } else { '' }

    Add-Content -Path $Csv -Value ("{0},{1},{2},{3},{4}" -f [DateTime]::UtcNow.ToString('o'), $gpu, $pct, $online, $charging) -Encoding ASCII
    Start-Sleep -Seconds $IntervalSeconds
}
