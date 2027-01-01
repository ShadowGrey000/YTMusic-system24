# Publishing the Windows app and browser extension

1. Set the same version in `app/Cargo.toml` and `extension/manifest.json`. Refresh the app entry in `app/Cargo.lock`, then add a matching version heading to the changelog.
2. Stage the intended extension files. The packager reads the Git index to avoid differences in line endings between machines.
3. From the repository root on Windows x64 with Python 3.11 or newer, run the following commands. Substitute the new version for the example tag.

```powershell
cargo build --manifest-path app/Cargo.toml --release --locked
python scripts/package.py v2.4.0 "$env:TEMP/ytmusic-release"
```

4. Update both download links and the release link in the README. Run `node scripts/site-check.mjs` to check that YouTube Music still has the parts the app uses. Check that the release notes include the install and uninstall commands and that each menu option selects the right package. Test each ZIP separately. The app archive contains only `ytmusic-system24.exe`. The extension archive has `manifest.json` at its root.
5. Push the reviewed commit and wait for both checks. Push an annotated tag matching the version, prefixed with `v`. The release workflow builds the Windows app from the tag, verifies both packages and publishes the two ZIPs and their checksums.

## Stores

These steps need the owner's accounts, so no workflow runs them.

- **winget** — After the release is published, run `python scripts/winget.py v2.5.0 "$env:TEMP/ytmusic-winget"` with the new tag, then `winget validate` on that folder. Submit the three files as a pull request to [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs). Updates installed from inside the app are unknown to winget, which may then ask for `--force`.
- **Chrome Web Store and Edge Add-ons** — Upload the extension ZIP. Its manifest is already at the root. Copy the texts from [store-listing.md](store-listing.md).

## Code signing

The EXE is not signed, so Windows SmartScreen can warn about a new release. Signing needs a certificate issued to the owner. Sign between the build and `scripts/package.py` in the release workflow, because the checksums cover the packaged EXE.

Use the published Windows checksum to verify downloads. Local builds may produce different bytes. Published releases are immutable.
