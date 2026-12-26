// From oddbench-org/clatra crates/storage/src/disk.rs#L1-L704 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0.
//! The disk of the operating system.
//!
//! Others can write in a shared folder too, so a symbolic link is refused in every
//! part of a path below the root. The root itself may be one. On Unix that also goes
//! for a file or a folder that is swapped for a link after the look at its name: each
//! folder is opened in the one before it, and the work is done in the last one.
//!
//! On Windows every path is looked up anew, so a swap at that moment still leads
//! elsewhere:
//! - a folder on the way becomes a link, and any operation works on what has the
//!   same name in another folder;
//! - the folder itself becomes one, and `list` gives the names in another folder;
//! - a file becomes one, and is read or written elsewhere.
//!
//! The tests show that a flush is asked for, not what a power loss leaves. The
//! systems promise it: `F_FULLFSYNC` on macOS, `fsync` on Linux, for a folder too.
//! For a network drive it depends on the server. On Windows a new name is to be
//! stored together with its file, see `rename`, and a removed one can come back.

use std::{
    fs::{File, TryLockError},
    io::{self, ErrorKind, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        PoisonError, RwLock,
        atomic::{AtomicUsize, Ordering},
    },
};

use crate::{Disk, Lock, NodeKind, components, too_large};
use system::Place;

/// A directory of the operating system.
///
/// Whoever can write to the synced folder may put a symbolic link there, so
/// links below the root are not followed.
#[derive(Clone, Debug)]
pub struct RealDisk {
    root: PathBuf,
    is_shared: bool,
}

impl RealDisk {
    /// Files only for their owner: on Unix a new file has the mode 0600 and a new
    /// directory 0700 from the start; the umask can only take more away.
    pub fn new(root: impl Into<PathBuf>) -> RealDisk {
        RealDisk {
            root: root.into(),
            is_shared: false,
        }
    }

    /// Files for everybody who may use this folder: on Unix a new file and a new
    /// directory get the mode and the group of the directory they are made in, whatever
    /// the umask is. But no file can be executed, and the owner can always read and
    /// write. A renamed file keeps what it has. Where the system refuses a mode, as on
    /// FAT32, what it gives by itself stays.
    ///
    /// On Linux only a member can give something to the group of the directory. If the
    /// user is not one, nobody else gets more than both this group and everybody have
    /// in the directory. With 2770 that is nothing: then the others cannot read what
    /// this user makes in a new subdirectory.
    ///
    /// On Linux a default access list goes before the mode. It is followed as by any
    /// other program, so the user's own group can get more than it has there. A list
    /// for the directory alone is not passed on: whoever it names gets what their group
    /// or everybody gets, be it more or less.
    ///
    /// macOS does not show set-group-id on an SMB drive, and shows its top directory as
    /// 0700 whatever the server has. If the server takes modes from macOS, files made
    /// there are closed to other users.
    ///
    /// On Windows this is the same as [`RealDisk::new`].
    pub fn shared(root: impl Into<PathBuf>) -> RealDisk {
        RealDisk {
            root: root.into(),
            is_shared: true,
        }
    }

    fn resolve(&self, path: &str) -> io::Result<Place> {
        system::find(&self.root, &components(path)?)
    }

    /// Opens an existing regular file. The look at the name tells links, folders
    /// and the rest apart in the same way on every system; [`open_file`] is for
    /// what takes the name after that.
    fn open(&self, path: &str, for_writing: bool) -> io::Result<File> {
        let place = self.resolve(path)?;
        if system::kind(&place)? != NodeKind::File {
            return Err(not_a_file());
        }
        open_file(&place, for_writing)
    }

    fn reader(&self, path: &str) -> io::Result<File> {
        self.open(path, false)
    }

    fn writer(&self, path: &str) -> io::Result<File> {
        self.open(path, true)
    }

    /// `renamed` is what an exclusive rename has said.
    fn or_look_first(&self, renamed: io::Result<()>, from: &str, to: &str) -> io::Result<()> {
        match renamed {
            Err(e) if e.kind() == ErrorKind::Unsupported => {}
            renamed => return renamed,
        }
        match system::kind(&self.resolve(to)?) {
            Err(e) if e.kind() == ErrorKind::NotFound => self.rename(from, to),
            Err(e) => Err(e),
            Ok(_) => Err(ErrorKind::AlreadyExists.into()),
        }
    }
}

fn not_a_file() -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, "not a file")
}

fn a_link() -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, "symbolic link inside the storage")
}

/// Opens a regular file and nothing else, whatever was seen under its name before.
fn open_file(place: &Place, for_writing: bool) -> io::Result<File> {
    let file = system::open_itself(place, for_writing)?;
    if !file.metadata()?.is_file() {
        return Err(not_a_file());
    }
    Ok(file)
}

/// What is asked of the system. A place is a name in an open folder. All is done in
/// this folder, even if another one or a link has its name by now.
#[cfg(unix)]
mod system {
    use std::{
        ffi::CStr,
        os::{
            fd::{AsFd, BorrowedFd, OwnedFd},
            unix::fs::fchown,
        },
    };

    use rustix::{
        fs::{
            AtFlags, CWD, Dir, FileType, Mode, OFlags, RawMode, RenameFlags, fchmod, fcntl_setfl,
            fstat, mkdirat, openat, renameat, renameat_with, stat, statat, unlinkat,
        },
        io::{Errno, retry_on_intr},
        path::Arg,
    };

    use super::*;

    pub struct Place {
        folder: OwnedFd,
        name: String,
    }

    /// Enough to pass through a folder that cannot be listed. This is `O_SEARCH`,
    /// which `rustix` does not have.
    #[cfg(target_vendor = "apple")]
    const PASS: OFlags = OFlags::from_bits_retain(0x4000_0000).union(OFlags::DIRECTORY);
    #[cfg(not(target_vendor = "apple"))]
    const PASS: OFlags = OFlags::PATH.union(OFlags::DIRECTORY);

    /// Opens one folder after the other. Only the root may be a link.
    ///
    /// Each is looked at before: if the first thing that macOS does with a folder on a
    /// network drive is to open it, its mode is shown as 0700 for some seconds.
    pub fn find(root: &Path, parts: &[&str]) -> io::Result<Place> {
        let (name, on_the_way) = parts.split_last().unwrap_or((&".", &[]));
        let flags = PASS | OFlags::CLOEXEC;
        stat(root)?;
        let mut place = Place {
            folder: retry_on_intr(|| openat(CWD, root, flags, Mode::empty()))?,
            name: String::new(),
        };
        for part in on_the_way {
            place.name = part.to_string();
            kind(&place)?;
            place.folder = open(&place, PASS)?;
        }
        place.name = name.to_string();
        match kind(&place) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
            _ => Ok(place),
        }
    }

    /// What has this name. A link is an error.
    pub fn kind(place: &Place) -> io::Result<NodeKind> {
        match look(&place.folder, &place.name)? {
            FileType::Symlink => Err(a_link()),
            kind => Ok(node_kind(kind)),
        }
    }

    fn look(folder: impl AsFd, name: impl Arg) -> rustix::io::Result<FileType> {
        let found = statat(folder, name, AtFlags::SYMLINK_NOFOLLOW)?;
        Ok(FileType::from_raw_mode(found.st_mode))
    }

    fn node_kind(kind: FileType) -> NodeKind {
        match kind {
            FileType::RegularFile => NodeKind::File,
            FileType::Directory => NodeKind::Directory,
            _ => NodeKind::Other,
        }
    }

    /// Opens what has this name. A link is an error.
    fn open(place: &Place, flags: OFlags) -> io::Result<OwnedFd> {
        let flags = flags | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let opened = retry_on_intr(|| openat(&place.folder, &place.name, flags, Mode::empty()));
        Ok(opened?)
    }

    /// A pipe does not block.
    pub fn open_itself(place: &Place, for_writing: bool) -> io::Result<File> {
        let access = if for_writing {
            OFlags::WRONLY
        } else {
            OFlags::RDONLY
        };
        let file = open(place, access | OFlags::NONBLOCK)?;
        // Only the opening must not wait. Some file systems would refuse to read.
        fcntl_setfl(&file, OFlags::empty())?;
        Ok(file.into())
    }

    /// Opens a folder and nothing else; a pipe does not block. Whoever puts one there
    /// must not make a flush fail: that counts against everything that is stored at
    /// the moment.
    pub fn open_folder(place: &Place) -> io::Result<File> {
        Ok(open(place, OFlags::RDONLY | OFlags::DIRECTORY)?.into())
    }

    pub fn list(place: &Place) -> io::Result<Vec<(String, NodeKind)>> {
        let mut folder = Dir::new(open_folder(place)?)?;
        let mut found = Vec::new();
        while let Some(entry) = folder.read() {
            let entry = entry?;
            let name = entry.file_name();
            let Some(kind) = listed_kind(folder.fd()?, name, entry.file_type())? else {
                continue;
            };
            match name.to_str() {
                Ok("." | "..") => {}
                Ok(name) => found.push((name.to_string(), kind)),
                Err(_) => found.push((name.to_string_lossy().into_owned(), NodeKind::Other)),
            }
        }
        Ok(found)
    }

    /// `told` is what the listing says. Where the file system says nothing, this looks
    /// at the name; `None` if it is gone by now.
    pub fn listed_kind(
        folder: BorrowedFd,
        name: &CStr,
        told: FileType,
    ) -> io::Result<Option<NodeKind>> {
        let kind = match told {
            FileType::Unknown => match look(folder, name) {
                Err(Errno::NOENT) => return Ok(None),
                seen => seen?,
            },
            told => told,
        };
        Ok(Some(node_kind(kind)))
    }

    pub fn create_dir(place: &Place, is_shared: bool) -> io::Result<()> {
        let rights = Rights::of(place, is_shared, Mode::from_raw_mode(0o7777))?;
        mkdirat(&place.folder, &place.name, rights.at_once)?;
        if is_shared {
            pass_rights_to_folder(place, rights);
        }
        Ok(())
    }

    pub fn create_file(place: &Place, is_shared: bool) -> io::Result<File> {
        let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC;
        let rights = Rights::of(place, is_shared, Mode::from_raw_mode(0o666))?;
        let name = &place.name;
        let made = retry_on_intr(|| openat(&place.folder, name, flags, rights.at_once))?;
        if is_shared {
            pass_rights(place, &made, rights);
        }
        Ok(made.into())
    }

    /// For what is new in a folder.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Rights {
        pub at_once: Mode,
        /// When it has the group of the folder. `None` if the system does the rest.
        pub then: Option<Mode>,
    }

    impl Rights {
        fn of(place: &Place, is_shared: bool, possible: Mode) -> io::Result<Rights> {
            if !is_shared {
                let at_once = Mode::RWXU & possible;
                return Ok(Rights {
                    at_once,
                    then: None,
                });
            }
            let folder = &place.folder;
            let mode = Mode::from_raw_mode(fstat(folder)?.st_mode) | Mode::RWXU;
            let [own, for_new] = ["system.posix_acl_access", "system.posix_acl_default"]
                .map(|name| access_list(folder, name));
            Ok(Rights::from_folder(mode & possible, own, for_new))
        }

        /// From the mode of the folder and its two access lists.
        pub fn from_folder(mode: Mode, own: List, for_new: List) -> Rights {
            match for_new {
                // The system follows it instead of the umask, and a change of the mode
                // would go against it.
                Ok(_) => Rights {
                    at_once: mode,
                    then: None,
                },
                Err(Errno::NODATA | Errno::NOTSUP) => {
                    let mode = own.map_or(mode, |list| without_mask(mode, &list));
                    Rights {
                        at_once: for_any_group(mode),
                        then: Some(mode),
                    }
                }
                // It is not known whether there is one. Rather too little than too much.
                Err(_) => Rights {
                    at_once: for_any_group(mode),
                    then: None,
                },
            }
        }
    }

    type List = rustix::io::Result<Vec<u8>>;

    #[cfg(any(target_os = "linux", target_os = "android"))]
    fn access_list(folder: &OwnedFd, name: &str) -> List {
        use std::os::fd::AsRawFd;
        // A folder that is only passed does not tell it by itself.
        let path = format!("/proc/self/fd/{}", folder.as_raw_fd());
        // The longest that Linux allows.
        let mut list = vec![0; 1 << 16];
        let len = rustix::fs::getxattr(path, name, &mut list[..])?;
        list.truncate(len);
        Ok(list)
    }

    /// Elsewhere a list is apart from the mode, and nothing here changes it.
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    fn access_list(_: &OwnedFd, _: &str) -> List {
        Err(Errno::NODATA)
    }

    /// If a folder has an access list, its mode does not show what the group may do, but
    /// the most that the group or anybody named in the list may.
    fn without_mask(mode: Mode, list: &[u8]) -> Mode {
        // After four bytes come eight for each entry: whose it is, the rights, a number.
        let (entries, _) = list.get(4..).unwrap_or_default().as_chunks::<8>();
        let group = entries.iter().find(|entry| entry[0] == 4);
        let group = RawMode::from(group.map_or(0, |entry| entry[2])) << 3;
        mode & (Mode::from_raw_mode(group) | !Mode::RWXG)
    }

    /// As long as something has the group of its maker, nobody but the owner gets more
    /// than both the group of the folder and everybody get there.
    fn for_any_group(mode: Mode) -> Mode {
        let bits = mode.bits();
        let both = bits & (bits >> 3) & 0o7;
        Mode::from_raw_mode(bits & !0o77 | both << 3 | both)
    }

    /// Adds what was kept back. A file system without such rights can refuse or show
    /// more than was asked for: then its own rights hold.
    pub fn pass_rights(place: &Place, made: &OwnedFd, rights: Rights) {
        let (Ok(folder), Ok(has)) = (fstat(&place.folder), fstat(made)) else {
            return;
        };
        // Linux takes the group of the user, if the folder has no set-group-id.
        let has_group =
            has.st_gid == folder.st_gid || fchown(made, None, Some(folder.st_gid)).is_ok();
        let Some(mode) = rights.then else { return };
        let mode = if has_group { mode } else { for_any_group(mode) };
        if !Mode::from_raw_mode(has.st_mode).contains(mode) {
            let _ = fchmod(made, mode);
        }
    }

    /// The new folder is empty. Another one can have its name by now, as a private one
    /// of the same owner.
    pub fn pass_rights_to_folder(place: &Place, rights: Rights) {
        let is_dot = |name: &CStr| matches!(name.to_bytes(), b"." | b"..");
        if let Ok(made) = open(place, OFlags::RDONLY | OFlags::DIRECTORY)
            && let Ok(mut inside) = Dir::read_from(&made)
            && inside.all(|entry| entry.is_ok_and(|entry| is_dot(entry.file_name())))
        {
            pass_rights(place, &made, rights);
        }
    }

    pub fn rename(from: &Place, to: &Place) -> io::Result<()> {
        Ok(renameat(&from.folder, &from.name, &to.folder, &to.name)?)
    }

    /// `Unsupported` on exFAT and FAT32 on macOS, and on some network drives.
    pub fn rename_exclusively(from: &Place, to: &Place) -> io::Result<()> {
        let flags = RenameFlags::NOREPLACE;
        let renamed = renameat_with(&from.folder, &from.name, &to.folder, &to.name, flags);
        renamed.map_err(|e| match e {
            // Linux says this for a file system that has no such rename, and for a
            // real mistake too: then the other rename says it again.
            Errno::INVAL => ErrorKind::Unsupported.into(),
            e => e.into(),
        })
    }

    pub fn remove_file(place: &Place) -> io::Result<()> {
        Ok(unlinkat(&place.folder, &place.name, AtFlags::empty())?)
    }
}

/// The standard library cannot do that. So on Windows a place is a path, and what is
/// under it can change between the look and the work.
#[cfg(not(unix))]
mod system {
    use std::fs::{self, OpenOptions};
    pub use std::fs::{remove_file, rename};

    use super::*;

    pub type Place = PathBuf;

    pub fn find(root: &Path, parts: &[&str]) -> io::Result<Place> {
        // One that is missing is an error for every call, as on Unix.
        fs::metadata(root)?;
        let mut full = root.to_path_buf();
        for part in parts {
            full.push(part);
            match kind(&full) {
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(full)
    }

    /// What has this name. A link is an error.
    pub fn kind(place: &Path) -> io::Result<NodeKind> {
        let found = fs::symlink_metadata(place)?;
        if found.is_symlink() {
            return Err(a_link());
        }
        Ok(node_kind(found.file_type()))
    }

    fn node_kind(kind: fs::FileType) -> NodeKind {
        if kind.is_file() {
            NodeKind::File
        } else if kind.is_dir() {
            NodeKind::Directory
        } else {
            NodeKind::Other
        }
    }

    /// Windows has a flag for links, but it also switches off what brings the
    /// contents of files that are kept elsewhere, as in a cloud.
    pub fn open_itself(place: &Path, for_writing: bool) -> io::Result<File> {
        let mut options = OpenOptions::new();
        options.read(!for_writing).write(for_writing).open(place)
    }

    pub fn list(place: &Path) -> io::Result<Vec<(String, NodeKind)>> {
        let mut found = Vec::new();
        for entry in fs::read_dir(place)? {
            let entry = entry?;
            let kind = node_kind(entry.file_type()?);
            found.push(match entry.file_name().into_string() {
                Ok(name) => (name, kind),
                Err(name) => (name.to_string_lossy().into_owned(), NodeKind::Other),
            });
        }
        Ok(found)
    }

    pub fn create_dir(place: &Path, _is_shared: bool) -> io::Result<()> {
        fs::create_dir(place)
    }

    pub fn create_file(place: &Path, _is_shared: bool) -> io::Result<File> {
        OpenOptions::new().write(true).create_new(true).open(place)
    }

    /// The standard library has none.
    pub fn rename_exclusively(_: &Path, _: &Path) -> io::Result<()> {
        Err(ErrorKind::Unsupported.into())
    }
}

/// `len` is how long the file was a moment ago.
fn read_whole(file: impl Read, len: u64, limit: u64) -> io::Result<Vec<u8>> {
    // Reserved once, so that a large file is not copied while it is read.
    let len = usize::try_from(len.min(limit)).map_err(|_| too_large())?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(len.saturating_add(1))
        .map_err(|e| io::Error::new(ErrorKind::OutOfMemory, e))?;
    // It can have grown meanwhile.
    file.take(limit.saturating_add(1)).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(too_large());
    }
    Ok(bytes)
}

/// A locked file. Closing it is not enough: a program that is just being started
/// has a copy of it for a moment, and the lock would last as long.
struct Locked(File);

impl Drop for Locked {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// Every flush of this program goes through here. Which drive has failed
/// is not worth knowing: then nothing that waits for a flush is trusted.
static FLUSHES: Flushes = Flushes::new();

/// Counts the flushes that fail.
///
/// Every flush holds the count for reading until its failure is in it. So who
/// asks for it waits for those that are running in other threads: the drive
/// may have lost the data already.
struct Flushes(RwLock<AtomicUsize>);

impl Flushes {
    const fn new() -> Flushes {
        Flushes(RwLock::new(AtomicUsize::new(0)))
    }

    fn flush(&self, file: &File) -> io::Result<()> {
        self.count(|| flush_drive(file))
    }

    fn count(&self, flush: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
        let failed = self.0.read().unwrap_or_else(PoisonError::into_inner);
        flush().inspect_err(|_| {
            failed.fetch_add(1, Ordering::Relaxed);
        })
    }

    fn failed(&self) -> usize {
        let mut failed = self.0.write().unwrap_or_else(PoisonError::into_inner);
        *failed.get_mut()
    }
}

fn flush_drive(file: &File) -> io::Result<()> {
    let flushed = file.sync_all();
    #[cfg(target_vendor = "apple")]
    let flushed = or_plainly(flushed, file);
    flushed
}

/// `flushed` is what the full flush has said. On macOS a network drive has none.
/// The plain one reaches the server, and that is all that can be done: it is no
/// failure.
#[cfg(target_vendor = "apple")]
fn or_plainly(flushed: io::Result<()>, file: &File) -> io::Result<()> {
    match flushed {
        Err(e) if e.kind() == ErrorKind::Unsupported => {
            Ok(rustix::io::retry_on_intr(|| rustix::fs::fsync(file))?)
        }
        flushed => flushed,
    }
}

impl Disk for RealDisk {
    fn read(&self, path: &str, limit: u64) -> io::Result<Vec<u8>> {
        let file = self.reader(path)?;
        let len = file.metadata()?.len();
        read_whole(file, len, limit)
    }

    fn read_at(&self, path: &str, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        let mut file = self.reader(path)?;
        file.seek(SeekFrom::Start(offset))?;
        let mut bytes = vec![0; len];
        file.read_exact(&mut bytes)?;
        Ok(bytes)
    }

    fn len(&self, path: &str) -> io::Result<u64> {
        Ok(self.reader(path)?.metadata()?.len())
    }

    fn list(&self, dir: &str) -> io::Result<Vec<(String, NodeKind)>> {
        system::list(&self.resolve(dir)?)
    }

    fn create_dir(&self, path: &str) -> io::Result<()> {
        system::create_dir(&self.resolve(path)?, self.is_shared)
    }

    fn create(&self, path: &str, content: &[u8]) -> io::Result<()> {
        let mut file = system::create_file(&self.resolve(path)?, self.is_shared)?;
        file.write_all(content)
    }

    fn write_at(&self, path: &str, offset: u64, bytes: &[u8]) -> io::Result<()> {
        let mut file = self.writer(path)?;
        file.seek(SeekFrom::Start(offset))?;
        file.write_all(bytes)
    }

    fn set_len(&self, path: &str, len: u64) -> io::Result<()> {
        self.writer(path)?.set_len(len)
    }

    fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        let to = self.resolve(to)?;
        system::rename(&self.resolve(from)?, &to)?;
        #[cfg(windows)]
        if to.is_file() {
            // `sync_dir` can do nothing there. Flushing the file should also flush
            // the journal of the file system with the new name. A folder
            // cannot be opened for that.
            FLUSHES.flush(&open_file(&to, true)?)?;
        }
        Ok(())
    }

    fn rename_new(&self, from: &str, to: &str) -> io::Result<()> {
        let [place, new_place] = [self.resolve(from)?, self.resolve(to)?];
        // Where the new name is the root, Linux says only that it is taken.
        system::kind(&place)?;
        self.or_look_first(system::rename_exclusively(&place, &new_place), from, to)
    }

    fn remove_file(&self, path: &str) -> io::Result<()> {
        system::remove_file(&self.resolve(path)?)
    }

    fn sync(&self, path: &str) -> io::Result<()> {
        // Windows flushes only a file opened for writing.
        FLUSHES.flush(&self.writer(path)?)
    }

    #[cfg(unix)]
    fn sync_dir(&self, path: &str) -> io::Result<()> {
        FLUSHES.flush(&system::open_folder(&self.resolve(path)?)?)
    }

    /// Windows cannot flush a directory, see `rename`.
    #[cfg(not(unix))]
    fn sync_dir(&self, path: &str) -> io::Result<()> {
        self.resolve(path).map(drop)
    }

    fn failed_flushes(&self) -> usize {
        FLUSHES.failed()
    }

    fn lock(&self, path: &str) -> io::Result<Lock> {
        match self.create(path, b"") {
            Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
        let file = self.writer(path)?;
        match file.try_lock() {
            Ok(()) => Ok(Lock::new(Locked(file))),
            Err(TryLockError::WouldBlock) => Err(ErrorKind::WouldBlock.into()),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::common::TempDir;

    fn kind<T: std::fmt::Debug>(result: io::Result<T>) -> ErrorKind {
        result.unwrap_err().kind()
    }

    #[test]
    fn without_an_exclusive_rename_nothing_that_is_there_is_replaced() {
        let dir = TempDir::new();
        let disk = RealDisk::new(dir.path());
        disk.create_dir("folder").unwrap();
        for name in ["new", "taken"] {
            disk.create(name, name.as_bytes()).unwrap();
        }
        let unsupported = || Err(ErrorKind::Unsupported.into());
        for to in ["taken", "folder"] {
            let renamed = disk.or_look_first(unsupported(), "new", to);
            assert_eq!(kind(renamed), ErrorKind::AlreadyExists);
        }
        assert_eq!(disk.read("taken", 9).unwrap(), b"taken");
        // Any other answer is the answer.
        let denied = Err(ErrorKind::PermissionDenied.into());
        let renamed = disk.or_look_first(denied, "new", "free");
        assert_eq!(kind(renamed), ErrorKind::PermissionDenied);
        disk.or_look_first(Ok(()), "new", "free").unwrap();
        assert_eq!(disk.read("new", 9).unwrap(), b"new");
        disk.or_look_first(unsupported(), "new", "free").unwrap();
        assert_eq!(disk.read("free", 9).unwrap(), b"new");
        assert_eq!(kind(disk.read("new", 9)), ErrorKind::NotFound);
        // What exFAT and FAT32 answer.
        #[cfg(target_vendor = "apple")]
        assert_eq!(
            io::Error::from(rustix::io::Errno::NOTSUP).kind(),
            ErrorKind::Unsupported
        );
    }

    /// Not the fallback: nothing can come in between.
    #[cfg(any(target_vendor = "apple", target_os = "linux"))]
    #[test]
    fn exclusive_rename_replaces_nothing() {
        let dir = TempDir::new();
        let disk = RealDisk::new(dir.path());
        for name in ["new", "taken"] {
            disk.create(name, name.as_bytes()).unwrap();
        }
        disk.create_dir("d").unwrap();
        let rename = |from, to| {
            system::rename_exclusively(&disk.resolve(from).unwrap(), &disk.resolve(to).unwrap())
        };
        assert_eq!(kind(rename("new", "taken")), ErrorKind::AlreadyExists);
        assert_eq!(disk.read("taken", 9).unwrap(), b"taken");
        rename("new", "free").unwrap();
        assert_eq!(disk.read("free", 9).unwrap(), b"new");
        // Linux gives the same answer for a file system without such a rename.
        let into_itself = rename("d", "d/d");
        assert_eq!(kind(into_itself), ErrorKind::Unsupported);
    }

    /// The file grows while it is read, perhaps without end.
    #[test]
    fn read_stops_after_the_limit() {
        struct More;
        impl Read for More {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                panic!("read on after the limit")
            }
        }
        let growing = io::repeat(b'1').take(5).chain(More);
        assert_eq!(kind(read_whole(growing, 1, 4)), ErrorKind::FileTooLarge);
        // It has grown, but not too much.
        let file = io::repeat(b'1').take(4);
        assert_eq!(read_whole(file, 1, 4).unwrap(), b"1111");
    }

    /// Whatever promises to flush has to wait while the count is held.
    #[test]
    fn every_promised_flush_is_made() {
        let dir = TempDir::new();
        // In an `Arc`: a disk with several owners has to flush as well.
        let disk = Arc::new(RealDisk::new(dir.path()));
        disk.create("f", b"1").unwrap();
        disk.create_dir("d").unwrap();
        let names: &[_] = if cfg!(windows) {
            &["sync", "rename"]
        } else {
            &["sync", "sync_dir", "sync_dir of the root"]
        };
        for name in names {
            let flush = || match *name {
                "sync" => disk.sync("f"),
                "rename" => disk.rename("f", "g"),
                "sync_dir" => disk.sync_dir("d"),
                _ => disk.sync_dir(""),
            };
            std::thread::scope(|threads| {
                let held = FLUSHES.0.write().unwrap();
                let running = threads.spawn(flush);
                std::thread::sleep(std::time::Duration::from_millis(100));
                let is_waiting = !running.is_finished();
                drop(held);
                running.join().unwrap().unwrap();
                assert!(is_waiting, "{name}");
            });
        }
    }

    /// `/dev/null` refuses the full flush, but not as a network drive does, and takes
    /// the plain one. A pipe refuses both. So they tell which one was asked for.
    #[cfg(target_vendor = "apple")]
    #[test]
    fn plain_flush_is_only_for_what_has_no_full_one() {
        let null = File::open("/dev/null").unwrap();
        flush_drive(&null).unwrap_err();
        let failed = Err(ErrorKind::StorageFull.into());
        assert_eq!(kind(or_plainly(failed, &null)), ErrorKind::StorageFull);
        let unsupported = || Err(ErrorKind::Unsupported.into());
        or_plainly(unsupported(), &null).unwrap();
        let (pipe, _writer) = io::pipe().unwrap();
        let pipe = File::from(std::os::fd::OwnedFd::from(pipe));
        let refused = or_plainly(unsupported(), &pipe);
        assert_eq!(kind(refused), ErrorKind::InvalidInput);
        or_plainly(Ok(()), &pipe).unwrap();
    }

    /// As if each had taken the name of a file just after the look at it.
    #[cfg(unix)]
    #[test]
    fn links_and_pipes_are_not_opened() {
        let dir = TempDir::new();
        let names = ["file", "link", "pipe", "folder"];
        let [file, link, pipe, folder] = names.map(|name| dir.path().join(name));
        let places = names.map(|name| RealDisk::new(dir.path()).resolve(name).unwrap());
        std::fs::write(&file, b"1").unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        std::os::unix::fs::symlink(dir.path(), &folder).unwrap();
        let [file, link, pipe, folder] = places;
        for for_writing in [false, true] {
            open_file(&link, for_writing).unwrap_err();
            open_file(&pipe, for_writing).unwrap_err();
            let opened = open_file(&file, for_writing).unwrap();
            let flags = rustix::fs::fcntl_getfl(opened).unwrap();
            assert!(!flags.contains(rustix::fs::OFlags::NONBLOCK));
        }
        assert_eq!(kind(open_file(&pipe, false)), ErrorKind::InvalidInput);
        // The same for a folder that is flushed.
        system::open_folder(&folder).unwrap_err();
        system::open_folder(&pipe).unwrap_err();
    }

    #[cfg(unix)]
    #[test]
    fn no_other_program_gets_what_is_open() {
        let dir = TempDir::new();
        let disk = RealDisk::new(dir.path());
        let [file, root] = ["file", ""].map(|path| disk.resolve(path).unwrap());
        let made = system::create_file(&file, false).unwrap();
        let [reader, writer] = [false, true].map(|write| open_file(&file, write).unwrap());
        let folder = system::open_folder(&root).unwrap();
        for opened in [made, reader, writer, folder] {
            let flags = rustix::io::fcntl_getfd(opened).unwrap();
            assert!(flags.contains(rustix::io::FdFlags::CLOEXEC));
        }
    }

    /// Not every file system tells in the listing what has a name.
    #[cfg(unix)]
    #[test]
    fn file_that_vanishes_while_listed_is_skipped() {
        use rustix::fs::FileType;
        use std::os::fd::AsFd;
        let dir = TempDir::new();
        let disk = RealDisk::new(dir.path());
        disk.create("file", b"").unwrap();
        disk.create_dir("folder").unwrap();
        std::os::unix::fs::symlink("file", dir.path().join("link")).unwrap();
        let folder = File::open(dir.path()).unwrap();
        let kind = |name, told| system::listed_kind(folder.as_fd(), name, told).unwrap();
        assert_eq!(kind(c"gone", FileType::Unknown), None);
        let names = [c"file", c"folder", c"link"];
        let kinds = [NodeKind::File, NodeKind::Directory, NodeKind::Other];
        assert_eq!(
            names.map(|name| kind(name, FileType::Unknown)),
            kinds.map(Some)
        );
        // Otherwise the listing is enough.
        let told = kind(c"gone", FileType::Directory);
        assert_eq!(told, Some(NodeKind::Directory));
    }

    /// Whoever can write in the folder can swap the new one before it gets its rights.
    #[cfg(unix)]
    #[test]
    fn folder_that_was_there_before_gets_no_rights() {
        use rustix::fs::Mode;
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = TempDir::new();
        let disk = RealDisk::new(dir.path());
        for name in ["new", "private", "empty"] {
            disk.create_dir(name).unwrap();
        }
        disk.create("private/f", b"1").unwrap();
        let link = disk.resolve("link").unwrap();
        symlink("empty", dir.path().join("link")).unwrap();
        let mode = Mode::from_raw_mode(0o750);
        let rights = system::Rights {
            at_once: mode,
            then: Some(mode),
        };
        for place in ["new", "private"].map(|name| disk.resolve(name).unwrap()) {
            system::pass_rights_to_folder(&place, rights);
        }
        system::pass_rights_to_folder(&link, rights);
        let modes = ["new", "private", "empty"].map(|name| {
            let found = dir.path().join(name).metadata().unwrap();
            found.permissions().mode() & 0o777
        });
        assert_eq!(modes, [0o750, 0o700, 0o700]);
    }

    /// The folder may be closed to the group of the user.
    #[cfg(unix)]
    #[test]
    fn group_of_the_user_gets_no_more_than_everybody() {
        use rustix::{fs::Mode, io::Errno};
        use system::Rights;
        let modes = [
            (0o664, 0o644),
            (0o660, 0o600),
            (0o2775, 0o2755),
            (0o662, 0o622),
            // Those in the group of the folder now count as everybody.
            (0o646, 0o644),
            (0o700, 0o700),
        ];
        for (mode, at_once) in modes {
            let [mode, at_once] = [mode, at_once].map(Mode::from_raw_mode);
            let rights = |for_new| Rights::from_folder(mode, Err(Errno::NODATA), Err(for_new));
            let then = Some(mode);
            assert_eq!(rights(Errno::NODATA), Rights { at_once, then });
            // If it is not known what the folder gives, nothing is added.
            let then = None;
            assert_eq!(rights(Errno::NOENT), Rights { at_once, then });
        }
    }

    #[cfg(unix)]
    #[test]
    fn group_that_is_refused_leaves_the_narrow_rights() {
        use std::os::unix::fs::MetadataExt;
        let dir = TempDir::new();
        let disk = RealDisk::new(dir.path());
        disk.create("file", b"").unwrap();
        // Only the system can give its own group to a file.
        let place = RealDisk::new("/").resolve("file").unwrap();
        let [at_once, then] = [0o600, 0o664].map(rustix::fs::Mode::from_raw_mode);
        let rights = system::Rights {
            at_once,
            then: Some(then),
        };
        let file = disk.reader("file").unwrap();
        system::pass_rights(&place, &file.into(), rights);
        let [file, root] = [&dir.path().join("file"), Path::new("/")].map(|path| path.metadata());
        let (file, root) = (file.unwrap(), root.unwrap());
        // As root this shows that the group comes first.
        let is_given = file.gid() == root.gid();
        let mode = if is_given { 0o664 } else { 0o644 };
        assert_eq!(file.mode() & 0o777, mode);
    }

    /// A program that is just being started has a copy of every open file, and with
    /// it the lock, until it runs.
    #[test]
    fn lock_ends_although_its_file_is_open_elsewhere() {
        let dir = TempDir::new();
        let path = dir.path().join("l");
        let file = File::create(&path).unwrap();
        let copy = file.try_clone().unwrap();
        file.try_lock().unwrap();
        let again = File::create(&path).unwrap();
        again.try_lock().unwrap_err();
        drop(Locked(file));
        again.try_lock().unwrap();
        drop(copy);
    }

    /// Every failure is in the count that everybody asks for. It goes for the whole
    /// program, so no other test here may ask whether something has failed.
    #[test]
    fn failed_flush_is_in_the_count_of_the_program() {
        let disk = Arc::new(RealDisk::new(""));
        let before = disk.failed_flushes();
        FLUSHES.count(|| Err(ErrorKind::Other.into())).unwrap_err();
        assert_eq!(disk.failed_flushes(), before + 1);
        crate::none_failed_since(&disk, before).unwrap_err();
        // A real one, too.
        #[cfg(unix)]
        {
            let null = File::open("/dev/null").unwrap();
            FLUSHES.flush(&null).unwrap_err();
            assert_eq!(disk.failed_flushes(), before + 2);
        }
    }

    /// A count of its own, because of the test before.
    #[test]
    fn count_waits_for_flushes_that_can_still_fail() {
        let flushes = Flushes::new();
        let (started, has_started) = std::sync::mpsc::channel();
        std::thread::scope(|threads| {
            let running = threads.spawn(|| {
                flushes.count(|| {
                    started.send(()).unwrap();
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    Err(ErrorKind::Other.into())
                })
            });
            has_started.recv().unwrap();
            assert_eq!(flushes.failed(), 1);
            running.join().unwrap().unwrap_err();
        });
    }
}
