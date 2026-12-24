param([string]$Name, [string]$Arguments)
$media = "$env:USERPROFILE\dev\video-editor-media"
New-Item -ItemType Directory -Force out | Out-Null
$expanded = $Arguments.Replace('MEDIA', $media).Split(' ') + @('--report', "out\$Name.json")
$env:RUST_LOG = 'iced_wgpu=info,wgpu_core=warn,wgpu_hal=error'
$process = Start-Process -FilePath .\target\release\spike-ui-iced.exe -ArgumentList $expanded -NoNewWindow -PassThru -RedirectStandardOutput "out\$Name.log" -RedirectStandardError "out\$Name.err"
$null = $process.Handle
if (-not $process.WaitForExit(75000)) { $process.Kill(); "timeout" }
"$Name exit $($process.ExitCode)"
Get-Content "out\$Name.log"
Get-Content "out\$Name.err" | Select-Object -Last 14
