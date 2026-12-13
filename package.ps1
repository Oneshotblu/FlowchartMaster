# Flowchart Master - make a new release.
#
#   powershell -ExecutionPolicy Bypass -File package.ps1                  (next release number)
#   powershell -ExecutionPolicy Bypass -File package.ps1 -Keep            (same release number again)
#   powershell -ExecutionPolicy Bypass -File package.ps1 -Publish         (package, then publish on GitHub)
#   powershell -ExecutionPolicy Bypass -File package.ps1 -Publish -Notes "What changed ..."
#
# Writes into dist\:
#   FlowchartMaster-Setup-<version>-r<release>.exe      the installer (the program saved under a "Setup" name)
#   Flowchart Master\                                  the portable version (runs without installing)
#   FlowchartMaster-<version>-r<release>-portable.zip  the portable version, zipped
#
# -Publish creates the GitHub release v<version>-r<release> and uploads the installer and the portable zip,
# using the GitHub login stored by Git Credential Manager. An existing release is never overwritten.
#
# The build also strips personal paths (the home folder and this folder) from the executable, so the
# published files do not show where the program was compiled.
#
# To publish an update, copy the new Setup file into the update folder (by default the folder
# people installed from): every installed copy finds it at start-up and offers to install it.

param([switch]$Keep, [switch]$Publish, [string]$Notes)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

$release = [int]((Get-Content release.txt -Raw).Trim())
if (-not $Keep) {
    $release += 1
    [IO.File]::WriteAllText((Join-Path $PSScriptRoot 'release.txt'), "$release`n")
}
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value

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

$dist = Join-Path $PSScriptRoot 'dist'
New-Item -ItemType Directory -Force $dist | Out-Null
$setup = Join-Path $dist ("FlowchartMaster-Setup-{0}-r{1}.exe" -f $version, $release)
Copy-Item $exe $setup -Force

$portable = Join-Path $dist 'Flowchart Master'
New-Item -ItemType Directory -Force $portable | Out-Null
New-Item -ItemType Directory -Force (Join-Path $portable 'portable_data') | Out-Null
Copy-Item $exe (Join-Path $portable 'FlowchartMaster.exe') -Force
Copy-Item USER_GUIDE.md, README.md -Destination $portable -Force
& $exe --export-samples (Join-Path $portable 'samples') | Out-Null

$zip = Join-Path $dist ("FlowchartMaster-{0}-r{1}-portable.zip" -f $version, $release)
Compress-Archive -Path $portable -DestinationPath $zip -Force

Write-Host "Release $release ($version) ready:"
Write-Host "  $setup"
Write-Host "  $portable"
Write-Host "  $zip"

if ($Publish) {
    $repo = (Select-String -Path (Join-Path $PSScriptRoot 'src\update.rs') -Pattern 'pub const DEFAULT_REPO: &str = "([^"]+)"').Matches[0].Groups[1].Value
    $tag = "v{0}-r{1}" -f $version, $release

    # shortcut: Windows PowerShell pipes to native programs badly (git sees no protocol), so stdin comes from a file
    $credIn = [IO.Path]::GetTempFileName()
    [IO.File]::WriteAllText($credIn, "protocol=https`nhost=github.com`n`n")
    $cred = cmd /c "git credential fill < `"$credIn`""
    Remove-Item $credIn
    $token = ($cred | Where-Object { $_ -like 'password=*' } | Select-Object -First 1) -replace '^password=', ''
    if ([string]::IsNullOrWhiteSpace($token)) {
        throw 'no GitHub token: sign in once with Git Credential Manager (git push to github.com) or set one up, then try again'
    }

    $headers = @{
        Authorization        = "Bearer $token"
        Accept               = 'application/vnd.github+json'
        'X-GitHub-Api-Version' = '2022-11-28'
        'User-Agent'         = 'FlowchartMaster-package'
    }

    $exists = $false
    try { Invoke-RestMethod -Uri "https://api.github.com/repos/$repo/releases/tags/$tag" -Headers $headers | Out-Null; $exists = $true } catch { }
    if ($exists) { throw "release $tag already exists on $repo (not overwritten)" }

    if ([string]::IsNullOrWhiteSpace($Notes)) {
        $Notes = "Flowchart Master $version, release $release.`n`n" +
            "- ``$(Split-Path $setup -Leaf)`` - the installer (no administrator rights needed; upgrades an older installation in place).`n" +
            "- ``$(Split-Path $zip -Leaf)`` - the portable build, unzip and run ``FlowchartMaster.exe``; settings stay in ``portable_data`` next to it."
    }

    $body = @{
        tag_name         = $tag
        target_commitish = 'main'
        name             = "Flowchart Master $version (release $release)"
        body             = $Notes
        draft            = $false
        prerelease       = $false
    } | ConvertTo-Json

    $rel = Invoke-RestMethod -Uri "https://api.github.com/repos/$repo/releases" -Method Post -Headers $headers -Body $body -ContentType 'application/json'
    $upload = $rel.upload_url -replace '\{\?name,label\}$', ''

    foreach ($file in @($setup, $zip)) {
        $leaf = Split-Path $file -Leaf
        $uri = "${upload}?name=$([uri]::EscapeDataString($leaf))"
        Invoke-RestMethod -Uri $uri -Method Post -Headers $headers -ContentType 'application/octet-stream' -InFile $file | Out-Null
        Write-Host "  uploaded $leaf"
    }

    Write-Host "Published ${tag}: $($rel.html_url)"
}
