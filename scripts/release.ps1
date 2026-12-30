# Makes a release: raises the version, tests, builds the one file people
# download and signs it for the updater.
#
#   powershell -ExecutionPolicy Bypass -File scripts\release.ps1 -Version 1.0.1 -Notes "What is new"
#   ... the same with -Publish: commits, tags, pushes and puts it on GitHub
#
# Needs the private key made by make-keys.ps1, and for -Publish the GitHub
# CLI (gh), signed in. Installed copies find the release within an hour.
# GenDock: leave -Arm64 out until it has its own ARM package. Once it does,
# always add it: ARM copies look for update-arm64.json in the newest release.
param(
    [Parameter(Mandatory = $true)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version,
    [string]$Notes = '',
    [string]$Keys,
    [string]$Gh = 'gh',
    # ARM64's files too (needs Visual Studio's ARM64 build tools)
    [switch]$Arm64,
    [switch]$Publish
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
if (-not $Keys) { $Keys = Join-Path (Split-Path $root) 'GenDock-Keys' }
# The owner's Rust; elsewhere the usual one is used.
if (Test-Path 'E:\Rust\cargo\bin') {
    $env:RUSTUP_HOME = 'E:\Rust\rustup'; $env:CARGO_HOME = 'E:\Rust\cargo'
    $env:Path = "E:\Rust\cargo\bin;$env:Path"
    $env:TEMP = Join-Path $root '.tmp'; $env:TMP = $env:TEMP
}
function Step([string]$what, [scriptblock]$do) {
    Write-Host "== $what"
    & $do
    if ($LASTEXITCODE -ne 0) { throw "$what failed" }
}
# A test feed must never end up in a release.
Remove-Item Env:GENDOCK_FEED -ErrorAction SilentlyContinue
Push-Location $root
try {
    if ($Publish) {
        if (git status --porcelain) { throw 'There are changes that are not committed' }
        if (git tag --list "v$Version") { throw "v$Version is there already" }
        Step 'GitHub' { & $Gh auth status }
    }
    # Only the package's own version, the first in the file.
    $toml = [IO.File]::ReadAllText("$root\Cargo.toml")
    $new = ([regex]'(?m)^version = "[^"]*"').Replace($toml, "version = `"$Version`"", 1)
    if ($new -ne $toml) { [IO.File]::WriteAllText("$root\Cargo.toml", $new) }
    # The same notes go on top of CHANGELOG.md, which the app shows in
    # Settings, Data & about, What's new (src\settings\notes.rs).
    $log = Join-Path $root 'CHANGELOG.md'
    $changes = ([IO.File]::ReadAllText($log)) -replace "`r`n", "`n"
    if ($changes -notmatch "(?m)^# $([regex]::Escape($Version)) \(") {
        $words = if ($Notes) { $Notes } else { "GenDock $Version" }
        $entry = "# $Version ($(Get-Date -Format 'yyyy-MM-dd'))`n`n$(($words -replace "`r`n", "`n").Trim())`n`n"
        $first = ([regex]'(?m)^# \d').Match($changes)
        if (-not $first.Success) { throw 'CHANGELOG.md has no version in it' }
        [IO.File]::WriteAllText($log, $changes.Insert($first.Index, $entry))
    }
    Step 'Tests' { cargo test --quiet }
    Step 'Build' { cargo build --release }
    # x64's files have the names they always had: installed copies fetch those.
    $kinds = @(@{ Name = 'x64'; End = ''; Exe = 'target\release\gendock.exe' })
    if ($Arm64) {
        Step 'Build for ARM64' { cargo build --release --target aarch64-pc-windows-msvc }
        $kinds += @{ Name = 'arm64'; End = '-arm64'; Exe = 'target\aarch64-pc-windows-msvc\release\gendock.exe' }
    }

    $dist = Join-Path $root 'dist'
    New-Item -ItemType Directory -Force $dist | Out-Null
    $files = foreach ($kind in $kinds) {
        $setup = Join-Path $dist "GenDock-Setup$($kind.End).exe"
        $offer = Join-Path $dist "update$($kind.End).json"
        Copy-Item $kind.Exe $setup -Force
        & (Join-Path $PSScriptRoot 'sign-update.ps1') -File $setup -Version $Version -Out $offer -Keys $Keys | Out-Null
        # The portable copy (#31): the app in a folder of its own. Its settings
        # stay in a data folder beside it, and updates replace it where it is.
        $zip = Join-Path $dist "GenDock-portable-$($kind.Name).zip"
        $box = Join-Path $dist 'portable'
        Remove-Item -Recurse -Force $box -ErrorAction SilentlyContinue
        New-Item -ItemType Directory -Force "$box\GenDock" | Out-Null
        # Named as the app, not as a setup (see src\setup\identity.rs): else
        # Windows never gives it notifications (#253).
        $latin = [Text.Encoding]::GetEncoding(28591)
        $program = $latin.GetString([IO.File]::ReadAllBytes((Join-Path $root $kind.Exe)))
        $asSetup = 'packageName="GenDock.SetupApp"'
        if ([regex]::Matches($program, [regex]::Escape($asSetup)).Count -ne 1) { throw 'The program names its package more or less than once' }
        [IO.File]::WriteAllBytes("$box\GenDock\gendock.exe", $latin.GetBytes($program.Replace($asSetup, 'packageName="GenDock.Personal"')))
        Compress-Archive -Path "$box\GenDock" -DestinationPath $zip -Force
        Remove-Item -Recurse -Force $box
        $setup, $zip, $offer
    }
    Write-Host "Ready: $($files -join ', ')"

    if (-not $Publish) { return }
    if (git status --porcelain) {
        Step 'Commit' { git commit -q -m "chore: release $Version" -- Cargo.toml Cargo.lock CHANGELOG.md }
    }
    Step 'Tag' { git tag "v$Version" }
    Step 'Push' { git push origin HEAD "v$Version" }
    # All files at once: "latest" must never have one without the others.
    $text = Join-Path $dist 'notes.md'
    [IO.File]::WriteAllText($text, $(if ($Notes) { $Notes } else { "GenDock $Version" }))
    Step 'Release' { & $Gh release create "v$Version" -R tientv2026/GenDock @files --title "GenDock $Version" --notes-file $text --latest }
} finally { Pop-Location }
