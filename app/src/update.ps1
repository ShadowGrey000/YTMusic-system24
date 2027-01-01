$ErrorActionPreference = 'Stop'
try {
  $repo = 'ShadowGrey000/YTMusic-system24'
  $release = Invoke-RestMethod -Uri "https://api.github.com/repos/$repo/releases/latest" -TimeoutSec 20
  $tag = $release.tag_name
  if ($tag -notmatch '^v\d+\.\d+\.\d+$') { throw 'Invalid release tag' }
  if ([version]$tag.Substring(1) -le [version]$env:YTM_VERSION) {
    Write-Output 'Already up to date.'
    return
  }
  $name = "YTMusic-system24-App-Windows-x64-$tag.zip"
  $asset = $release.assets | Where-Object name -eq $name
  if ($asset.digest -notmatch '^sha256:([a-f0-9]{64})$') { throw 'Missing release digest' }
  $expected = $Matches[1]
  $exe = $env:YTM_EXE
  $dir = [IO.Path]::GetDirectoryName($exe)
  $stage = Join-Path $dir ([IO.Path]::GetRandomFileName())
  $null = New-Item -ItemType Directory -Path $stage
  try {
    $zip = Join-Path $stage $name
    Invoke-WebRequest "https://github.com/$repo/releases/download/$tag/$name" -UseBasicParsing -OutFile $zip -TimeoutSec 60
    if ((Get-FileHash -LiteralPath $zip).Hash -ne $expected) { throw 'Checksum mismatch' }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::OpenRead($zip)
    $next = Join-Path $stage 'ytmusic-system24.exe'
    try {
      if ($archive.Entries.Count -ne 1 -or $archive.Entries[0].FullName -cne 'ytmusic-system24.exe') { throw 'Unexpected archive contents' }
      [IO.Compression.ZipFileExtensions]::ExtractToFile($archive.Entries[0],$next)
    } finally { $archive.Dispose() }
    if ((Get-Item -LiteralPath $next).VersionInfo.ProductVersion -ne $tag.Substring(1)) { throw 'Version mismatch' }
    $backup = "$exe.$([guid]::NewGuid()).bak"
    [IO.File]::Move($exe,$backup)
    try { [IO.File]::Move($next,$exe) } catch { [IO.File]::Move($backup,$exe); throw }
    # Keep only the newest backup. The name must match what this script creates.
    $pattern = '^' + [regex]::Escape([IO.Path]::GetFileName($exe)) + '\.[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}\.bak$'
    Get-ChildItem -LiteralPath $dir -File | Where-Object { $_.Name -match $pattern -and $_.FullName -ne $backup } |
      Remove-Item -Force -ErrorAction SilentlyContinue
    Write-Output "Installed $tag. Restart to use it. Previous EXE saved as $backup"
  } finally { Remove-Item -LiteralPath $stage -Recurse -Force }
} catch { Write-Output "Update failed. $($_.Exception.Message)" }
