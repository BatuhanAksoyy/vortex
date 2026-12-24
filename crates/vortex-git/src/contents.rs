//! A changed file as it was and as it is, for those whose difference is not
//! in lines, such as pictures.

use std::path::Path;

use crate::{Area, Change, git};

/// The bytes before and after a change; `None` where there is no file, or
/// one too large to hold.
pub type Versions = [Option<Vec<u8>>; 2];

/// Past this a file is not read.
const MOST: u64 = 32 * 1024 * 1024;

/// The file of `change` before and after it, in the repository at `root`.
#[must_use]
pub fn versions(root: &Path, change: &Change) -> Versions {
    let path = vortex_sys::slashed(&change.path);
    let original = change.original.as_deref().map(vortex_sys::slashed);
    let original = original.as_deref().unwrap_or(&path);
    let on_disk = || read_file(&root.join(&change.path));
    match change.area {
        Area::Staged => [
            blob(root, &format!("HEAD:{original}")),
            blob(root, &format!(":{path}")),
        ],
        Area::Unstaged => [blob(root, &format!(":{path}")), on_disk()],
        Area::Conflicted => [blob(root, &format!("HEAD:{path}")), on_disk()],
        Area::Untracked => [None, on_disk()],
    }
}

/// What commit `id` made of a file: `paths` are its names before and after,
/// where it was there.
#[must_use]
pub fn versions_in(root: &Path, id: &str, paths: [Option<&str>; 2]) -> Versions {
    let [before, after] = paths;
    [
        before.and_then(|path| blob(root, &format!("{id}^:{path}"))),
        after.and_then(|path| blob(root, &format!("{id}:{path}"))),
    ]
}

fn read_file(path: &Path) -> Option<Vec<u8>> {
    let length = path.symlink_metadata().ok()?.len();
    (length <= MOST).then(|| std::fs::read(path).ok()).flatten()
}

fn blob(root: &Path, name: &str) -> Option<Vec<u8>> {
    let size = git(root, &["cat-file", "-s", name], &[0]).ok()?;
    let size: u64 = String::from_utf8_lossy(&size.stdout).trim().parse().ok()?;
    if size > MOST {
        return None;
    }
    let output = git(root, &["cat-file", "blob", name], &[0]).ok()?;
    Some(output.stdout)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::{status, tests::repository};

    #[test]
    fn a_change_is_read_before_and_after() {
        let dir = repository();
        let root = dir.path();
        let old: &[u8] = b"one\ntwo\n";
        let new: &[u8] = b"\x89PNG\xff\x00";
        fs::write(root.join("kept.txt"), new).expect("write");
        fs::write(root.join("new.bin"), new).expect("write");
        let changes = || status(root).expect("status").changes;
        let read = |change: &Change| versions(root, change);
        let both = [Some(old.to_vec()), Some(new.to_vec())];
        assert_eq!(read(&changes()[0]), both);
        assert_eq!(read(&changes()[1]), [None, Some(new.to_vec())]);
        crate::stage(root, &changes()[..1]).expect("stage");
        assert_eq!(read(&changes()[0]), both);
        let id = crate::commit(root, "Picture").expect("commit");
        let paths = [Some("kept.txt"); 2];
        assert_eq!(versions_in(root, &id, paths), both);
    }
}
