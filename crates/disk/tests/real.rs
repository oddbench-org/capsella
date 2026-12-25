//! What the disk of the operating system promises, seen from outside.

mod check;
mod common;

use std::{io::ErrorKind, sync::Arc};

use capsella_disk::{Disk, RealDisk};
use check::{check, kind};
use common::TempDir;
#[cfg(unix)]
use {capsella_disk::NodeKind, check::check_refused};

// From oddbench-org/clatra crates/storage/src/disk.rs#L1-L704 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0.
#[test]
fn guarantees_hold() {
    let dir = TempDir::new();
    check(&RealDisk::new(dir.path()), cfg!(windows));
    let shared = TempDir::new();
    check(&Arc::new(RealDisk::new(shared.path())), cfg!(windows));
    let for_all = TempDir::new();
    check(&RealDisk::shared(for_all.path()), cfg!(windows));
}

#[test]
fn missing_root_is_not_made() {
    let dir = TempDir::new();
    let root = dir.path().join("gone");
    for disk in [RealDisk::new(&root), RealDisk::shared(&root)] {
        assert_eq!(kind(disk.create_dir("")), ErrorKind::NotFound);
        assert_eq!(kind(disk.create("f", b"1")), ErrorKind::NotFound);
        assert!(!root.exists());
    }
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
    check(&RealDisk::new(link), false);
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
