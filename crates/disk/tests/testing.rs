//! What the disk for tests keeps, what it loses, and how it fails.

use std::io::{self, ErrorKind};

use capsella_disk::{
    Disk,
    testing::{Fault, TestDisk},
};

fn kind<T: std::fmt::Debug>(result: io::Result<T>) -> ErrorKind {
    result.unwrap_err().kind()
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
    let disk = TestDisk::new();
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
    assert_eq!(left_after, [64, 0]);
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
    assert_eq!(left_after, [64, 0]);
    let left_after = left(|disk| {
        let other = disk.beside();
        let before = disk.failed_flushes();
        other.fail_after(0, Fault::Elsewhere);
        other.sync_dir("").unwrap();
        assert_eq!(disk.failed_flushes(), before + 1);
        disk.sync("written").unwrap();
    });
    assert_eq!(left_after, [64, 0]);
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
