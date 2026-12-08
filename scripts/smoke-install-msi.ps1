$ErrorActionPreference = 'Stop'

$installer = Get-ChildItem 'src-tauri/target/release/bundle/msi' -Filter '*.msi' |
    Select-Object -First 1
if (-not $installer) {
    throw 'Tauri did not produce an MSI installer.'
}

$target = Join-Path $env:RUNNER_TEMP 'stream-grabber-msi-smoke'
$process = Start-Process msiexec.exe -ArgumentList @(
    '/a', "`"$($installer.FullName)`"", '/qn', "TARGETDIR=`"$target`""
) -Wait -PassThru
if ($process.ExitCode -ne 0) {
    throw "MSI administrative extraction failed with exit code $($process.ExitCode)."
}

$application = Get-ChildItem $target -Filter 'yt-tweak.exe' -Recurse |
    Select-Object -First 1
if (-not $application) {
    throw 'The extracted MSI does not contain yt-tweak.exe.'
}

Write-Host "MSI smoke succeeded: $($application.FullName)"
