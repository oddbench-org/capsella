//! What the disk for tests keeps, what it loses, and how it fails.

use capsella_disk::{
    Disk,
    testing::{Fault, TestDisk},
};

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
