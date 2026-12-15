# Publishes the current version of Flowchart Master on GitHub (Oneshotblu/FlowchartMaster).
#   .\publish-release.ps1           builds dist\, commits, pushes and creates the release
#   .\publish-release.ps1 -DryRun   prints version, tag and release notes, changes nothing
#   .\publish-release.ps1 -Bump     if this version is already published, bumps Cargo.toml to the next patch
param(
    [switch]$DryRun,
    [switch]$Bump
)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

$repo = 'Oneshotblu/FlowchartMaster'
$api = 'https://api.github.com'

# Current version, from Cargo.toml.
$version = (Select-String -Path 'Cargo.toml' -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
if (-not $version) { throw 'version not found in Cargo.toml' }

# Token from Git Credential Manager; it is never printed and never written to a file.
$env:GIT_TERMINAL_PROMPT = '0'
$q = Join-Path $env:TEMP 'flowchartmaster-cred-query.txt'
[IO.File]::WriteAllText($q, "protocol=https`nhost=github.com`n`n", (New-Object Text.ASCIIEncoding))
$cred = (cmd /c "git credential fill < `"$q`"" 2>$null) -join "`n"
Remove-Item -LiteralPath $q -Force -ErrorAction SilentlyContinue
$secret = ($cred -split "`r?`n" | Where-Object { $_ -like 'password=*' } | Select-Object -First 1)
if (-not $secret) {
    throw 'No GitHub token found. Sign in to GitHub with git first (git push once from a terminal), then run this script again.'
}
$headers = @{
    'User-Agent'    = 'FlowchartMaster-publish'
    'Accept'        = 'application/vnd.github+json'
    'Authorization' = 'Bearer ' + $secret.Substring('password='.Length)
}

$me = Invoke-RestMethod -Uri "$api/user" -Headers $headers -Method Get
Write-Output "Signed in as $($me.login)"

# In PowerShell 5.1 Invoke-RestMethod returns the JSON array as a single object; the pipe unrolls it.
$releases = @(Invoke-RestMethod -Uri "$api/repos/$repo/releases?per_page=30" -Headers $headers -Method Get | ForEach-Object { $_ })

function Test-Released([string]$v) {
    $pattern = '^FlowchartMaster-Setup-' + [regex]::Escape($v) + '(-r\d+)?\.exe$'
    foreach ($r in $releases) {
        foreach ($a in $r.assets) {
            if ($a.name -match $pattern) { return $true }
        }
    }
    return $false
}

function Next-Patch([string]$v) {
    $p = $v -split '\.'
    return "$($p[0]).$($p[1]).$([int]$p[2] + 1)"
}

# Already released? Stop, or with -Bump move Cargo.toml to the next patch version.
if (Test-Released $version) {
    Write-Output "Version $version is already released."
    if (-not $Bump) {
        throw "Version $version is already released. Bump Cargo.toml to $(Next-Patch $version) or run this script with -Bump."
    }
    while (Test-Released $version) {
        $next = Next-Patch $version
        if ($DryRun) {
            Write-Output "-DryRun: Cargo.toml would be updated to $next"
        }
        else {
            $cargo = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'Cargo.toml'))
            $cargo = [regex]::Replace($cargo, '(?m)^version\s*=\s*"[^"]+"', "version = `"$next`"")
            [IO.File]::WriteAllText((Join-Path $PSScriptRoot 'Cargo.toml'), $cargo)
            Write-Output "Cargo.toml version updated to $next"
        }
        $version = $next
    }
}

# Previous release and its version (read from the setup asset name; old names carry -rN).
$previous = $releases | Where-Object { -not $_.draft } | Sort-Object { [datetime]$_.published_at } -Descending | Select-Object -First 1
$prevVersion = $null
if ($previous) {
    foreach ($a in $previous.assets) {
        if ($a.name -match '^FlowchartMaster-Setup-(\d+\.\d+\.\d+)(?:-r\d+)?\.exe$') { $prevVersion = $Matches[1]; break }
    }
}

$tag = "v$version"
$title = "Flowchart Master $version"

# Release notes: the "### New in X.Y.Z" sections newer than the previous release, newest first.
$sections = @()
$current = $null
foreach ($line in (Get-Content 'CHANGELOG.md' -Encoding UTF8)) {
    if ($line -match '^### New in (\d+\.\d+\.\d+)(.*)$') {
        $current = @{
            Version = [version]$Matches[1]
            Title   = ($Matches[1] + $Matches[2]).Trim()
            Lines   = New-Object System.Collections.ArrayList
        }
        $sections += $current
    }
    elseif ($line -match '^#{1,3} ') {
        $current = $null
    }
    elseif ($current -and $line -match '^\s*-\s+') {
        [void]$current.Lines.Add('- ' + ($line -replace '^\s*-\s+', ''))
    }
}

$selected = $sections | Where-Object {
    $_.Version -le [version]$version -and (-not $prevVersion -or $_.Version -gt [version]$prevVersion)
} | Sort-Object { $_.Version } -Descending

$noteLines = New-Object System.Collections.ArrayList
[void]$noteLines.Add("# Flowchart Master $version")
foreach ($s in $selected) {
    [void]$noteLines.Add('')
    [void]$noteLines.Add('## ' + $s.Title)
    foreach ($l in $s.Lines) { [void]$noteLines.Add($l) }
}
[void]$noteLines.Add('')
[void]$noteLines.Add("**Packages:** ``FlowchartMaster-Setup-$version.exe`` = installer and update in one click; ``FlowchartMaster-$version-Portable.zip`` = no installation.")
$notes = $noteLines -join "`n"

if ($DryRun) {
    Write-Output "Version: $version"
    if ($previous) {
        $shown = 'unknown'
        if ($prevVersion) { $shown = $prevVersion }
        Write-Output "Previous release: $($previous.tag_name) (version $shown)"
    }
    else {
        Write-Output 'Previous release: none'
    }
    Write-Output "Tag: $tag"
    Write-Output "Title: $title"
    Write-Output ''
    Write-Output $notes
    exit 0
}

# Build and publish.
& (Join-Path $PSScriptRoot 'build-dist.ps1')
$setup = "dist\FlowchartMaster-Setup-$version.exe"
$portableZip = "dist\FlowchartMaster-$version-Portable.zip"
foreach ($file in @($setup, $portableZip)) {
    if (-not (Test-Path $file)) { throw "missing $file (build-dist.ps1 should have created it)" }
}

git add -A
if ($LASTEXITCODE -ne 0) { throw 'git add failed' }
$changes = git status --porcelain
if ($changes) {
    git commit -m "Release $version"
    if ($LASTEXITCODE -ne 0) { throw 'git commit failed' }
}
git push origin HEAD:main
if ($LASTEXITCODE -ne 0) { throw 'git push failed' }

$payload = @{
    tag_name         = $tag
    name             = $title
    target_commitish = 'main'
    body             = $notes
    draft            = $false
    prerelease       = $false
} | ConvertTo-Json
$json = [System.Text.Encoding]::UTF8.GetBytes($payload)
$release = Invoke-RestMethod -Uri "$api/repos/$repo/releases" -Method Post -Headers $headers -ContentType 'application/json; charset=utf-8' -Body $json

try {
    foreach ($file in @($setup, $portableZip)) {
        $name = Split-Path $file -Leaf
        $upload = "https://uploads.github.com/repos/$repo/releases/$($release.id)/assets?name=" + [uri]::EscapeDataString($name)
        Invoke-RestMethod -Uri $upload -Method Post -Headers $headers -ContentType 'application/octet-stream' -InFile $file | Out-Null
        Write-Output "Uploaded $name"
    }
}
catch {
    $err = $_
    try {
        Invoke-RestMethod -Uri "$api/repos/$repo/releases/$($release.id)" -Method Delete -Headers $headers | Out-Null
        Write-Output "Upload failed; deleted release $tag"
    }
    catch {
        Write-Output "Upload failed; could not delete release $tag ($($_.Exception.Message))"
    }
    throw $err
}

Write-Output $release.html_url
