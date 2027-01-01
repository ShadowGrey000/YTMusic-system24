"""Write the winget manifests for a published release. Usage: winget.py v2.5.0 OUTPUT_FOLDER"""
import json
from pathlib import Path
import re
import sys
import urllib.request

REPO = "ShadowGrey000/YTMusic-system24"
ID = "ShadowGrey000.YTMusicSystem24"
SCHEMA = "1.28.0"


def manifest(kind, version, body):
    return (f"# yaml-language-server: $schema=https://aka.ms/winget-manifest.{kind}.{SCHEMA}.schema.json\n"
            f"PackageIdentifier: {ID}\nPackageVersion: {version}\n{body}"
            f"ManifestType: {kind}\nManifestVersion: {SCHEMA}\n")


def main(tag, output):
    if not re.fullmatch(r"v\d+\.\d+\.\d+", tag):
        raise SystemExit("Expected a tag such as v2.5.0")
    version = tag[1:]
    with urllib.request.urlopen(f"https://api.github.com/repos/{REPO}/releases/tags/{tag}", timeout=20) as reply:
        release = json.load(reply)
    name = f"YTMusic-system24-App-Windows-x64-{tag}.zip"
    asset = next((item for item in release["assets"] if item["name"] == name), None)
    digest = re.fullmatch(r"sha256:([0-9a-f]{64})", (asset or {}).get("digest") or "")
    if not digest:
        raise SystemExit(f"The release has no {name} with a SHA-256 digest")
    home = f"https://github.com/{REPO}"
    files = {
        f"{ID}.yaml": manifest("version", version, "DefaultLocale: en-US\n"),
        f"{ID}.installer.yaml": manifest("installer", version, f"""\
InstallerType: zip
NestedInstallerType: portable
NestedInstallerFiles:
- RelativeFilePath: ytmusic-system24.exe
  PortableCommandAlias: ytmusic-system24
ReleaseDate: {release["published_at"][:10]}
Dependencies:
  PackageDependencies:
  - PackageIdentifier: Microsoft.EdgeWebView2Runtime
Installers:
- Architecture: x64
  InstallerUrl: {home}/releases/download/{tag}/{name}
  InstallerSha256: {digest[1].upper()}
"""),
        f"{ID}.locale.en-US.yaml": manifest("defaultLocale", version, f"""\
PackageLocale: en-US
Publisher: ShadowGrey000
PublisherUrl: https://github.com/ShadowGrey000
PackageName: YT Music // system24
PackageUrl: {home}
License: Proprietary
LicenseUrl: {home}/blob/{tag}/LICENSE
ShortDescription: A YouTube Music app with a mini player, equalizer, lyrics and the system24 theme built in.
ReleaseNotesUrl: {home}/releases/tag/{tag}
Tags:
- music
- youtube-music
- mini-player
"""),
    }
    output.mkdir(parents=True, exist_ok=True)
    for file, text in files.items():
        (output / file).write_text(text, encoding="utf-8", newline="\n")
        print(output / file)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    main(sys.argv[1], Path(sys.argv[2]))
