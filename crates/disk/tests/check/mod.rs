//! What the real disk and the one for tests have to do alike.

use std::io::{self, ErrorKind};

use capsella_disk::{Disk, NodeKind};

// From oddbench-org/clatra crates/storage/src/disk.rs#L1-L704 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0.
pub fn kind<T: std::fmt::Debug>(result: io::Result<T>) -> ErrorKind {
    result.unwrap_err().kind()
}

/// What every disk has to do. Windows answers in another way here and there.
pub fn check(disk: &dyn Disk, is_windows: bool) {
    disk.create_dir("a").unwrap();
    assert_eq!(kind(disk.create_dir("a")), ErrorKind::AlreadyExists);
    assert_eq!(kind(disk.create_dir("x/y")), ErrorKind::NotFound);
    assert_eq!(kind(disk.read("a", 9)), ErrorKind::InvalidInput);
    disk.create("a/f", b"12345").unwrap();
    assert_eq!(kind(disk.create("a/f", b"")), ErrorKind::AlreadyExists);
    assert_eq!(kind(disk.create("x/f", b"")), ErrorKind::NotFound);
    assert_eq!(disk.read("a/f", 5).unwrap(), b"12345");
    assert_eq!(kind(disk.read("a/f", 4)), ErrorKind::FileTooLarge);
    assert_eq!(kind(disk.read("a/g", 4)), ErrorKind::NotFound);
    assert_eq!(disk.read("a/f", 9).unwrap(), b"12345");
    assert_eq!(disk.read_at("a/f", 3, 2).unwrap(), b"45");
    assert_eq!(kind(disk.read_at("a/f", 3, 3)), ErrorKind::UnexpectedEof);
    disk.write_at("a/f", 4, b"67").unwrap();
    assert_eq!(kind(disk.write_at("a/g", 0, b"1")), ErrorKind::NotFound);
    disk.set_len("a/f", 5).unwrap();
    assert_eq!(disk.read("a/f", 9).unwrap(), b"12346");
    assert_eq!(disk.len("a/f").unwrap(), 5);
    disk.create("g", b"old").unwrap();
    disk.sync("a/f").unwrap();
    disk.rename("a/f", "g").unwrap();
    disk.sync_dir("").unwrap();
    assert_eq!(disk.read("g", 9).unwrap(), b"12346");
    let mut root = disk.list("").unwrap();
    root.sort_by(|a, b| a.0.cmp(&b.0));
    let expected = [("a", NodeKind::Directory), ("g", NodeKind::File)];
    assert_eq!(root, expected.map(|(n, k)| (n.to_string(), k)));
    assert_eq!(kind(disk.list("x")), ErrorKind::NotFound);
    let taken_by_folder = if is_windows {
        ErrorKind::PermissionDenied
    } else {
        ErrorKind::IsADirectory
    };
    assert_eq!(kind(disk.rename("g", "a")), taken_by_folder);
    disk.create("a/h", b"12").unwrap();
    assert_eq!(
        kind(disk.rename_new("a/h", "g")),
        ErrorKind::AlreadyExists,
        "nothing is replaced"
    );
    assert_eq!(kind(disk.rename_new("a/h", "a")), ErrorKind::AlreadyExists);
    assert_eq!(kind(disk.rename_new("a/i", "h")), ErrorKind::NotFound);
    disk.rename_new("a/h", "h").unwrap();
    assert_eq!(disk.read("h", 9).unwrap(), b"12");
    assert_eq!(kind(disk.sync("a/h")), ErrorKind::NotFound);
    // Windows has nothing to flush for a folder.
    if !is_windows {
        assert_eq!(kind(disk.sync_dir("x")), ErrorKind::NotFound);
    }
    disk.rename("h", "a/h").unwrap();
    disk.remove_file("a/h").unwrap();
    assert_eq!(kind(disk.lock("x/l")), ErrorKind::NotFound);
    let lock = disk.lock("a/l").unwrap();
    let other = disk.lock("a/m").unwrap();
    assert_eq!(kind(disk.lock("a/l")), ErrorKind::WouldBlock);
    drop(lock);
    let lock = disk.lock("a/l").unwrap();
    assert_eq!(kind(disk.lock("a/l")), ErrorKind::WouldBlock);
    drop((lock, other));
    disk.remove_file("a/l").unwrap();
    disk.remove_file("a/m").unwrap();
    for path in ["..", "../g", "/g", "./g", "a//g", "c:g", "..\\g"] {
        check_refused(disk, path);
    }
}

/// No operation takes this path.
pub fn check_refused(disk: &dyn Disk, path: &str) {
    let results = [
        ("read", disk.read(path, 9).map(drop)),
        ("read_at", disk.read_at(path, 0, 1).map(drop)),
        ("len", disk.len(path).map(drop)),
        ("list", disk.list(path).map(drop)),
        ("create_dir", disk.create_dir(path)),
        ("create", disk.create(path, b"")),
        ("write_at", disk.write_at(path, 0, b"x")),
        ("set_len", disk.set_len(path, 0)),
        ("rename", disk.rename(path, "new")),
        ("rename to", disk.rename("g", path)),
        ("rename_new", disk.rename_new(path, "new")),
        ("rename_new to", disk.rename_new("g", path)),
        ("remove_file", disk.remove_file(path)),
        ("sync", disk.sync(path)),
        ("sync_dir", disk.sync_dir(path)),
        ("lock", disk.lock(path).map(drop)),
    ];
    for (name, result) in results {
        assert_eq!(kind(result), ErrorKind::InvalidInput, "{name} {path}");
    }
}
