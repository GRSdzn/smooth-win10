# Observe an already running portable build. No new window, settings or log file.
[CmdletBinding(DefaultParameterSetName='Resources')]
param(
    [Parameter(Mandatory=$true)] [string] $Executable,
    [ValidateRange(1, 86400)] [int] $Seconds = 300,
    [Parameter(ParameterSetName='Resources')] [ValidateRange(1, 60)] [int] $Interval = 5,
    [Parameter(ParameterSetName='Resources')] [switch] $Gpu,
    [Parameter(Mandatory=$true, ParameterSetName='Geometry')] [switch] $WorkArea
)
$ErrorActionPreference = 'Stop'
function Get-SmoothEngineSum([object[]]$Counters, [int[]]$ProcessIds) {
    $sum = $null
    foreach ($engine in $Counters) {
        if ($engine.Name -match '^pid_(\d+)_' -and $ProcessIds -contains [int]$Matches[1] -and $null -ne $engine.UtilizationPercentage) {
            $sum = [double]$sum + [double]$engine.UtilizationPercentage
        }
    }
    return $sum
}
if (!$WorkArea -and $Interval -gt $Seconds) {throw 'The sample interval exceeds the observation period.'}
$exe = Get-Item -LiteralPath $Executable -Force
if ($exe.PSIsContainer -or $exe.Name -ne 'SmoothWin10.exe' -or
    $exe.Attributes -band [IO.FileAttributes]::ReparsePoint -or $exe.VersionInfo.ProductName -ne 'Smooth Win10') {
    throw 'Select the actual portable SmoothWin10.exe file.'
}
$session = (Get-Process -Id $PID).SessionId
$workers = @(Get-Process -Name SmoothWin10 -ErrorAction SilentlyContinue |
    Where-Object { $_.SessionId -eq $session -and $_.Path -eq $exe.FullName })
if (!$workers.Count) {throw 'Start the selected version of Smooth before measuring.'}
# A separate probe keeps 50 ms activity out of CPU and GPU measurements.
# No titles, screenshots, input events or changes to the taskbar.
if ($WorkArea) {
    try {
        if (-not ('SmoothWin10.Tools.AreaProbe' -as [type])) {
            $savedTemp = $env:TEMP
            $savedTmp = $env:TMP
            try {
                # Windows PowerShell 5.1 compiles the helper with CodeDOM.
                $env:TEMP = $env:TMP = $exe.DirectoryName
                Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
namespace SmoothWin10.Tools {
    public sealed class AreaProbe {
        const int ExtendedFrameBounds = 9, Cloaked = 14;
        const int PerMonitorAwareV2 = -4;
        const uint DefaultToPrimary = 1, PrimaryFlag = 1;
        [StructLayout(LayoutKind.Sequential)]
        public struct Rect { public int Left, Top, Right, Bottom; }
        [StructLayout(LayoutKind.Sequential)]
        struct Point { public int X, Y; }
        [StructLayout(LayoutKind.Sequential)]
        struct Info { public int Size; public Rect Screen, Work; public uint Flags; }
        [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr dpi);
        [DllImport("user32.dll")] static extern IntPtr MonitorFromPoint(Point p, uint flags);
        [DllImport("user32.dll")] static extern IntPtr MonitorFromWindow(IntPtr window, uint flags);
        [DllImport("user32.dll")] static extern bool GetMonitorInfoW(IntPtr monitor, ref Info info);
        [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
        [DllImport("user32.dll")] static extern bool IsZoomed(IntPtr window);
        [DllImport("user32.dll")] static extern bool IsWindowArranged(IntPtr window);
        [DllImport("user32.dll")] static extern bool IsIconic(IntPtr window);
        [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
        [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr window, int attr, out Rect bounds, int bytes);

        delegate bool WindowVisitor(IntPtr h, IntPtr param);
        [DllImport("user32.dll")] static extern bool EnumWindows(WindowVisitor visitor, IntPtr param);
        [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
        [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr window, int attr, out int value, int bytes);

        public int Samples, ScreenChanges, WorkAreaChanges, ReservedBottomMinPx, ReservedBottomMaxPx;
        public int MaximizedSamples, BackgroundSamples, ComparablePairs, WindowBottomChanges;
        public int? MaximizedGapMinPx, MaximizedGapMaxPx;
        public int SnapPairSamples;
        public int? SnapLeftMinPx, SnapLeftMaxPx, SnapRightMinPx, SnapRightMaxPx;
        IntPtr leftPane, rightPane;
        uint leftOwner, rightOwner;
        Rect lastScreen, lastWork;
        IntPtr lastWindow, fallback;
        uint lastOwner, fallbackOwner;
        int lastBottom;

        // A different application or a missing measurement breaks the pair.
        public void Record(Rect screen, Rect work, IntPtr window, uint owner, int bottom) {
            int reserve = screen.Bottom - work.Bottom;
            bool sameScreen = Samples > 0 && screen.Equals(lastScreen);
            if (Samples > 0 && !sameScreen) ScreenChanges++;
            if (Samples > 0 && !work.Equals(lastWork)) WorkAreaChanges++;
            if (Samples == 0 || reserve < ReservedBottomMinPx) ReservedBottomMinPx = reserve;
            if (Samples == 0 || reserve > ReservedBottomMaxPx) ReservedBottomMaxPx = reserve;
            if (window != IntPtr.Zero) {
                int gap = screen.Bottom - bottom;
                if (!MaximizedGapMinPx.HasValue || gap < MaximizedGapMinPx.Value) MaximizedGapMinPx = gap;
                if (!MaximizedGapMaxPx.HasValue || gap > MaximizedGapMaxPx.Value) MaximizedGapMaxPx = gap;
                if (sameScreen && lastWindow == window && lastOwner == owner) {
                    ComparablePairs++;
                    if (lastBottom != bottom) WindowBottomChanges++;
                }
                MaximizedSamples++;
            }
            lastScreen = screen;
            lastWork = work;
            lastWindow = window;
            lastOwner = owner;
            lastBottom = bottom;
            Samples++;
        }
        // Only frame geometry on the current virtual desktop is relevant.
        static bool Frame(IntPtr h, IntPtr primary, out uint pid, out Rect bounds, bool snapped = false) {
            pid = 0;
            bounds = new Rect();
            int hidden;
            uint confirmed;
            return h != IntPtr.Zero && (snapped ? IsWindowArranged(h) : IsZoomed(h)) && !IsIconic(h) && IsWindowVisible(h)
                && MonitorFromWindow(h, 0) == primary
                && GetWindowThreadProcessId(h, out pid) != 0 && pid != 0
                && DwmGetWindowAttribute(h, Cloaked, out hidden, sizeof(int)) == 0 && hidden == 0
                && DwmGetWindowAttribute(h, ExtendedFrameBounds, out bounds, Marshal.SizeOf(typeof(Rect))) == 0
                && bounds.Right > bounds.Left && bounds.Bottom > bounds.Top
                && GetWindowThreadProcessId(h, out confirmed) != 0 && pid == confirmed;
        }
        static bool Side(Rect r, Rect work, bool left) {
            // Do not assume the expected gap. Exclude top/bottom quarters.
            if (Math.Abs(r.Top - work.Top) > 2 || (long)(r.Bottom - r.Top) * 4 < (long)(work.Bottom - work.Top) * 3) return false;
            return left ? Math.Abs(r.Left - work.Left) <= 2 && r.Right < work.Right - 2
                        : Math.Abs(r.Right - work.Right) <= 2 && r.Left > work.Left + 2;
        }
        void FindPair(IntPtr primary, Rect work) {
            try {
                // Check availability outside the native enumeration callback.
                IsWindowArranged(GetForegroundWindow());
            } catch (EntryPointNotFoundException) { return; }
            EnumWindows(delegate(IntPtr h, IntPtr ignored) {
                Rect r;
                uint owner;
                if (!Frame(h, primary, out owner, out r, true)) return true;
                if (leftPane == IntPtr.Zero && Side(r, work, true)) { leftPane = h; leftOwner = owner; }
                if (rightPane == IntPtr.Zero && Side(r, work, false)) { rightPane = h; rightOwner = owner; }
                return leftPane == IntPtr.Zero || rightPane == IntPtr.Zero;
            }, IntPtr.Zero);
        }
        void SamplePair(IntPtr primary, Info info) {
            if (Samples == 0) FindPair(primary, info.Work);
            if (leftPane == IntPtr.Zero || rightPane == IntPtr.Zero) return;
            Rect left, right;
            uint a, b;
            if (!Frame(leftPane, primary, out a, out left, true) || a != leftOwner
                || !Frame(rightPane, primary, out b, out right, true) || b != rightOwner) return;
            RecordPair(info.Screen, info.Work, left, right);
        }
        public void RecordPair(Rect screen, Rect work, Rect left, Rect right) {
            if (!Side(left, work, true) || !Side(right, work, false) || Math.Abs(left.Right - right.Left) > 4) return;
            int x = screen.Bottom - left.Bottom, y = screen.Bottom - right.Bottom;
            SnapLeftMinPx = Math.Min(x, SnapLeftMinPx ?? x);
            SnapLeftMaxPx = Math.Max(x, SnapLeftMaxPx ?? x);
            SnapRightMinPx = Math.Min(y, SnapRightMinPx ?? y);
            SnapRightMaxPx = Math.Max(y, SnapRightMaxPx ?? y);
            SnapPairSamples++;
        }
        public void Sample() {
            IntPtr old = SetThreadDpiAwarenessContext(new IntPtr(PerMonitorAwareV2));
            if (old == IntPtr.Zero) throw new InvalidOperationException("Per-monitor DPI unavailable.");
            try {
                IntPtr primary = MonitorFromPoint(new Point(), DefaultToPrimary);
                Info info = new Info { Size = Marshal.SizeOf(typeof(Info)) };
                if (primary == IntPtr.Zero || !GetMonitorInfoW(primary, ref info) || (info.Flags & PrimaryFlag) == 0)
                    throw new InvalidOperationException("Primary display unavailable.");
                SamplePair(primary, info);
                IntPtr h = GetForegroundWindow();
                Rect r;
                uint owner;
                if (Frame(h, primary, out owner, out r) && h == GetForegroundWindow()) {
                    Record(info.Screen, info.Work, h, owner, r.Bottom);
                    return;
                }
                // A non-maximized terminal may be in front of the window being
                // tested. Choose one fallback once, never enumerate per sample.
                if (Samples == 0) {
                    EnumWindows(delegate(IntPtr other, IntPtr ignored) {
                        Rect candidate;
                        if (!Frame(other, primary, out fallbackOwner, out candidate)) return true;
                        fallback = other;
                        return false;
                    }, IntPtr.Zero);
                }
                if (fallback != IntPtr.Zero && Frame(fallback, primary, out owner, out r) && owner == fallbackOwner) {
                    BackgroundSamples++;
                    Record(info.Screen, info.Work, fallback, owner, r.Bottom);
                } else {
                    Record(info.Screen, info.Work, IntPtr.Zero, 0, 0);
                }
            } finally { SetThreadDpiAwarenessContext(old); }
        }
    }
}
"@
            } finally {
                $env:TEMP = $savedTemp
                $env:TMP = $savedTmp
            }
        }
        $area = [SmoothWin10.Tools.AreaProbe]::new()
        $watch = [Diagnostics.Stopwatch]::StartNew()
        $lastMs = 0.0
        $gapMs = 0.0
        do {
            $area.Sample()
            $nowMs = $watch.Elapsed.TotalMilliseconds
            if ($area.Samples -gt 1) { $gapMs = [Math]::Max($gapMs, ($nowMs - $lastMs)) }
            $lastMs = $nowMs
            $left = $Seconds * 1000 - $nowMs
            if ($left -le 0) { break }
            Start-Sleep -Milliseconds ([int][Math]::Min(50.0, [Math]::Ceiling($left)))
        } while ($true)
        foreach ($proc in $workers) {
            if ($proc.HasExited) { throw 'Smooth exited during measurement.' }
        }
        [pscustomobject]@{
            Version = $exe.VersionInfo.ProductVersion
            Samples = $area.Samples
            ElapsedSeconds = [Math]::Round($nowMs / 1000, 3)
            LongestSampleGapMs = [Math]::Round($gapMs, 2)
            ScreenChanges = $area.ScreenChanges
            WorkAreaChanges = $area.WorkAreaChanges
            ReservedBottomMinPx = $area.ReservedBottomMinPx
            ReservedBottomMaxPx = $area.ReservedBottomMaxPx
            MaximizedSamples = $area.MaximizedSamples
            BackgroundSamples = $area.BackgroundSamples
            ComparablePairs = $area.ComparablePairs
            WindowBottomChanges = if ($area.ComparablePairs) { $area.WindowBottomChanges } else { $null }
            MaximizedGapMinPx = $area.MaximizedGapMinPx
            MaximizedGapMaxPx = $area.MaximizedGapMaxPx
            SnapPairSamples = $area.SnapPairSamples
            SnapLeftMinPx = $area.SnapLeftMinPx
            SnapLeftMaxPx = $area.SnapLeftMaxPx
            SnapRightMinPx = $area.SnapRightMinPx
            SnapRightMaxPx = $area.SnapRightMaxPx
        }
        return
    } finally { foreach ($proc in $workers) { $proc.Dispose() } }
}
$workerIds = @($workers.Id | Sort-Object)
$logical = [Environment]::ProcessorCount
$initialCpu = 0.0
$initialHandles = 0
$privateStart = 0
$gpuSamples = 0
$gpuTotal = 0.0
$gpuPeak = 0.0
$dwmId = $null
$dwmChanged = $false
$dwmSamples = 0
$dwmTotal = 0.0
$dwmPeak = 0.0
$peakWorking = 0.0
$peakCpu = 0.0
# At most 86,400 doubles (one per complete second in a 24-hour run).
# Exclude a shorter last interval from equal-interval percentiles.
$intervals = [double[]]::new([int][Math]::Floor($Seconds / $Interval))
$complete = 0
$minPrivate = [double]::PositiveInfinity
$maxPrivate = 0.0
$sumPrivate = 0.0
$sumWorking = 0.0
$count = 0
try {
    foreach ($proc in $workers) {
        $proc.Refresh()
        $initialCpu += $proc.TotalProcessorTime.TotalSeconds
        $initialHandles += $proc.HandleCount
        $privateStart += $proc.PrivateMemorySize64
    }
    $peakHandles = $initialHandles
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $previous = $initialCpu
    $elapsed = 0.0
    while ($elapsed -lt $Seconds) {
        $until = [Math]::Min([double]$Seconds, [double](($count + 1) * $Interval))
        $ms = [Math]::Ceiling(1000 * ($until - $timer.Elapsed.TotalSeconds))
        if ($ms -gt 0) { Start-Sleep -Milliseconds ([int]$ms) }
        $seen = @(Get-Process -Name SmoothWin10 -ErrorAction SilentlyContinue |
            Where-Object { $_.SessionId -eq $session -and $_.Path -eq $exe.FullName })
        try {
            if ($seen.Count -ne $workers.Count -or (Compare-Object $workerIds @($seen.Id))) {
                throw 'Smooth changed processes during measurement. Start a new sample after switching modes.'
            }
        } finally {foreach ($proc in $seen) { $proc.Dispose() }}
        $cpu = 0.0
        $privateBytes = 0.0
        $ws = 0.0
        $handles = 0
        foreach ($proc in $workers) {
            $proc.Refresh()
            if ($proc.HasExited) {throw 'Smooth exited during measurement.'}
            $cpu += $proc.TotalProcessorTime.TotalSeconds
            $privateBytes += $proc.PrivateMemorySize64
            $ws += $proc.WorkingSet64
            $handles += $proc.HandleCount
        }
        $now = $timer.Elapsed.TotalSeconds
        if ($now -le $elapsed -or $cpu -lt $previous) {throw 'Process time counter changed unexpectedly.'}
        $intervalCpu = 100.0 * ($cpu - $previous) / ($now - $elapsed) / $logical
        $peakCpu = [Math]::Max($peakCpu, $intervalCpu)
        if ($count -lt $intervals.Length) {
            $intervals[$count] = $intervalCpu
            $complete++
        }
        $previous = $cpu
        $elapsed = $now
        $peakHandles = [Math]::Max($peakHandles, $handles)
        $minPrivate = [Math]::Min($minPrivate, $privateBytes)
        $maxPrivate = [Math]::Max($maxPrivate, $privateBytes)
        $sumPrivate += $privateBytes
        $peakWorking = [Math]::Max($peakWorking, $ws)
        $sumWorking += $ws
        $count++
        if ($Gpu) {
            # One query for the entire sample. DWM composes the whole desktop,
            # so report its engines separately. A missing counter stays unknown.
            try {
                $counters = @(Get-CimInstance -ClassName Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine -Filter "Name LIKE '%engtype_3D'" -ErrorAction Stop)
                $appReading = Get-SmoothEngineSum $counters $workerIds
                if ($null -ne $appReading) {
                    $gpuTotal += $appReading
                    $gpuPeak = [Math]::Max($gpuPeak, $appReading)
                    $gpuSamples++
                }
                $desktop = @(Get-Process -Name dwm -ErrorAction SilentlyContinue)
                try {
                    $local = @($desktop | Where-Object { $_.SessionId -eq $session })
                    if ($local.Count -eq 1) {
                        $desktopId = $local[0].Id
                        if ($null -eq $dwmId) { $dwmId = $desktopId }
                        if ($desktopId -ne $dwmId) { $dwmChanged = $true }
                        $composition = Get-SmoothEngineSum $counters @($desktopId)
                        if ($null -ne $composition) {
                            $dwmTotal += $composition
                            $dwmPeak = [Math]::Max($dwmPeak, $composition)
                            $dwmSamples++
                        }
                    }
                } finally {foreach ($proc in $desktop) { $proc.Dispose() }}
            } catch {
                Write-Verbose 'GPU counters are unavailable.'
            }
        }
        if ($until -ge $Seconds) { break }
        if ($timer.Elapsed.TotalSeconds -ge ($until + $Interval)) { throw 'Sampling fell behind. Use a longer interval or omit -Gpu.' }
    }
    $oneCore = 100.0 * ($cpu - $initialCpu) / $elapsed
    # Nearest rank. Sort only populated slots when the run finishes late.
    [Array]::Sort($intervals, 0, $complete)
    $median = $intervals[[int][Math]::Ceiling(0.50 * $complete) - 1]
    $p95 = $intervals[[int][Math]::Ceiling(0.95 * $complete) - 1]
    $gpuMeanResult = $null
    $gpuPeakResult = $null
    if ($gpuSamples) {
        $gpuMeanResult = [Math]::Round(($gpuTotal / $gpuSamples), 2)
        $gpuPeakResult = $gpuPeak
    }
    $dwmMeanResult = $null
    $dwmPeakResult = $null
    if ($dwmSamples -and !$dwmChanged) {
        $dwmMeanResult = [Math]::Round(($dwmTotal / $dwmSamples), 2)
        $dwmPeakResult = $dwmPeak
    }
    [pscustomobject]@{
        Version = $exe.VersionInfo.ProductVersion
        Processes = $workers.Count
        Samples = $count
        ElapsedSeconds = [Math]::Round($elapsed, 2)
        LogicalProcessors = $logical
        SmoothCpuPercent = [Math]::Round(($oneCore / $logical), 3)
        CompleteIntervals = $complete
        MedianIntervalCpuPercent = [Math]::Round($median, 3)
        P95IntervalCpuPercent = [Math]::Round($p95, 3)
        PeakIntervalCpuPercent = [Math]::Round($peakCpu, 3)
        OneCoreCpuPercent = [Math]::Round($oneCore, 3)
        PrivateStartMiB = [Math]::Round(($privateStart / 1MB), 2)
        PrivateMeanMiB = [Math]::Round(($sumPrivate / $count / 1MB), 2)
        PrivateMinMiB = [Math]::Round(($minPrivate / 1MB), 2)
        PrivateMaxMiB = [Math]::Round(($maxPrivate / 1MB), 2)
        PrivateEndMiB = [Math]::Round(($privateBytes / 1MB), 2)
        PrivateChangeMiB = [Math]::Round((($privateBytes - $privateStart) / 1MB), 2)
        WorkingSetMeanMiB = [Math]::Round(($sumWorking / $count / 1MB), 2)
        WorkingSetPeakMiB = [Math]::Round(($peakWorking / 1MB), 2)
        HandlesStart = $initialHandles
        HandlesPeak = $peakHandles
        HandlesEnd = $handles
        HandlesChange = $handles - $initialHandles
        Gpu3DSamples = $gpuSamples
        Gpu3DMeanPercent = $gpuMeanResult
        Gpu3DPeakPercent = $gpuPeakResult
        DwmGpu3DSamples = $dwmSamples
        DwmGpu3DMeanPercent = $dwmMeanResult
        DwmGpu3DPeakPercent = $dwmPeakResult
        DwmProcessChanged = if ($null -ne $dwmId) { $dwmChanged } else { $null }
    }
} finally {
    foreach ($proc in $workers) { $proc.Dispose() }
}
