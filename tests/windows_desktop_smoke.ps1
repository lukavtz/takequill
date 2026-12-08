param(
    [Parameter(Mandatory = $true)]
    [string]$ExecutablePath,
    [string]$ArtifactsPath = (Join-Path $env:TEMP ("TakeQuill-WindowsSmoke-{0}" -f (Get-Date -Format 'yyyyMMdd-HHmmss'))),
    [ValidateRange(0, 3600000)]
    [int]$StressDurationMs = 0,
    [ValidateRange(0, 30)]
    [int]$CancelAfterSeconds = 0,
    [switch]$SignalOnly,
    [int]$SignalProcessId = 0
)

$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$resolvedExecutable = (Resolve-Path -LiteralPath $ExecutablePath).Path
$resolvedArtifacts = [System.IO.Path]::GetFullPath($ArtifactsPath)
$repoPrefix = $repoRoot.TrimEnd('\') + '\'
if ($resolvedArtifacts.Equals($repoRoot, [System.StringComparison]::OrdinalIgnoreCase) -or
    $resolvedArtifacts.StartsWith($repoPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
    throw "ArtifactsPath must be outside the repository. Use a directory under `$env:TEMP."
}
New-Item -ItemType Directory -Force -Path $resolvedArtifacts | Out-Null

$windowScriptPath = Join-Path $resolvedArtifacts 'GeneratedCaptureWindow.ps1'
@'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
$form = New-Object System.Windows.Forms.Form
$form.Text = 'TakeQuill Generated Capture Test'
$form.Name = 'TakeQuillGeneratedCaptureTest'
$form.Size = New-Object System.Drawing.Size(720, 420)
$form.StartPosition = 'CenterScreen'
$form.BackColor = [System.Drawing.Color]::FromArgb(24, 35, 54)
$label = New-Object System.Windows.Forms.Label
$label.Dock = 'Fill'
$label.TextAlign = 'MiddleCenter'
$label.Font = New-Object System.Drawing.Font('Segoe UI', 24, [System.Drawing.FontStyle]::Bold)
$label.ForeColor = [System.Drawing.Color]::White
$label.Text = 'TakeQuill test frame 0'
$form.Controls.Add($label)
$script:frame = 0
$timer = New-Object System.Windows.Forms.Timer
$timer.Interval = 250
$timer.Add_Tick({
    $script:frame++
    $label.Text = "TakeQuill test frame $script:frame`r`nGenerated motion only"
    $hue = ($script:frame * 13) % 360
    $red = [int](128 + 127 * [Math]::Sin($hue * [Math]::PI / 180))
    $green = [int](128 + 127 * [Math]::Sin(($hue + 120) * [Math]::PI / 180))
    $blue = [int](128 + 127 * [Math]::Sin(($hue + 240) * [Math]::PI / 180))
    $label.ForeColor = [System.Drawing.Color]::FromArgb(255, $red, $green, $blue)
})
$form.Add_Shown({ $timer.Start() })
$form.Add_FormClosed({ $timer.Stop() })
[void]$form.ShowDialog()
'@ | Set-Content -Encoding UTF8 -LiteralPath $windowScriptPath

$powershellExe = Join-Path $env:WINDIR 'System32\WindowsPowerShell\v1.0\powershell.exe'
if (-not (Test-Path -LiteralPath $powershellExe)) {
    throw 'Windows PowerShell 5.1 is required to create the isolated STA test window.'
}

if (-not ('TakeQuillSmokeNative' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class TakeQuillSmokeNative {
    [StructLayout(LayoutKind.Sequential)]
    public struct Rect {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }
    [DllImport("user32.dll")]
    public static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter,
        int X, int Y, int cx, int cy, uint uFlags);
    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hWnd, out Rect rect);
    [DllImport("kernel32.dll", SetLastError = true)]
    public static extern bool FreeConsole();
    [DllImport("kernel32.dll", SetLastError = true)]
    public static extern bool AttachConsole(uint processId);
    [DllImport("kernel32.dll", SetLastError = true)]
    public static extern bool SetConsoleCtrlHandler(IntPtr handler, bool add);
    [DllImport("kernel32.dll", SetLastError = true)]
    public static extern bool GenerateConsoleCtrlEvent(uint eventType, uint processGroupId);
}
'@
}

if ($SignalOnly) {
    [void][TakeQuillSmokeNative]::FreeConsole()
    if (-not [TakeQuillSmokeNative]::AttachConsole([uint32]$SignalProcessId)) {
        [Console]::Error.WriteLine("AttachConsole failed with Win32 $([Runtime.InteropServices.Marshal]::GetLastWin32Error()).")
        exit 2
    }
    [void][TakeQuillSmokeNative]::SetConsoleCtrlHandler([IntPtr]::Zero, $true)
    if (-not [TakeQuillSmokeNative]::GenerateConsoleCtrlEvent(0, 0)) {
        [Console]::Error.WriteLine("GenerateConsoleCtrlEvent failed with Win32 $([Runtime.InteropServices.Marshal]::GetLastWin32Error()).")
        exit 3
    }
    [void][TakeQuillSmokeNative]::FreeConsole()
    exit 0
}

function Get-WindowBounds {
    param([IntPtr]$Handle)
    $rect = New-Object TakeQuillSmokeNative+Rect
    if (-not [TakeQuillSmokeNative]::GetWindowRect($Handle, [ref]$rect)) {
        throw 'Could not query the generated test window bounds.'
    }
    [pscustomobject]@{
        Width = $rect.Right - $rect.Left
        Height = $rect.Bottom - $rect.Top
    }
}

function Start-GeneratedWindow {
    $process = Start-Process -FilePath $powershellExe -ArgumentList @(
        '-NoProfile', '-ExecutionPolicy', 'Bypass', '-STA', '-File', $windowScriptPath
    ) -PassThru
    for ($attempt = 0; $attempt -lt 50; $attempt++) {
        Start-Sleep -Milliseconds 100
        $process.Refresh()
        if ($process.MainWindowHandle -ne [IntPtr]::Zero) {
            return $process
        }
    }
    if (-not $process.HasExited) {
        Stop-Process -Id $process.Id -Force
    }
    throw 'The generated test window did not become available.'
}

function Invoke-TakeQuill {
    param(
        [string[]]$Arguments,
        [string]$Name,
        [switch]$WaitForResult,
        [switch]$HiddenConsole
    )

    $stdoutPath = Join-Path $resolvedArtifacts "$Name.stdout.json"
    $stderrPath = Join-Path $resolvedArtifacts "$Name.stderr.log"
    $quotedArguments = foreach ($argument in $Arguments) {
        '"' + $argument.Replace('"', '\"') + '"'
    }
    $startParams = @{
        FilePath = $resolvedExecutable
        ArgumentList = ($quotedArguments -join ' ')
        PassThru = $true
        RedirectStandardOutput = $stdoutPath
        RedirectStandardError = $stderrPath
    }
    if ($HiddenConsole) { $startParams.WindowStyle = 'Normal' }
    $process = Start-Process @startParams
    $exitCode = $null
    if ($WaitForResult) {
        $process.WaitForExit()
        $process.Refresh()
        $exitCode = [int]$process.ExitCode
    }
    [pscustomobject]@{
        Process = $process
        ExitCode = $exitCode
        Stdout = $stdoutPath
        Stderr = $stderrPath
    }
}

function Read-CliJson {
    param([pscustomobject]$Invocation)
    $stdout = Get-Content -Raw -LiteralPath $Invocation.Stdout
    if ([string]::IsNullOrWhiteSpace($stdout)) {
        throw "TakeQuill produced no JSON. stderr: $(Get-Content -Raw -LiteralPath $Invocation.Stderr)"
    }
    try {
        return $stdout | ConvertFrom-Json
    }
    catch {
        throw "TakeQuill stdout was not valid JSON: $stdout"
    }
}

function Assert-Png {
    param([string]$Path)
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    $signature = [byte[]](137, 80, 78, 71, 13, 10, 26, 10)
    if ($bytes.Length -lt 8) { throw 'Screenshot output is too short to be a PNG.' }
    for ($index = 0; $index -lt $signature.Length; $index++) {
        if ($bytes[$index] -ne $signature[$index]) { throw 'Screenshot output has an invalid PNG signature.' }
    }
}

function Assert-WebmDuration {
    param([string]$Path, [double]$ExpectedSeconds = 10)
    $probe = & ffprobe -v error -show_entries format=duration:stream=codec_name,width,height -of json $Path
    if ($LASTEXITCODE -ne 0) { throw "ffprobe failed: $probe" }
    $media = $probe | ConvertFrom-Json
    $duration = [double]$media.format.duration
    $tolerance = [Math]::Max(0.5, $ExpectedSeconds * 0.002)
    if ($media.streams.Count -eq 0 -or $duration -lt ($ExpectedSeconds - $tolerance) -or $duration -gt ($ExpectedSeconds + $tolerance)) {
        throw "Expected a $ExpectedSeconds-second video; got $($media.format.duration) seconds."
    }
    if ($media.streams[0].codec_name -ne 'vp9') {
        throw "Expected VP9 output; got $($media.streams[0].codec_name)."
    }
    return $media
}

$windowProcess = $null
$duplicateProcess = $null
$resizeRecord = $null
$closeRecord = $null
try {
    $doctor = Invoke-TakeQuill -Arguments @('doctor', '--json') -Name 'doctor' -WaitForResult
    if ($doctor.ExitCode -ne 0) {
        throw "doctor failed with exit code $($doctor.ExitCode): $(Get-Content -Raw -LiteralPath $doctor.Stderr)"
    }
    $doctorJson = Read-CliJson $doctor
    if ($doctorJson.version -ne 1 -or $doctorJson.ok -ne $true) {
        throw "doctor returned an invalid JSON envelope: $(Get-Content -Raw -LiteralPath $doctor.Stdout)"
    }

    $windowProcess = Start-GeneratedWindow
    $windowId = $windowProcess.MainWindowHandle.ToInt64().ToString()
    $screenshotPath = Join-Path $resolvedArtifacts 'generated-window.png'
    $screenshot = Invoke-TakeQuill -Arguments @(
        'screenshot', '--window', $windowId, '--output', $screenshotPath, '--json'
    ) -Name 'screenshot' -WaitForResult
    if ($screenshot.ExitCode -ne 0) {
        throw "screenshot failed: $(Get-Content -Raw -LiteralPath $screenshot.Stderr)"
    }
    $screenshotJson = Read-CliJson $screenshot
    Assert-Png -Path $screenshotPath
    if ($screenshotJson.version -ne 1 -or $screenshotJson.ok -ne $true -or
        $screenshotJson.result.width -le 0 -or $screenshotJson.result.height -le 0) {
        throw 'screenshot returned invalid dimensions.'
    }

    if ($CancelAfterSeconds -gt 0) {
        $cancelVideo = Join-Path $resolvedArtifacts 'generated-cancel.webm'
        $cancel = Invoke-TakeQuill -Arguments @(
            'record', '--window', $windowId, '--duration-ms', '600000', '--output', $cancelVideo, '--json'
        ) -Name 'record-cancel' -WaitForResult:$false -HiddenConsole
        $readyDeadline = [DateTime]::UtcNow.AddSeconds(15)
        [string]$cancelStderr = [string]::Empty
        while ([DateTime]::UtcNow -lt $readyDeadline -and
            [string]::IsNullOrEmpty($cancelStderr)) {
            $cancelStderr = [string](Get-Content -Raw -LiteralPath $cancel.Stderr)
            $cancel.Process.Refresh()
            if ($cancel.Process.HasExited) { throw 'Recorder exited before reporting readiness.' }
            Start-Sleep -Milliseconds 100
        }
        $cancelStderr = [string](Get-Content -Raw -LiteralPath $cancel.Stderr)
        if ([string]::IsNullOrEmpty($cancelStderr) -or -not $cancelStderr.Contains('record_ready')) {
            throw 'Recorder did not report readiness within 15 seconds.'
        }
        Start-Sleep -Seconds $CancelAfterSeconds
        $signalHelper = Start-Process -FilePath $powershellExe -WindowStyle Hidden -PassThru -ArgumentList @(
            '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $PSCommandPath,
            '-ExecutablePath', $resolvedExecutable, '-ArtifactsPath', $resolvedArtifacts,
            '-SignalOnly', '-SignalProcessId', [string]$cancel.Process.Id
        )
        $signalHelper.WaitForExit()
        $signalHelper.Refresh()
        if ($signalHelper.ExitCode -ne 0) {
            throw "Private-console signal helper failed with exit code $($signalHelper.ExitCode)."
        }
        $cancel.Process.WaitForExit()
        $cancel.Process.Refresh()
        $cancel.ExitCode = [int]$cancel.Process.ExitCode
        if ($cancel.ExitCode -ne 0) { throw "Cancelled record failed: $(Get-Content -Raw -LiteralPath $cancel.Stderr)" }
        $cancelJson = Read-CliJson $cancel
        if ($cancelJson.version -ne 1 -or $cancelJson.ok -ne $true -or
            $cancelJson.result.stop_reason -ne 'user_stopped' -or $cancelJson.result.frames -le 0) {
            throw "Expected user_stopped after Ctrl+C: $(Get-Content -Raw -LiteralPath $cancel.Stdout)"
        }
        $decoded = & ffmpeg -hide_banner -loglevel error -i $cancelVideo -f null - 2>&1
        if ($LASTEXITCODE -ne 0) { throw "Cancelled output did not decode completely: $decoded" }
        [pscustomobject]@{
            status = 'cancel_passed'
            executable = $resolvedExecutable
            artifacts = $resolvedArtifacts
            doctor = $doctorJson
            screenshot = $screenshotJson
            cancel_record = $cancelJson
            decoded = $true
            stderr = Get-Content -Raw -LiteralPath $cancel.Stderr
        } | ConvertTo-Json -Depth 8
        return
    }

    if ($StressDurationMs -gt 0) {
        $stressVideo = Join-Path $resolvedArtifacts 'generated-stress.webm'
        $stress = Invoke-TakeQuill -Arguments @(
            'record', '--window', $windowId, '--duration-ms', [string]$StressDurationMs,
            '--output', $stressVideo, '--json'
        ) -Name 'record-stress' -WaitForResult:$false
        $samples = [System.Collections.Generic.List[object]]::new()
        $sampleClock = [System.Diagnostics.Stopwatch]::StartNew()
        while (-not $stress.Process.HasExited) {
            Start-Sleep -Seconds 60
            $stress.Process.Refresh()
            if (-not $stress.Process.HasExited) {
                $samples.Add([pscustomobject]@{
                    elapsed_seconds = [int]$sampleClock.Elapsed.TotalSeconds
                    process = 'takequill'
                    working_set_bytes = [long]$stress.Process.WorkingSet64
                    cpu_seconds = [double]$stress.Process.TotalProcessorTime.TotalSeconds
                    stderr_tail = (Get-Content -Tail 2 -LiteralPath $stress.Stderr) -join ' | '
                })
                $childProcesses = @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $($stress.Process.Id)" -ErrorAction SilentlyContinue)
                foreach ($child in $childProcesses) {
                    $childProcess = Get-Process -Id $child.ProcessId -ErrorAction SilentlyContinue
                    if ($null -ne $childProcess) {
                        $samples.Add([pscustomobject]@{
                            elapsed_seconds = [int]$sampleClock.Elapsed.TotalSeconds
                            process = $childProcess.ProcessName
                            working_set_bytes = [long]$childProcess.WorkingSet64
                            cpu_seconds = [double]$childProcess.TotalProcessorTime.TotalSeconds
                            stderr_tail = $null
                        })
                    }
                }
            }
        }
        $stress.Process.Refresh()
        $stress.ExitCode = [int]$stress.Process.ExitCode
        if ($stress.ExitCode -ne 0) {
            throw "Stress record failed: $(Get-Content -Raw -LiteralPath $stress.Stderr)"
        }
        $stressJson = Read-CliJson $stress
        $actualEncodedSeconds = $stressJson.result.duration_ms / 1000.0
        if ($stressJson.version -ne 1 -or $stressJson.ok -ne $true -or
            $stressJson.result.stop_reason -ne 'duration_reached' -or
            $stressJson.result.frames -le 0 -or
            [Math]::Abs($stressJson.result.duration_ms - ($stressJson.result.frames * 1000 / 30)) -gt 34 -or
            $stressJson.result.elapsed_ms -lt ($StressDurationMs - 1000) -or
            $stressJson.result.source_frames -le 1) {
            throw "Stress record returned unexpected result: $(Get-Content -Raw -LiteralPath $stress.Stdout)"
        }
        $stressMedia = Assert-WebmDuration -Path $stressVideo -ExpectedSeconds $actualEncodedSeconds
        [pscustomobject]@{
            status = 'stress_passed'
            executable = $resolvedExecutable
            artifacts = $resolvedArtifacts
            doctor = $doctorJson
            screenshot = $screenshotJson
            stress_record = $stressJson
            media = $stressMedia
            process_samples = @($samples)
            child_exit_code = $stress.ExitCode
            stderr = Get-Content -Raw -LiteralPath $stress.Stderr
        } | ConvertTo-Json -Depth 8
        return
    }

    $durationVideo = Join-Path $resolvedArtifacts 'generated-motion-10s.webm'
    $durationRecord = Invoke-TakeQuill -Arguments @(
        'record', '--window', $windowId, '--duration-ms', '10000', '--output', $durationVideo, '--json'
    ) -Name 'record-duration' -WaitForResult
    if ($durationRecord.ExitCode -ne 0) {
        throw "10-second record failed: $(Get-Content -Raw -LiteralPath $durationRecord.Stderr)"
    }
    $durationJson = Read-CliJson $durationRecord
    if ($durationJson.version -ne 1 -or $durationJson.ok -ne $true -or
        $durationJson.result.stop_reason -ne 'duration_reached' -or $durationJson.result.frames -le 0) {
        throw "10-second recording returned unexpected result: $(Get-Content -Raw -LiteralPath $durationRecord.Stdout)"
    }
    $media = Assert-WebmDuration -Path $durationVideo

    $resizeVideo = Join-Path $resolvedArtifacts 'generated-resize.webm'
    $resizeRecord = Invoke-TakeQuill -Arguments @(
        'record', '--window', $windowId, '--duration-ms', '10000', '--output', $resizeVideo, '--json'
    ) -Name 'record-resize' -WaitForResult:$false
    Start-Sleep -Milliseconds 1500
    $beforeResize = Get-WindowBounds -Handle $windowProcess.MainWindowHandle
    $resizeApplied = [TakeQuillSmokeNative]::SetWindowPos(
        $windowProcess.MainWindowHandle, [IntPtr]::Zero, 620, 320, 900, 520, 0x0004
    )
    if (-not $resizeApplied) { throw 'Could not resize the generated test window.' }
    Start-Sleep -Milliseconds 250
    $afterResize = Get-WindowBounds -Handle $windowProcess.MainWindowHandle
    if ($afterResize.Width -eq $beforeResize.Width -and $afterResize.Height -eq $beforeResize.Height) {
        throw "Generated test window bounds did not change: $($beforeResize.Width)x$($beforeResize.Height)."
    }
    $resizeRecord.Process.WaitForExit()
    $resizeRecord.Process.Refresh()
    $resizeRecord.ExitCode = [int]$resizeRecord.Process.ExitCode
    if ($resizeRecord.ExitCode -ne 0) {
        throw "resize record failed: $(Get-Content -Raw -LiteralPath $resizeRecord.Stderr)"
    }
    $resizeJson = Read-CliJson $resizeRecord
    if ($resizeJson.version -ne 1 -or $resizeJson.ok -ne $true -or
        $resizeJson.result.stop_reason -ne 'source_resized') {
        throw "Expected source_resized after resize: $(Get-Content -Raw -LiteralPath $resizeRecord.Stdout)"
    }

    Stop-Process -Id $windowProcess.Id -Force
    $windowProcess = Start-GeneratedWindow
    $windowId = $windowProcess.MainWindowHandle.ToInt64().ToString()
    $closeVideo = Join-Path $resolvedArtifacts 'generated-close.webm'
    $closeRecord = Invoke-TakeQuill -Arguments @(
        'record', '--window', $windowId, '--duration-ms', '10000', '--output', $closeVideo, '--json'
    ) -Name 'record-close' -WaitForResult:$false
    Start-Sleep -Milliseconds 1500
    Stop-Process -Id $windowProcess.Id -Force
    $windowProcess = $null
    $closeRecord.Process.WaitForExit()
    $closeRecord.Process.Refresh()
    $closeRecord.ExitCode = [int]$closeRecord.Process.ExitCode
    if ($closeRecord.ExitCode -ne 0) {
        throw "close record failed: $(Get-Content -Raw -LiteralPath $closeRecord.Stderr)"
    }
    $closeJson = Read-CliJson $closeRecord
    if ($closeJson.version -ne 1 -or $closeJson.ok -ne $true -or
        $closeJson.result.stop_reason -ne 'source_closed') {
        throw "Expected source_closed after window close: $(Get-Content -Raw -LiteralPath $closeRecord.Stdout)"
    }

    $windowProcess = Start-GeneratedWindow
    $duplicateProcess = Start-GeneratedWindow
    $duplicateOutput = Join-Path $resolvedArtifacts 'duplicate-title.png'
    $duplicate = Invoke-TakeQuill -Arguments @(
        'screenshot', '--window', 'TakeQuill Generated Capture Test', '--output', $duplicateOutput, '--json'
    ) -Name 'screenshot-duplicate-title' -WaitForResult
    if ($duplicate.Process.ExitCode -eq 0 -or (Test-Path -LiteralPath $duplicateOutput)) {
        throw 'A duplicate visible title should be rejected; select a numeric HWND instead.'
    }

    [pscustomobject]@{
        status = 'passed'
        executable = $resolvedExecutable
        artifacts = $resolvedArtifacts
        doctor = $doctorJson
        screenshot = $screenshotJson
        duration_record = $durationJson
        media = $media
        resize_record = $resizeJson
        close_record = $closeJson
        duplicate_title_rejected = $true
    } | ConvertTo-Json -Depth 8
}
finally {
    foreach ($record in @($resizeRecord, $closeRecord)) {
        if ($null -ne $record -and -not $record.Process.HasExited) {
            Stop-Process -Id $record.Process.Id -Force
        }
    }
    foreach ($window in @($windowProcess, $duplicateProcess)) {
        if ($null -ne $window -and -not $window.HasExited) {
            Stop-Process -Id $window.Id -Force
        }
    }
}
