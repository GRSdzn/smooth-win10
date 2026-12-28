# Windows PowerShell 5.1, x64. Inspect an already running portable panel.
# The optional test creates and removes exactly one local silent toast.
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)] [string] $Executable,
    [switch] $SendLocalTest
)

$ErrorActionPreference = 'Stop'
$app = Get-Item -LiteralPath $Executable -Force
if ($app.PSIsContainer -or $app.Name -ne 'SmoothWin10.exe' -or
    ($app.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $app.VersionInfo.ProductName -ne 'Smooth Win10') {
    throw 'Select the running portable SmoothWin10.exe.'
}

Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$session = (Get-Process -Id $PID).SessionId
$processes = @(Get-Process -Name SmoothWin10 -ErrorAction SilentlyContinue |
    Where-Object { $_.SessionId -eq $session -and $_.Path -eq $app.FullName })

function Get-PanelSurfaces {
    # The uppermost window can be the transparent display surface. UIA
    # lives on an input surface, including when the bar is auto-hidden.
    foreach ($process in $processes) {
        if ($process.HasExited) { throw 'Smooth exited during the check.' }
        $owner = [System.Windows.Automation.PropertyCondition]::new(
            [System.Windows.Automation.AutomationElement]::ProcessIdProperty, $process.Id)
        $windows = [System.Windows.Automation.AutomationElement]::RootElement.FindAll(
            [System.Windows.Automation.TreeScope]::Children, $owner)
        foreach ($window in $windows) {
            if ($window.Current.ProcessId -eq $process.Id -and $window.Current.ClassName -eq 'SmoothShell') {
                $window
            }
        }
    }
}

function Test-PanelBanner($Surfaces, [string]$Marker) {
    # Surface 5 is Island::Pill, group 0x7ffff. Limit every search to the
    # panel and that group. Never print labels, sender names or messages.
    $where = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::AutomationIdProperty, '57ffff')
    $children = [System.Windows.Automation.TreeScope]::Children
    foreach ($surface in $Surfaces) {
        $group = $surface.FindFirst($children, $where)
        if (!$group) { continue }
        $buttons = $group.FindAll($children, [System.Windows.Automation.Condition]::TrueCondition)
        foreach ($button in $buttons) {
            $info = $button.Current
            if (!$info.IsOffscreen -and $info.BoundingRectangle.Width -gt 0 -and
                $info.BoundingRectangle.Height -gt 0 -and $info.Name.Contains($Marker)) {
                return $true
            }
        }
    }
    return $false
}

$surfaces = @(Get-PanelSurfaces)
if ($surfaces.Count -eq 0) { throw 'No input or display surface for the selected Smooth process.' }
Write-Host 'Smooth' $app.VersionInfo.ProductVersion 'processes' $processes.Count 'surfaces' $surfaces.Count
if (!$SendLocalTest) {
    Write-Host 'No test message sent. Enable banners with visible text and use -SendLocalTest to check delivery.'
    return
}

if ($PSVersionTable.PSEdition -ne 'Desktop' -or
    (Get-Process -Id $PID).Name -ne 'powershell' -or ![Environment]::Is64BitProcess) {
    throw 'Run this test in Windows PowerShell x64.'
}
# Use the registration of the shell executing this script. No shortcut,
# package, registry write or request for notification permission is needed.
$sender = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe'
if (@(Get-StartApps | Where-Object { $_.AppID -eq $sender }).Count -ne 1) {
    throw 'Windows PowerShell has no unique Start registration on this PC.'
}
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$manager = [Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime]
$notifier = $manager::CreateToastNotifier($sender)
if ([string]$notifier.Setting -ne 'Enabled') { throw 'Local notifications are disabled for Windows PowerShell.' }

$tag = [Guid]::NewGuid().ToString('N').Substring(0, 16)
$groupId = 'SmoothTest'
$marker = 'Smooth check ' + $tag.Substring(0, 6).ToUpperInvariant()
$xml = [Windows.Data.Xml.Dom.XmlDocument,Windows.Data.Xml.Dom.XmlDocument,ContentType=WindowsRuntime]::new()
$xml.LoadXml("<toast duration='short'><visual><binding template='ToastGeneric'><text>$marker</text><text>Local notification test</text></binding></visual><audio silent='true'/></toast>")
$toast = [Windows.UI.Notifications.ToastNotification,Windows.UI.Notifications,ContentType=WindowsRuntime]::new($xml)
$toast.Tag = $tag
$toast.Group = $groupId
$toast.ExpirationTime = [DateTimeOffset]::Now.AddSeconds(12)
$accepted = $false
$visible = $null
$sent = $false
$timer = [Diagnostics.Stopwatch]::StartNew()
try {
    $notifier.Show($toast)
    $sent = $true
    $nextHistory = 250
    while ($timer.ElapsedMilliseconds -lt 8000) {
        Start-Sleep -Milliseconds 100
        if ($null -eq $visible) {
            try {
                if (Test-PanelBanner $surfaces $marker) { $visible = $timer.ElapsedMilliseconds }
            } catch [System.Windows.Automation.ElementNotAvailableException] {
                $surfaces = @(Get-PanelSurfaces)
            }
        }
        if (!$accepted -and $timer.ElapsedMilliseconds -ge $nextHistory) {
            $accepted = @($manager::History.GetHistory($sender) |
                Where-Object { $_.Tag -ceq $tag -and $_.Group -ceq $groupId }).Count -eq 1
            $nextHistory = $timer.ElapsedMilliseconds + 500
        }
        if ($accepted -and $null -ne $visible) { break }
    }
} finally {
    if ($sent) { $manager::History.Remove($tag, $groupId, $sender) }
}
[pscustomobject]@{
    FoundInWindows = $accepted
    MatchedVisibleBanner = $null -ne $visible
    FirstObservedMs = $visible
    TestEntryRemoved = @($manager::History.GetHistory($sender) |
        Where-Object { $_.Tag -ceq $tag -and $_.Group -ceq $groupId }).Count -eq 0
}
