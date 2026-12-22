[CmdletBinding()]
param(
    [string]$OutputDirectory = (Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'ClipCaptionAI/portable')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) {
    throw 'Build the Windows package on a Windows machine with the Rust MSVC toolchain.'
}

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$manifest = Join-Path $repo 'rust/native-desktop/Cargo.toml'
$target = 'x86_64-pc-windows-msvc'
$cargoCommand = Get-Command cargo -CommandType Application -ErrorAction SilentlyContinue
if (-not $cargoCommand) {
    throw 'Cargo is missing from PATH. Install Rust for Windows and reopen PowerShell.'
}
$cargo = $cargoCommand.Source
$buildDirectory = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'ClipCaptionAI/build'
& $cargo build --locked --release --target $target --manifest-path $manifest --target-dir $buildDirectory
if ($LASTEXITCODE -ne 0) {
    throw "Native Windows build failed (cargo exit code $LASTEXITCODE)."
}

$binary = Join-Path $buildDirectory "$target/release/clipcaptionai-native.exe"
$releaseFiles = @{
    'clipcaptionai-native.exe' = $binary
    'LICENSE' = Join-Path $repo 'LICENSE'
    'QUICKSTART.md' = Join-Path $repo 'docs/NATIVE-DESKTOP-QUICKSTART.md'
}
$releaseFiles['Cargo.lock'] = Join-Path $repo 'rust/native-desktop/Cargo.lock'
foreach ($inputPath in $releaseFiles.Values) {
    if (-not (Test-Path -LiteralPath $inputPath -PathType Leaf)) {
        throw "Missing package input: $inputPath"
    }
}

# Publish into a fresh directory and keep each run separate from older artifacts.
$releaseRoot = [IO.Path]::GetFullPath($OutputDirectory)
[IO.Directory]::CreateDirectory($releaseRoot) | Out-Null
$archiveName = 'ClipCaptionAI-native-windows-x64.zip'
$runId = [Guid]::NewGuid().ToString('N')
$stage = Join-Path $releaseRoot ".building-$runId"
$runPath = Join-Path $releaseRoot $runId
$payload = Join-Path $stage 'ClipCaptionAI-native'
$archive = Join-Path $stage $archiveName
$checksum = Join-Path $stage 'SHA256SUMS.txt'
try {
    [IO.Directory]::CreateDirectory($payload) | Out-Null
    foreach ($name in $releaseFiles.Keys) {
        Copy-Item -LiteralPath $releaseFiles[$name] -Destination (Join-Path $payload $name)
    }

    Compress-Archive -LiteralPath $payload -DestinationPath $archive -CompressionLevel Optimal
    $hash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $archiveName" | Set-Content -LiteralPath $checksum -Encoding ascii
    foreach ($name in $releaseFiles.Keys) {
        [IO.File]::Delete((Join-Path $payload $name))
    }
    [IO.Directory]::Delete($payload)
    [IO.Directory]::Move($stage, $runPath)
} finally {
    if ([IO.Directory]::Exists($stage)) {
        if ([IO.Directory]::Exists($payload)) {
            foreach ($name in $releaseFiles.Keys) {
                [IO.File]::Delete((Join-Path $payload $name))
            }
            [IO.Directory]::Delete($payload)
        }
        [IO.File]::Delete($archive)
        [IO.File]::Delete($checksum)
        [IO.Directory]::Delete($stage)
    }
}

Write-Output (Join-Path $runPath $archiveName)
Write-Output (Join-Path $runPath 'SHA256SUMS.txt')
