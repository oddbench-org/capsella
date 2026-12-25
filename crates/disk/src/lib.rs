//! Writing files without loss: the few operations that the local copy and a
//! storage in a folder need, and what each of them promises.

mod real;
#[cfg(feature = "testing")]
pub mod testing;

#[cfg(test)]
#[path = "../tests/common/mod.rs"]
mod common;

use std::{
    io::{self, ErrorKind},
    sync::Arc,
};

pub use real::RealDisk;

// From oddbench-org/clatra crates/storage/src/disk.rs#L1-L704 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    File,
    Directory,
    /// Symbolic links and everything else the storage never uses.
    Other,
}

/// Exclusive use of a part of the disk, until dropped.
pub struct Lock {
    _held: Box<dyn Send + Sync>,
}

impl Lock {
    pub(crate) fn new(held: impl Send + Sync + 'static) -> Lock {
        Lock {
            _held: Box::new(held),
        }
    }
}

impl std::fmt::Debug for Lock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Lock")
    }
}

/// Files under one root. Paths are relative to it and separated by `/`; the
/// empty path is the root. Names that Windows reserves, as `nul`, are not refused.
///
/// Nothing is sure to survive a power loss before [`Disk::sync`] for the
/// content of a file and [`Disk::sync_dir`] for the names in a directory.
///
/// Who may use a new file or directory on Unix is chosen with [`RealDisk::new`] or
/// [`RealDisk::shared`]. An access list that a folder passes on still applies. On
/// Windows both have the rights that the directory around them passes on.
///
/// On Linux whatever opens a file can answer `WouldBlock` while another program
/// holds a lease on it, as a file server does.
pub trait Disk: Send + Sync {
    /// Whole file; `FileTooLarge` if it is longer than `limit`.
    fn read(&self, path: &str, limit: u64) -> io::Result<Vec<u8>>;
    /// Exactly `len` bytes, otherwise `UnexpectedEof`.
    fn read_at(&self, path: &str, offset: u64, len: usize) -> io::Result<Vec<u8>>;
    fn len(&self, path: &str) -> io::Result<u64>;
    /// Names in a directory. One that is not Unicode is given approximately
    /// and as [`NodeKind::Other`].
    fn list(&self, dir: &str) -> io::Result<Vec<(String, NodeKind)>>;

    /// `AlreadyExists` if there is anything under this name.
    fn create_dir(&self, path: &str) -> io::Result<()>;
    /// Makes a file; `AlreadyExists` if there is anything under this name. Any
    /// other error can leave a part of it.
    fn create(&self, path: &str, content: &[u8]) -> io::Result<()>;
    /// Writes into an existing file.
    fn write_at(&self, path: &str, offset: u64, bytes: &[u8]) -> io::Result<()>;
    fn set_len(&self, path: &str, len: u64) -> io::Result<()>;
    /// Replaces the target atomically. On Windows an error can come from the flush
    /// after that too: then the name has changed.
    fn rename(&self, from: &str, to: &str) -> io::Result<()>;
    /// The same, but `AlreadyExists` if there is anything under the new name.
    /// Where the system or the file system has no such rename, what appears
    /// after a look at the name and before the rename is replaced.
    ///
    /// Where case is ignored, a file's own name in another case counts as taken,
    /// except on APFS and HFS+. [`Disk::rename`] changes it on macOS and Windows; on
    /// Linux it succeeds, but the old name stays.
    fn rename_new(&self, from: &str, to: &str) -> io::Result<()>;
    fn remove_file(&self, path: &str) -> io::Result<()>;
    /// Waits until the content of a file is safe on the drive.
    fn sync(&self, path: &str) -> io::Result<()>;
    /// The same for the names in a directory. Windows has no such flush, so this
    /// does nothing there but look at the path.
    fn sync_dir(&self, path: &str) -> io::Result<()>;

    /// How many flushes of this program have failed so far, on any drive. Such a
    /// failure can take with it what was only written, and on a file system without
    /// a journal names too. The next flush does not tell. So whoever writes asks
    /// before that and after the flush, see [`none_failed_since`]: the one that
    /// failed may have been told to somebody else, or to nobody.
    ///
    /// This waits for the flushes that are running. If one of them hangs, as on a
    /// network drive that is gone, this hangs too, and then every other flush.
    fn failed_flushes(&self) -> usize;

    /// Locks a file made for this, against other programs and this one;
    /// `WouldBlock` if it is locked already, or if there is a lease on it. The end
    /// of the program frees it, the file itself stays.
    ///
    /// On a network drive macOS holds it against other programs only. This one gets
    /// it again, and dropping either of the two frees it; on an SMB drive so does
    /// `read` or `len` of the file. So take it once and leave the file alone.
    fn lock(&self, path: &str) -> io::Result<Lock>;
}

/// One disk can have several owners.
impl<D: Disk + ?Sized> Disk for Arc<D> {
    fn read(&self, path: &str, limit: u64) -> io::Result<Vec<u8>> {
        (**self).read(path, limit)
    }
    fn read_at(&self, path: &str, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        (**self).read_at(path, offset, len)
    }
    fn len(&self, path: &str) -> io::Result<u64> {
        (**self).len(path)
    }
    fn list(&self, dir: &str) -> io::Result<Vec<(String, NodeKind)>> {
        (**self).list(dir)
    }
    fn create_dir(&self, path: &str) -> io::Result<()> {
        (**self).create_dir(path)
    }
    fn create(&self, path: &str, content: &[u8]) -> io::Result<()> {
        (**self).create(path, content)
    }
    fn write_at(&self, path: &str, offset: u64, bytes: &[u8]) -> io::Result<()> {
        (**self).write_at(path, offset, bytes)
    }
    fn set_len(&self, path: &str, len: u64) -> io::Result<()> {
        (**self).set_len(path, len)
    }
    fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        (**self).rename(from, to)
    }
    fn rename_new(&self, from: &str, to: &str) -> io::Result<()> {
        (**self).rename_new(from, to)
    }
    fn remove_file(&self, path: &str) -> io::Result<()> {
        (**self).remove_file(path)
    }
    fn sync(&self, path: &str) -> io::Result<()> {
        (**self).sync(path)
    }
    fn sync_dir(&self, path: &str) -> io::Result<()> {
        (**self).sync_dir(path)
    }
    fn failed_flushes(&self) -> usize {
        (**self).failed_flushes()
    }
    fn lock(&self, path: &str) -> io::Result<Lock> {
        (**self).lock(path)
    }
}

/// Splits a path, refusing one that could leave the tree.
pub(crate) fn components(path: &str) -> io::Result<Vec<&str>> {
    if path.is_empty() {
        return Ok(Vec::new());
    }
    let parts: Vec<_> = path.split('/').collect();
    let is_bad = |p: &&str| matches!(*p, "" | "." | "..") || p.contains(['\\', ':', '\0']);
    if parts.iter().any(is_bad) {
        return Err(io::Error::new(ErrorKind::InvalidInput, "invalid path"));
    }
    Ok(parts)
}

pub(crate) fn too_large() -> io::Error {
    io::Error::new(ErrorKind::FileTooLarge, "file is larger than allowed")
}

/// An error if a flush has failed since [`Disk::failed_flushes`] was
/// `before`. Ask after flushing what was written since then: it can be lost
/// although that flush has succeeded. The drive can be another one, as that of a
/// shared folder, so it is worth trying to write once more.
pub fn none_failed_since(disk: &impl Disk, before: usize) -> io::Result<()> {
    if disk.failed_flushes() != before {
        return Err(io::Error::other(
            "the drive failed to store something meanwhile, so this may be lost too",
        ));
    }
    Ok(())
}
