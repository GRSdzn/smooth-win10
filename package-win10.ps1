# Package the verified Windows executable and only the documented user-facing files.
# This script never pushes a tag or publishes a release.
[CmdletBinding()]
param([string]$Executable = 'target\release\smooth.exe', [switch]$SoftwareOnly, [switch]$Versioned)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
Add-Type -AssemblyName System.IO.Compression.FileSystem
$root = (Get-Item -LiteralPath $PSScriptRoot).FullName
$exe = (Get-Item -LiteralPath $Executable).FullName
if (!$exe.StartsWith("$root\", [StringComparison]::OrdinalIgnoreCase)) {throw 'Expected an executable from this checkout'}
$version = [regex]::Match([IO.File]::ReadAllText("$root\Cargo.toml"), '(?m)^version = "([^"]+)"').Groups[1].Value
if ($version -notmatch '^\d+\.\d+\.\d+(?:-(?:alpha|beta|rc)(?:\.\d+)?)?$') {throw 'Expected a stable, alpha, beta or rc version'}
$info = (Get-Item -LiteralPath $exe).VersionInfo
if ($info.ProductName -ne 'Smooth Win10' -or $info.ProductVersion -ne $version -or $info.FileVersion -ne $version) {throw 'Unexpected product or resource version'}
if (!(Select-String -Quiet -LiteralPath .\CHANGELOG.md -Pattern ('^## ' + [regex]::Escape($version) + '$'))) {throw 'Missing changelog entry'}
$status = git status --porcelain --untracked-files=normal
if ($LASTEXITCODE -or $status) {throw 'Package a clean, committed checkout so the source archive matches'}
$head = git rev-parse --verify HEAD
if ($LASTEXITCODE) {throw 'Missing source revision'}
$stem = "SmoothWin10-$version"
$releaseDir = [IO.Path]::GetFullPath("$root\out\release")
$out = if ($Versioned) {Join-Path $releaseDir $version} else {$releaseDir}
if (!$out.StartsWith("$root\out\", [StringComparison]::OrdinalIgnoreCase)) {throw 'Expected local release folder'}
foreach($directory in "$root\out",$releaseDir,$out) {
    if (!(Test-Path -LiteralPath $directory)) {New-Item -ItemType Directory -Path $directory | Out-Null}
    if ((Get-Item -Force -LiteralPath $directory).Attributes -band [IO.FileAttributes]::ReparsePoint) {throw 'Unexpected output link'}
}
$binary = "$out\$stem-x64.zip"
$source = "$out\$stem-source.zip"
$sum = "$out\SHA256SUMS.txt"
$entries = [ordered]@{
    'SmoothWin10.exe' = $exe
    'README.md' = "$root\PORTABLE.md"
    'CHANGELOG.md' = "$root\CHANGELOG.md"
    'LICENSE' = "$root\LICENSE"
}
foreach($path in $entries.Values) {
    if ((Get-Item -Force -LiteralPath $path).Attributes -band [IO.FileAttributes]::ReparsePoint) {throw "Unexpected link: $path"}
}
$stage = Join-Path $out ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $stage | Out-Null
$binName = [IO.Path]::GetFileName($binary)
$srcName = [IO.Path]::GetFileName($source)
try {
    $zip = [IO.Compression.ZipFile]::Open("$stage\$binName", 'Create')
    try {
        foreach ($pair in $entries.GetEnumerator()) {
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $pair.Value, $pair.Key, [IO.Compression.CompressionLevel]::Optimal)
        }
    } finally { $zip.Dispose() }
    $archiveArgs = @('crates','.gitignore','.gitattributes','Cargo.toml','Cargo.lock','rustfmt.toml','LICENSE','CHANGELOG.md','README.md','README.ru.md','README.pl.md','CONTRIBUTING.md','PORTABLE.md','package-win10.ps1','test-portable.ps1','test-notifications.ps1','measure-win10.ps1','.github/workflows','docs/images','docs/ROADMAP.ru.md','docs/QA.ru.md','docs/OPTIMIZATION.ru.md')
    git archive --format=zip "--output=$stage\$srcName" "--prefix=$stem/" $head -- $archiveArgs
    if ($LASTEXITCODE) {throw 'Source archive failed'}
    $sources = [IO.Compression.ZipFile]::OpenRead("$stage\$srcName")
    try {
        $paths = @($sources.Entries.FullName)
        $expectedSources = @(
            'Cargo.toml'
            'Cargo.lock'
            'crates/shell/src/portable.rs'
            'crates/shell/src/tray_popup.rs'
            'crates/shell/src/preferences.rs'
            'crates/shell/src/view_load.rs'
            'crates/shell/src/main.rs'
            'crates/core/src/style.rs'
            'crates/core/src/style_file.rs'
            'crates/core/styles/air-focus/SmoothStyle.json'
            'crates/core/styles/pearl-dock/SmoothStyle.json'
            'crates/core/styles/graphite/SmoothStyle.json'
            'crates/shell/src/views/settings/styles.rs'
            'measure-win10.ps1'
            'test-notifications.ps1'
            'test-portable.ps1'
            'package-win10.ps1'
            'crates/platform/src/brightness.rs'
            'crates/shell/src/frame_wake.rs'
            'crates/shell/src/names.rs'
            'LICENSE'
            'docs/images/smooth-win10.png'
            'docs/ROADMAP.ru.md'
            'docs/QA.ru.md'
            'docs/OPTIMIZATION.ru.md'
            'README.md'
            'README.ru.md'
            'README.pl.md'
        )
        foreach ($required in $expectedSources) {
            if ($paths -cnotcontains "$stem/$required") {throw "Source archive missing $required"}
        }
        foreach ($readme in 'README.md','README.ru.md','README.pl.md') {
            $entry=$sources.GetEntry("$stem/$readme")
            $reader=[IO.StreamReader]::new($entry.Open(), [Text.Encoding]::UTF8)
            try { $body=$reader.ReadToEnd() } finally { $reader.Dispose() }
            foreach ($link in [regex]::Matches($body, '(?:\]\(|src=")(docs/images/[^")\s]+)')) {
                $image=$link.Groups[1].Value
                if ($paths -cnotcontains "$stem/$image") {throw "$readme references missing image $image"}
            }
        }
        if ($paths -match '(^|/)(\.data|\.git|out|target)/|\.(exe|pdb|csv|zip)$') {throw 'Unexpected file in source archive'}
    } finally { $sources.Dispose() }
    & "$PSScriptRoot\test-portable.ps1" -Archive "$stage\$binName" -Executable $exe -SoftwareOnly:$SoftwareOnly
    if (!$?) {throw 'Portable validation failed'}
    $checks = foreach ($name in $binName,$srcName) {
        (Get-FileHash -LiteralPath "$stage\$name" -Algorithm SHA256).Hash.ToLowerInvariant() + '  ' + $name
    }
    [IO.File]::WriteAllLines("$stage\SHA256SUMS.txt", [string[]]$checks, [Text.Encoding]::ASCII)
    foreach ($name in $binName,$srcName,'SHA256SUMS.txt') {
        $dest=[IO.Path]::GetFullPath("$out\$name")
        if (!$dest.StartsWith("$out\", [StringComparison]::OrdinalIgnoreCase)) {throw 'Unsafe artifact path'}
        if ((Test-Path -LiteralPath $dest) -and ((Get-Item -Force -LiteralPath $dest).Attributes -band ([IO.FileAttributes]::ReparsePoint -bor [IO.FileAttributes]::Directory))) {throw 'Unexpected artifact target'}
        Move-Item -Force -LiteralPath "$stage\$name" -Destination $dest
    }
} finally {
    # A failed source check or portable test must not leave a second copy
    # of the executable or sources. Only this invocation's three names qualify.
    $actual = Get-Item -LiteralPath $stage -Force
    if (($actual.Attributes -band [IO.FileAttributes]::ReparsePoint) -or !$actual.PSIsContainer -or
        $actual.FullName -cne $stage -or $actual.Parent.FullName -cne $out -or
        $actual.Name -cnotmatch '^[a-f0-9]{32}$' -or
        ((Get-Item -LiteralPath $out -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        ((Get-Item -LiteralPath (Split-Path -LiteralPath $out) -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Unexpected release stage'
    }
    foreach ($name in $binName,$srcName,'SHA256SUMS.txt') {
        $path = Join-Path $actual.FullName $name
        if (!(Test-Path -LiteralPath $path)) {continue}
        $item = Get-Item -LiteralPath $path -Force
        if ($item.PSIsContainer -or $item.DirectoryName -cne $stage -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Unexpected item in release stage'
        }
        Remove-Item -LiteralPath $item.FullName -Force
    }
    [IO.Directory]::Delete($actual.FullName, $false)
}
Write-Host "Validated $stem from $head"
Get-Item -LiteralPath $binary,$source,$sum | Select-Object Name,Length
$checks
