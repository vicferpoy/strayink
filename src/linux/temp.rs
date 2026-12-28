//! Keep Rune's promised snapshots and KWin's temporary script in a private directory.

use std::env;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

static DIRECTORY: OnceLock<PathBuf> = OnceLock::new();

fn private(dir: &Path) -> bool {
    // Strip trailing separators and dots so lstat cannot follow a final symlink.
    let path: PathBuf = dir.components().collect();
    path.is_absolute() && fs::symlink_metadata(path).is_ok_and(|m| {
        m.is_dir() && m.uid() == rustix::process::geteuid().as_raw() && m.mode() & 0o077 == 0
    })
}

// Run before any other initialization. Rune chooses its own staging root from
// temp_dir(), so change TMPDIR only in the replacement process image.
pub fn prepare() -> std::io::Result<()> {
    // Executing /proc/self/exe resets the main thread name to "exe".
    let _ = rustix::thread::set_name(c"strayink");
    let temp = env::temp_dir();
    if private(&temp) {
        let _ = DIRECTORY.set(temp);
        return Ok(());
    }
    let Some(runtime) = env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) else { return Ok(()) };
    if runtime == temp || !private(&runtime) { return Ok(()) }
    let mut args = env::args_os();
    let Some(name) = args.next() else { return Ok(()) };
    // Preserve the PID and argv[0]. A failed exec may have reset SIGPIPE.
    Err(Command::new("/proc/self/exe").arg0(name).args(args).env("TMPDIR", runtime).exec())
}

pub fn directory() -> Option<&'static Path> {
    DIRECTORY.get().map(PathBuf::as_path).filter(|dir| private(dir))
}

const LIFETIME: Duration = Duration::from_secs(24 * 60 * 60);

pub fn can_promise() -> bool {
    directory().is_some_and(|dir| sweep(&dir.join("rune-drag-promises")))
}

// Rune only sweeps once per process. Repeat its cleanup for each drag
// because Strayink can stay in the tray for days.
fn sweep(root: &Path) -> bool {
    match fs::symlink_metadata(root) {
        Ok(m) if m.is_dir() && m.uid() == rustix::process::geteuid().as_raw() => {
            rune::drag_out::promise::sweep_stale_staging_dirs_in(root, SystemTime::now(), LIFETIME);
            true
        }
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
        _ => false,
    }
}

#[cfg(test)]
#[test]
fn only_private_absolute_directories_can_hold_snapshots() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let parent = tempfile::Builder::new().permissions(fs::Permissions::from_mode(0o700)).tempdir().unwrap();
    let dir = parent.path().join("private");
    let link = parent.path().join("link");
    assert!(!private(Path::new(".")));
    assert!(!private(&dir));
    fs::create_dir(&dir).unwrap();
    for mode in [0o700, 0o750, 0o701, 0o777] {
        fs::set_permissions(&dir, fs::Permissions::from_mode(mode)).unwrap();
        assert_eq!(private(&dir), mode == 0o700);
    }
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    symlink(&dir, &link).unwrap();
    assert!(!private(&link));
    assert!(!private(&link.join(".")));
    let file = tempfile::NamedTempFile::new_in(&dir).unwrap();
    assert!(!private(file.path()));
}

#[cfg(test)]
#[test]
fn sweep_removes_only_stale_staging_directories() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let temp = tempfile::Builder::new().permissions(fs::Permissions::from_mode(0o700)).tempdir().unwrap();
    let root = temp.path().join("rune-drag-promises");
    assert!(sweep(&root));
    fs::create_dir(&root).unwrap();
    let old = SystemTime::now() - LIFETIME - Duration::from_secs(1);
    let stale = root.join("old");
    let recent = root.join("another-app");
    let outside = temp.path().join("outside");
    for dir in [&stale, &recent, &outside] {
        fs::create_dir(dir).unwrap();
        fs::write(dir.join("file"), b"png").unwrap();
    }
    symlink(&outside, stale.join("link")).unwrap();
    symlink(&outside, root.join("link")).unwrap();
    fs::write(root.join("file"), b"keep").unwrap();
    for path in [&stale, &outside, &root.join("file")] {
        fs::File::open(path).unwrap().set_modified(old).unwrap();
    }
    assert!(!sweep(&root.join("link")));
    assert!(!sweep(&root.join("file")));
    assert!(sweep(&root));
    assert!(!stale.exists());
    assert_eq!(fs::read(recent.join("file")).unwrap(), b"png");
    assert_eq!(fs::read(outside.join("file")).unwrap(), b"png");
    assert_eq!(fs::read(root.join("file")).unwrap(), b"keep");
    assert!(root.join("link").is_symlink());
}
