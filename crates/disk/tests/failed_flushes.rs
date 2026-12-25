//! The only test in its program: the count of failed flushes goes for the whole
//! program, and what other tests store meanwhile would be refused.
#![cfg(unix)]

use std::{fs, sync::Arc};

use capsella_disk::{Disk, RealDisk, none_failed_since};

// From oddbench-org/clatra crates/storage/tests/failed_flushes.rs#L13-L32 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0.
/// `/dev/null` cannot be flushed. The count goes for all disks: they can lie
/// on one drive.
#[test]
fn failed_flushes_are_counted() {
    let dir = format!("{}/failed_flushes", env!("CARGO_TARGET_TMPDIR"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir(&dir).unwrap();
    let (disk, devices) = (Arc::new(RealDisk::new(&dir)), RealDisk::new("/dev"));
    disk.create("f", b"1").unwrap();
    disk.sync("f").unwrap();
    disk.sync_dir("").unwrap();
    // There is nothing to flush here.
    disk.sync("missing").unwrap_err();
    disk.sync_dir("missing").unwrap_err();
    assert_eq!(disk.failed_flushes(), 0);
    devices.sync_dir("null").unwrap_err();
    assert_eq!(disk.failed_flushes(), 1);
    devices.sync_dir("null").unwrap_err();
    assert_eq!(disk.failed_flushes(), 2);
    // What was written before one of them may be lost, what comes after is not.
    none_failed_since(&disk, 1).unwrap_err();
    none_failed_since(&disk, 2).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}
