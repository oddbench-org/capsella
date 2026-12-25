//! What the disk for tests keeps, what it loses, and how it fails.

mod check;
#[cfg(unix)]
mod common;

use std::{
    collections::BTreeSet,
    io::{self, ErrorKind},
    sync::Arc,
};

use capsella_disk::{
    Disk,
    testing::{Fault, TestDisk},
};
use check::{check, kind};

#[test]
fn both_disks_behave_alike() {
    check(&TestDisk::new(), false);
    check(&TestDisk::ignoring_case(), false);
    check(&TestDisk::like_windows(), true);
    check(&Arc::new(TestDisk::new()), false);
}

/// Does the operation with this number and gives the answer as text.
#[cfg(unix)]
fn answer(
    disk: &dyn Disk,
    number: usize,
    [path, to]: [&str; 2],
    at: u64,
    len: usize,
) -> Result<String, ErrorKind> {
    fn text<T: std::fmt::Debug>(result: io::Result<T>) -> Result<String, ErrorKind> {
        let text = result.map(|found| format!("{found:?}"));
        text.map_err(|error| error.kind())
    }
    let bytes = &b"abcdef"[..len];
    match number {
        0 => text(disk.rename(path, to)),
        1 => text(disk.rename_new(path, to)),
        2 => text(disk.remove_file(path)),
        3 => text(disk.read(path, at)),
        4 => text(disk.read_at(path, at, len)),
        5 => text(disk.len(path)),
        6 => text(disk.list(path).map(|mut names| {
            names.sort_by(|a, b| a.0.cmp(&b.0));
            names
        })),
        7 => text(disk.create_dir(path)),
        8 => text(disk.create(path, bytes)),
        9 => text(disk.write_at(path, at, bytes)),
        10 => text(disk.set_len(path, at)),
        11 => text(disk.sync(path)),
        12 => text(disk.sync_dir(path)),
        _ => text(disk.lock(path).map(drop)),
    }
}

/// Also where no caller should get to, as in a path that goes through a file.
#[cfg(unix)]
#[test]
fn both_disks_answer_alike_to_anything() {
    const PATHS: [&str; 10] = [
        "", "a", "b", "a/a", "a/b", "b/a", "a/a/a", "a/a/b", "a/", "a/../b",
    ];
    for seed in 1..=200_u64 {
        let mut random = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut below = |limit: usize| {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            (random >> 16) as usize % limit
        };
        let dir = common::TempDir::new();
        let (real, test) = (capsella_disk::RealDisk::new(dir.path()), TestDisk::new());
        let mut before = Vec::new();
        for _ in 0..60 {
            let (number, at, len) = (below(14), below(9) as u64, below(7));
            let paths = [PATHS[below(PATHS.len())], PATHS[below(PATHS.len())]];
            let [path, to] = paths;
            let is_dir = |path| real.list(path).is_ok();
            let is_wrong = |path| real.sync_dir(path).is_err() && real.sync(path).is_err();
            let is_inside = |a: &str, b: &str| b.is_empty() || a.starts_with(&format!("{b}/"));
            // Each system has an answer of its own to these, or another reason.
            let (is_skipped, is_vague) = match number {
                // In memory no folder takes the place of an empty one.
                0 | 1 => (
                    path.is_empty() || path == to || (is_dir(path) && is_dir(to)),
                    is_inside(to, path)
                        || (number == 0 && is_inside(path, to))
                        || (is_wrong(path) && is_wrong(to)),
                ),
                2 => (false, is_dir(path)),
                _ => (false, false),
            };
            if is_skipped {
                continue;
            }
            let [real, test] =
                [&real as &dyn Disk, &test].map(|disk| answer(disk, number, paths, at, len));
            before.push(format!("{number} {paths:?} {at} {len}: {real:?}"));
            let is_alike = real == test || (is_vague && real.is_err() && test.is_err());
            assert!(is_alike, "{seed}: {before:#?}, but in memory {test:?}");
        }
    }
}

/// Every operation that a fault can hit. Each would work on [`with_files`].
type Change = fn(&TestDisk) -> io::Result<()>;
const CHANGES: [(&str, Change); 10] = [
    ("create", |disk| disk.create("new", b"1234")),
    ("create_dir", |disk| disk.create_dir("new")),
    ("write_at", |disk| disk.write_at("f", 0, b"5678")),
    ("set_len", |disk| disk.set_len("f", 9)),
    ("rename", |disk| disk.rename("f", "g")),
    ("rename_new", |disk| disk.rename_new("f", "new")),
    ("remove_file", |disk| disk.remove_file("f")),
    ("sync", |disk| disk.sync("f")),
    ("sync_dir", |disk| disk.sync_dir("d")),
    ("lock", |disk| disk.lock("l").map(drop)),
];

fn with_files() -> TestDisk {
    fill(TestDisk::new())
}

fn fill(disk: TestDisk) -> TestDisk {
    disk.create_dir("d").unwrap();
    for name in ["f", "g"] {
        disk.create(name, b"1234").unwrap();
    }
    disk
}

#[test]
fn new_faults() {
    let faults = [
        (Fault::NoSpace, ErrorKind::StorageFull),
        (Fault::Denied, ErrorKind::PermissionDenied),
        (Fault::ReadOnly, ErrorKind::ReadOnlyFilesystem),
        (Fault::Once, ErrorKind::Other),
        (Fault::PowerLoss, ErrorKind::Other),
    ];
    for (fault, expected) in faults {
        for (name, change) in CHANGES {
            let disk = with_files();
            disk.fail_after(1, fault);
            disk.create("before", b"").unwrap();
            assert_eq!(kind(change(&disk)), expected, "{fault:?} {name}");
            assert!(!disk.resume(), "it has happened: {fault:?} {name}");
        }
        // One that did not happen is taken back.
        let disk = with_files();
        disk.fail_after(1, fault);
        disk.sync("f").unwrap();
        assert!(disk.resume());
        disk.sync("f").unwrap();
        disk.fail_after(0, fault);
        disk.fail_read_after(0);
        disk.restart(1);
        assert!(!disk.resume(), "a restart does that too: {fault:?}");
    }
}

/// What still fails after the operation that a fault has hit.
#[test]
fn some_faults_last() {
    let work_when_full = ["remove_file", "sync", "sync_dir"];
    for (fault, lasts, work) in [
        (Fault::Once, false, &[][..]),
        (Fault::Denied, false, &[]),
        (Fault::Elsewhere, false, &[]),
        (Fault::NoSpace, true, &work_when_full),
        (Fault::ReadOnly, true, &[]),
    ] {
        for (name, change) in CHANGES {
            let disk = with_files();
            disk.fail_after(0, fault);
            let hit = disk.create("d/x", b"").map_err(|error| error.kind());
            assert_eq!(hit.is_ok(), fault == Fault::Elsewhere);
            // Reading always works.
            assert_eq!(disk.read("f", 9).unwrap(), b"1234");
            let later = change(&disk).map_err(|error| error.kind());
            let fails = lasts && !work.contains(&name);
            let expected = if fails { hit } else { Ok(()) };
            assert_eq!(later, expected, "{fault:?} {name}");
            disk.resume();
            disk.create_dir("room").unwrap();
            // A restart ends it too.
            disk.fail_after(0, fault);
            let _ = disk.create("d/y", b"");
            disk.restart(1);
            disk.create_dir("more room").unwrap();
        }
    }
}

/// Who writes something else has to hear of it.
#[test]
fn failed_flush_is_counted() {
    for fault in [Fault::Once, Fault::NoSpace, Fault::ReadOnly] {
        let disk = with_files();
        disk.fail_after(0, fault);
        disk.sync("f").unwrap_err();
        assert_eq!(disk.failed_flushes(), 1, "{fault:?}");
    }
}

/// It stands for a file that cannot be opened: no flush has failed.
#[test]
fn denied_operation_does_nothing() {
    for (name, change) in CHANGES {
        let disk = with_files();
        let (files, flushes) = (disk.files(), disk.failed_flushes());
        disk.fail_after(0, Fault::Denied);
        change(&disk).unwrap_err();
        assert_eq!(disk.files(), files, "{name}");
        assert_eq!(disk.failed_flushes(), flushes, "{name}");
    }
}

/// `deny` takes away the rights to a path, as `chmod 0` does.
fn check_denied(disk: &dyn Disk, deny: impl Fn(&str)) {
    let denied = |name: &str, result: io::Result<()>| {
        assert_eq!(kind(result), ErrorKind::PermissionDenied, "{name}");
    };
    for folder in ["d", "d/sub", "d/empty"] {
        disk.create_dir(folder).unwrap();
    }
    for file in ["f", "d/f", "d/sub/f"] {
        disk.create(file, b"1234").unwrap();
    }

    deny("d/f");
    denied("read", disk.read("d/f", 9).map(drop));
    denied("read_at", disk.read_at("d/f", 0, 1).map(drop));
    denied("len", disk.len("d/f").map(drop));
    denied("write_at", disk.write_at("d/f", 0, b"5"));
    denied("set_len", disk.set_len("d/f", 1));
    denied("sync", disk.sync("d/f"));
    denied("lock", disk.lock("d/f").map(drop));
    assert_eq!(kind(disk.create("d/f", b"")), ErrorKind::AlreadyExists);
    // Its name belongs to the folder.
    assert_eq!(disk.list("d").unwrap().len(), 3);
    disk.rename("d/f", "d/g").unwrap();
    denied("read", disk.read("d/g", 9).map(drop));
    disk.remove_file("d/g").unwrap();

    deny("d/empty");
    denied("list", disk.list("d/empty").map(drop));
    deny("d");
    denied("list", disk.list("d").map(drop));
    denied("sync_dir", disk.sync_dir("d"));
    // Nor does anybody learn what is there and what is not.
    for path in ["d/sub/f", "d/missing"] {
        denied("read", disk.read(path, 9).map(drop));
        denied("read_at", disk.read_at(path, 0, 1).map(drop));
        denied("len", disk.len(path).map(drop));
        denied("list", disk.list(path).map(drop));
        denied("create_dir", disk.create_dir(path));
        denied("create", disk.create(path, b""));
        denied("write_at", disk.write_at(path, 0, b"5"));
        denied("set_len", disk.set_len(path, 1));
        denied("rename", disk.rename(path, "new"));
        denied("rename to", disk.rename("f", path));
        denied("rename_new", disk.rename_new(path, "new"));
        denied("rename_new to", disk.rename_new("f", path));
        denied("remove_file", disk.remove_file(path));
        denied("sync", disk.sync(path));
        denied("sync_dir", disk.sync_dir(path));
        denied("lock", disk.lock(path).map(drop));
    }
    // It is still a folder, so no file takes its place.
    disk.rename("f", "d").unwrap_err();
    assert_eq!(kind(disk.rename_new("f", "d")), ErrorKind::AlreadyExists);
    disk.remove_file("d").unwrap_err();
    assert_eq!(disk.read("f", 9).unwrap(), b"1234");
    assert_eq!(disk.list("").unwrap().len(), 2);

    deny("");
    denied("list", disk.list("").map(drop));
    denied("sync_dir", disk.sync_dir(""));
    denied("read", disk.read("f", 9).map(drop));
    denied("create", disk.create("new", b""));
}

#[test]
fn denied_folder_is_not_empty() {
    let disk = TestDisk::new();
    check_denied(&disk, |path| disk.deny(path));
    // Whoever looks at the drive sees it all.
    let expected = files(&[("d/sub/f", "1234"), ("f", "1234")]);
    assert_eq!(disk.files(), expected);
    // It stays so after a new start.
    let disk = with_files();
    disk.settle();
    disk.deny("d");
    disk.resume();
    disk.restart(1);
    assert_eq!(kind(disk.list("d")), ErrorKind::PermissionDenied);
    assert_eq!(disk.list("").unwrap().len(), 3);
}

#[cfg(unix)]
#[test]
fn lost_rights_look_the_same_on_the_real_disk() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let dir = common::TempDir::new();
    let set = |path: &str, mode| {
        let mode = fs::Permissions::from_mode(mode);
        fs::set_permissions(dir.path().join(path), mode).unwrap();
    };
    fs::write(dir.path().join("probe"), b"").unwrap();
    set("probe", 0);
    let may_all = fs::read(dir.path().join("probe")).is_ok();
    fs::remove_file(dir.path().join("probe")).unwrap();
    // No mode keeps the administrator out.
    if !may_all {
        let disk = capsella_disk::RealDisk::new(dir.path());
        check_denied(&disk, |path| set(path, 0));
        for path in ["", "d", "d/empty"] {
            set(path, 0o700);
        }
    }
}

/// Paths and contents, as [`TestDisk::files`] gives them.
type Files = Vec<(String, Vec<u8>)>;

fn files(files: &[(&str, &str)]) -> Files {
    let file = |(path, content): &(&str, &str)| (path.to_string(), content.as_bytes().to_vec());
    files.iter().map(file).collect()
}

/// Everything that a power loss can leave of [`with_files`] and `act`.
fn outcomes(act: impl Fn(&TestDisk)) -> BTreeSet<Files> {
    outcomes_on(TestDisk::new, act)
}

fn outcomes_on(new: fn() -> TestDisk, act: impl Fn(&TestDisk)) -> BTreeSet<Files> {
    let after = |seed| {
        let disk = fill(new());
        disk.settle();
        act(&disk);
        disk.restart(seed);
        disk.files()
    };
    (0..2000).map(after).collect()
}

#[test]
fn unsynced_data_is_lost() {
    // The names in a folder, in any order.
    let two = |disk: &TestDisk| {
        disk.remove_file("g").unwrap();
        disk.rename("f", "h").unwrap();
    };
    let possible = [
        files(&[("f", "1234"), ("g", "1234")]),
        files(&[("f", "1234")]),
        files(&[("g", "1234"), ("h", "1234")]),
        files(&[("h", "1234")]),
    ];
    assert_eq!(outcomes(two), possible.clone().into());
    let flushed = outcomes(|disk| {
        two(disk);
        disk.sync_dir("").unwrap();
    });
    assert_eq!(flushed, possible[3..].iter().cloned().collect());

    // Any part of the new content, over the old one or behind it. In place of the
    // rest there can be the old content or anything else.
    let write = |disk: &TestDisk| disk.write_at("f", 2, b"abcd").unwrap();
    let left = outcomes(write).into_iter().map(|files| files[0].1.clone());
    let left: BTreeSet<_> = left.collect();
    let possible: [&[u8]; 8] = [
        b"1234",
        b"12abcd",
        b"12a4",
        b"1234cd",
        b"12ab\0d",
        b"12ab\0\0",
        b"12ab\xff\xff",
        b"12\xff\xff",
    ];
    for possible in possible {
        assert!(left.contains(possible), "{possible:?} is not in {left:?}");
    }
    for left in left {
        let mut parts = left.iter().zip(b"12abcd").zip(b"1234\0\0");
        assert!(parts.all(|((left, new), old)| [*new, *old, 0, 0xff].contains(left)));
        assert!(left.starts_with(b"12") && left.len() <= 6);
    }
    let flushed = outcomes(|disk| {
        write(disk);
        disk.sync("f").unwrap();
    });
    assert_eq!(flushed, [files(&[("f", "12abcd"), ("g", "1234")])].into());
}

/// Each leaves something that is not flushed.
type Unsynced = fn(&TestDisk);
const UNSYNCED: [(&str, Unsynced); 5] = [
    ("write_at", |disk| disk.write_at("f", 0, b"abcd").unwrap()),
    ("set_len", |disk| disk.set_len("f", 1).unwrap()),
    ("create", |disk| disk.create("new", b"").unwrap()),
    ("rename", |disk| disk.rename("f", "g").unwrap()),
    ("remove_file", |disk| disk.remove_file("g").unwrap()),
];

/// While a flush runs, any part is there already, and any part is not.
#[test]
fn power_loss_can_hit_a_flush() {
    for (name, act) in UNSYNCED {
        let during = outcomes(|disk| {
            act(disk);
            disk.fail_after(0, Fault::PowerLoss);
            disk.sync("f").or(disk.sync_dir("")).unwrap_err();
            assert_eq!(disk.failed_flushes(), 0, "the drive has not refused it");
        });
        assert_eq!(during, outcomes(act), "{name}");
    }
}

/// What was only written when a flush failed can be lost or not, whatever is flushed
/// after that. Only the count tells.
#[test]
fn failed_flush_leaves_a_doubt_for_good() {
    for (name, act) in UNSYNCED {
        for fault in [Fault::Once, Fault::Elsewhere] {
            let left = outcomes(|disk| {
                act(disk);
                let before = disk.failed_flushes();
                disk.fail_after(0, fault);
                let hit = disk.sync_dir("d");
                assert_eq!(hit.is_ok(), fault == Fault::Elsewhere);
                assert_eq!(disk.failed_flushes(), before + 1);
                for file in ["f", "g", "new"] {
                    let _ = disk.sync(file);
                }
                disk.sync_dir("").unwrap();
                assert_eq!(disk.failed_flushes(), before + 1);
            });
            assert_eq!(left, outcomes(act), "{name} {fault:?}");
            assert!(left.len() > 1);
        }
        // Only a test can end the doubt.
        let settled = outcomes(|disk| {
            act(disk);
            disk.fail_after(0, Fault::Elsewhere);
            disk.sync_dir("").unwrap();
            disk.settle();
        });
        assert_eq!(settled.len(), 1, "{name}");
    }
}

/// What is done after the failure is safe with the next flush, whatever becomes of
/// what was done before it.
#[test]
fn after_a_failed_flush_new_data_is_safe() {
    let left = outcomes(|disk| {
        disk.set_len("f", 1).unwrap();
        disk.create("new", b"").unwrap();
        disk.fail_after(0, Fault::Once);
        disk.sync("f").unwrap_err();
        disk.write_at("f", 0, b"abcd").unwrap();
        disk.sync("f").unwrap();
        disk.rename("f", "g").unwrap();
        disk.sync_dir("").unwrap();
    });
    let new = files(&[("g", "abcd"), ("new", "")]);
    assert_eq!(left, [new[..1].to_vec(), new].into());
}

/// No disk that ignores case can hold both, whichever change is lost.
#[test]
fn power_loss_leaves_no_name_twice() {
    let left = outcomes_on(TestDisk::ignoring_case, |disk| {
        disk.remove_file("g").unwrap();
        disk.fail_after(0, Fault::Elsewhere);
        disk.create("G", b"new").unwrap();
        disk.sync("G").unwrap();
        disk.sync_dir("").unwrap();
    });
    assert_eq!(left, [files(&[("G", "new"), ("f", "1234")])].into());
    let left = outcomes_on(TestDisk::ignoring_case, |disk| {
        disk.remove_file("g").unwrap();
        disk.create("G", b"new").unwrap();
        disk.fail_after(0, Fault::Elsewhere);
        disk.remove_file("g").unwrap();
        disk.sync_dir("").unwrap();
    });
    assert_eq!(left, [files(&[("f", "1234")])].into());
}

/// Not every file system of Windows lets it take the place of an empty one.
#[test]
fn folder_replaces_nothing() {
    let disk = with_files();
    disk.create_dir("e").unwrap();
    assert_eq!(kind(disk.rename("d", "e")), ErrorKind::IsADirectory);
    assert_eq!(kind(disk.rename("d", "f")), ErrorKind::NotADirectory);
    assert_eq!(disk.list("").unwrap().len(), 4);
}

#[test]
fn where_case_is_ignored_any_case_names_the_file() {
    let acts: [(Unsynced, &[&str]); 5] = [
        (|disk| disk.remove_file("F").unwrap(), &["g"]),
        (|disk| disk.rename("F", "h").unwrap(), &["g", "h"]),
        (|disk| disk.rename("F", "D/h").unwrap(), &["d/h", "g"]),
        (|disk| disk.rename_new("F", "h").unwrap(), &["g", "h"]),
        (|disk| disk.rename_new("F", "D/h").unwrap(), &["d/h", "g"]),
    ];
    for (act, expected) in acts {
        let disk = fill(TestDisk::ignoring_case());
        act(&disk);
        let left = disk.files().into_iter().map(|(path, _)| path);
        assert_eq!(left.collect::<Vec<_>>(), expected);
    }
    // On the usual disk that is another file.
    let disk = with_files();
    disk.create("F", b"").unwrap();
    assert_eq!(disk.read("f", 9).unwrap(), b"1234");
}

/// Whoever needs an order has to make it.
#[test]
fn names_come_in_no_useful_order() {
    let disk = TestDisk::new();
    for name in ["a", "b", "c"] {
        disk.create(name, b"").unwrap();
    }
    let names = disk.list("").unwrap().into_iter().map(|(name, _)| name);
    assert!(!names.is_sorted());
}

/// The lock is on the file, whatever its name, and needs the right to write it.
#[test]
fn lock_is_on_the_file() {
    let disk = TestDisk::ignoring_case();
    let held = disk.lock("l").unwrap();
    assert_eq!(kind(disk.lock("L")), ErrorKind::WouldBlock);
    disk.rename("l", "m").unwrap();
    assert_eq!(kind(disk.lock("m")), ErrorKind::WouldBlock);
    drop(held);
    for fault in [Fault::Once, Fault::Denied, Fault::ReadOnly] {
        disk.fail_after(0, fault);
        disk.lock("m").unwrap_err();
        disk.resume();
    }
    // The full disk has room for a file that is there.
    disk.fail_after(0, Fault::NoSpace);
    disk.create("n", b"").unwrap_err();
    let held = disk.lock("m").unwrap();
    // The end of the program frees it, even if a test still has the value.
    disk.settle();
    disk.restart(1);
    let again = disk.lock("m").unwrap();
    drop(held);
    assert_eq!(kind(disk.lock("m")), ErrorKind::WouldBlock);
    drop(again);
    disk.lock("m").unwrap();
}

/// Between the look at the name and the rename.
#[test]
fn file_that_comes_at_the_last_moment() {
    for (new, is_replaced) in [
        (TestDisk::new as fn() -> TestDisk, false),
        (TestDisk::like_windows, true),
    ] {
        let disk = fill(new());
        disk.arrives_late("new", b"late");
        // Only under that name.
        disk.rename_new("f", "h").unwrap();
        let renamed = disk.rename_new("h", "new").map_err(|error| error.kind());
        if is_replaced {
            assert_eq!(renamed, Ok(()));
            let left = files(&[("g", "1234"), ("new", "1234")]);
            assert_eq!(disk.files(), left);
        } else {
            assert_eq!(renamed, Err(ErrorKind::AlreadyExists));
            let left = files(&[("g", "1234"), ("h", "1234"), ("new", "late")]);
            assert_eq!(disk.files(), left);
        }
        // What was there before that is never replaced.
        let taken = disk.rename_new("new", "g");
        assert_eq!(kind(taken), ErrorKind::AlreadyExists);
    }
}

/// Nothing else flushes a name there.
#[test]
fn names_on_windows_are_flushed_with_their_file() {
    let left = |act: fn(&TestDisk)| outcomes_on(TestDisk::like_windows, act);
    let (f, g) = (("f", "1234"), ("g", "1234"));
    let make = |disk: &TestDisk| {
        disk.create_dir("d/new").unwrap();
        disk.create("d/new/f", b"1").unwrap();
        disk.create("d/new/g", b"").unwrap();
        disk.sync("d/new/f").unwrap();
    };
    // Not those beside it. On another system it is none at all.
    let (new, beside) = (("d/new/f", "1"), ("d/new/g", ""));
    let made = files(&[new, f, g]);
    let expected = [made.clone(), files(&[new, beside, f, g])];
    assert_eq!(left(make), expected.into());
    assert!(outcomes(make).contains(&files(&[f, g])));

    // The way to a file is all its folders, also those that were renamed since.
    let expected = files(&[("d/other/f", "1"), f, g]);
    let renamed = left(|disk| {
        disk.create_dir("d/new").unwrap();
        disk.create("d/new/f", b"1").unwrap();
        disk.sync("d/new/f").unwrap();
        disk.rename("d/new", "d/other").unwrap();
    });
    assert_eq!(renamed, [made, expected.clone()].into());
    let flushed = left(|disk| {
        disk.create_dir("d/new").unwrap();
        disk.create("d/new/f", b"1").unwrap();
        disk.sync("d/new/f").unwrap();
        disk.rename("d/new", "d/other").unwrap();
        disk.sync("d/other/f").unwrap();
    });
    assert_eq!(flushed, [expected].into());

    // A removed one can come back, whatever is flushed.
    let removed = left(|disk| {
        disk.remove_file("g").unwrap();
        disk.sync_dir("").unwrap();
        disk.sync("f").unwrap();
    });
    assert_eq!(removed, [files(&[f, g]), files(&[f])].into());

    // A rename flushes the content and the name.
    for rename in [Disk::rename, Disk::rename_new] {
        let renamed = outcomes_on(TestDisk::like_windows, |disk| {
            disk.write_at("f", 0, b"abcd").unwrap();
            rename(disk, "f", "h").unwrap();
        });
        assert_eq!(renamed, [files(&[g, ("h", "abcd")])].into());
    }
}

/// It answers what a real one there does.
#[test]
fn flush_of_a_folder_on_windows_does_nothing() {
    let disk = TestDisk::like_windows().beside();
    disk.sync_dir("missing").unwrap();
    disk.create("f", b"").unwrap();
    assert_eq!(kind(disk.create("F", b"")), ErrorKind::AlreadyExists);
    // But it is a step that can fail.
    disk.fail_after(1, Fault::Once);
    disk.sync_dir("").unwrap();
    disk.sync_dir("").unwrap_err();
    assert_eq!(disk.failed_flushes(), 0);
}

/// A power loss during a move can leave the file in both folders.
#[test]
fn file_in_two_folders_keeps_its_new_name_on_windows() {
    let moved = |seed| {
        let disk = fill(TestDisk::like_windows());
        disk.settle();
        disk.rename("f", "d/f").unwrap();
        disk.restart(seed);
        disk
    };
    let seed = (0..100).find(|seed| moved(*seed).files().len() == 3);
    for later in 0..100 {
        let disk = moved(seed.unwrap());
        disk.rename("d/f", "d/h").unwrap();
        disk.restart(later);
        assert!(disk.len("d/h").is_ok());
    }
}

/// The file cannot be opened for the flush after the rename.
#[test]
fn denied_file_is_renamed_with_an_error_on_windows() {
    let disk = fill(TestDisk::like_windows());
    disk.deny("f");
    assert_eq!(kind(disk.rename("f", "h")), ErrorKind::PermissionDenied);
    assert_eq!(disk.list("").unwrap().len(), 3);
    assert!(disk.files().iter().any(|(path, _)| path == "h"));
    assert_eq!(disk.failed_flushes(), 0);
}

/// The flush after the rename fails.
#[test]
fn failed_rename_on_windows_can_have_changed_the_name() {
    for (new, fault, is_changed) in [
        (TestDisk::new as fn() -> TestDisk, Fault::Once, false),
        (TestDisk::like_windows, Fault::Once, true),
        (TestDisk::like_windows, Fault::NoSpace, true),
        (TestDisk::like_windows, Fault::ReadOnly, false),
        (TestDisk::like_windows, Fault::Denied, false),
    ] {
        let disk = fill(new());
        disk.settle();
        disk.fail_after(0, fault);
        disk.rename("f", "h").unwrap_err();
        assert_eq!(disk.len("h").is_ok(), is_changed, "{fault:?}");
        assert_eq!(disk.len("f").is_ok(), !is_changed, "{fault:?}");
        assert_eq!(disk.failed_flushes(), usize::from(is_changed), "{fault:?}");
    }
    // Nothing flushes a folder.
    for fault in [Fault::Once, Fault::NoSpace] {
        let disk = fill(TestDisk::like_windows());
        disk.fail_after(0, fault);
        disk.rename("d", "e").unwrap_err();
        assert!(disk.list("d").is_ok() && disk.list("e").is_err());
        assert_eq!(disk.failed_flushes(), 0);
    }
    let left = outcomes_on(TestDisk::like_windows, |disk| {
        disk.fail_after(0, Fault::Once);
        disk.rename("f", "g").unwrap_err();
        disk.sync("g").unwrap();
    });
    let changed = files(&[("g", "1234")]);
    let same = files(&[("f", "1234"), ("g", "1234")]);
    assert_eq!(left, [changed, same].into(), "in doubt for good");
}

/// How a test goes through every step of something: until the fault does not happen.
#[test]
fn every_step_can_be_broken() {
    let mut seen = BTreeSet::new();
    for step in 0.. {
        let disk = with_files();
        disk.settle();
        disk.fail_after(step, Fault::PowerLoss);
        let done = disk
            .create("new", b"5678")
            .and_then(|()| disk.sync("new"))
            .and_then(|()| disk.rename("new", "f"))
            .and_then(|()| disk.sync_dir(""));
        let is_over = disk.resume();
        assert_eq!(done.is_ok(), is_over, "{step}");
        disk.restart(step as u64);
        let left = disk.read("f", 9).unwrap();
        assert!(left == b"5678" || (left == b"1234" && !is_over));
        seen.insert(left);
        if is_over {
            assert_eq!(step, 4);
            break;
        }
    }
    assert_eq!(seen.len(), 2);
}

/// Content is written in part, a length is set. Names change as a whole, and only a
/// power loss leaves open whether they did.
#[test]
fn broken_operation_can_be_half_done() {
    for (fault, is_named) in [
        (Fault::Once, false),
        (Fault::NoSpace, false),
        (Fault::ReadOnly, false),
        (Fault::PowerLoss, true),
    ] {
        let disk = with_files();
        let broken = |change: Change| {
            disk.fail_after(0, fault);
            change(&disk).unwrap_err();
            disk.resume();
        };
        broken(|disk| disk.write_at("f", 0, b"5678"));
        broken(|disk| disk.set_len("g", 3));
        broken(|disk| disk.create("new", b"1234"));
        broken(|disk| disk.create_dir("e"));
        broken(|disk| disk.rename("g", "h"));
        let g = if is_named { "h" } else { "g" };
        let left = files(&[("f", "5634"), (g, "123"), ("new", "12")]);
        assert_eq!(disk.files(), left, "{fault:?}");
        assert_eq!(disk.list("e").is_ok(), is_named, "{fault:?}");
    }
    let left = outcomes(|disk| {
        disk.fail_after(0, Fault::PowerLoss);
        disk.remove_file("g").unwrap_err();
    });
    let same = files(&[("f", "1234"), ("g", "1234")]);
    assert_eq!(left, [same, files(&[("f", "1234")])].into());
}

#[test]
fn wrong_offset_does_not_fill_the_memory() {
    let disk = with_files();
    for offset in [64 << 20, u64::MAX - 1] {
        let written = disk.write_at("f", offset, b"5");
        assert_eq!(kind(written), ErrorKind::FileTooLarge);
        assert_eq!(kind(disk.set_len("f", offset + 1)), ErrorKind::FileTooLarge);
    }
    assert_eq!(disk.len("f").unwrap(), 4);
}

#[test]
fn reading_can_fail_and_is_counted() {
    let disk = with_files();
    disk.fail_read_after(1);
    assert_eq!(disk.len("f").unwrap(), 4);
    assert_eq!(kind(disk.read("f", 9)), ErrorKind::Other);
    // Writing does not count.
    disk.fail_read_after(0);
    disk.write_at("f", 0, b"5").unwrap();
    assert!(disk.resume());
    let before = disk.bytes_read();
    assert_eq!(kind(disk.read("f", 3)), ErrorKind::FileTooLarge);
    assert_eq!(disk.bytes_read(), before);
    assert_eq!(disk.read("f", 4).unwrap(), b"5234");
    assert_eq!(disk.read_at("f", 1, 2).unwrap(), b"23");
    assert_eq!(disk.bytes_read(), before + 6);
}

#[test]
fn power_loss_stops_the_whole_device() {
    let disk = with_files();
    let other = disk.beside();
    disk.fail_after(0, Fault::PowerLoss);
    disk.sync("f").unwrap_err();
    other.create("f", b"").unwrap_err();
    disk.list("").unwrap_err();
    for disk in [&disk, &other] {
        disk.restart(1);
    }
    other.create("f", b"").unwrap();
}

// From oddbench-org/clatra crates/storage/src/testing.rs#L1-L971 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0.
/// What is left of files that were flushed and only written, over many power
/// losses: how often each was whole.
fn left(act: impl Fn(&TestDisk)) -> [usize; 2] {
    let mut whole = [0; 2];
    for seed in 0..64 {
        let disk = TestDisk::new();
        for name in ["flushed", "written"] {
            disk.create(name, b"1234").unwrap();
        }
        disk.sync_dir("").unwrap();
        disk.sync("flushed").unwrap();
        act(&disk);
        disk.restart(seed);
        for (name, whole) in ["flushed", "written"].iter().zip(&mut whole) {
            *whole += usize::from(disk.read(name, 9).unwrap() == b"1234");
        }
    }
    whole
}

#[test]
fn data_is_safe_only_after_a_flush() {
    let [flushed, written] = left(|_| {});
    assert_eq!(flushed, 64);
    assert!(written < 64, "{written}");
    assert_eq!(left(|disk| disk.sync("written").unwrap()), [64, 64]);
    // A flush that failed says nothing, and the next one does not know.
    let left_after = left(|disk| {
        disk.fail_after(0, Fault::Once);
        disk.sync("flushed").unwrap_err();
        disk.sync("written").unwrap();
    });
    assert!(left_after[0] == 64 && left_after[1] < 64, "{left_after:?}");
}

#[test]
fn flush_beside_can_only_do_harm() {
    let [flushed, written] = left(|disk| disk.beside().sync_dir("").unwrap());
    assert!(flushed == 64 && written < 64, "{written}");
    let left_after = left(|disk| {
        let other = disk.beside();
        other.fail_after(0, Fault::Once);
        other.sync_dir("").unwrap_err();
        disk.sync("written").unwrap();
    });
    assert!(left_after[0] == 64 && left_after[1] < 64, "{left_after:?}");
    let left_after = left(|disk| {
        let other = disk.beside();
        let before = disk.failed_flushes();
        other.fail_after(0, Fault::Elsewhere);
        other.sync_dir("").unwrap();
        assert_eq!(disk.failed_flushes(), before + 1);
        disk.sync("written").unwrap();
    });
    assert!(left_after[0] == 64 && left_after[1] < 64, "{left_after:?}");
    // What is written after that is safe with the next flush.
    let left_after = left(|disk| {
        let other = disk.beside();
        other.fail_after(0, Fault::Once);
        other.sync_dir("").unwrap_err();
        disk.write_at("written", 0, b"1234").unwrap();
        disk.sync("written").unwrap();
    });
    assert_eq!(left_after, [64, 64]);
}

#[test]
fn where_case_is_ignored_a_replaced_file_keeps_its_name() {
    let disk = TestDisk::ignoring_case();
    let names = |dir: &str| -> Vec<String> {
        let found = disk.list(dir).unwrap();
        found.into_iter().map(|(name, _)| name).collect()
    };
    disk.create_dir("d").unwrap();
    disk.create_dir("e").unwrap();
    // From beside it and from another folder.
    for from in ["d/new", "e/new"] {
        disk.create("d/ABC", b"old").unwrap();
        disk.create(from, b"new").unwrap();
        disk.rename(from, "d/abc").unwrap();
        assert_eq!(names("d"), ["ABC"]);
        assert_eq!(disk.read("d/abc", 9).unwrap(), b"new");
        disk.remove_file("d/ABC").unwrap();
    }
    // A file that is renamed to its own name gets the case asked for.
    disk.create("d/ABC", b"one").unwrap();
    disk.rename("d/ABC", "d/abc").unwrap();
    assert_eq!(names("d"), ["abc"]);
    assert_eq!(disk.read("d/abc", 9).unwrap(), b"one");
}
