# Download official release packages without running them or replacing existing folders.
& {
    $ErrorActionPreference = 'Stop'
    Write-Host "YT Music // system24"
    Write-Host "  1  Windows x64 app (theme included)"
    Write-Host "  2  Chrome / Edge extension"
    Write-Host "  3  Both, in separate folders"
    Write-Host "  0  Cancel"
    do {
        $choice = Read-Host 'Choose a download [1/2/3/0]'
        if ([string]::IsNullOrWhiteSpace($choice) -or $choice -eq '0') { return }
    } until ($choice -in '1', '2', '3')

    $repo = 'ShadowGrey000/YTMusic-system24'
    $release = Invoke-RestMethod "https://api.github.com/repos/$repo/releases/latest"
    $tag = $release.tag_name
    if ($tag -notmatch '^v[0-9]+\.[0-9]+\.[0-9]+$') {
        throw 'Unexpected release version.'
    }

    $downloads = Join-Path $HOME 'Downloads'
    $null = [IO.Directory]::CreateDirectory($downloads)
    function Get-YTMusicPackage([string]$package) {
        $name = "YTMusic-system24-$package-$tag.zip"
        $asset = $release.assets | Where-Object { $_.name -eq $name }
        if ($asset.digest -notmatch '^sha256:([a-f0-9]{64})$') {
            throw "No verified download found for $name."
        }
        $expected = $Matches[1]
        $app = $package -eq 'App-Windows-x64'
        $folder = if ($app) { "YTMusic-system24-$tag" } else { "YTMusic-system24-Extension-$tag" }
        $destination = Join-Path $downloads $folder
        if (Test-Path -LiteralPath $destination) {
            Write-Output "Skipped existing folder: $destination"
            return
        }

        $temp = Join-Path $downloads ([IO.Path]::GetRandomFileName())
        $null = New-Item -ItemType Directory -Path $temp
        try {
            $zip = Join-Path $temp $name
            $unpacked = Join-Path $temp 'unpacked'
            $url = "https://github.com/$repo/releases/download/$tag/$name"
            Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $zip
            if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $expected) {
                throw "SHA-256 verification failed for $name."
            }
            Expand-Archive -LiteralPath $zip -DestinationPath $unpacked
            if ($app) {
                $exe = Get-Item -LiteralPath (Join-Path $unpacked 'ytmusic-system24.exe')
                $version = $exe.VersionInfo.ProductVersion
            } else {
                $manifest = Get-Content -LiteralPath (Join-Path $unpacked 'manifest.json') -Raw | ConvertFrom-Json
                $version = $manifest.version
            }
            if ("v$version" -ne $tag) { throw "Version mismatch for $name." }
            [IO.Directory]::Move($unpacked, $destination)
            if ($app) {
                Write-Output "Verified $tag. Open $destination\ytmusic-system24.exe to start YT Music."
            } else {
                Write-Output "Verified $tag. Enable Developer mode in chrome://extensions or edge://extensions."
                Write-Output "Choose Load unpacked and select $destination"
            }
        } finally {
            Remove-Item -LiteralPath $temp -Recurse -Force
        }
    }

    if ($choice -in '1', '3') { Get-YTMusicPackage 'App-Windows-x64' }
    if ($choice -in '2', '3') { Get-YTMusicPackage 'Extension' }
}
