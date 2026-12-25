[CmdletBinding()]
param(
    [string]$Version = "",
    [string]$ReleaseTag = "",
    [switch]$SkipTests
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

function Invoke-Native {
    param(
        [Parameter(Mandatory = $true)]
        [string]$WorkingDirectory,
        [Parameter(Mandatory = $true)]
        [string]$FilePath,
        [string[]]$ArgumentList = @()
    )

    Write-Host "==> [$WorkingDirectory] $FilePath $($ArgumentList -join ' ')"
    Push-Location $WorkingDirectory
    try {
        & $FilePath @ArgumentList
        if ($LASTEXITCODE -ne 0) {
            throw "Command failed with exit code ${LASTEXITCODE}: $FilePath $($ArgumentList -join ' ')"
        }
    }
    finally {
        Pop-Location
    }
}

function Get-InfoPlistShortVersion {
    param(
        [Parameter(Mandatory = $true)]
        [string]$PlistPath
    )

    if (-not (Test-Path -LiteralPath $PlistPath -PathType Leaf)) {
        throw "Info.plist not found at $PlistPath"
    }

    $settings = New-Object System.Xml.XmlReaderSettings
    $settings.DtdProcessing = [System.Xml.DtdProcessing]::Ignore
    $settings.XmlResolver = $null

    $doc = New-Object System.Xml.XmlDocument
    $doc.XmlResolver = $null

    $reader = [System.Xml.XmlReader]::Create($PlistPath, $settings)
    try {
        $doc.Load($reader)
    }
    finally {
        $reader.Dispose()
    }

    $dictNode = $doc.SelectSingleNode("/plist/dict")
    if ($null -eq $dictNode) {
        throw "Invalid Info.plist format: missing /plist/dict in $PlistPath"
    }

    $expectValue = $false
    foreach ($child in $dictNode.ChildNodes) {
        if ($child.NodeType -ne [System.Xml.XmlNodeType]::Element) {
            continue
        }

        if ($expectValue) {
            if ($child.Name -ne "string") {
                throw "Expected <string> for CFBundleShortVersionString, found <$($child.Name)>."
            }
            $value = $child.InnerText.Trim()
            if ([string]::IsNullOrWhiteSpace($value)) {
                throw "CFBundleShortVersionString is empty in $PlistPath"
            }
            return $value
        }

        if ($child.Name -eq "key" -and $child.InnerText.Trim() -eq "CFBundleShortVersionString") {
            $expectValue = $true
        }
    }

    throw "CFBundleShortVersionString not found in $PlistPath"
}

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$rootDir = (Resolve-Path (Join-Path $scriptDir "..\..")).Path
$infoPlistPath = Join-Path $rootDir "Resources\Info.plist"
$windowsDir = Join-Path $rootDir "windows"
$coreCrateDir = Join-Path $windowsDir "crates\mepaste-core"
$tauriDir = Join-Path $windowsDir "src-tauri"
$distIndexPath = Join-Path $windowsDir "dist\index.html"
$releaseDir = Join-Path $rootDir "build\release"

$appVersion = Get-InfoPlistShortVersion -PlistPath $infoPlistPath
$resolvedVersion = if ([string]::IsNullOrWhiteSpace($Version)) { $appVersion } else { $Version.Trim() }

if ($resolvedVersion -ne $appVersion) {
    throw "Asset version ($resolvedVersion) must match app version ($appVersion)."
}

$expectedTag = "v$appVersion"
$isGitHubTagBuild = ($env:GITHUB_ACTIONS -eq "true" -and $env:GITHUB_REF_TYPE -eq "tag")
$resolvedReleaseTag = ""

if (-not [string]::IsNullOrWhiteSpace($ReleaseTag)) {
    $resolvedReleaseTag = $ReleaseTag.Trim()
    if ($resolvedReleaseTag -ne $expectedTag) {
        throw "Release tag ($resolvedReleaseTag) must match app version ($expectedTag)."
    }
    if ($isGitHubTagBuild -and -not [string]::IsNullOrWhiteSpace($env:GITHUB_REF_NAME) -and $env:GITHUB_REF_NAME -ne $resolvedReleaseTag) {
        throw "GITHUB_REF_NAME ($($env:GITHUB_REF_NAME)) does not match -ReleaseTag ($resolvedReleaseTag)."
    }
}
elseif ($isGitHubTagBuild) {
    $resolvedReleaseTag = if ($null -eq $env:GITHUB_REF_NAME) { "" } else { $env:GITHUB_REF_NAME.Trim() }
    if ($resolvedReleaseTag -ne $expectedTag) {
        throw "Release tag ($resolvedReleaseTag) must match app version ($expectedTag)."
    }
}

$hadPreviousReleaseEnv = Test-Path Env:MEPASTE_RELEASE_VERSION
$previousReleaseEnv = if ($hadPreviousReleaseEnv) { $env:MEPASTE_RELEASE_VERSION } else { $null }

try {
    if (-not [string]::IsNullOrWhiteSpace($resolvedReleaseTag)) {
        if ($hadPreviousReleaseEnv -and -not [string]::IsNullOrWhiteSpace($previousReleaseEnv) -and $previousReleaseEnv.Trim() -ne $resolvedReleaseTag) {
            throw "MEPASTE_RELEASE_VERSION ($previousReleaseEnv) must match release tag ($resolvedReleaseTag)."
        }
        Write-Host "Build mode: official release ($resolvedReleaseTag)"
    }
    else {
        # Match macOS release-version.sh: local and PR builds stay development builds
        # so the app displays dev-<short-sha> instead of a release tag.
        Write-Host "Build mode: development (version $resolvedVersion, runtime label dev-<short-sha>)"
    }

    # Keep test runs clean and deterministic without a stamped release version env var.
    Remove-Item Env:MEPASTE_RELEASE_VERSION -ErrorAction SilentlyContinue

    if (-not $SkipTests) {
        Invoke-Native -WorkingDirectory $coreCrateDir -FilePath "cargo" -ArgumentList @("test")
        Invoke-Native -WorkingDirectory $tauriDir -FilePath "cargo" -ArgumentList @("test")
    }

    $isWindowsHost = [System.Environment]::OSVersion.Platform -eq [System.PlatformID]::Win32NT
    $npmCmd = if ($isWindowsHost) { "npm.cmd" } else { "npm" }
    Invoke-Native -WorkingDirectory $windowsDir -FilePath $npmCmd -ArgumentList @("ci")

    if (-not $SkipTests) {
        Invoke-Native -WorkingDirectory $windowsDir -FilePath $npmCmd -ArgumentList @("test")
    }

    Invoke-Native -WorkingDirectory $windowsDir -FilePath $npmCmd -ArgumentList @("run", "build")

    if (-not (Test-Path -LiteralPath $distIndexPath -PathType Leaf)) {
        throw "Frontend build output missing: $distIndexPath"
    }

    if (-not [string]::IsNullOrWhiteSpace($resolvedReleaseTag)) {
        $env:MEPASTE_RELEASE_VERSION = $resolvedReleaseTag
    }

    Invoke-Native -WorkingDirectory $tauriDir -FilePath "cargo" -ArgumentList @("build", "--release", "--features", "custom-protocol")

    $sourceExe = Join-Path $tauriDir "target\release\MePaste.exe"
    if (-not (Test-Path -LiteralPath $sourceExe -PathType Leaf)) {
        throw "Built executable not found: $sourceExe"
    }

    $sourceInfo = Get-Item -LiteralPath $sourceExe
    if ($sourceInfo.Length -le 0) {
        throw "Built executable is empty: $sourceExe"
    }

    New-Item -ItemType Directory -Path $releaseDir -Force | Out-Null

    $exeName = "MePaste-v$resolvedVersion-win-x64.exe"
    $destExe = Join-Path $releaseDir $exeName
    $checksumPath = Join-Path $releaseDir "$exeName.sha256"

    Copy-Item -LiteralPath $sourceExe -Destination $destExe -Force

    $destInfo = Get-Item -LiteralPath $destExe
    if (-not $destInfo.Exists -or $destInfo.Length -le 0) {
        throw "Packaged executable is missing or empty: $destExe"
    }

    # Verify Windows PE version metadata stamped by build.rs
    $versionInfo = $destInfo.VersionInfo
    $fileVersion = if ($null -eq $versionInfo.FileVersion) { "" } else { $versionInfo.FileVersion.Trim() }
    $productVersion = if ($null -eq $versionInfo.ProductVersion) { "" } else { $versionInfo.ProductVersion.Trim() }
    $productName = if ($null -eq $versionInfo.ProductName) { "" } else { $versionInfo.ProductName.Trim() }

    if ($fileVersion -ne $resolvedVersion -and $fileVersion -ne "$resolvedVersion.0") {
        throw "PE FileVersion ('$fileVersion') does not match expected version '$resolvedVersion' (or '$resolvedVersion.0')."
    }
    if ($productVersion -ne $resolvedVersion -and $productVersion -ne "$resolvedVersion.0" -and $productVersion -ne $expectedTag) {
        throw "PE ProductVersion ('$productVersion') does not match expected version '$resolvedVersion'."
    }
    if (-not [string]::IsNullOrWhiteSpace($productName) -and $productName -ne "MePaste") {
        throw "PE ProductName ('$productName') does not match 'MePaste'."
    }

    # Write lowercase SHA-256 + two spaces + filename (UTF-8 without BOM, LF) to match macOS shasum -a 256
    $hash = (Get-FileHash -LiteralPath $destExe -Algorithm SHA256).Hash.ToLowerInvariant()
    $checksumLine = "$hash  $exeName`n"
    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($checksumPath, $checksumLine, $utf8NoBom)

    Write-Host "Prepared release asset: $destExe ($([Math]::Round($destInfo.Length / 1MB, 2)) MB)"
    Write-Host "PE FileVersion: $fileVersion | ProductVersion: $productVersion"
    Write-Host "SHA-256: $hash"
    Write-Host "Checksum file: $checksumPath"
}
finally {
    if ($hadPreviousReleaseEnv) {
        $env:MEPASTE_RELEASE_VERSION = $previousReleaseEnv
    }
    else {
        Remove-Item Env:MEPASTE_RELEASE_VERSION -ErrorAction SilentlyContinue
    }
}
