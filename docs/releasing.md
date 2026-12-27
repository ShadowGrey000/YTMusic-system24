# Publishing the Windows app and browser extension

1. Set the same version in `app/Cargo.toml` and `extension/manifest.json`. Refresh the app entry in `app/Cargo.lock`, then add a matching version heading to the changelog.
2. Stage the intended extension files. The packager reads the Git index to avoid differences in line endings between machines.
3. From the repository root on Windows x64 with Python 3.11 or newer, run the following commands. Substitute the new version for the example tag.

```powershell
cargo build --manifest-path app/Cargo.toml --release --locked
python scripts/package.py v2.4.0 "$env:TEMP/ytmusic-release"
```

4. Update both download links, the release link, the extension commands and their SHA-256 digest in the README. Check that the release notes include the PowerShell chooser and that each menu option selects the right package. Test each ZIP separately. The app archive contains only `ytmusic-system24.exe`. The extension archive has `manifest.json` at its root.
5. Push the reviewed commit and wait for both checks. Push an annotated tag matching the version, prefixed with `v`. The release workflow builds the Windows app from the tag, verifies both packages and publishes the two ZIPs and their checksums.

Use the published Windows checksum to verify downloads. Local builds may produce different bytes. Published releases are immutable.
