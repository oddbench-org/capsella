// From oddbench-org/clatra crates/storage/src/disk.rs#L1-L704 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0.
//! The disk of the operating system.
//!
//! Others can write in a shared folder too, so a symbolic link is refused in every
//! part of a path below the root. The root itself may be one. On Unix a file that
//! is swapped for a link or a pipe after the look at its name is refused as well.
//!
//! What a swap at that moment can still do, because every path is looked up anew:
//! - a folder on the way becomes a link, and any operation works on what has the
//!   same name in another folder;
//! - the folder itself becomes one, and `list` gives the names in another folder;
//! - on Windows a file becomes one too, and is read or written elsewhere.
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
}

impl RealDisk {
    pub fn new(root: impl Into<PathBuf>) -> RealDisk {
        RealDisk { root: root.into() }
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

/// What is asked of the system. A place is a path, so what is under it can change
/// between the look and the work.
mod system {
    use std::fs::{self, OpenOptions};
    pub use std::fs::{remove_file, rename};

    use super::*;

    pub type Place = PathBuf;

    pub fn find(root: &Path, parts: &[&str]) -> io::Result<Place> {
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

    /// Opens what has this name: a link is an error, and a pipe does not block.
    #[cfg(unix)]
    pub fn open_itself(place: &Path, for_writing: bool) -> io::Result<File> {
        use rustix::fs::{OFlags, fcntl_setfl};
        use std::os::unix::fs::OpenOptionsExt;
        let flags = OFlags::NOFOLLOW | OFlags::NONBLOCK;
        let file = OpenOptions::new()
            .read(!for_writing)
            .write(for_writing)
            .custom_flags(flags.bits().cast_signed())
            .open(place)?;
        // Only the opening must not wait. Some file systems would refuse to read.
        fcntl_setfl(&file, OFlags::empty())?;
        Ok(file)
    }

    /// Windows has a flag for links, but it also switches off what brings the
    /// contents of files that are kept elsewhere, as in a cloud.
    #[cfg(not(unix))]
    pub fn open_itself(place: &Path, for_writing: bool) -> io::Result<File> {
        let mut options = OpenOptions::new();
        options.read(!for_writing).write(for_writing).open(place)
    }

    /// Opens a folder and nothing else; a pipe does not block. Whoever puts one there
    /// must not make a flush fail: that counts against everything that is stored at
    /// the moment.
    #[cfg(unix)]
    pub fn open_folder(place: &Path, may_be_link: bool) -> io::Result<File> {
        use rustix::fs::OFlags;
        use std::os::unix::fs::OpenOptionsExt;
        let mut flags = OFlags::DIRECTORY;
        flags.set(OFlags::NOFOLLOW, !may_be_link);
        OpenOptions::new()
            .read(true)
            .custom_flags(flags.bits().cast_signed())
            .open(place)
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

    pub fn create_dir(place: &Path) -> io::Result<()> {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.recursive(false).create(place)
    }

    pub fn create_file(place: &Path) -> io::Result<File> {
        let mut options = OpenOptions::new();
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.write(true).create_new(true).open(place)
    }

    /// `Unsupported` on exFAT and FAT32 on macOS, and on some network drives.
    #[cfg(any(target_vendor = "apple", target_os = "linux", target_os = "android"))]
    pub fn rename_exclusively(from: &Path, to: &Path) -> io::Result<()> {
        use rustix::{
            fs::{CWD, RenameFlags, renameat_with},
            io::Errno,
        };
        renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE).map_err(|e| match e {
            // Linux says this for a file system that has no such rename, and for a
            // real mistake too: then the other rename says it again.
            Errno::INVAL => ErrorKind::Unsupported.into(),
            e => e.into(),
        })
    }

    /// The standard library has none.
    #[cfg(not(any(target_vendor = "apple", target_os = "linux", target_os = "android")))]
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
        system::create_dir(&self.resolve(path)?)
    }

    fn create(&self, path: &str, content: &[u8]) -> io::Result<()> {
        system::create_file(&self.resolve(path)?)?.write_all(content)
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
        let renamed = system::rename_exclusively(&self.resolve(from)?, &self.resolve(to)?);
        self.or_look_first(renamed, from, to)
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
        // The root may be a link.
        let folder = system::open_folder(&self.resolve(path)?, path.is_empty())?;
        FLUSHES.flush(&folder)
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
        let [new, taken, free] = ["new", "taken", "free"].map(|name| dir.path().join(name));
        std::fs::write(&new, b"new").unwrap();
        std::fs::write(&taken, b"taken").unwrap();
        let renamed = system::rename_exclusively(&new, &taken);
        assert_eq!(kind(renamed), ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&taken).unwrap(), b"taken");
        system::rename_exclusively(&new, &free).unwrap();
        assert_eq!(std::fs::read(&free).unwrap(), b"new");
        // Linux gives the same answer for a file system without such a rename.
        let into_itself = system::rename_exclusively(dir.path(), &dir.path().join("d"));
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
        let [file, link, pipe] = ["file", "link", "pipe"].map(|name| dir.path().join(name));
        std::fs::write(&file, b"1").unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        for for_writing in [false, true] {
            open_file(&link, for_writing).unwrap_err();
            open_file(&pipe, for_writing).unwrap_err();
            let opened = open_file(&file, for_writing).unwrap();
            let flags = rustix::fs::fcntl_getfl(opened).unwrap();
            assert!(!flags.contains(rustix::fs::OFlags::NONBLOCK));
        }
        let read = open_file(&pipe, false);
        assert_eq!(kind(read), ErrorKind::InvalidInput);
        // The same for a folder that is flushed.
        let folder = dir.path().join("folder");
        std::os::unix::fs::symlink(dir.path(), &folder).unwrap();
        system::open_folder(&folder, false).unwrap_err();
        system::open_folder(&folder, true).unwrap();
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
