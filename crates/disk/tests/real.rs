//! What the disk of the operating system promises, seen from outside.

mod common;

use std::{
    io::{self, ErrorKind},
    sync::Arc,
};

use capsella_disk::{Disk, NodeKind, RealDisk};
use common::TempDir;

// From oddbench-org/clatra crates/storage/src/disk.rs#L1-L704 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0.
fn kind<T: std::fmt::Debug>(result: io::Result<T>) -> ErrorKind {
    result.unwrap_err().kind()
}

/// What every disk has to do.
fn check(disk: &dyn Disk) {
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
    let taken_by_folder = if cfg!(windows) {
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
    #[cfg(unix)]
    assert_eq!(kind(disk.sync_dir("x")), ErrorKind::NotFound);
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
fn check_refused(disk: &dyn Disk, path: &str) {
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

#[test]
fn guarantees_hold() {
    let dir = TempDir::new();
    check(&RealDisk::new(dir.path()));
    let shared = TempDir::new();
    check(&Arc::new(RealDisk::new(shared.path())));
}

#[cfg(unix)]
#[test]
fn links_are_not_followed() {
    use std::{fs, os::unix::fs::symlink};
    let (outside, dir) = (TempDir::new(), TempDir::new());
    fs::write(outside.path().join("f"), b"secret").unwrap();
    symlink(outside.path(), dir.path().join("d")).unwrap();
    symlink(outside.path().join("f"), dir.path().join("f")).unwrap();
    let disk = RealDisk::new(dir.path());
    disk.create("g", b"ours").unwrap();
    for path in ["d/f", "d/new", "d", "f"] {
        check_refused(&disk, path);
    }
    disk.remove_file("g").unwrap();
    assert_eq!(fs::read(outside.path().join("f")).unwrap(), b"secret");
    let kinds = disk.list("").unwrap();
    assert!(kinds.iter().all(|(_, k)| *k == NodeKind::Other));
}

/// macOS takes only names in Unicode.
#[cfg(target_os = "linux")]
#[test]
fn name_that_is_not_unicode_is_listed_as_foreign() {
    use std::{ffi::OsStr, fs, os::unix::ffi::OsStrExt};
    let dir = TempDir::new();
    fs::write(dir.path().join(OsStr::from_bytes(b"f\xff")), b"").unwrap();
    let found = RealDisk::new(dir.path()).list("").unwrap();
    assert_eq!(found, [("f\u{fffd}".to_string(), NodeKind::Other)]);
}

/// The user chooses the root, so it may be a link.
#[cfg(unix)]
#[test]
fn root_can_be_a_link() {
    let (dir, links) = (TempDir::new(), TempDir::new());
    let link = links.path().join("root");
    std::os::unix::fs::symlink(dir.path(), &link).unwrap();
    check(&RealDisk::new(link));
}

/// Whoever can write in the folder can swap a file between the look at its name and
/// the opening.
#[cfg(unix)]
#[test]
fn file_swapped_for_a_link_or_a_pipe_is_not_used() {
    use std::{fs, os::unix::fs::symlink, process::Command, sync::mpsc, thread, time::Duration};
    let (outside, dir) = (TempDir::new(), TempDir::new());
    let [secret, file, pipe] = ["secret", "file", "pipe"].map(|name| outside.path().join(name));
    fs::write(&secret, b"secret").unwrap();
    fs::write(&file, b"good").unwrap();
    assert!(
        Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .unwrap()
            .success()
    );
    let (name, next) = (dir.path().join("f"), dir.path().join("next"));

    let disk = RealDisk::new(dir.path());
    let (stop, stopped) = mpsc::channel::<()>();
    let (done, result) = mpsc::channel();
    thread::spawn(move || {
        let mut good = 0;
        while stopped.try_recv() == Err(mpsc::TryRecvError::Empty) {
            if let Ok(content) = disk.read("f", 9) {
                assert_eq!(content, b"good");
                good += 1;
            }
            let _ = disk.write_at("f", 0, b"good");
        }
        done.send(good).unwrap();
    });
    for _ in 0..500 {
        symlink(&secret, &next).unwrap();
        fs::rename(&next, &name).unwrap();
        for other in [&file, &pipe, &file] {
            fs::hard_link(other, &next).unwrap();
            fs::rename(&next, &name).unwrap();
        }
    }
    drop(stop);
    // A pipe would block for ever.
    let good = result.recv_timeout(Duration::from_secs(20)).unwrap();
    assert!(good > 0);
    assert_eq!(fs::read(&secret).unwrap(), b"secret");
}

/// The other program is this test, started once more and then killed.
#[test]
fn lock_is_between_programs_and_ends_with_them() {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    use std::{env, thread::sleep, time::Duration};
    const ROOT: &str = "CAPSELLA_DISK_TEST_LOCK";
    if let Some(root) = env::var_os(ROOT) {
        let _lock = RealDisk::new(root).lock("l").unwrap();
        println!("held");
        return sleep(Duration::from_secs(60));
    }
    let dir = TempDir::new();
    let mut other = Command::new(env::current_exe().unwrap())
        .args(["--exact", "lock_is_between_programs_and_ends_with_them"])
        .arg("--nocapture")
        .env(ROOT, dir.path())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(other.stdout.take().unwrap()).lines();
    assert!(lines.any(|line| line.unwrap().ends_with("held")));
    let disk = RealDisk::new(dir.path());
    let locked = disk.lock("l");
    other.kill().unwrap();
    other.wait().unwrap();
    assert_eq!(kind(locked), ErrorKind::WouldBlock);
    // Windows may take a moment.
    assert!((0..100).any(|_| {
        sleep(Duration::from_millis(20));
        disk.lock("l").is_ok()
    }));
}

/// No umask widens the rights. One that takes more away shows that they are there from
/// the start: a later change of the mode would give them back.
#[cfg(unix)]
#[test]
fn mode_is_600() {
    use std::{env, fs, os::unix::fs::PermissionsExt, process::Command};
    const ROOT: &str = "CAPSELLA_DISK_TEST_MODE";
    if let Some(root) = env::var_os(ROOT) {
        // This test, started once more by a shell with another umask.
        let disk = RealDisk::new(root);
        disk.create_dir("d").unwrap();
        disk.create("f", b"1").unwrap();
        disk.create("next", b"2").unwrap();
        disk.rename("next", "renamed").unwrap();
        drop(disk.lock("l"));
        return;
    }
    for umask in [0, 0o277] {
        let dir = TempDir::new();
        let run = "umask $0 && exec \"$@\"";
        let output = Command::new("sh")
            .args(["-c", run, &format!("{umask:o}")])
            .arg(env::current_exe().unwrap())
            .args(["--exact", "mode_is_600"])
            .env(ROOT, dir.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        for (name, mode) in [("d", 0o700), ("f", 0o600), ("renamed", 0o600), ("l", 0o600)] {
            let found = fs::metadata(dir.path().join(name)).unwrap().permissions();
            let expected = mode & !umask;
            assert_eq!(found.mode() & 0o7777, expected, "{name}, umask {umask:o}");
        }
    }
}
