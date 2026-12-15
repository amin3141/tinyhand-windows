param(
    [string] $WixCommand = 'wix',
    [string] $ChocolateyCommand = 'choco.exe',
    [ValidateRange(1024, 65535)] [int] $PreviewPort = 18854
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$version = (Select-String -LiteralPath "$root/Cargo.toml" -Pattern '^version = "(\d+\.\d+\.\d+)"$' | Select-Object -First 1).Matches.Groups[1].Value
if (!$version) { throw 'Expected a three-part MSI-compatible Cargo package version.' }
$exe = Get-Item -LiteralPath "$root/target/release/tinyhand-windows.exe"
$out = Join-Path $root "target/packages/$version"
$msiDir = Join-Path $out 'msi'
$chocoDir = Join-Path $out 'chocolatey'
$staging = Join-Path $out 'work/chocolatey'
$wixWork = Join-Path $out 'work/wix'
$winget = Join-Path $out 'winget'
$localWinget = Join-Path $out 'winget-local'
foreach ($dir in @($msiDir, $chocoDir, "$staging/tools", $wixWork, $winget, $localWinget)) {
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
}

# A release keeps its MSI identity across builds. Different versions share the UpgradeCode.
$hashAlgorithm = [System.Security.Cryptography.SHA256]::Create()
try {
    $bytes = $hashAlgorithm.ComputeHash([Text.Encoding]::UTF8.GetBytes("amin3141.TinyHand/x64/user/$version"))
} finally { $hashAlgorithm.Dispose() }
$bytes[7] = ($bytes[7] -band 15) -bor 128
$bytes[8] = ($bytes[8] -band 63) -bor 128
$product = [Guid]::new([byte[]]$bytes[0..15]).ToString('B').ToUpperInvariant()
$filename = "TinyHand-$version-x64.msi"
$msi = Join-Path $msiDir $filename
& $WixCommand build "$PSScriptRoot/TinyHand.wxs" -arch x64 -d "Root=$root" -d "Exe=$($exe.FullName)" -d "Version=$version" -d "ProductCode=$product" -intermediateFolder $wixWork -pdbtype none -o $msi
if ($LASTEXITCODE) { throw "WiX failed with exit code $LASTEXITCODE." }
$hash = (Get-FileHash -LiteralPath $msi -Algorithm SHA256).Hash
$releaseUrl = "https://github.com/amin3141/tinyhand-windows/releases/download/v$version/$filename"
$utf8 = [Text.UTF8Encoding]::new($false)

function Write-Template([string]$Template, [string]$Destination, [string]$Url = $releaseUrl) {
    $source = [IO.File]::ReadAllText((Join-Path $PSScriptRoot $Template))
    $source = $source.Replace('@VERSION@', $version).Replace('@URL@', $Url).Replace('@HASH@', $hash).Replace('@PRODUCT@', $product)
    [IO.File]::WriteAllText($Destination, $source, $utf8)
}
foreach ($directory in @($winget, $localWinget)) {
    $url = if ($directory -eq $localWinget) { "http://127.0.0.1:$PreviewPort/$filename" } else { $releaseUrl }
    Write-Template 'winget/version.yaml.in' "$directory/amin3141.TinyHand.yaml" $url
    Write-Template 'winget/locale.en-US.yaml.in' "$directory/amin3141.TinyHand.locale.en-US.yaml" $url
    Write-Template 'winget/installer.yaml.in' "$directory/amin3141.TinyHand.installer.yaml" $url
}
Write-Template 'chocolatey/tinyhand-windows.nuspec.in' "$staging/tinyhand-windows.nuspec"
Write-Template 'chocolatey/chocolateyinstall.ps1.in' "$staging/tools/chocolateyinstall.ps1"
Write-Template 'chocolatey/chocolateyuninstall.ps1.in' "$staging/tools/chocolateyuninstall.ps1"
Copy-Item -LiteralPath "$PSScriptRoot/chocolatey/Invoke-TinyHandMsi.ps1" -Destination "$staging/tools/Invoke-TinyHandMsi.ps1"
Copy-Item -LiteralPath $msi -Destination "$staging/tools/$filename"
Copy-Item -LiteralPath "$root/LICENSE" -Destination "$staging/tools/LICENSE.txt"
[IO.File]::WriteAllText("$staging/tools/VERIFICATION.txt", "The embedded MSI is built from the MIT-licensed TinyHand for Windows source using packaging/Build-Packages.ps1.`r`nRelease URL: $releaseUrl`r`nMSI SHA-256: $hash`r`nVerify with: Get-FileHash -Algorithm SHA256 .\$filename`r`n", $utf8)
& $ChocolateyCommand pack "$staging/tinyhand-windows.nuspec" --output-directory $chocoDir --no-progress
if ($LASTEXITCODE) { throw "Chocolatey pack failed with exit code $LASTEXITCODE." }
Write-Output "Packages for TinyHand $version are in $out"
Write-Output "MSI product $product, SHA-256 $hash"
