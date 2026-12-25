//! A folder in which others can write too.
#![cfg(unix)]

mod common;

use std::{
    fs::{self, Permissions},
    io,
    os::unix::fs::{PermissionsExt, symlink},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use capsella_disk::{Disk, RealDisk};
use common::TempDir;
use rustix::fs::{CWD, RenameFlags, renameat_with};

fn text<T: std::fmt::Debug>(result: io::Result<T>) -> String {
    format!("{:?}", result.map_err(|error| error.kind()))
}

/// Each answers something else in the foreign folder, or changes it. In ours none
/// changes anything, so it can be repeated.
type Operation = (&'static str, fn(&dyn Disk) -> String);
const OPERATIONS: [Operation; 16] = [
    ("read", |disk| text(disk.read("d/f", 9))),
    ("read_at", |disk| text(disk.read_at("d/f", 0, 4))),
    ("len", |disk| text(disk.len("d/f"))),
    ("list", |disk| {
        text(disk.list("d").map(|mut found| {
            found.sort_by(|a, b| a.0.cmp(&b.0));
            found
        }))
    }),
    ("create_dir", |disk| text(disk.create_dir("d/folder"))),
    ("create", |disk| text(disk.create("d/new", b""))),
    ("write_at", |disk| text(disk.write_at("d/f", 0, b"ours"))),
    ("set_len", |disk| text(disk.set_len("d/f", 4))),
    ("rename", |disk| text(disk.rename("d/gone", "x"))),
    ("rename to", |disk| text(disk.rename("own", "d/folder"))),
    ("rename_new", |disk| text(disk.rename_new("d/gone", "x"))),
    ("rename_new to", |disk| {
        text(disk.rename_new("own", "d/new"))
    }),
    ("remove_file", |disk| text(disk.remove_file("d/gone"))),
    ("sync", |disk| text(disk.sync("d/new"))),
    ("sync_dir", |disk| text(disk.sync_dir("d/folder"))),
    ("lock", |disk| text(disk.lock("d/l"))),
];

/// Whoever can write in the folder can swap a folder in it for a link at any moment.
#[test]
fn swapped_folder_is_not_entered() {
    let (dir, outside) = (TempDir::new(), TempDir::new());
    let [folder, link] = ["d", "link"].map(|name| dir.path().join(name));
    fs::create_dir_all(folder.join("folder")).unwrap();
    for (name, content) in [("d/f", "ours"), ("d/new", ""), ("d/l", ""), ("own", "")] {
        fs::write(dir.path().join(name), content).unwrap();
    }
    for name in ["f", "gone"] {
        fs::write(outside.path().join(name), "foreign").unwrap();
    }
    symlink(outside.path(), &link).unwrap();
    // At no moment there is nothing under the name.
    let swap = || renameat_with(CWD, &folder, CWD, &link, RenameFlags::EXCHANGE).unwrap();

    let disk = RealDisk::new(dir.path());
    let right = OPERATIONS.map(|(_, operation)| operation(&disk));
    swap();
    for (name, operation) in OPERATIONS {
        assert_eq!(operation(&disk), "Err(InvalidInput)", "{name}");
    }
    // The second if it became a link after the look at it.
    let refusals = ["Err(InvalidInput)", "Err(NotADirectory)"];
    let is_over = AtomicBool::new(false);
    thread::scope(|threads| {
        for ((name, operation), right) in OPERATIONS.into_iter().zip(&right) {
            let (is_over, disk) = (&is_over, &disk);
            threads.spawn(move || {
                let (mut done, mut refused) = (0, 0);
                while !is_over.load(Ordering::Relaxed) {
                    match operation(disk) {
                        answer if answer == *right => done += 1,
                        answer if refusals.contains(&answer.as_str()) => refused += 1,
                        answer => panic!("{name}: {answer}"),
                    }
                }
                assert!(done > 0 && refused > 0, "{name}: {done} {refused}");
            });
        }
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            swap();
        }
        is_over.store(true, Ordering::Relaxed);
    });
    let mut left: Vec<_> = fs::read_dir(outside.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    left.sort();
    assert_eq!(left, ["f", "gone"].map(|name| outside.path().join(name)));
    for path in left {
        assert_eq!(fs::read(path).unwrap(), b"foreign");
    }
}

/// Who may work in a folder need not be allowed to list those above it.
#[test]
fn folder_that_cannot_be_listed_is_passed() {
    let dir = TempDir::new();
    let disk = RealDisk::new(dir.path());
    disk.create_dir("closed").unwrap();
    disk.create_dir("closed/d").unwrap();
    let open_to = |mode| {
        fs::set_permissions(dir.path().join("closed"), Permissions::from_mode(mode)).unwrap();
    };
    open_to(0o300);
    disk.create("closed/d/f", b"1").unwrap();
    assert_eq!(disk.read("closed/d/f", 9).unwrap(), b"1");
    assert_eq!(disk.list("closed/d").unwrap().len(), 1);
    // Otherwise it cannot be deleted.
    open_to(0o700);
}
