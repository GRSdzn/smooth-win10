# Tests only the local ZIP built by package-win10.ps1. No Explorer replacement.
[CmdletBinding()]
param([Parameter(Mandatory=$true)][string]$Archive, [Parameter(Mandatory=$true)][string]$Executable, [switch]$SoftwareOnly)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$root = (Get-Item -LiteralPath $PSScriptRoot).FullName
$out = Join-Path $root 'out'
if ((Get-Item -Force -LiteralPath $out).Attributes -band [IO.FileAttributes]::ReparsePoint) {throw 'Unexpected output link'}
$id = [guid]::NewGuid().ToString('N')
$work = Join-Path $out "qa-$id"
# Include a space and Cyrillic letters even in Windows PowerShell with a legacy code page.
$folder = Join-Path $work (([string][char]0x041C) + [char]0x043E + [char]0x044F + ' Win10')
$app = Join-Path $folder 'SmoothWin10.exe'
$profilePath = Join-Path $folder '.data'
$old = @{}
foreach ($key in 'PATH','SMOOTH_HOME','SMOOTH_TEST','SMOOTH_TEST_SECONDS') { $old[$key]=[Environment]::GetEnvironmentVariable($key) }
function Test-PortableMode([string[]]$Arguments,[int]$Expected=0) {
    $proc = Start-Process -FilePath $app -ArgumentList $Arguments -WorkingDirectory $work -PassThru -WindowStyle Hidden
    try {
        if (!$proc.WaitForExit(30000)) { $proc.Kill(); $proc.WaitForExit(); throw "Timeout for $Arguments" }
        if ($proc.ExitCode -ne $Expected) {throw "Exit $($proc.ExitCode) for $Arguments, expected $Expected"}
        Write-Host "Portable $Arguments verified (exit $Expected)"
    } finally { $proc.Dispose() }
}
New-Item -ItemType Directory -Path $work | Out-Null
try {
    $z = [IO.Compression.ZipFile]::OpenRead((Get-Item -LiteralPath $Archive).FullName)
    try {
        $files = @('SmoothWin10.exe','README.md','CHANGELOG.md','LICENSE')
        if ($z.Entries.Count -ne $files.Count -or (Compare-Object $files @($z.Entries.FullName) -CaseSensitive)) {throw 'Unexpected ZIP contents'}
        [IO.Compression.ZipFileExtensions]::ExtractToDirectory($z, $folder)
    } finally { $z.Dispose() }
    if ((Get-FileHash -LiteralPath $app).Hash -ne (Get-FileHash -LiteralPath $Executable).Hash) {throw 'Packed executable differs from build'}
    $env:PATH="$env:SystemRoot\System32;$env:SystemRoot"
    $env:SMOOTH_HOME="$work\must-stay-empty"
    $env:SMOOTH_TEST='1'
    $env:SMOOTH_TEST_SECONDS='5'
    $version=(Get-Item -LiteralPath $app).VersionInfo.ProductVersion
    $identity=(& $app --version | Out-String).Trim()
    if ($LASTEXITCODE -or $identity -ne "Smooth Win10 $version" -or (Test-Path -LiteralPath $profilePath)) {throw 'Incorrect --version or early profile creation'}
    # Even explicitly selected replacement modes must respect the diagnostic flag.
    Test-PortableMode @('--startup') 2
    Test-PortableMode @('--replace') 2
    Test-PortableMode @('--startup','--replace') 2
    Test-PortableMode @('--not-a-command') 2
    if (Test-Path -LiteralPath $profilePath) {throw 'Protected launch created a profile'}
    if ($SoftwareOnly) {
        # Use CPU rendering with a synthetic profile. Neither signal another
        # instance nor launch the desktop replacement or recovery tests.
        New-Item -ItemType Directory -Path $profilePath | Out-Null
        $cfg = Join-Path $profilePath 'config.toml'
        [IO.File]::WriteAllText($cfg, "[general]" + [char]10 + 'language = "pl"')
        $hash=(Get-FileHash -LiteralPath $cfg).Hash
        Test-PortableMode @('--check-graphics')
        Test-PortableMode @('--render','start','preview.png','ru','local-only','hide-name','width=1280')
        $preview=Get-Item -LiteralPath (Join-Path $work 'preview.png')
        if ($preview.Length -lt 256 -or $preview.Attributes -band [IO.FileAttributes]::ReparsePoint) {throw 'Invalid software preview'}
        if ((Get-FileHash -LiteralPath $cfg).Hash -ne $hash -or (Test-Path -LiteralPath "$work\.data") -or (Test-Path -LiteralPath $env:SMOOTH_HOME) -or (Test-Path -LiteralPath "$profilePath\win10-session.txt")) {throw 'Software check modified the profile or created session state'}
        Write-Host 'Archive, version, Unicode path, profile isolation and CPU rendering verified.'
        return
    }
    [IO.File]::WriteAllText($profilePath, 'Occupied')
    Test-PortableMode @('--try','--test-timeout=5') 5
    if ([IO.File]::ReadAllText($profilePath) -ne 'Occupied') {throw 'Existing file was changed'}
    Remove-Item -LiteralPath $profilePath
    $created = $false
    $guard=[Threading.Mutex]::new($false,'Local\SmoothShell-25ea7c50d341eabf',[ref]$created)
    try {
        if (!$created) {throw 'Close the running instance before checking the package'}
        Test-PortableMode @('--try','--test-timeout=5') 1
        Test-PortableMode @('--restore') 4
        if (Test-Path -LiteralPath $profilePath) {throw 'A second copy created a profile'}
    } finally { $guard.Dispose() }
    Test-PortableMode @('--smoke-test')
    if (!(Test-Path -LiteralPath "$profilePath\test" -PathType Container)) {throw 'No local test profile'}
    $cfg = "$profilePath\config.toml"
    [IO.File]::WriteAllText($cfg, "[general]" + [char]10 + 'language = "pl"')
    $hash=(Get-FileHash -LiteralPath $cfg).Hash
    Test-PortableMode @('--probe-owner')
    for ($i=0; $i -lt 80 -and (Test-Path -LiteralPath "$profilePath\test\guard-test.txt"); $i++) { Start-Sleep -Milliseconds 100 }
    if ((Test-Path -LiteralPath "$profilePath\test\guard-test.txt") -or (Test-Path -LiteralPath "$profilePath\win10-session.txt") -or @(Get-ChildItem -LiteralPath $profilePath -Filter 'guard-*.ready').Count) {throw 'Watchdog left state behind'}
    if ((Get-FileHash -LiteralPath $cfg).Hash -ne $hash -or (Test-Path -LiteralPath "$work\.data") -or (Test-Path -LiteralPath $env:SMOOTH_HOME)) {throw 'Profile escaped the portable folder or settings changed'}
    Write-Host 'Archive, version, Unicode path, profile isolation, mutex, recovery verified.'
} finally {
    foreach ($key in $old.Keys) { [Environment]::SetEnvironmentVariable($key, $old[$key]) }
    $resolved = (Resolve-Path -LiteralPath $work).Path
    if ($resolved -ne "$root\out\qa-$id" -or (Get-Item -Force -LiteralPath $resolved).Attributes -band [IO.FileAttributes]::ReparsePoint) {throw 'Unexpected test folder'}
    # Only the unique disposable directory created above, never any installed profile.
    Remove-Item -LiteralPath $resolved -Recurse -Force
}
