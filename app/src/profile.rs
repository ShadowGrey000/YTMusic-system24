use crate::{Error, TITLE};
use std::{
    fs, io,
    os::windows::{
        fs::MetadataExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, HANDLE, HWND, WAIT_OBJECT_0},
        Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, GetDriveTypeW, GetVolumePathNameW},
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
            Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
        },
        UI::{
            Shell::{
                FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog,
                SIGDN_FILESYSPATH,
            },
            WindowsAndMessaging::{IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_YESNO, MessageBoxW},
        },
    },
    core::{HRESULT, HSTRING, PCWSTR, w},
};

const POINTER: &str = "profile.txt";
const MARKER: &str = ".ytmusic-profile";
const SIGNATURE: &str = "YTMusic-system24 profile v1";

fn confirm(owner: Option<HWND>, text: &str) -> bool {
    unsafe {
        MessageBoxW(
            owner,
            &HSTRING::from(text),
            &HSTRING::from(TITLE),
            MB_ICONWARNING | MB_YESNO | MB_DEFBUTTON2,
        ) == IDYES
    }
}

fn existing(folder: &Path) -> bool {
    folder.is_absolute()
        && folder.join("browser").is_dir()
        && fs::read_to_string(folder.join(MARKER)).is_ok_and(|s| s == SIGNATURE)
}

pub fn active(base: &Path) -> io::Result<Option<PathBuf>> {
    let path = base.join(POINTER);
    match fs::read_to_string(&path) {
        Ok(value) => {
            let folder = match value.strip_prefix("account:") {
                Some(name) if valid_name(name) => {
                    base.join("accounts").join(format!("user-{name}"))
                }
                _ => PathBuf::from(value),
            };
            if existing(&folder) {
                return Ok(Some(folder));
            }
            if !confirm(
                None,
                &format!(
                    "The saved profile is unavailable:\n{}\n\nReconnect its drive and choose No to quit, or choose Yes to switch to the default profile in {}.",
                    folder.display(),
                    base.display()
                ),
            ) {
                return Ok(None);
            }
            fs::remove_file(path)?;
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    Ok(Some(base.to_owned()))
}

fn choose(owner: HWND) -> Result<Option<PathBuf>, Error> {
    // The WebView UI thread already runs in a COM apartment.
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
        dialog.SetTitle(w!("Choose where to store the YTMusic-system24 folder"))?;
        if let Err(e) = dialog.Show(Some(owner)) {
            if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
                return Ok(None);
            }
            return Err(e.into());
        }
        let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let parent = PathBuf::from(webview2_com::take_pwstr(path));
        let mut volume = [0u16; 1024];
        GetVolumePathNameW(&HSTRING::from(parent.as_os_str()), &mut volume)?;
        if GetDriveTypeW(PCWSTR(volume.as_ptr())) == 4 {
            return Err("Choose a private local drive, not a network share.".into());
        }
        Ok(Some(if existing(&parent) { parent } else { parent.join("YTMusic-system24") }))
    }
}

pub struct Change {
    destination: PathBuf,
    copy: bool,
    browser: OwnedHandle,
}

pub fn request(
    owner: HWND,
    base: &Path,
    current: &Path,
    reset: bool,
    view: &wry::WebView,
) -> Result<Option<Change>, Error> {
    use wry::WebViewExtWindows;
    let destination = if reset {
        base.to_owned()
    } else if let Some(folder) = choose(owner)? {
        folder
    } else {
        return Ok(None);
    };
    if destination == current {
        return Ok(None);
    }
    let copy = destination != base && !destination.try_exists()?;
    let action = if copy {
        validate_destination(current, &destination)?;
        "Copy your WebView2 profile (including sign-in cookies) and settings here? Only choose a private location. The current folder will remain as a backup."
    } else if destination == base || existing(&destination) {
        "Switch to the saved settings and sign-in in this folder? The two profiles will stay separate."
    } else {
        return Err(
            "That folder already exists and is not a YT Music profile. Choose another location."
                .into(),
        );
    };
    if !confirm(
        Some(owner),
        &format!(
            "{action}\n\n{}\n\nThe app will restart. Copying a large profile may take a moment.",
            destination.display()
        ),
    ) {
        return Ok(None);
    }
    let mut pid = 0;
    let browser = unsafe {
        view.controller().CoreWebView2()?.BrowserProcessId(&mut pid)?;
        OwnedHandle::from_raw_handle(OpenProcess(PROCESS_SYNCHRONIZE, false, pid)?.0)
    };
    Ok(Some(Change { destination, copy, browser }))
}

impl Change {
    pub fn apply(self, base: &Path, current: &Path) -> io::Result<()> {
        // Both views have closed. The separate WebView2 browser may still be flushing its databases.
        if unsafe { WaitForSingleObject(HANDLE(self.browser.as_raw_handle()), 30000) }
            != WAIT_OBJECT_0
        {
            return Err(io::Error::other(
                "WebView2 did not finish closing. The profile was not copied.",
            ));
        }
        activate(base, current, &self.destination, self.copy)
    }
}

fn validate_destination(current: &Path, destination: &Path) -> io::Result<()> {
    let source = current.canonicalize()?;
    let parent = destination
        .parent()
        .ok_or_else(|| io::Error::other("Missing parent folder"))?
        .canonicalize()?;
    if parent.ancestors().any(|p| p.as_os_str().eq_ignore_ascii_case(source.as_os_str())) {
        return Err(io::Error::other("Choose a folder outside the current profile."));
    }
    Ok(())
}

fn copy_tree(source: &Path, target: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(source)?;
    if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
        return Err(io::Error::other("Cannot copy a profile containing links or junctions."));
    }
    if meta.is_dir() {
        fs::create_dir(target)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            copy_tree(&entry.path(), &target.join(entry.file_name()))?;
        }
    } else {
        fs::copy(source, target)?;
    }
    Ok(())
}

fn activate(base: &Path, current: &Path, destination: &Path, copy: bool) -> io::Result<()> {
    let pointer = base.join(POINTER);
    if destination == base {
        return fs::remove_file(pointer);
    }
    if copy {
        validate_destination(current, destination)?;
        fs::create_dir(destination)?;
        let result = (|| {
            for name in [
                "browser",
                "state.txt",
                "desktop.json",
                "resume.txt",
                "history.jsonl",
                "scrobble.dat",
            ] {
                if !matches!(name, "browser" | "state.txt") && !current.join(name).try_exists()? {
                    continue;
                }
                copy_tree(&current.join(name), &destination.join(name))?;
            }
            fs::write(destination.join(MARKER), SIGNATURE)
        })();
        if let Err(error) = result {
            // This call created the directory exclusively. Never remove an existing profile.
            let _ = fs::remove_dir_all(destination);
            return Err(error);
        }
    }
    if !existing(destination) {
        return Err(io::Error::other("The chosen profile is unavailable."));
    }
    write_pointer(
        base,
        destination.to_str().ok_or_else(|| io::Error::other("Invalid folder name"))?,
    )
}

fn write_pointer(base: &Path, value: &str) -> io::Result<()> {
    let temp = base.join("profile.txt.tmp");
    fs::write(&temp, value)?;
    fs::rename(temp, base.join(POINTER))
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

pub fn named(base: &Path, name: &str) -> io::Result<()> {
    if !valid_name(name) {
        return Err(io::Error::other("Use 1–32 letters, numbers, - or _."));
    }
    let profiles = base.join("accounts");
    fs::create_dir_all(&profiles)?;
    let folder = profiles.join(format!("user-{name}"));
    if !folder.try_exists()? {
        fs::create_dir(&folder)?;
        fs::create_dir(folder.join("browser"))?;
        fs::write(folder.join(MARKER), SIGNATURE)?;
    }
    if !existing(&folder) {
        return Err(io::Error::other("Invalid account folder."));
    }
    // A named profile should follow the portable folder when its drive letter changes.
    write_pointer(base, &format!("account:{name}"))
}

pub fn names(base: &Path) -> Vec<String> {
    let mut list: Vec<_> = fs::read_dir(base.join("accounts"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|f| existing(&f.path()))
        .filter_map(|f| f.file_name().to_str()?.strip_prefix("user-").map(str::to_owned))
        .collect();
    list.sort();
    list
}

pub fn portable_dir() -> io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name("YTMusic-data"))
}

pub fn portable(on: bool) -> io::Result<()> {
    let dir = portable_dir()?;
    if on {
        if !dir.try_exists()? {
            fs::create_dir(&dir)?;
            fs::write(dir.join(MARKER), SIGNATURE)?;
        }
        if fs::read_to_string(dir.join(MARKER))? != SIGNATURE {
            return Err(io::Error::other("Folder already in use"));
        }
        fs::write(dir.join(".portable"), SIGNATURE)
    } else {
        fs::remove_file(dir.join(".portable"))
    }
}
pub fn is_portable() -> bool {
    portable_dir()
        .is_ok_and(|dir| fs::read_to_string(dir.join(".portable")).is_ok_and(|s| s == SIGNATURE))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(name: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("ytm-{}-{name}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let base = root.join("default");
        fs::create_dir_all(base.join("browser/EBWebView/Default")).unwrap();
        fs::write(base.join("browser/EBWebView/Default/test.db"), b"sample").unwrap();
        fs::write(base.join("state.txt"), "audio_only=true").unwrap();
        (root, base)
    }

    #[test]
    fn copies_and_switches_without_merging_profiles() {
        let (root, base) = fixture("switch");
        let custom = root.join("Música '🎵'");
        assert_eq!(active(&base).unwrap().unwrap(), base);
        activate(&base, &base, &custom, true).unwrap();
        assert_eq!(active(&base).unwrap().unwrap(), custom);
        assert!(crate::store::State::load(&custom).audio_only);
        assert_eq!(fs::read(custom.join("browser/EBWebView/Default/test.db")).unwrap(), b"sample");
        fs::write(custom.join("state.txt"), "audio_only=false").unwrap();
        let other = root.join("other");
        activate(&base, &custom, &other, true).unwrap();
        assert_eq!(active(&base).unwrap().unwrap(), other);
        activate(&base, &other, &base, false).unwrap();
        assert_eq!(active(&base).unwrap().unwrap(), base);
        assert!(crate::store::State::load(&base).audio_only);
        activate(&base, &base, &custom, false).unwrap();
        assert!(!crate::store::State::load(&custom).audio_only);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_copy_preserves_source_and_never_adopts_an_unrelated_folder() {
        let (root, base) = fixture("failure");
        let occupied = root.join("unrelated");
        fs::create_dir(&occupied).unwrap();
        fs::write(occupied.join("keep"), "keep").unwrap();
        assert!(activate(&base, &base, &occupied, true).is_err());
        assert!(activate(&base, &base, &occupied, false).is_err());
        assert!(occupied.join("keep").exists());
        assert!(activate(&base, &base, &base.join("browser/copy"), true).is_err());
        fs::remove_file(base.join("state.txt")).unwrap();
        let incomplete = root.join("incomplete");
        assert!(activate(&base, &base, &incomplete, true).is_err());
        assert!(!incomplete.exists());
        assert_eq!(active(&base).unwrap().unwrap(), base);
        assert!(base.join("browser/EBWebView/Default/test.db").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn named_profile_follows_moved_base() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().join("portable");
        named(&base, "Alpha").unwrap();
        let moved = root.path().join("moved");
        fs::rename(base, &moved).unwrap();
        assert_eq!(active(&moved).unwrap().unwrap(), moved.join("accounts/user-Alpha"));
    }

    #[test]
    fn named_profiles_are_isolated_and_reused() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        for bad in ["", "..", "a/b", r"C:\test", "a.b"] {
            assert!(named(base, bad).is_err());
        }
        named(base, "first").unwrap();
        let a = active(base).unwrap().unwrap();
        fs::write(a.join("desktop.json"), "{}").unwrap();
        named(base, "second").unwrap();
        assert!(!active(base).unwrap().unwrap().join("desktop.json").exists());
        named(base, "first").unwrap();
        assert_eq!(names(base), ["first", "second"]);
        assert_eq!(active(base).unwrap().unwrap(), a);
    }
}
