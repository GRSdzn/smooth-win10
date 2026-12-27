# Package the verified Windows executable and only the documented user-facing files.
# This script never pushes a tag or publishes a release.
[CmdletBinding()]
param([string]$Executable = 'target\release\smooth.exe')
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
Add-Type -AssemblyName System.IO.Compression.FileSystem
$root = (Get-Item -LiteralPath $PSScriptRoot).FullName
$exe = (Get-Item -LiteralPath $Executable).FullName
if (!$exe.StartsWith("$root\", [StringComparison]::OrdinalIgnoreCase)) {throw 'Expected an executable from this checkout'}
$version = [regex]::Match([IO.File]::ReadAllText("$root\Cargo.toml"), '(?m)^version = "([^"]+)"').Groups[1].Value
if ($version -notmatch '^\d+\.\d+\.\d+-alpha(?:\.\d+)?$') {throw 'This packager is for alpha builds only'}
$info = (Get-Item -LiteralPath $exe).VersionInfo
if ($info.ProductName -ne 'Smooth Win10' -or $info.ProductVersion -ne $version -or $info.FileVersion -ne $version) {throw 'Unexpected product or resource version'}
if (!(Select-String -Quiet -LiteralPath .\CHANGELOG.md -Pattern ('^## ' + [regex]::Escape($version) + '$'))) {throw 'Missing changelog entry'}
$status = git status --porcelain --untracked-files=normal
if ($LASTEXITCODE -or $status) {throw 'Package a clean, committed checkout so the source archive matches'}
$head = git rev-parse --verify HEAD
if ($LASTEXITCODE) {throw 'Missing source revision'}
$stem = "SmoothWin10-$version"
$out = [IO.Path]::GetFullPath("$root\out\release")
if (!$out.StartsWith("$root\out\", [StringComparison]::OrdinalIgnoreCase)) {throw 'Expected local release folder'}
foreach($directory in "$root\out",$out) {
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
$zip = [IO.Compression.ZipFile]::Open("$stage\$binName", 'Create')
try {
    foreach ($pair in $entries.GetEnumerator()) {
        [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $pair.Value, $pair.Key, [IO.Compression.CompressionLevel]::Optimal)
    }
} finally { $zip.Dispose() }
$archiveArgs = @('crates','.gitignore','.gitattributes','Cargo.toml','Cargo.lock','rustfmt.toml','LICENSE','CHANGELOG.md','README.md','README.ru.md','README.pl.md','CONTRIBUTING.md','PORTABLE.md','package-win10.ps1','test-portable.ps1','.github/workflows','docs/images','docs/ROADMAP.ru.md','docs/QA.ru.md')
git archive --format=zip "--output=$stage\$srcName" "--prefix=$stem/" $head -- $archiveArgs
if ($LASTEXITCODE) {throw 'Source archive failed'}
$sources = [IO.Compression.ZipFile]::OpenRead("$stage\$srcName")
try {
    $paths = @($sources.Entries.FullName)
    foreach ($required in 'Cargo.toml','Cargo.lock','crates/shell/src/portable.rs','crates/shell/src/main.rs','LICENSE','docs/images/smooth-win10.png','docs/ROADMAP.ru.md','docs/QA.ru.md','README.ru.md','README.pl.md') {
        if ($paths -cnotcontains "$stem/$required") {throw "Source archive missing $required"}
    }
    if ($paths -match '(^|/)(\.data|\.git|out|target)/|\.(exe|pdb|csv|zip)$') {throw 'Unexpected file in source archive'}
} finally { $sources.Dispose() }
& "$PSScriptRoot\test-portable.ps1" -Archive "$stage\$binName" -Executable $exe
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
# The stage directory was just created by this invocation and is now empty.
[IO.Directory]::Delete($stage)
Write-Host "Validated $stem from $head"
Get-Item -LiteralPath $binary,$source,$sum | Select-Object Name,Length
$checks
