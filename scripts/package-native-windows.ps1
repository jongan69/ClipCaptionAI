[CmdletBinding()]
param(
    [string]$OutputDirectory = (Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'ClipCaptionAI/portable'),
    [string]$PrebuiltBinary,
    [string]$MediaToolsDirectory,
    [string]$InstallerCompiler
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) {
    throw 'Build the Windows package on a Windows machine with the Rust MSVC toolchain.'
}

if ($InstallerCompiler) {
    if (-not $MediaToolsDirectory) { throw 'An installer requires a qualified bundled media toolset.' }
    $InstallerCompiler = (Get-Command $InstallerCompiler -CommandType Application -ErrorAction Stop).Source
}

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$manifest = Join-Path $repo 'rust/native-desktop/Cargo.toml'
$target = 'x86_64-pc-windows-msvc'
if ($PrebuiltBinary) {
    $binary = (Resolve-Path -LiteralPath $PrebuiltBinary).Path
    if (-not (Test-Path -LiteralPath $binary -PathType Leaf)) { throw 'PrebuiltBinary must be the qualified Windows executable.' }
} else {
    $cargoCommand = Get-Command cargo -CommandType Application -ErrorAction SilentlyContinue
    if (-not $cargoCommand) { throw 'Cargo is missing from PATH. Install Rust for Windows and reopen PowerShell.' }
    $cargo = $cargoCommand.Source
    $buildDirectory = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'ClipCaptionAI/build'
    & $cargo build --locked --release --target $target --manifest-path $manifest --target-dir $buildDirectory
    if ($LASTEXITCODE -ne 0) { throw "Native Windows build failed (cargo exit code $LASTEXITCODE)." }
    $binary = Join-Path $buildDirectory "$target/release/clipcaptionai-native.exe"
}
$releaseFiles = @{
    'clipcaptionai-native.exe' = $binary
    'LICENSE' = Join-Path $repo 'LICENSE'
    'QUICKSTART.md' = Join-Path $repo 'docs/NATIVE-DESKTOP-QUICKSTART.md'
    'LONG-RECORDING-WORKBENCH.md' = Join-Path $repo 'docs/NATIVE-LONG-RECORDING-WORKBENCH.md'
}
$releaseFiles['Cargo.lock'] = Join-Path $repo 'rust/native-desktop/Cargo.lock'
if ($MediaToolsDirectory) {
    $tools = (Resolve-Path -LiteralPath $MediaToolsDirectory).Path
    foreach ($name in @('ffmpeg.exe','ffprobe.exe','ffplay.exe')) {
        $releaseFiles["bin/$name"] = Join-Path $tools "bin/$name"
    }
    $releaseFiles['third-party/ffmpeg/LICENSE'] = Join-Path $tools 'LICENSE'
    $releaseFiles['third-party/ffmpeg/README.txt'] = Join-Path $tools 'README.txt'
}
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
$installerName = 'ClipCaptionAI-native-windows-x64-setup.exe'
$installer = Join-Path $stage $installerName
try {
    [IO.Directory]::CreateDirectory($payload) | Out-Null
    foreach ($name in $releaseFiles.Keys) {
        $destination = Join-Path $payload $name
        [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($destination)) | Out-Null
        Copy-Item -LiteralPath $releaseFiles[$name] -Destination $destination
    }

    if ($MediaToolsDirectory) {
        $previousPath = $env:PATH
        try {
            $env:PATH = ''
            # The Windows GUI executable returns control early without a pipeline.
            # Wait for its own exit code before checking or removing staged files.
            & (Join-Path $payload 'clipcaptionai-native.exe') --doctor | Out-Host
            if ($LASTEXITCODE -ne 0) { throw "Bundled media doctor failed (exit code $LASTEXITCODE)." }
            & (Join-Path $payload 'bin/ffplay.exe') -version | Out-Null
            if ($LASTEXITCODE -ne 0) { throw "Bundled FFplay failed (exit code $LASTEXITCODE)." }
        } finally {
            $env:PATH = $previousPath
        }
    }

    Compress-Archive -LiteralPath $payload -DestinationPath $archive -CompressionLevel Optimal
    $hash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $archiveName" | Set-Content -LiteralPath $checksum -Encoding ascii
    if ($InstallerCompiler) {
        & $InstallerCompiler "/DPAYLOAD=$payload" "/DOUTPUT=$installer" (Join-Path $repo 'scripts/native-desktop-windows.nsi')
        if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $installer -PathType Leaf)) {
            throw 'NSIS did not produce an installer.'
        }
        $installerHash = (Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash.ToLowerInvariant()
        "$installerHash  $installerName" | Add-Content -LiteralPath $checksum -Encoding ascii
    }
    foreach ($name in $releaseFiles.Keys) {
        [IO.File]::Delete((Join-Path $payload $name))
    }
    foreach ($relative in @('third-party/ffmpeg','third-party','bin')) {
        $sub = Join-Path $payload $relative
        if ([IO.Directory]::Exists($sub)) { [IO.Directory]::Delete($sub) }
    }
    [IO.Directory]::Delete($payload)
    [IO.Directory]::Move($stage, $runPath)
} finally {
    if ([IO.Directory]::Exists($stage)) {
        if ([IO.Directory]::Exists($payload)) {
            foreach ($name in $releaseFiles.Keys) {
                [IO.File]::Delete((Join-Path $payload $name))
            }
            foreach ($relative in @('third-party/ffmpeg','third-party','bin')) {
                $sub = Join-Path $payload $relative
                if ([IO.Directory]::Exists($sub)) { [IO.Directory]::Delete($sub) }
            }
            [IO.Directory]::Delete($payload)
        }
        [IO.File]::Delete($archive)
        [IO.File]::Delete($installer)
        [IO.File]::Delete($checksum)
        [IO.Directory]::Delete($stage)
    }
}

Write-Output (Join-Path $runPath $archiveName)
if ($InstallerCompiler) { Write-Output (Join-Path $runPath $installerName) }
Write-Output (Join-Path $runPath 'SHA256SUMS.txt')
