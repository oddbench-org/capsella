// From oddbench-org/clatra crates/storage/src/disk.rs#L1-L704 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0.
//! The disk of the operating system.

use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, ErrorKind, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        PoisonError, RwLock,
        atomic::{AtomicUsize, Ordering},
    },
};

use crate::{Disk, Lock, NodeKind, components, too_large};

/// A directory of the operating system.
///
/// Whoever can write to the synced folder may put a symbolic link there, so
/// links below the root are not followed. This does not protect against a
/// program on this device that swaps them at the same moment.
#[derive(Clone, Debug)]
pub struct RealDisk {
    root: PathBuf,
}

impl RealDisk {
    pub fn new(root: impl Into<PathBuf>) -> RealDisk {
        RealDisk { root: root.into() }
    }

    fn resolve(&self, path: &str) -> io::Result<PathBuf> {
        let mut full = self.root.clone();
        for part in components(path)? {
            full.push(part);
            match fs::symlink_metadata(&full) {
                Ok(meta) if meta.is_symlink() => {
                    let text = "symbolic link inside the storage";
                    return Err(io::Error::new(ErrorKind::InvalidInput, text));
                }
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(full)
    }

    /// Opens an existing regular file: opening a pipe could block for ever.
    fn open(&self, path: &str, options: &OpenOptions) -> io::Result<File> {
        let full = self.resolve(path)?;
        if !fs::symlink_metadata(&full)?.is_file() {
            return Err(io::Error::new(ErrorKind::InvalidInput, "not a file"));
        }
        options.open(full)
    }

    fn reader(&self, path: &str) -> io::Result<File> {
        self.open(path, OpenOptions::new().read(true))
    }

    fn writer(&self, path: &str) -> io::Result<File> {
        self.open(path, OpenOptions::new().write(true))
    }

    fn create_file(&self, path: &str, content: &[u8], options: &OpenOptions) -> io::Result<()> {
        let full = self.resolve(path)?;
        let mut file = options.open(full)?;
        file.write_all(content)
    }

    /// `renamed` is what an exclusive rename has said.
    fn or_look_first(&self, renamed: io::Result<()>, from: &str, to: &str) -> io::Result<()> {
        match renamed {
            Err(e) if e.kind() == ErrorKind::Unsupported => {}
            renamed => return renamed,
        }
        match fs::symlink_metadata(self.resolve(to)?) {
            Err(e) if e.kind() == ErrorKind::NotFound => self.rename(from, to),
            Err(e) => Err(e),
            Ok(_) => Err(ErrorKind::AlreadyExists.into()),
        }
    }
}

/// A locked file. Closing it is not enough: a program that is just being started
/// has a copy of it for a moment, and the lock would last as long.
struct Locked(File);

impl Drop for Locked {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// Every full flush of this program goes through here. Which drive has failed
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
        let failed = self.0.read().unwrap_or_else(PoisonError::into_inner);
        file.sync_all().inspect_err(|_| {
            failed.fetch_add(1, Ordering::Relaxed);
        })
    }

    fn failed(&self) -> usize {
        let mut failed = self.0.write().unwrap_or_else(PoisonError::into_inner);
        *failed.get_mut()
    }
}

/// `Unsupported` on exFAT and FAT32, among others.
#[cfg(target_vendor = "apple")]
fn rename_exclusively(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    Ok(renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE)?)
}

/// The standard library has none.
#[cfg(not(target_vendor = "apple"))]
fn rename_exclusively(_: &Path, _: &Path) -> io::Result<()> {
    Err(ErrorKind::Unsupported.into())
}

impl Disk for RealDisk {
    fn read(&self, path: &str, limit: u64) -> io::Result<Vec<u8>> {
        let file = self.reader(path)?;
        // Reserved once, so that a large file is not copied while it is read.
        let len = file.metadata()?.len().min(limit);
        let len = usize::try_from(len).map_err(|_| too_large())?;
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
        let mut found = Vec::new();
        for entry in fs::read_dir(self.resolve(dir)?)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            found.push(match entry.file_name().into_string() {
                Ok(name) if kind.is_file() => (name, NodeKind::File),
                Ok(name) if kind.is_dir() => (name, NodeKind::Directory),
                Ok(name) => (name, NodeKind::Other),
                Err(name) => (name.to_string_lossy().into_owned(), NodeKind::Other),
            });
        }
        Ok(found)
    }

    fn create_dir(&self, path: &str) -> io::Result<()> {
        fs::create_dir(self.resolve(path)?)
    }

    fn create(&self, path: &str, content: &[u8]) -> io::Result<()> {
        let mut options = OpenOptions::new();
        self.create_file(path, content, options.write(true).create_new(true))
    }

    // Windows keeps the folder of the state for one user by itself.
    #[cfg(unix)]
    fn create_private_dir(&self, path: &str) -> io::Result<()> {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .mode(0o700)
            .create(self.resolve(path)?)
    }

    #[cfg(unix)]
    fn create_private(&self, path: &str, content: &[u8]) -> io::Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        let mut options = OpenOptions::new();
        let options = options.write(true).create_new(true).mode(0o600);
        self.create_file(path, content, options)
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
        fs::rename(self.resolve(from)?, &to)?;
        if cfg!(windows) && to.is_file() {
            // `sync_dir` can do nothing there. Flushing the file also flushes
            // the journal of the file system with the new name. A folder
            // cannot be opened for that.
            FLUSHES.flush(&OpenOptions::new().write(true).open(to)?)?;
        }
        Ok(())
    }

    fn rename_new(&self, from: &str, to: &str) -> io::Result<()> {
        let renamed = rename_exclusively(&self.resolve(from)?, &self.resolve(to)?);
        self.or_look_first(renamed, from, to)
    }

    fn remove_file(&self, path: &str) -> io::Result<()> {
        fs::remove_file(self.resolve(path)?)
    }

    fn sync(&self, path: &str) -> io::Result<()> {
        // Windows flushes only a file opened for writing.
        FLUSHES.flush(&self.writer(path)?)
    }

    fn sync_dir(&self, path: &str) -> io::Result<()> {
        let full = self.resolve(path)?;
        // Windows cannot flush a directory, see `rename`. A new or removed name
        // may be lost there, but not out of order.
        if cfg!(unix) {
            FLUSHES.flush(&File::open(full)?)?;
        }
        Ok(())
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

    /// Not the count of the program: what other tests store would be refused.
    /// That one has a test in a program of its own, `tests/failed_flushes.rs`.
    #[test]
    fn count_waits_for_flushes_that_can_still_fail() {
        let flushes = Flushes::new();
        std::thread::scope(|threads| {
            let running = flushes.0.read().unwrap();
            let asked = threads.spawn(|| flushes.failed());
            std::thread::sleep(std::time::Duration::from_millis(50));
            running.fetch_add(1, Ordering::Relaxed);
            drop(running);
            assert_eq!(asked.join().unwrap(), 1);
        });
    }
}
