# Download the latest Windows app without running it or replacing an existing copy.
& {
    $ErrorActionPreference = 'Stop'
    $repo = 'ShadowGrey000/YTMusic-system24'
    $release = Invoke-RestMethod "https://api.github.com/repos/$repo/releases/latest"
    $tag = $release.tag_name
    if ($tag -notmatch '^v[0-9]+\.[0-9]+\.[0-9]+$') {
        throw 'Unexpected release version.'
    }

    $name = "YTMusic-system24-App-Windows-x64-$tag.zip"
    $asset = $release.assets | Where-Object { $_.name -eq $name }
    if ($asset.digest -notmatch '^sha256:([a-f0-9]{64})$') {
        throw "No Windows x64 download with a SHA-256 digest was found for $tag."
    }
    $expected = $Matches[1]
    $downloads = Join-Path $HOME 'Downloads'
    $destination = Join-Path $downloads "YTMusic-system24-$tag"
    if (Test-Path -LiteralPath $destination) {
        throw "Already exists: $destination. Move the folder before downloading the same version again."
    }

    $null = [IO.Directory]::CreateDirectory($downloads)
    $temp = Join-Path $downloads ([IO.Path]::GetRandomFileName())
    $null = New-Item -ItemType Directory -Path $temp
    try {
        $zip = Join-Path $temp $name
        $unpacked = Join-Path $temp 'app'
        $url = "https://github.com/$repo/releases/download/$tag/$name"
        Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $zip
        if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $expected) {
            throw 'Windows download failed SHA-256 verification.'
        }
        Expand-Archive -LiteralPath $zip -DestinationPath $unpacked
        $exe = Get-Item -LiteralPath (Join-Path $unpacked 'ytmusic-system24.exe')
        if ("v$($exe.VersionInfo.ProductVersion)" -ne $tag) {
            throw 'The downloaded executable does not match the release version.'
        }
        [IO.Directory]::Move($unpacked, $destination)
        Write-Output "Verified $tag. Open $destination\ytmusic-system24.exe to start YT Music."
    } finally {
        Remove-Item -LiteralPath $temp -Recurse -Force
    }
}
