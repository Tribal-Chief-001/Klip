//! Sending a folder: what the sender walks, and where the receiver puts each file.
//!
//! The sender never follows a symlink and sends regular files only. The receiver makes one new top folder
//! per send, creates the folders in between one component at a time (never through a symlink, never with `..`),
//! and puts every file in there under the usual rules (a name that is taken gets a number).

use crate::files::sanitize_file_name;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// At most this many files in one folder send, and this many folder levels below the top one.
pub const MAX_FILES: usize = 1000;
pub const MAX_DEPTH: usize = klip_net::file::MAX_FOLDER_DEPTH;
/// A send that has been quiet this long is over: its folder is forgotten (and removed when it is still empty).
const BATCH_IDLE: Duration = Duration::from_secs(3600);

/// Opens the file with this index of a folder send, when its turn comes (a phone hands out file descriptors, not paths).
pub type Opener = std::sync::Arc<dyn Fn(usize) -> io::Result<fs::File> + Send + Sync>;

/// One file of a folder to send: a path on this computer, or an index for an [`Opener`].
#[derive(Clone)]
pub struct FolderEntry {
    pub path: PathBuf,
    /// The file's own (cleaned) name.
    pub name: String,
    /// The folders between the top one and the file (cleaned names).
    pub rel: Vec<String>,
    pub size: u64,
    pub index: usize,
    pub open: Option<Opener>,
}

impl std::fmt::Debug for FolderEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FolderEntry")
            .field("path", &self.path)
            .field("name", &self.name)
            .field("rel", &self.rel)
            .field("size", &self.size)
            .finish()
    }
}

/// A file of a folder that somebody else lists (the Android app, from a document tree).
#[derive(Debug, Clone)]
pub struct ExternalEntry {
    pub rel: Vec<String>,
    pub name: String,
    pub size: u64,
}

/// The same limits as a walk, for a list that did not come from a walk. Names are cleaned here too.
pub fn from_entries(
    top: &str,
    entries: Vec<ExternalEntry>,
    opener: Opener,
) -> Result<Walked, String> {
    if entries.is_empty() {
        return Err("the folder has no files to send".into());
    }
    if entries.len() > MAX_FILES {
        return Err(format!("the folder has more than {MAX_FILES} files"));
    }
    if entries.iter().any(|e| e.rel.len() > MAX_DEPTH) {
        return Err(format!("the folder is deeper than {MAX_DEPTH} levels"));
    }
    let total = entries
        .iter()
        .fold(0u64, |sum, e| sum.saturating_add(e.size));
    let entries = entries
        .into_iter()
        .enumerate()
        .map(|(index, e)| FolderEntry {
            path: PathBuf::new(),
            name: sanitize_file_name(&e.name),
            rel: e.rel.iter().map(|c| sanitize_file_name(c)).collect(),
            size: e.size,
            index,
            open: Some(std::sync::Arc::clone(&opener)),
        })
        .collect();
    Ok(Walked {
        top: sanitize_file_name(top),
        entries,
        total,
        skipped: 0,
    })
}

#[derive(Debug)]
pub struct Walked {
    /// The folder's own name, cleaned.
    pub top: String,
    pub entries: Vec<FolderEntry>,
    pub total: u64,
    /// Symlinks and special files that were left out.
    pub skipped: usize,
}

/// List the regular files under `root` without following any link.
pub fn walk(root: &Path) -> Result<Walked, String> {
    let raw = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut walked = Walked {
        top: sanitize_file_name(&raw),
        entries: Vec::new(),
        total: 0,
        skipped: 0,
    };
    visit(root, &mut Vec::new(), &mut walked)?;
    if walked.entries.is_empty() {
        return Err("the folder has no files to send".into());
    }
    Ok(walked)
}

fn visit(dir: &Path, rel: &mut Vec<String>, out: &mut Walked) -> Result<(), String> {
    let mut children: Vec<_> = fs::read_dir(dir)
        .map_err(|e| format!("cannot read {}: {e}", dir.display()))?
        .flatten()
        .collect();
    children.sort_by_key(|c| c.file_name());
    for child in children {
        let path = child.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            out.skipped += 1;
            continue;
        };
        let kind = meta.file_type();
        if kind.is_symlink() {
            out.skipped += 1;
        } else if kind.is_dir() {
            if rel.len() + 1 > MAX_DEPTH {
                return Err(format!("the folder is deeper than {MAX_DEPTH} levels"));
            }
            rel.push(sanitize_file_name(&child.file_name().to_string_lossy()));
            visit(&path, rel, out)?;
            rel.pop();
        } else if kind.is_file() {
            if out.entries.len() >= MAX_FILES {
                return Err(format!("the folder has more than {MAX_FILES} files"));
            }
            out.total = out.total.saturating_add(meta.len());
            let index = out.entries.len();
            out.entries.push(FolderEntry {
                name: sanitize_file_name(&child.file_name().to_string_lossy()),
                path,
                rel: rel.clone(),
                size: meta.len(),
                index,
                open: None,
            });
        } else {
            out.skipped += 1;
        }
    }
    Ok(())
}

/// The folder inside `top` that a file with this `rel` goes to, creating it one component at a time. A name that
/// already exists must be a plain folder: a file or a symlink there is refused, so nothing is ever created
/// through a link.
pub fn place_in_folder(top: &Path, rel: &[String]) -> io::Result<PathBuf> {
    if fs::symlink_metadata(top)?.file_type().is_symlink() {
        return Err(io::Error::other("a link is where the top folder should be"));
    }
    let mut dir = top.to_path_buf();
    for part in rel {
        dir.push(sanitize_file_name(part));
        match fs::symlink_metadata(&dir) {
            Ok(m) if m.is_dir() => {}
            Ok(_) => {
                return Err(io::Error::other(
                    "a file or a link is where the folder should be",
                ))
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => fs::create_dir(&dir)?,
            Err(e) => return Err(e),
        }
    }
    Ok(dir)
}

struct Batch {
    dir: PathBuf,
    last_used: Instant,
    /// Files of this send being received right now: a folder in use is never cleaned up.
    active: usize,
}

type BatchKey = (Vec<u8>, [u8; 16]);

const MAX_BATCHES: usize = 256;

/// The receiver's memory of folder sends: `(device, batch id)` to the new top folder made for it.
#[derive(Default)]
pub struct BatchBook {
    batches: Mutex<HashMap<BatchKey, Batch>>,
}

impl BatchBook {
    pub fn dir(
        &self,
        device: &[u8],
        batch: [u8; 16],
        top: &str,
        base: &Path,
    ) -> io::Result<PathBuf> {
        self.dir_at(Instant::now(), device, batch, top, base)
    }

    pub fn dir_at(
        &self,
        now: Instant,
        device: &[u8],
        batch: [u8; 16],
        top: &str,
        base: &Path,
    ) -> io::Result<PathBuf> {
        let mut map = self.batches.lock().unwrap_or_else(|e| e.into_inner());
        map.retain(|_, b| {
            let idle = b.active == 0 && now.saturating_duration_since(b.last_used) > BATCH_IDLE;
            if idle {
                prune_empty(&b.dir); // only removes what is empty
            }
            !idle
        });
        let key = (device.to_vec(), batch);
        if let Some(b) = map.get_mut(&key) {
            // Whoever moves received files away may have removed the emptied folder since the last file.
            match fs::symlink_metadata(&b.dir) {
                Ok(m) if m.file_type().is_dir() => {}
                Ok(_) => {
                    return Err(io::Error::other(
                        "a file or a link is where the folder should be",
                    ))
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => fs::create_dir_all(&b.dir)?,
                Err(e) => return Err(e),
            }
            b.last_used = now;
            b.active += 1;
            return Ok(b.dir.clone());
        }
        if map.len() >= MAX_BATCHES {
            return Err(io::Error::other("too many folder transfers are active"));
        }
        let dir = new_top_folder(base, &sanitize_file_name(top))?;
        map.insert(
            key,
            Batch {
                dir: dir.clone(),
                last_used: now,
                active: 1,
            },
        );
        Ok(dir)
    }

    /// A file of this send was received: the send is quiet again from now on.
    pub fn finished(&self, device: &[u8], batch: [u8; 16]) {
        self.finished_at(Instant::now(), device, batch);
    }

    pub fn finished_at(&self, now: Instant, device: &[u8], batch: [u8; 16]) {
        if let Some(b) = self
            .batches
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_mut(&(device.to_vec(), batch))
        {
            b.active = b.active.saturating_sub(1);
            b.last_used = now;
        }
    }

    /// A file of this send failed. The folders made for it that are still empty (it never got a file) are taken
    /// away, and when that was the whole top folder the send is forgotten.
    pub fn failed(&self, device: &[u8], batch: [u8; 16]) {
        let mut map = self.batches.lock().unwrap_or_else(|e| e.into_inner());
        let key = (device.to_vec(), batch);
        if let Some(b) = map.get_mut(&key) {
            b.active = b.active.saturating_sub(1);
            if b.active == 0 {
                prune_empty(&b.dir);
                if !b.dir.exists() {
                    map.remove(&key);
                }
            }
        }
    }
}

/// Remove `dir` and every folder under it that holds no file at all, deepest first. Files and symlinks are never touched.
fn prune_empty(dir: &Path) {
    if !fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_dir()) {
        return;
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                prune_empty(&e.path());
            }
        }
    }
    let _ = fs::remove_dir(dir); // fails while anything is left inside
}

/// `base/name`, or `base/name (2)`, ... made with `create_dir` so two sends can never share one.
fn new_top_folder(base: &Path, name: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(base)?;
    for n in 1..=10_000u32 {
        let candidate = if n == 1 {
            name.to_string()
        } else {
            format!("{name} ({n})")
        };
        let dir = base.join(candidate);
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "too many folders with that name",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("klip-folders-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(path: &Path, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn a_folder_is_walked_with_its_structure_sizes_and_a_clean_top_name() {
        let root = temp("walk1").join("Holiday 2026");
        put(&root.join("a.txt"), b"12345");
        put(&root.join("Day 1/raw/b.cr2"), &[0u8; 100]);
        put(&root.join("Day 1/c.jpg"), &[1u8; 10]);
        let w = walk(&root).unwrap();
        assert_eq!(w.top, "Holiday 2026");
        assert_eq!(w.total, 115);
        assert_eq!(w.skipped, 0);
        let mut seen: Vec<(Vec<String>, u64)> =
            w.entries.iter().map(|e| (e.rel.clone(), e.size)).collect();
        seen.sort();
        assert_eq!(
            seen,
            vec![
                (vec![], 5),
                (vec!["Day 1".to_string()], 10),
                (vec!["Day 1".to_string(), "raw".to_string()], 100),
            ]
        );
        assert!(w
            .entries
            .iter()
            .all(|e| e.path.is_file() && e.path.starts_with(&root)));
    }

    fn ext(rel: &[&str], name: &str, size: u64) -> ExternalEntry {
        ExternalEntry {
            rel: rel.iter().map(|s| s.to_string()).collect(),
            name: name.to_string(),
            size,
        }
    }

    fn no_opener() -> Opener {
        std::sync::Arc::new(|_| Err(io::Error::other("not called")))
    }

    #[test]
    fn a_list_from_outside_becomes_a_folder_job_with_clean_names_and_a_total() {
        let w = from_entries(
            "Trip: 2026",
            vec![ext(&[], "a.txt", 5), ext(&["Day 1", "CON"], "b:c.jpg", 100)],
            no_opener(),
        )
        .unwrap();
        assert_eq!(w.top, "Trip_ 2026");
        assert_eq!(w.total, 105);
        assert_eq!(w.entries.len(), 2);
        assert_eq!(w.entries[1].name, "b_c.jpg");
        assert_eq!(
            w.entries[1].rel,
            vec!["Day 1".to_string(), "_CON".to_string()]
        );
        assert_eq!((w.entries[0].index, w.entries[1].index), (0, 1));
        assert!(w.entries.iter().all(|e| e.open.is_some()));
    }

    #[test]
    fn sizes_a_provider_makes_up_cannot_overflow_the_total() {
        let w = from_entries(
            "T",
            vec![
                ext(&[], "a", u64::MAX),
                ext(&[], "b", u64::MAX),
                ext(&[], "c", 7),
            ],
            no_opener(),
        )
        .unwrap();
        assert_eq!(
            w.total,
            u64::MAX,
            "the sum saturates instead of overflowing (release builds abort on overflow)"
        );
    }

    #[test]
    fn a_list_from_outside_obeys_the_same_limits_as_a_walk() {
        assert!(from_entries("T", vec![], no_opener())
            .unwrap_err()
            .contains("no files"));
        let many: Vec<_> = (0..=MAX_FILES)
            .map(|i| ext(&[], &format!("f{i}"), 1))
            .collect();
        assert!(from_entries("T", many, no_opener())
            .unwrap_err()
            .contains("1000"));
        let deep: Vec<String> = (0..=MAX_DEPTH).map(|i| format!("d{i}")).collect();
        let deep: Vec<&str> = deep.iter().map(String::as_str).collect();
        assert!(from_entries("T", vec![ext(&deep, "x", 1)], no_opener())
            .unwrap_err()
            .contains("16"));
        assert!(from_entries("T", vec![ext(&deep[..MAX_DEPTH], "x", 1)], no_opener()).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_loops_and_special_files_are_skipped_and_counted() {
        let root = temp("walk2").join("f");
        put(&root.join("real.txt"), b"x");
        std::os::unix::fs::symlink(root.join("real.txt"), root.join("link.txt")).unwrap();
        std::os::unix::fs::symlink(&root, root.join("loop")).unwrap();
        std::os::unix::fs::symlink("/etc", root.join("etc")).unwrap();
        let fifo = std::ffi::CString::new(root.join("pipe").to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
        let w = walk(&root).unwrap();
        assert_eq!(w.entries.len(), 1);
        assert_eq!(
            w.skipped, 4,
            "two links to files and folders, a loop, a fifo"
        );
    }

    #[test]
    fn limits_and_empty_folders_are_refused_with_a_reason() {
        let root = temp("walk3");
        assert!(walk(&root).unwrap_err().contains("no files"));
        for i in 0..=MAX_FILES {
            put(&root.join(format!("f{i}")), b"x");
        }
        assert!(walk(&root).unwrap_err().contains("1000"));
        let deep = temp("walk4");
        let mut p = deep.clone();
        for i in 0..=MAX_DEPTH {
            p = p.join(format!("d{i}"));
        }
        put(&p.join("x"), b"x");
        assert!(walk(&deep).unwrap_err().contains("16"));
        let ok = temp("walk5");
        let mut p = ok.clone();
        for i in 0..MAX_DEPTH {
            p = p.join(format!("d{i}"));
        }
        put(&p.join("x"), b"x");
        assert_eq!(
            walk(&ok).unwrap().entries.len(),
            1,
            "exactly 16 levels is allowed"
        );
    }

    // Names with ':' or '*' (or a folder called CON) cannot exist on Windows: only a Unix sender can have them.
    #[cfg(unix)]
    #[test]
    fn hostile_and_reserved_names_are_cleaned_per_component() {
        let root = temp("walk6b").join("Holiday: 2026");
        put(&root.join("a.txt"), b"x");
        assert_eq!(walk(&root).unwrap().top, "Holiday_ 2026");
        hostile_names_part_two();
    }

    #[cfg(unix)]
    fn hostile_names_part_two() {
        let root = temp("walk6");
        put(&root.join("CON/a:b/x*.txt"), b"x");
        let w = walk(&root).unwrap();
        assert_eq!(
            w.entries[0].rel,
            vec!["_CON".to_string(), "a_b".to_string()]
        );
    }

    #[test]
    fn folders_are_created_one_component_at_a_time_inside_the_top_folder() {
        let top = temp("place1");
        let dir = place_in_folder(&top, &["Day 1".into(), "raw".into()]).unwrap();
        assert_eq!(dir, top.join("Day 1").join("raw"));
        assert!(dir.is_dir());
        assert_eq!(place_in_folder(&top, &[]).unwrap(), top);
        // The same place again is fine (several files go to it).
        assert_eq!(
            place_in_folder(&top, &["Day 1".into(), "raw".into()]).unwrap(),
            dir
        );
        // Dots and slashes cannot climb out.
        let sneaky = place_in_folder(&top, &["..".into(), "x/../../y".into()]).unwrap();
        assert!(sneaky.starts_with(&top), "{sneaky:?}");
    }

    #[test]
    fn a_file_or_a_symlink_where_a_folder_should_be_is_refused() {
        let top = temp("place2");
        put(&top.join("taken"), b"i am a file");
        assert!(place_in_folder(&top, &["taken".into()]).is_err());
        #[cfg(unix)]
        {
            let outside = temp("place2-outside");
            std::os::unix::fs::symlink(&outside, top.join("link")).unwrap();
            assert!(place_in_folder(&top, &["link".into(), "inner".into()]).is_err());
            assert!(
                !outside.join("inner").exists(),
                "nothing was created through the link"
            );
        }
    }

    #[test]
    fn one_new_top_folder_per_send_and_never_a_shared_one_between_devices() {
        let base = temp("batch1");
        let book = BatchBook::default();
        let now = Instant::now();
        let a1 = book.dir_at(now, b"Pad", [1; 16], "Trip", &base).unwrap();
        let a2 = book.dir_at(now, b"Pad", [1; 16], "Trip", &base).unwrap();
        assert_eq!(a1, a2, "every file of one send goes to the same folder");
        assert_eq!(a1, base.join("Trip"));
        let b = book.dir_at(now, b"Tab", [1; 16], "Trip", &base).unwrap();
        assert_eq!(
            b,
            base.join("Trip (2)"),
            "another device with the same batch id gets its own folder"
        );
        let again = book.dir_at(now, b"Pad", [2; 16], "Trip", &base).unwrap();
        assert_eq!(
            again,
            base.join("Trip (3)"),
            "a second send of the same folder is a new folder"
        );
    }

    #[test]
    fn an_empty_abandoned_folder_goes_when_its_send_expires_and_a_used_one_stays() {
        let base = temp("batch2");
        let book = BatchBook::default();
        let t0 = Instant::now();
        let empty = book.dir_at(t0, b"Pad", [1; 16], "Empty", &base).unwrap();
        let used = book.dir_at(t0, b"Pad", [2; 16], "Used", &base).unwrap();
        put(&used.join("f.txt"), b"x");
        book.finished_at(t0, b"Pad", [1; 16]);
        book.finished_at(t0, b"Pad", [2; 16]);
        // Any later request prunes what has been idle for over an hour.
        book.dir_at(
            t0 + Duration::from_secs(3601),
            b"Pad",
            [3; 16],
            "Other",
            &base,
        )
        .unwrap();
        assert!(!empty.exists(), "an empty folder nobody used is removed");
        assert!(used.exists(), "a folder with files is never removed");
    }

    #[test]
    fn a_failed_file_takes_away_the_whole_empty_folder_tree_it_made_but_never_a_file() {
        let base = temp("batch4");
        let book = BatchBook::default();
        let top = book
            .dir_at(Instant::now(), b"Pad", [1; 16], "T", &base)
            .unwrap();
        place_in_folder(&top, &["a".into(), "b".into(), "c".into()]).unwrap();
        book.failed(b"Pad", [1; 16]);
        assert!(!top.exists(), "the empty tree is gone");

        let top = book
            .dir_at(Instant::now(), b"Pad", [2; 16], "T", &base)
            .unwrap();
        let deep = place_in_folder(&top, &["x".into(), "y".into()]).unwrap();
        place_in_folder(&top, &["empty".into(), "tree".into()]).unwrap();
        put(&deep.join("keep.txt"), b"data");
        book.failed(b"Pad", [2; 16]);
        assert!(
            deep.join("keep.txt").exists(),
            "a received file is never removed"
        );
        assert!(!top.join("empty").exists(), "the empty branch is pruned");
    }

    #[test]
    fn a_folder_with_a_file_in_flight_survives_other_transfers_and_is_quiet_from_its_last_file() {
        let base = temp("batch5");
        let book = BatchBook::default();
        let t0 = Instant::now();
        let busy = book.dir_at(t0, b"Pad", [1; 16], "Long", &base).unwrap();
        // Two hours later another transfer asks: the first file of "Long" is still arriving.
        book.dir_at(
            t0 + Duration::from_secs(7200),
            b"Tab",
            [9; 16],
            "Other",
            &base,
        )
        .unwrap();
        assert!(
            busy.exists(),
            "a send with a file in flight is not cleaned up"
        );
        book.finished_at(t0 + Duration::from_secs(7200), b"Pad", [1; 16]);
        book.dir_at(
            t0 + Duration::from_secs(7200 + 1800),
            b"Tab",
            [8; 16],
            "Third",
            &base,
        )
        .unwrap();
        assert!(busy.exists(), "quiet for only half an hour");
        book.dir_at(
            t0 + Duration::from_secs(7200 + 3700),
            b"Tab",
            [7; 16],
            "Fourth",
            &base,
        )
        .unwrap();
        assert!(
            !busy.exists(),
            "an hour after its last file an empty folder goes"
        );
    }

    #[test]
    fn a_failed_first_file_removes_the_still_empty_folder() {
        let base = temp("batch3");
        let book = BatchBook::default();
        let dir = book
            .dir_at(Instant::now(), b"Pad", [1; 16], "T", &base)
            .unwrap();
        book.failed(b"Pad", [1; 16]);
        assert!(!dir.exists());
        // The send's next file simply makes a new folder.
        assert!(book
            .dir_at(Instant::now(), b"Pad", [1; 16], "T", &base)
            .unwrap()
            .exists());
    }
}
