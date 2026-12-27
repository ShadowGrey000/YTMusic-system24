"""Build the two release archives from a clean checkout and a Windows x64 build."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tomllib
import zipfile


def package(path, files, compression):
    with zipfile.ZipFile(path, "w") as archive:
        for name, data in files:
            # Fixed metadata keeps the extension checksum independent of checkout time and OS.
            entry = zipfile.ZipInfo(name)
            entry.create_system = 3
            archive.writestr(entry, data, compress_type=compression)
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    print(digest, path.name)
    path.with_suffix(".zip.sha256").write_text(f"{digest}  {path.name}\n", encoding="ascii")


def main(tag, output):
    version = tomllib.loads(Path("app/Cargo.toml").read_text())["package"]["version"]
    if tag != f"v{version}" or json.loads(Path("extension/manifest.json").read_bytes())["version"] != version:
        raise SystemExit("Tag, Windows app and extension versions must match")
    exe = Path("app/target/release/ytmusic-system24.exe")
    binary = exe.read_bytes()
    offset = int.from_bytes(binary[60:64], "little")
    if binary[:2] != b"MZ" or binary[offset:offset+6] != b"PE\0\0\x64\x86":
        raise SystemExit("Expected a Windows x64 executable")
    output.mkdir(exist_ok=True, parents=True)
    package(output / f"YTMusic-system24-App-Windows-x64-{tag}.zip",
            [(exe.name, binary)], zipfile.ZIP_DEFLATED)
    # Read tracked blobs from the index so Git's Windows CRLF conversion has no effect.
    paths = subprocess.check_output(["git", "ls-files", "-z", "extension/"]).decode().split("\0")
    files = [(p.removeprefix("extension/"), subprocess.check_output(["git", "show", ":" + p]))
             for p in paths if p]
    package(output / f"YTMusic-system24-Extension-{tag}.zip", files, zipfile.ZIP_STORED)


if __name__ == "__main__":
    main(sys.argv[1], Path(sys.argv[2]))
