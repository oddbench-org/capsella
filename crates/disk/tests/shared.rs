//! A folder in which others can write too.
#![cfg(unix)]

mod common;

use std::{
    env,
    fs::{self, Permissions},
    io,
    os::unix::fs::{MetadataExt, PermissionsExt, chown, symlink},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use capsella_disk::{Disk, RealDisk};
use common::TempDir;
#[cfg(target_os = "linux")]
use rustix::fs::XattrFlags;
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

    let disks = [RealDisk::new(dir.path()), RealDisk::shared(dir.path())];
    let right = OPERATIONS.map(|(_, operation)| operation(&disks[0]));
    swap();
    for disk in &disks {
        for (name, operation) in OPERATIONS {
            assert_eq!(operation(disk), "Err(InvalidInput)", "{name}");
        }
    }
    // The second if it became a link after the look at it.
    let refusals = ["Err(InvalidInput)", "Err(NotADirectory)"];
    let is_over = AtomicBool::new(false);
    thread::scope(|threads| {
        for ((name, operation), right) in OPERATIONS.into_iter().zip(&right) {
            let (is_over, disks) = (&is_over, &disks);
            threads.spawn(move || {
                let (mut done, mut refused) = (0, 0);
                let go_on = |_: &_| !is_over.load(Ordering::Relaxed);
                for disk in disks.iter().cycle().take_while(go_on) {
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

/// The rights as `ls` would show them in numbers.
fn mode(path: impl AsRef<Path>) -> String {
    let mode = fs::metadata(path).unwrap().permissions().mode();
    format!("{:o}", mode & 0o7777)
}

/// The umask goes for the whole program, so a shell starts this test once more with
/// another one.
#[test]
fn rights_come_from_the_place() {
    const ROOT: &str = "CAPSELLA_DISK_TEST_RIGHTS";
    /// The mode of a folder, of a new folder in it and of a new file.
    const PLACES: [[&str; 3]; 5] = [
        ["2770", "2770", "660"],
        ["755", "755", "644"],
        ["1777", "1777", "666"],
        // The owner can always work with what is new.
        ["370", "770", "660"],
        ["711", "711", "600"],
    ];
    let fill = |disk: &RealDisk| {
        disk.create_dir("d").unwrap();
        disk.create("f", b"1").unwrap();
        disk.create("next", b"2").unwrap();
        disk.rename("next", "renamed").unwrap();
        // Makes the file, even if the umask lets nobody write.
        drop(disk.lock("l"));
    };
    if let Some(root) = env::var_os(ROOT).map(PathBuf::from) {
        for [place, ..] in PLACES {
            let disk = RealDisk::shared(root.join(place));
            fill(&disk);
            disk.create("d/f", b"3").unwrap();
            // The folder around a file counts, not the root.
            disk.create_dir("other").unwrap();
            let other = root.join(place).join("other");
            fs::set_permissions(other, Permissions::from_mode(0o750)).unwrap();
            disk.create("other/f", b"4").unwrap();
        }
        return fill(&RealDisk::new(root.join("private")));
    }
    for umask in ["022", "000", "277"] {
        let dir = TempDir::new();
        for [place, ..] in PLACES {
            let path = dir.path().join(place);
            fs::create_dir(&path).unwrap();
            let mode = u32::from_str_radix(place, 8).unwrap();
            fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
        }
        fs::create_dir(dir.path().join("private")).unwrap();
        let output = Command::new("sh")
            .args(["-c", "umask $0 && exec \"$@\"", umask])
            .arg(env::current_exe().unwrap())
            .args(["--exact", "rights_come_from_the_place"])
            .env(ROOT, dir.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let check = |place: &str, folder: &str, file: &str, names: &[&str]| {
            let place = dir.path().join(place);
            assert_eq!(mode(place.join("d")), folder, "{place:?}, umask {umask}");
            for name in names {
                assert_eq!(
                    mode(place.join(name)),
                    file,
                    "{place:?} {name}, umask {umask}"
                );
            }
        };
        for [place, folder, file] in PLACES {
            check(place, folder, file, &["f", "renamed", "l", "d/f"]);
            assert_eq!(mode(dir.path().join(place).join("other/f")), "640");
            // Otherwise not each of them can be deleted.
            let path = dir.path().join(place);
            fs::set_permissions(path, Permissions::from_mode(0o700)).unwrap();
        }
        // From these the umask can take something away.
        let [folder, file] = if umask == "277" {
            ["500", "400"]
        } else {
            ["700", "600"]
        };
        check("private", folder, file, &["f", "renamed", "l"]);
    }
}

/// Linux takes the group of the user, if the folder has no set-group-id.
#[test]
fn group_comes_from_the_place() {
    let dir = TempDir::new();
    let group = |path: PathBuf| fs::metadata(path).unwrap().gid();
    let own = group(dir.path().to_path_buf());
    let groups = Command::new("id").arg("-G").output().unwrap().stdout;
    let groups = String::from_utf8(groups).unwrap();
    // Nobody can give a folder to a group that he is not in.
    let mut groups = groups.split_whitespace().map(|id| id.parse().unwrap());
    let Some(other) = groups.find(|id| *id != own) else {
        return;
    };
    chown(dir.path(), None, Some(other)).unwrap();
    let disk = RealDisk::shared(dir.path());
    disk.create_dir("d").unwrap();
    disk.create("f", b"1").unwrap();
    assert_eq!(
        ["d", "f"].map(|name| group(dir.path().join(name))),
        [other; 2]
    );
    // Also if the folder has a list for what is new in it.
    #[cfg(target_os = "linux")]
    {
        let entries = [(1, 7, u32::MAX), (4, 7, u32::MAX), (0x20, 0, u32::MAX)];
        set_list(dir.path(), "system.posix_acl_default", &entries);
        disk.create("listed", b"1").unwrap();
        assert_eq!(group(dir.path().join("listed")), other);
    }
}

/// Gives a folder an access list. Each entry says whose it is, by a number that Linux
/// has for that, then the rights and the user.
#[cfg(target_os = "linux")]
fn set_list(folder: &Path, name: &str, entries: &[(u16, u16, u32)]) {
    let mut list = 2_u32.to_le_bytes().to_vec();
    for (whose, rights, user) in entries {
        list.extend([whose.to_le_bytes(), rights.to_le_bytes()].concat());
        list.extend(user.to_le_bytes());
    }
    rustix::fs::setxattr(folder, name, &list, XattrFlags::empty()).unwrap();
}

/// On Linux a folder can have a list of the rights for what is new in it.
#[cfg(target_os = "linux")]
#[test]
fn list_for_new_files_goes_before_the_mode() {
    let dir = TempDir::new();
    fs::set_permissions(dir.path(), Permissions::from_mode(0o755)).unwrap();
    // The owner, the group and the others.
    let entries = [(1, 7, u32::MAX), (4, 7, u32::MAX), (0x20, 0, u32::MAX)];
    set_list(dir.path(), "system.posix_acl_default", &entries);
    let disk = RealDisk::shared(dir.path());
    disk.create_dir("d").unwrap();
    disk.create("f", b"1").unwrap();
    disk.create("d/f", b"1").unwrap();
    let modes = ["d", "f", "d/f"].map(|name| mode(dir.path().join(name)));
    assert_eq!(modes, ["750", "640", "640"]);
}

/// With an access list the mode shows for the group what anybody in the list may do.
#[cfg(target_os = "linux")]
#[test]
fn group_gets_no_rights_of_others_in_the_list() {
    let dir = TempDir::new();
    // The owner, a user, the group, the most for both of these, and the others.
    let entries = [
        (1, 7, u32::MAX),
        (2, 7, 12345),
        (4, 5, u32::MAX),
        (0x10, 7, u32::MAX),
        (0x20, 5, u32::MAX),
    ];
    set_list(dir.path(), "system.posix_acl_access", &entries);
    assert_eq!(mode(dir.path()), "775");
    let disk = RealDisk::shared(dir.path());
    disk.create_dir("d").unwrap();
    disk.create("f", b"1").unwrap();
    let modes = ["d", "f"].map(|name| mode(dir.path().join(name)));
    assert_eq!(modes, ["755", "644"]);
}
