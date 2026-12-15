# Builds the release and the distribution packages into .\dist
# The program's version (from Cargo.toml) follows each file name:
#   FlowchartMaster-Setup-<version>.exe      installer (per user, no admin rights; the program
#                                            opens its install wizard when its file name contains "setup")
#   FlowchartMaster-<version>-Portable.zip   FlowchartMaster-<version>.exe + USER_GUIDE.md, README.md,
#                                            samples\ and portable_data\ (settings stay next to the program)
# The installed copy keeps the fixed name FlowchartMaster.exe, so shortcuts and the .orgm file type
# stay valid from one version to the next.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

$version = (Select-String -Path 'Cargo.toml' -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
if (-not $version) { throw 'version not found in Cargo.toml' }

# No personal paths in the binary. RUSTFLAGS is split on spaces and both paths contain spaces,
# so the encoded form is used instead: one flag per segment, with 0x1f between them.
$flags = @(
    "--remap-path-prefix=$env:USERPROFILE=~"
    "--remap-path-prefix=$PSScriptRoot=."
    '-C'
    'link-arg=/PDBALTPATH:%_PDB%'
)
$env:CARGO_ENCODED_RUSTFLAGS = $flags -join [string][char]0x1f

cargo build --release
if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }

$exe = Join-Path $PSScriptRoot 'target\release\FlowchartMaster.exe'
$text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe))
foreach ($p in @($env:USERPROFILE, $PSScriptRoot)) {
    if ($p -and $text.IndexOf($p, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
        throw "personal path still in the executable: $p"
    }
}
Write-Host 'no personal paths in the executable'

# End-to-end self-test of the release program before packaging.
$test = Join-Path $env:TEMP 'flowchartmaster-release-selftest.json'
Remove-Item $test -Force -ErrorAction SilentlyContinue
Start-Process -FilePath $exe -ArgumentList @('--self-test', $test) -Wait
if (-not (Test-Path $test)) { throw 'self-test wrote no result' }
$result = Get-Content $test -Raw -Encoding UTF8 | ConvertFrom-Json
Remove-Item $test -Force -ErrorAction SilentlyContinue
if (-not $result.passed) {
    $result.steps | Where-Object { -not $_.passed } | ForEach-Object { Write-Output ("FAILED {0}: {1}" -f $_.step, $_.detail) }
    throw 'self-test failed'
}
Write-Host ("self-test passed ({0} steps)" -f @($result.steps).Count)

# Fresh dist\: old installers, portable zips and folders of previous versions are removed.
$dist = Join-Path $PSScriptRoot 'dist'
Remove-Item $dist -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $dist | Out-Null

$setup = Join-Path $dist "FlowchartMaster-Setup-$version.exe"
Copy-Item $exe $setup -Force

$portable = Join-Path $env:TEMP ("flowchartmaster-portable-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force $portable | Out-Null
$portableData = Join-Path $portable 'portable_data'
New-Item -ItemType Directory -Force $portableData | Out-Null
# Compress-Archive drops empty folders, so a marker keeps portable_data in the zip (and turns on portable mode).
Set-Content -Path (Join-Path $portableData 'portable.txt') -Value 'Settings, recovery and samples are stored in this folder.' -Encoding ascii
Copy-Item $exe (Join-Path $portable "FlowchartMaster-$version.exe") -Force
Copy-Item USER_GUIDE.md, README.md -Destination $portable -Force
$samples = Start-Process -FilePath $exe -ArgumentList @('--export-samples', (Join-Path $portable 'samples')) -Wait -PassThru
if ($samples.ExitCode -ne 0) { throw 'export-samples failed' }

$zip = Join-Path $dist "FlowchartMaster-$version-Portable.zip"
Compress-Archive -Path (Join-Path $portable '*') -DestinationPath $zip -Force
Remove-Item $portable -Recurse -Force

Write-Host "Release $version ready:"
Write-Host "  $setup"
Write-Host "  $zip"
Get-ChildItem $dist | Select-Object Name, Length
