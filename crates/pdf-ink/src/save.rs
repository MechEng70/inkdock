// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Saving a new file without ever changing or replacing an existing one.

use std::{
    ffi::OsString,
    fmt,
    fs::{File, OpenOptions},
    io::{self, Read, Seek, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    },
    path::{Path, PathBuf},
};

use rustix::{
    fs::{AtFlags, CWD, Mode, OFlags, XattrFlags, fremovexattr, fsetxattr, getxattr, linkat, open},
    io::Errno,
};

const MAX_NAMES: u32 = 10_000;
/// Like other programs: the system's own mask takes rights away from this.
const NEW_FILE: Access = Access {
    mode: 0o666,
    like: None,
};

/// Who may read and change a file that is about to be made.
struct Access {
    mode: u32,
    /// The file that the new one should not be more open than.
    like: Option<Like>,
}

struct Like {
    /// The group that the mode speaks of. A new file can get another one.
    group: u32,
    /// Names more people. The group's part of the mode then means the most that
    /// anybody on the list may do, not what the group may do.
    list: Option<Vec<u8>>,
}

const ACCESS_LIST: &str = "system.posix_acl_access";

/// The access list of a file as Linux keeps it.
fn list_of(path: &Path) -> Option<Vec<u8>> {
    let mut list = vec![0; 65536];
    match getxattr(path, ACCESS_LIST, &mut list) {
        Ok(size) => {
            list.truncate(size);
            Some(list)
        }
        Err(Errno::NODATA | Errno::OPNOTSUPP) => None,
        // There may be one. An empty list can't be given to the new file, so
        // that one is for its owner only.
        Err(_) => Some(Vec::new()),
    }
}

impl Access {
    fn like(path: &Path) -> io::Result<Self> {
        let file = std::fs::metadata(path)?;
        let list = list_of(path);
        let everybody = if list.is_some() { 0o700 } else { 0o777 };
        Ok(Self {
            mode: file.mode() & everybody,
            like: Some(Like {
                group: file.gid(),
                list,
            }),
        })
    }

    /// Call this before anything is written.
    fn fit(&self, file: &File) -> io::Result<()> {
        let Some(like) = &self.like else {
            return Ok(());
        };
        let made = file.metadata()?;
        let is_same_group = like.group == made.gid();
        if let Some(list) = &like.list
            && is_same_group
            && !list.is_empty()
            && fsetxattr(file, ACCESS_LIST, list, XattrFlags::empty()).is_ok()
        {
            return Ok(());
        }
        // A list that came from the folder. Most files have none.
        let _ = fremovexattr(file, ACCESS_LIST);
        let now = made.mode() & 0o777;
        let mode = match (&like.list, is_same_group) {
            (Some(_), _) => now & 0o700,
            (None, false) => without_group(now),
            (None, true) => now,
        };
        if mode == now {
            return Ok(());
        }
        // The owner may always do this, except where the mount decides who may
        // read the files, as on a USB stick or some network folders.
        match file.set_permissions(std::fs::Permissions::from_mode(mode)) {
            Err(e) if is_not_possible(&e) => Ok(()),
            result => result,
        }
    }
}

fn is_not_possible(e: &io::Error) -> bool {
    [
        Errno::PERM,
        Errno::ACCESS,
        Errno::INVAL,
        Errno::OPNOTSUPP,
        Errno::NOSYS,
    ]
    .iter()
    .any(|c| e.raw_os_error() == Some(c.raw_os_error()))
}

/// The group and everybody else get only what both had.
fn without_group(mode: u32) -> u32 {
    let both = mode >> 3 & mode & 0o007;
    mode & 0o700 | both << 3 | both
}

#[derive(Debug)]
pub enum SaveError {
    /// The original was changed, moved or deleted after it was opened.
    OriginalChanged,
    /// No free name was found.
    NoFreeName,
    /// The chosen name is taken.
    Exists,
    /// What was written does not match what should be there.
    Verify,
    Io(io::Error),
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OriginalChanged => {
                f.write_str("The original file was changed or moved after you opened it.")
            }
            Self::NoFreeName => f.write_str("There are too many signed copies in this folder."),
            Self::Exists => f.write_str("A file with this name is already there."),
            Self::Verify => f.write_str("The saved file did not pass its check."),
            Self::Io(e) => match e.kind() {
                io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
                    f.write_str("You cannot save in this folder.")
                }
                io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => {
                    f.write_str("There is not enough space.")
                }
                _ => f.write_str("The file could not be saved."),
            },
        }
    }
}

impl std::error::Error for SaveError {}

impl From<io::Error> for SaveError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// Saves `data` next to `original` as `<name>-signed.pdf`, or with a number if
/// that is taken. `opened` is what the original held when it was opened.
pub fn save_copy(original: &Path, opened: &[u8], data: &[u8]) -> Result<PathBuf, SaveError> {
    save_copy_in(folder_of(original), original, opened, data)
}

/// Like [`save_copy`], but into another folder.
pub fn save_copy_in(
    folder: &Path,
    original: &Path,
    opened: &[u8],
    data: &[u8],
) -> Result<PathBuf, SaveError> {
    if std::fs::read(original).map_err(|_| SaveError::OriginalChanged)? != opened {
        return Err(SaveError::OriginalChanged);
    }
    // The copy is as private as the original.
    let mut access = Access::like(original)?;
    access.mode = access.mode & 0o666 | 0o600;
    let names = (1..=MAX_NAMES).map(|n| folder.join(signed_name(original, n)));
    let saved = match unnamed_file(folder, &access) {
        Ok(file) => save_unnamed(file, data, names)?,
        Err(e) if no_unnamed_support(&e) => save_named(data, &access, names)?,
        Err(e) => return Err(e.into()),
    };
    sync_folder(folder);
    Ok(saved)
}

/// Saves `data` under exactly this name. Fails with [`SaveError::Exists`] if
/// the name is taken, so nothing can be replaced.
pub fn save_new(path: &Path, data: &[u8]) -> Result<(), SaveError> {
    let folder = folder_of(path);
    let names = || std::iter::once(path.to_path_buf());
    let saved = match unnamed_file(folder, &NEW_FILE) {
        Ok(file) => save_unnamed(file, data, names()),
        Err(e) if no_unnamed_support(&e) => save_named(data, &NEW_FILE, names()),
        Err(e) => return Err(e.into()),
    };
    saved.map_err(|e| match e {
        SaveError::NoFreeName => SaveError::Exists,
        e => e,
    })?;
    sync_folder(folder);
    Ok(())
}

/// Replaces a file the user agreed to replace. The new one is written beside it
/// first, so a failure leaves the old one whole.
pub fn replace(path: &Path, data: &[u8]) -> Result<(), SaveError> {
    // A link stays a link: the file it leads to is replaced.
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let access = Access::like(&path).unwrap_or(NEW_FILE);
    let folder = folder_of(&path);
    let names = (1..=MAX_NAMES).map(|n| {
        let mut name = OsString::from(".");
        name.push(path.file_name().unwrap_or_default());
        name.push(format!(".{n}.part"));
        folder.join(name)
    });
    let new = save_named(data, &access, names)?;
    if let Err(e) = std::fs::rename(&new, &path) {
        // This is the file created just above.
        let _ = std::fs::remove_file(&new);
        return Err(e.into());
    }
    sync_folder(folder);
    Ok(())
}

fn folder_of(path: &Path) -> &Path {
    match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    }
}

/// Makes a new name itself survive a power cut. Not all filesystems can.
fn sync_folder(folder: &Path) {
    let _ = File::open(folder).and_then(|d| d.sync_all());
}

/// `report.pdf` gives `report-signed.pdf`, then `report-signed-2.pdf`.
fn signed_name(original: &Path, n: u32) -> OsString {
    let is_pdf = original
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    let stem = if is_pdf {
        original.file_stem()
    } else {
        original.file_name()
    };
    let mut name = stem.unwrap_or_default().to_os_string();
    name.push("-signed");
    if n > 1 {
        name.push(format!("-{n}"));
    }
    name.push(".pdf");
    name
}

fn unnamed_file(folder: &Path, access: &Access) -> io::Result<File> {
    let flags = OFlags::TMPFILE | OFlags::RDWR | OFlags::CLOEXEC;
    let file = File::from(open(folder, flags, Mode::from_raw_mode(access.mode))?);
    access.fit(&file)?;
    Ok(file)
}

fn no_unnamed_support(e: &io::Error) -> bool {
    [Errno::OPNOTSUPP, Errno::ISDIR, Errno::NOENT, Errno::INVAL]
        .iter()
        .any(|c| e.raw_os_error() == Some(c.raw_os_error()))
}

/// Writes a file that has no name yet, checks it, then gives it a name. Giving
/// it a name fails if the name exists, so nothing can be replaced.
fn save_unnamed(
    mut file: File,
    data: &[u8],
    names: impl Iterator<Item = PathBuf>,
) -> Result<PathBuf, SaveError> {
    write_and_check(&mut file, data)?;
    let source = format!("/proc/self/fd/{}", file.as_raw_fd());
    for name in names {
        match linkat(CWD, &source, CWD, &name, AtFlags::SYMLINK_FOLLOW) {
            Ok(()) => return Ok(name),
            Err(Errno::EXIST) => {}
            Err(e) => return Err(io::Error::from(e).into()),
        }
    }
    Err(SaveError::NoFreeName)
}

/// For filesystems without unnamed files, such as some cloud folders.
fn save_named(
    data: &[u8],
    access: &Access,
    names: impl Iterator<Item = PathBuf>,
) -> Result<PathBuf, SaveError> {
    for name in names {
        let new = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(access.mode)
            .open(&name);
        match new {
            Ok(mut file) => {
                let result = access.fit(&file).map_err(SaveError::from);
                if let Err(e) = result.and_then(|()| write_and_check(&mut file, data)) {
                    // This is the file created just above, not someone else's.
                    let _ = std::fs::remove_file(&name);
                    return Err(e);
                }
                return Ok(name);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    Err(SaveError::NoFreeName)
}

fn write_and_check(file: &mut File, data: &[u8]) -> Result<(), SaveError> {
    file.write_all(data)?;
    file.sync_all()?;
    file.rewind()?;
    let mut back = Vec::with_capacity(data.len());
    file.read_to_end(&mut back)?;
    if back == data {
        Ok(())
    } else {
        Err(SaveError::Verify)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Dir(PathBuf, #[allow(dead_code)] tempfile::TempDir);
    impl Dir {
        fn new() -> Self {
            let t = tempfile::tempdir().unwrap();
            Self(t.path().to_path_buf(), t)
        }
        fn original(&self) -> PathBuf {
            let p = self.0.join("report.pdf");
            fs::write(&p, b"old").unwrap();
            p
        }
        fn list(&self) -> Vec<String> {
            let mut v: Vec<_> = fs::read_dir(&self.0)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            v.sort();
            v
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o700));
        }
    }

    #[test]
    fn names() {
        for (from, n, to) in [
            ("report.pdf", 1, "report-signed.pdf"),
            ("report.pdf", 2, "report-signed-2.pdf"),
            ("REPORT.PDF", 1, "REPORT-signed.pdf"),
            ("a.b.pdf", 1, "a.b-signed.pdf"),
            ("scan", 1, "scan-signed.pdf"),
            ("notes.txt", 1, "notes.txt-signed.pdf"),
            ("a-signed.pdf", 1, "a-signed-signed.pdf"),
        ] {
            assert_eq!(signed_name(Path::new(from), n), OsString::from(to));
        }
    }

    #[test]
    fn never_replaces_anything() {
        let d = Dir::new();
        let o = d.original();
        fs::write(d.0.join("report-signed.pdf"), b"mine").unwrap();
        // A dangling link also counts as taken.
        std::os::unix::fs::symlink("/nonexistent/x", d.0.join("report-signed-2.pdf")).unwrap();
        let saved = save_copy(&o, b"old", b"new").unwrap();
        assert_eq!(saved, d.0.join("report-signed-3.pdf"));
        assert_eq!(fs::read(saved).unwrap(), b"new");
        assert_eq!(fs::read(d.0.join("report-signed.pdf")).unwrap(), b"mine");
        assert_eq!(fs::read(o).unwrap(), b"old");
    }

    #[test]
    fn many_saves_at_once_all_get_their_own_file() {
        let d = Dir::new();
        let o = d.original();
        let mut saved: Vec<_> = std::thread::scope(|s| {
            let jobs: Vec<_> = (0..16_u8)
                .map(|i| {
                    let o = &o;
                    s.spawn(move || (save_copy(o, b"old", &[i]).unwrap(), i))
                })
                .collect();
            jobs.into_iter().map(|j| j.join().unwrap()).collect()
        });
        for (path, i) in &saved {
            assert_eq!(fs::read(path).unwrap(), [*i]);
        }
        saved.sort();
        saved.dedup_by(|a, b| a.0 == b.0);
        assert_eq!(saved.len(), 16);
    }

    #[test]
    fn fallback_does_not_replace_either() {
        let d = Dir::new();
        fs::write(d.0.join("a"), b"mine").unwrap();
        let names = || ["a", "b"].iter().map(|n| d.0.join(n));
        assert_eq!(
            save_named(b"new", &NEW_FILE, names()).unwrap(),
            d.0.join("b")
        );
        assert_eq!(fs::read(d.0.join("a")).unwrap(), b"mine");
        assert!(matches!(
            save_named(b"new", &NEW_FILE, names()),
            Err(SaveError::NoFreeName)
        ));
    }

    #[test]
    fn stops_when_the_original_changed_or_is_gone() {
        let d = Dir::new();
        let o = d.original();
        fs::write(&o, b"edited").unwrap();
        assert!(matches!(
            save_copy(&o, b"old", b"new"),
            Err(SaveError::OriginalChanged)
        ));
        fs::remove_file(&o).unwrap();
        assert!(matches!(
            save_copy(&o, b"old", b"new"),
            Err(SaveError::OriginalChanged)
        ));
        assert!(d.list().is_empty());
    }

    #[test]
    fn read_only_folder_leaves_nothing_behind() {
        let d = Dir::new();
        let o = d.original();
        fs::set_permissions(&d.0, fs::Permissions::from_mode(0o500)).unwrap();
        let e = save_copy(&o, b"old", b"new").unwrap_err();
        assert_eq!(e.to_string(), "You cannot save in this folder.");
        assert_eq!(d.list(), ["report.pdf"]);
    }

    #[test]
    fn copy_is_as_private_as_the_original() {
        let d = Dir::new();
        let o = d.original();
        fs::set_permissions(&o, fs::Permissions::from_mode(0o600)).unwrap();
        let saved = save_copy(&o, b"old", b"new").unwrap();
        assert_eq!(
            fs::metadata(saved).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    /// Lets one more user read, and the file's group not.
    fn add_list(path: &Path, name: &str) {
        let mut list = 2u32.to_le_bytes().to_vec();
        for (kind, may, who) in [
            (0x01u16, 6u16, u32::MAX), // The owner.
            (0x02, 4, 12345),          // One more user.
            (0x04, 0, u32::MAX),       // The group.
            (0x10, 4, u32::MAX),       // The most that a list or group may do.
            (0x20, 0, u32::MAX),       // Everybody else.
        ] {
            list.extend(kind.to_le_bytes());
            list.extend(may.to_le_bytes());
            list.extend(who.to_le_bytes());
        }
        rustix::fs::setxattr(path, name, &list, XattrFlags::empty()).unwrap();
    }
    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().mode() & 0o777
    }

    #[test]
    fn the_copy_has_the_same_access_list() {
        let d = Dir::new();
        let o = d.original();
        fs::set_permissions(&o, fs::Permissions::from_mode(0o600)).unwrap();
        add_list(&o, ACCESS_LIST);
        let list = list_of(&o);
        assert!(list.is_some());
        let copy = save_copy(&o, b"old", b"new").unwrap();
        assert_eq!((list_of(&copy), mode(&copy)), (list.clone(), 0o640));
        replace(&o, b"new").unwrap();
        assert_eq!((list_of(&o), mode(&o)), (list, 0o640));
    }

    #[test]
    fn the_copy_does_not_take_a_list_from_its_folder() {
        let d = Dir::new();
        let o = d.original();
        fs::set_permissions(&o, fs::Permissions::from_mode(0o640)).unwrap();
        add_list(&d.0, "system.posix_acl_default");
        let copy = save_copy(&o, b"old", b"new").unwrap();
        assert_eq!((list_of(&copy), mode(&copy)), (None, 0o640));
        // A new file has no original to be like, so the folder decides.
        let new = d.0.join("sketch.png");
        save_new(&new, b"one").unwrap();
        assert!(list_of(&new).is_some());
    }

    #[test]
    fn another_group_gets_no_more_than_everybody() {
        let d = Dir::new();
        let path = d.0.join("a");
        let file = File::create(&path).unwrap();
        let own = file.metadata().unwrap().gid();
        for (before, group, list, wanted) in [
            (0o640, own, None, 0o640),
            (0o640, own + 1, None, 0o600),
            (0o644, own + 1, None, 0o644),
            (0o664, own + 1, None, 0o644),
            // Its group may not read it, but here counts as everybody.
            (0o604, own + 1, None, 0o600),
            // The list names people, and cannot be given to another group.
            (0o644, own + 1, Some(vec![]), 0o600),
        ] {
            file.set_permissions(fs::Permissions::from_mode(before))
                .unwrap();
            let like = Some(Like { group, list });
            Access { mode: before, like }.fit(&file).unwrap();
            assert_eq!(mode(&path), wanted);
        }
    }

    #[test]
    fn a_mount_that_decides_the_rights_does_not_stop_saving() {
        // Belongs to root, so its rights cannot be changed here.
        let file = File::open("/proc/version").unwrap();
        if fs::metadata("/proc/self").unwrap().uid() == 0 {
            return;
        }
        let like = Some(Like {
            group: file.metadata().unwrap().gid() + 1,
            list: Some(vec![]),
        });
        assert!(Access { mode: 0o600, like }.fit(&file).is_ok());
    }

    #[test]
    fn full_disk_leaves_nothing_behind() {
        // /dev/full accepts opens and fails every write with "no space".
        let mut full = OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/full")
            .unwrap();
        let e = write_and_check(&mut full, b"new").unwrap_err();
        assert_eq!(e.to_string(), "There is not enough space.");
    }

    #[test]
    fn a_chosen_name_is_never_replaced_unasked() {
        let d = Dir::new();
        let path = d.0.join("sketch.png");
        save_new(&path, b"one").unwrap();
        assert!(matches!(save_new(&path, b"two"), Err(SaveError::Exists)));
        assert_eq!(fs::read(&path).unwrap(), b"one");
        assert_eq!(d.list(), ["sketch.png"]);
    }

    #[test]
    fn replacing_keeps_the_mode_and_follows_a_link() {
        let d = Dir::new();
        let (path, link) = (d.0.join("a.png"), d.0.join("link.png"));
        fs::write(&path, b"old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        std::os::unix::fs::symlink(&path, &link).unwrap();
        replace(&link, b"new").unwrap();
        assert!(link.is_symlink());
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o640
        );
        assert_eq!(d.list(), ["a.png", "link.png"]);
    }

    #[test]
    fn a_failed_replacement_leaves_the_old_file_whole() {
        let d = Dir::new();
        let path = d.0.join("a.png");
        fs::write(&path, b"old").unwrap();
        fs::set_permissions(&d.0, fs::Permissions::from_mode(0o500)).unwrap();
        let result = replace(&path, b"new");
        fs::set_permissions(&d.0, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(result.is_err());
        assert_eq!(fs::read(&path).unwrap(), b"old");
        assert_eq!(d.list(), ["a.png"]);
    }
}
