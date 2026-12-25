// From oddbench-org/clatra crates/storage/src/testing.rs#L1-L971 at 8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1, Apache-2.0.
//! A disk in memory for tests. It keeps what [`Disk`] promises, loses what it does
//! not promise, and fails when it is told to.
//!
//! Where systems differ, it takes the harder case: names reach the drive in any
//! order, a failed flush leaves names in doubt too, and `list` does not sort. Where
//! neither is harder, there is a choice: [`TestDisk::ignoring_case`] and
//! [`TestDisk::like_windows`].
//!
//! What it does not show:
//! - rights of new files, links, and names that are not Unicode;
//! - `WouldBlock` because of a lease, and a lock that a network drive gives twice;
//! - a rename inside one folder that a power loss leaves half done, as on FAT32;
//! - damage beside the bytes that were being written;
//! - that the old content can be read again after a failed flush, without a restart;
//! - a flush that hangs.

use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, ErrorKind},
    sync::{
        Arc, Mutex, MutexGuard, Weak,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use crate::{Disk, Lock, NodeKind, components, too_large};

/// A fault in the program must not fill the memory.
const MAX_LEN: usize = 64 << 20;

/// What happens at the chosen operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// This and every later operation fails until [`TestDisk::restart`].
    PowerLoss,
    /// Only this operation fails. A write is half done then, and
    /// [`Disk::set_len`] is done in full. After a failed [`Disk::sync`] nobody
    /// knows what became of the data written before it, as on Linux: flushing
    /// again reports success although the data may never reach the disk. That
    /// goes for every file of the device: the system may have handed any of it to
    /// the drive by itself. It goes for names too, as on a file system without a
    /// journal.
    Once,
    /// This operation works, but just before it a flush fails somewhere else in
    /// the program. It leaves the same doubt, and only [`Disk::failed_flushes`]
    /// tells.
    Elsewhere,
    /// As [`Fault::Once`], but every later change fails too until
    /// [`TestDisk::resume`], as on a disk that may only be read. Reading works.
    ReadOnly,
    /// As [`Fault::Once`], but the disk stays full until [`TestDisk::resume`]:
    /// only removing, flushing and reading work. A rename needs room too, as on
    /// APFS.
    NoSpace,
    /// Only this operation fails, and nothing of it is done, as without the
    /// right to it. For a right that stays lost there is [`TestDisk::deny`].
    Denied,
}

impl Fault {
    fn error(self) -> io::Error {
        match self {
            Fault::ReadOnly => ErrorKind::ReadOnlyFilesystem.into(),
            Fault::NoSpace => ErrorKind::StorageFull.into(),
            Fault::Denied => ErrorKind::PermissionDenied.into(),
            _ => io::Error::other("injected fault"),
        }
    }
}

/// The end of an operation that this fault has hit.
fn broken(fault: Option<Fault>) -> io::Result<()> {
    fault.map_or(Ok(()), |fault| Err(fault.error()))
}

/// A disk in memory. After a power loss only flushed data and names are sure to
/// be there; of the rest any part can be, in any order.
#[derive(Debug)]
pub struct TestDisk(Mutex<State>);

#[derive(Debug)]
struct State {
    /// The first node is the root.
    nodes: Vec<Node>,
    /// Operations left until the fault.
    fault: Option<(usize, Fault)>,
    /// A fault that goes on.
    lasting: Option<Fault>,
    /// Reads left until one fails.
    read_fault: Option<usize>,
    /// Shared by the disks of one device, as is the next one.
    is_off: Arc<AtomicBool>,
    failed_flushes: Arc<AtomicUsize>,
    /// How many of these this disk has suffered from.
    seen_failures: usize,
    /// By file. Held as long as the [`Lock`] with the other end exists.
    locks: BTreeMap<usize, Weak<()>>,
    /// Names that differ only in the case of ASCII letters are the same, as
    /// on the usual disks of macOS and Windows. A name keeps the case it was
    /// given.
    ignores_case: bool,
    /// See [`TestDisk::like_windows`].
    is_windows: bool,
    /// Appears just before the next [`Disk::rename_new`] to this path.
    late: Option<(String, Vec<u8>)>,
    /// See [`TestDisk::deny`].
    denied: BTreeSet<usize>,
    /// See [`TestDisk::bytes_read`].
    bytes_read: usize,
}

type Names = BTreeMap<String, usize>;

#[derive(Debug)]
enum Node {
    File {
        live: Vec<u8>,
        /// What the drive held before the changes.
        held: Vec<u8>,
        changes: Vec<(Change, Fate)>,
    },
    Dir {
        live: Names,
        held: Names,
        /// Each item is atomic.
        changes: Vec<(Naming, Fate)>,
    },
}

/// Names with their new nodes, or without one if they go.
type Naming = Vec<(String, Option<usize>)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    /// A power loss leaves any part of it.
    Written,
    /// The same, and no flush makes sure of it any more: one has failed.
    Doubtful,
    Flushed,
}

#[derive(Clone, Debug)]
enum Change {
    Write(usize, Vec<u8>),
    SetLen(usize),
}

impl Change {
    fn apply(&self, content: &mut Vec<u8>) {
        match self {
            // Does not even make the file longer.
            Change::Write(_, bytes) if bytes.is_empty() => {}
            Change::Write(offset, bytes) => {
                let end = offset + bytes.len();
                if content.len() < end {
                    content.resize(end, 0);
                }
                content[*offset..end].copy_from_slice(bytes);
            }
            Change::SetLen(len) => content.resize(*len, 0),
        }
    }
}

/// No directory holds two names that are the same, whatever was lost before.
fn apply_names(names: &mut Names, change: &Naming, ignores_case: bool) {
    for (name, node) in change {
        names.retain(|old, _| old != name && !(ignores_case && old.eq_ignore_ascii_case(name)));
        names.extend(node.map(|node| (name.clone(), node)));
    }
}

impl Default for TestDisk {
    fn default() -> TestDisk {
        TestDisk::new()
    }
}

impl TestDisk {
    pub fn new() -> TestDisk {
        TestDisk(Mutex::new(State {
            nodes: vec![Node::dir()],
            fault: None,
            lasting: None,
            read_fault: None,
            is_off: Arc::default(),
            failed_flushes: Arc::default(),
            seen_failures: 0,
            locks: BTreeMap::new(),
            ignores_case: false,
            is_windows: false,
            late: None,
            denied: BTreeSet::new(),
            bytes_read: 0,
        }))
    }

    /// Another disk of the same device and the same program: a power loss stops
    /// both, so restart each. A flush that fails leaves in doubt what was written
    /// to either of them.
    pub fn beside(&self) -> TestDisk {
        let (disk, ours) = (TestDisk::new(), self.state());
        let mut state = disk.state();
        (state.ignores_case, state.is_windows) = (ours.ignores_case, ours.is_windows);
        state.is_off = Arc::clone(&ours.is_off);
        state.failed_flushes = Arc::clone(&ours.failed_flushes);
        drop(state);
        disk
    }

    /// A sync client brings this file in the last moment before
    /// [`Disk::rename_new`] gives something its name. That is a step of its own
    /// for [`TestDisk::fail_after`].
    pub fn arrives_late(&self, path: &str, content: &[u8]) {
        self.state().late = Some((path.into(), content.to_vec()));
    }

    /// A disk that takes names in another case for the same name. A rename
    /// over another file keeps the name that one had. [`Disk::rename_new`] cannot
    /// change only the case, although it can on macOS.
    pub fn ignoring_case() -> TestDisk {
        let disk = TestDisk::new();
        disk.state().ignores_case = true;
        disk
    }

    /// A disk with what the real one does on Windows only. It ignores case, and:
    /// - `sync_dir` does nothing. A flush of a file stores the names on the way to
    ///   it; a name that was only removed can always come back;
    /// - a rename flushes the file, but not a folder. If that flush fails, the name
    ///   has changed;
    /// - `rename_new` replaces what comes at the last moment. So it is also on
    ///   file systems without such a rename, as exFAT.
    ///
    /// What has to work everywhere is tested on this one and on a usual one.
    pub fn like_windows() -> TestDisk {
        let disk = TestDisk::ignoring_case();
        disk.state().is_windows = true;
        disk
    }

    /// Lets `count` changing operations pass and breaks the next one. Flushes and
    /// locks count too, reading does not. Counting up until [`TestDisk::resume`]
    /// finds the fault still waiting breaks every step once.
    pub fn fail_after(&self, count: usize, fault: Fault) {
        self.state().fault = Some((count, fault));
    }

    /// Lets `count` reads succeed and fails the next one.
    pub fn fail_read_after(&self, count: usize) {
        self.state().read_fault = Some(count);
    }

    /// Takes away the rights to this file, or to this folder and everything in
    /// it, for good. A new name does not bring them back: that and removing a
    /// file only need the rights to the folder around it.
    pub fn deny(&self, path: &str) {
        let mut state = self.state();
        let index = state.find(path).expect("only what is there has rights");
        state.denied.insert(index);
    }

    /// How much content of files was given out so far.
    pub fn bytes_read(&self) -> usize {
        self.state().bytes_read
    }

    /// Makes sure of everything so far, also of what is in doubt.
    pub fn settle(&self) {
        for node in &mut self.state().nodes {
            node.fates().for_each(|fate| *fate = Fate::Flushed);
        }
    }

    /// Starts again with everything that was written, as after a crash of the
    /// program alone. Returns whether a fault was still waiting.
    pub fn resume(&self) -> bool {
        let mut state = self.state();
        state.is_off.store(false, Ordering::Relaxed);
        state.lasting = None;
        state.fault.take().is_some() | state.read_fault.take().is_some()
    }

    /// Cuts the power if it is still on and starts again. `seed` decides how
    /// much of the data that was not flushed is left.
    pub fn restart(&self, seed: u64) {
        let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let mut state = self.state();
        (state.fault, state.lasting, state.read_fault) = (None, None, None);
        state.is_off.store(false, Ordering::Relaxed);
        state.locks.clear();
        let ignores_case = state.ignores_case;
        for node in &mut state.nodes {
            node.lose(&mut random, ignores_case);
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        let mut state = self.0.lock().expect("no test panics while holding it");
        let failures = state.failed_flushes.load(Ordering::Relaxed);
        if failures != state.seen_failures {
            state.seen_failures = failures;
            let nodes = state.nodes.iter_mut();
            nodes.for_each(|node| node.decide(Fate::Doubtful));
        }
        state
    }

    fn powered(&self) -> io::Result<MutexGuard<'_, State>> {
        let state = self.state();
        if state.is_off() {
            return Err(io::Error::other("power is off"));
        }
        Ok(state)
    }

    /// Takes the state for a reading operation.
    fn reading(&self) -> io::Result<MutexGuard<'_, State>> {
        let mut state = self.powered()?;
        if let Some(left) = state.read_fault {
            state.read_fault = left.checked_sub(1);
            broken((left == 0).then_some(Fault::Once))?;
        }
        Ok(state)
    }

    /// The content of a file, or a part of it that `choose` takes.
    fn content_of(
        &self,
        path: &str,
        choose: impl FnOnce(&[u8]) -> io::Result<&[u8]>,
    ) -> io::Result<Vec<u8>> {
        let mut state = self.reading()?;
        let content = choose(state.content(state.find(path)?)?)?.to_vec();
        state.bytes_read += content.len();
        Ok(content)
    }

    /// Takes the state for a changing operation, with the fault that hits it.
    fn changing(&self, needs_room: bool) -> io::Result<(MutexGuard<'_, State>, Option<Fault>)> {
        let mut state = self.powered()?;
        let fault = match state.fault.take() {
            Some((0, fault)) => Some(fault),
            waiting => {
                state.fault = waiting.map(|(left, fault)| (left - 1, fault));
                let lasting = state.lasting;
                lasting.filter(|fault| needs_room || *fault == Fault::ReadOnly)
            }
        };
        match fault {
            Some(Fault::ReadOnly | Fault::NoSpace) => state.lasting = fault,
            Some(Fault::PowerLoss) => state.is_off.store(true, Ordering::Relaxed),
            Some(Fault::Denied) => return Err(Fault::Denied.error()),
            Some(Fault::Elsewhere) => {
                state.failed_flushes.fetch_add(1, Ordering::Relaxed);
                drop(state);
                return Ok((self.powered()?, None));
            }
            Some(Fault::Once) | None => {}
        }
        Ok((state, fault))
    }

    /// Changes names in one or two directories. If broken by a power loss, the
    /// change may still have reached the disk; otherwise nothing happens, except on
    /// Windows, where a file is flushed after its rename.
    fn rename_nodes(
        &self,
        needs_room: bool,
        plan: impl Fn(&State) -> io::Result<Vec<(usize, Naming)>>,
    ) -> io::Result<()> {
        let (mut state, fault) = self.changing(needs_room)?;
        let changes = plan(&state)?;
        let mut moved = changes.iter().flat_map(|(_, change)| change);
        let moved = moved.find_map(|(_, node)| *node);
        let flushed = moved.filter(|node| state.is_windows && !state.is_dir(*node));
        let is_flush_broken = matches!(fault, Some(Fault::Once | Fault::NoSpace));
        if fault.is_none() || state.is_off() || (flushed.is_some() && is_flush_broken) {
            for (dir, change) in changes {
                state.change_names(dir, change);
            }
            if let Some(file) = flushed {
                state.content(file)?;
                state.flush(file, fault);
            }
        }
        broken(fault)
    }

    fn change_file(&self, path: &str, change: Change) -> io::Result<()> {
        let (mut state, fault) = self.changing(true)?;
        let index = state.file(path)?;
        let len = match &change {
            Change::Write(at, bytes) => at.saturating_add(bytes.len()),
            Change::SetLen(len) => *len,
        };
        if len > MAX_LEN {
            return Err(too_large());
        }
        let change = match change {
            Change::Write(at, bytes) if fault.is_some() => {
                Change::Write(at, bytes[..bytes.len() / 2].to_vec())
            }
            change => change,
        };
        state.nodes[index].change(change);
        broken(fault)
    }

    fn flush(&self, path: &str, find: fn(&State, &str) -> io::Result<usize>) -> io::Result<()> {
        let (mut state, fault) = self.changing(false)?;
        let index = find(&state, path)?;
        state.flush(index, fault);
        broken(fault)
    }

    /// Everything that was written or named so far, as another program sees
    /// it that looks at every file: its path and content.
    pub fn files(&self) -> Vec<(String, Vec<u8>)> {
        let state = self.state();
        let (mut found, mut next) = (Vec::new(), vec![(String::new(), 0)]);
        while let Some((path, index)) = next.pop() {
            match &state.nodes[index] {
                Node::File { live, .. } => found.push((path, live.clone())),
                Node::Dir { live, .. } => {
                    let start = if index == 0 { path } else { path + "/" };
                    let inside = live
                        .iter()
                        .map(|(name, node)| (start.clone() + name, *node));
                    next.extend(inside);
                }
            }
        }
        found.sort();
        found
    }
}

impl State {
    fn is_off(&self) -> bool {
        self.is_off.load(Ordering::Relaxed)
    }

    fn flush(&mut self, index: usize, fault: Option<Fault>) {
        if fault.is_none() {
            self.nodes[index].decide(Fate::Flushed);
            if self.is_windows {
                self.flush_names_of(index);
            }
        } else if !self.is_off() {
            self.failed_flushes.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Makes sure of the names on the way to this node. A power loss during a move
    /// can have left it in two directories.
    fn flush_names_of(&mut self, node: usize) {
        for dir in 0..self.nodes.len() {
            if !self.nodes[dir].holds(node) {
                continue;
            }
            if let Node::Dir { changes, .. } = &mut self.nodes[dir] {
                let is_name = |change: &Naming| change.iter().any(|(_, new)| *new == Some(node));
                let new = changes.iter_mut().filter(|(change, _)| is_name(change));
                let new = new.filter(|(_, fate)| *fate == Fate::Written);
                new.for_each(|(_, fate)| *fate = Fate::Flushed);
            }
            self.flush_names_of(dir);
        }
    }

    /// The answer where a directory stands in the way of a file.
    fn taken_by_dir(&self) -> io::Error {
        match self.is_windows {
            true => ErrorKind::PermissionDenied.into(),
            false => ErrorKind::IsADirectory.into(),
        }
    }

    fn find(&self, path: &str) -> io::Result<usize> {
        let mut index = 0;
        for part in components(path)? {
            let names = self.names(index)?;
            let next = names.get(&self.key(index, part));
            index = *next.ok_or(ErrorKind::NotFound)?;
        }
        Ok(index)
    }

    /// The name under which the directory holds `name`, which can differ in
    /// case; `name` itself if it holds none.
    fn key(&self, dir: usize, name: &str) -> String {
        let names = self.names(dir).ok().filter(|_| self.ignores_case);
        let mut same = names.into_iter().flat_map(|names| names.keys());
        let found = same.find(|key| key.eq_ignore_ascii_case(name));
        found.map_or_else(|| name.to_string(), String::clone)
    }

    fn is_dir(&self, index: usize) -> bool {
        matches!(self.nodes[index], Node::Dir { .. })
    }

    /// For whatever looks into a directory, also on the way to something else.
    fn names(&self, index: usize) -> io::Result<&Names> {
        match &self.nodes[index] {
            _ if self.denied.contains(&index) => Err(ErrorKind::PermissionDenied.into()),
            Node::Dir { live, .. } => Ok(live),
            Node::File { .. } => Err(ErrorKind::NotADirectory.into()),
        }
    }

    fn file(&self, path: &str) -> io::Result<usize> {
        let index = self.find(path)?;
        self.content(index).map(|_| index)
    }

    fn directory(&self, path: &str) -> io::Result<usize> {
        let index = self.find(path)?;
        self.names(index).map(|_| index)
    }

    /// For whatever opens a file.
    fn content(&self, index: usize) -> io::Result<&Vec<u8>> {
        match &self.nodes[index] {
            _ if self.denied.contains(&index) => Err(ErrorKind::PermissionDenied.into()),
            Node::File { live, .. } => Ok(live),
            Node::Dir { .. } => Err(ErrorKind::InvalidInput.into()),
        }
    }

    /// The directory a path lies in, and the last name.
    fn place(&self, path: &str) -> io::Result<(usize, String)> {
        if components(path)?.is_empty() {
            return Err(ErrorKind::AlreadyExists.into());
        }
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
        Ok((self.directory(dir)?, name.to_string()))
    }

    /// What gets a new name, and what is there under that name already.
    fn renamed(&self, from: &str, to: &str) -> io::Result<(usize, Option<usize>)> {
        let there = match self.find(to) {
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            found => Some(found?),
        };
        let node = self.find(from)?;
        // No directory goes into itself.
        let mut around = to.match_indices('/').map(|(at, _)| self.find(&to[..at]));
        if node == 0 || around.any(|dir| dir.is_ok_and(|dir| dir == node)) {
            return Err(ErrorKind::InvalidInput.into());
        }
        Ok((node, there))
    }

    /// The change that takes this node to another name, in the same directory or not.
    fn moved(
        &self,
        node: usize,
        from: &str,
        (new_dir, new): (usize, String),
    ) -> io::Result<Vec<(usize, Naming)>> {
        let (old_dir, old) = self.place(from)?;
        let (gone, put) = ((old, None), (new, Some(node)));
        if old_dir == new_dir {
            return Ok(vec![(new_dir, vec![gone, put])]);
        }
        Ok(vec![(new_dir, vec![put]), (old_dir, vec![gone])])
    }

    fn add(&mut self, path: &str, node: Node) -> io::Result<()> {
        let (dir, name) = self.place(path)?;
        if self.names(dir)?.contains_key(&self.key(dir, &name)) {
            return Err(ErrorKind::AlreadyExists.into());
        }
        self.nodes.push(node);
        let index = self.nodes.len() - 1;
        self.change_names(dir, vec![(name, Some(index))]);
        Ok(())
    }

    fn change_names(&mut self, dir: usize, change: Naming) {
        if let Node::Dir { live, changes, .. } = &mut self.nodes[dir] {
            apply_names(live, &change, self.ignores_case);
            changes.push((change, Fate::Written));
        }
    }
}

impl Node {
    fn dir() -> Node {
        Node::Dir {
            live: Names::new(),
            held: Names::new(),
            changes: Vec::new(),
        }
    }

    fn file() -> Node {
        Node::File {
            live: Vec::new(),
            held: Vec::new(),
            changes: Vec::new(),
        }
    }

    fn holds(&self, node: usize) -> bool {
        matches!(self, Node::Dir { live, .. } if live.values().any(|inside| *inside == node))
    }

    fn change(&mut self, change: Change) {
        if let Node::File { live, changes, .. } = self {
            change.apply(live);
            changes.push((change, Fate::Written));
        }
    }

    fn fates(&mut self) -> Box<dyn Iterator<Item = &mut Fate> + '_> {
        match self {
            Node::File { changes, .. } => Box::new(changes.iter_mut().map(|(_, fate)| fate)),
            Node::Dir { changes, .. } => Box::new(changes.iter_mut().map(|(_, fate)| fate)),
        }
    }

    /// Decides on what was only written so far.
    fn decide(&mut self, now: Fate) {
        let written = self.fates().filter(|fate| **fate == Fate::Written);
        written.for_each(|fate| *fate = now);
    }

    fn lose(&mut self, random: &mut Random, ignores_case: bool) {
        match self {
            Node::File {
                live,
                held,
                changes,
            } => {
                for (change, fate) in changes.drain(..) {
                    match change {
                        change if fate == Fate::Flushed => change.apply(held),
                        _ if random.below(2) == 0 => {}
                        Change::Write(at, bytes) => {
                            // Parts reach the disk in any order. Where one does
                            // not, there is what was there before, or anything.
                            let part = 1 + random.below(bytes.len().max(1));
                            for (i, bytes) in bytes.chunks(part).enumerate() {
                                let at = at + i * part;
                                if random.below(2) == 0 {
                                    Change::Write(at, bytes.to_vec()).apply(held);
                                } else if random.below(2) == 0 {
                                    let other = vec![[0, 0xff][random.below(2)]; bytes.len()];
                                    Change::Write(at, other).apply(held);
                                }
                            }
                        }
                        change => change.apply(held),
                    }
                }
                live.clone_from(held);
            }
            Node::Dir {
                live,
                held,
                changes,
            } => {
                for (change, fate) in changes.drain(..) {
                    if fate == Fate::Flushed || random.below(2) == 0 {
                        apply_names(held, &change, ignores_case);
                    }
                }
                live.clone_from(held);
            }
        }
    }
}

impl Disk for TestDisk {
    fn lock(&self, path: &str) -> io::Result<Lock> {
        let is_new = self.state().find(path).is_err();
        let (mut state, fault) = self.changing(is_new)?;
        if is_new {
            state.add(path, Node::file())?;
        }
        let file = state.file(path)?;
        broken(fault)?;
        let is_held = |l: &Weak<()>| l.strong_count() > 0;
        if state.locks.get(&file).is_some_and(is_held) {
            return Err(ErrorKind::WouldBlock.into());
        }
        let held = Arc::new(());
        state.locks.insert(file, Arc::downgrade(&held));
        Ok(Lock::new(held))
    }

    fn read(&self, path: &str, limit: u64) -> io::Result<Vec<u8>> {
        self.content_of(path, |content| match content.len() as u64 > limit {
            true => Err(too_large()),
            false => Ok(content),
        })
    }

    fn read_at(&self, path: &str, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        self.content_of(path, |content| {
            if len == 0 {
                return Ok(&[]);
            }
            let rest = usize::try_from(offset).ok().and_then(|o| content.get(o..));
            let found = rest.and_then(|r| r.get(..len));
            Ok(found.ok_or(ErrorKind::UnexpectedEof)?)
        })
    }

    fn len(&self, path: &str) -> io::Result<u64> {
        let state = self.reading()?;
        Ok(state.content(state.find(path)?)?.len() as u64)
    }

    fn list(&self, dir: &str) -> io::Result<Vec<(String, NodeKind)>> {
        let state = self.reading()?;
        let names = state.names(state.find(dir)?)?;
        let kind = |index: &usize| match state.nodes[*index] {
            Node::File { .. } => NodeKind::File,
            Node::Dir { .. } => NodeKind::Directory,
        };
        // Sorted names would hide that a real disk does not sort them.
        let names = names.iter().rev();
        Ok(names.map(|(n, i)| (n.clone(), kind(i))).collect())
    }

    fn create_dir(&self, path: &str) -> io::Result<()> {
        let (mut state, fault) = self.changing(true)?;
        if fault.is_none() || state.is_off() {
            state.add(path, Node::dir())?;
        }
        broken(fault)
    }

    fn create(&self, path: &str, content: &[u8]) -> io::Result<()> {
        let (mut state, fault) = self.changing(true)?;
        state.add(path, Node::file())?;
        let len = if fault.is_some() {
            content.len() / 2
        } else {
            content.len()
        };
        let index = state.find(path)?;
        state.nodes[index].change(Change::Write(0, content[..len].to_vec()));
        broken(fault)
    }

    fn write_at(&self, path: &str, offset: u64, bytes: &[u8]) -> io::Result<()> {
        let offset = usize::try_from(offset).map_err(|_| too_large())?;
        self.change_file(path, Change::Write(offset, bytes.to_vec()))
    }

    fn set_len(&self, path: &str, len: u64) -> io::Result<()> {
        let len = usize::try_from(len).map_err(|_| too_large())?;
        self.change_file(path, Change::SetLen(len))
    }

    fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        self.rename_nodes(true, |state| {
            let (node, there) = state.renamed(from, to)?;
            // Not the node itself under its name in another case.
            let replaced = there.filter(|there| *there != node);
            if replaced.is_some_and(|there| state.is_dir(there)) {
                // Not even an empty one: not every file system of Windows can.
                return Err(state.taken_by_dir());
            }
            if replaced.is_some() && state.is_dir(node) {
                return Err(ErrorKind::NotADirectory.into());
            }
            let (dir, mut name) = state.place(to)?;
            if replaced.is_some() {
                // The name stays in the case it had, as on APFS.
                name = state.key(dir, &name);
            }
            state.moved(node, from, (dir, name))
        })
    }

    fn rename_new(&self, from: &str, to: &str) -> io::Result<()> {
        let is_exclusive = !self.state().is_windows || self.state().find(to).is_ok();
        let late = self.state().late.take_if(|(path, _)| path == to);
        if let Some((path, content)) = late {
            self.create(&path, &content)?;
        }
        if !is_exclusive {
            return self.rename(from, to);
        }
        self.rename_nodes(true, |state| {
            let (node, there) = state.renamed(from, to)?;
            if there.is_some() {
                return Err(ErrorKind::AlreadyExists.into());
            }
            state.moved(node, from, state.place(to)?)
        })
    }

    fn remove_file(&self, path: &str) -> io::Result<()> {
        self.rename_nodes(false, |state| {
            if state.is_dir(state.find(path)?) {
                return Err(state.taken_by_dir());
            }
            let (dir, name) = state.place(path)?;
            Ok(vec![(dir, vec![(name, None)])])
        })
    }

    fn sync(&self, path: &str) -> io::Result<()> {
        self.flush(path, State::file)
    }

    fn sync_dir(&self, path: &str) -> io::Result<()> {
        if self.state().is_windows {
            components(path)?;
            return self.changing(false).and_then(|(_, fault)| broken(fault));
        }
        self.flush(path, State::directory)
    }

    fn failed_flushes(&self) -> usize {
        self.state().seen_failures
    }
}

/// Enough to choose what a crash leaves, the same for the same seed.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 16) % limit as u64) as usize
    }
}
