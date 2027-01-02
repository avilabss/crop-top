use std::collections::hash_map::DefaultHasher;
use std::fs::{self, File, OpenOptions, Permissions};
use std::hash::Hasher;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use file_id::{FileId, get_file_id};
use tempfile::NamedTempFile;

/// Why a finished picture isn't where it should be.
#[derive(Debug, thiserror::Error)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Error))]
pub enum NotSaved {
    /// That file is one of the pictures it was made from.
    #[error("that is the original")]
    IsTheOriginal,
    /// The settings or the pictures are others by now, so this isn't what's asked for any more.
    #[error("something else is asked for by now")]
    Outdated,
    /// There is another file, and this app may not put a new one in its place: a sandbox can leave that to the system. It isn't an
    /// original, so an app whose system has a way can use it, with the file from [`crate::CropTop::hand_out`].
    #[error("only the system can replace that file")]
    OnlyTheSystemCan,
    #[error("{reason}")]
    Failed { reason: String },
}

impl From<io::Error> for NotSaved {
    fn from(error: io::Error) -> Self {
        Self::Failed { reason: error.to_string() }
    }
}

/// What is in a file. A copy has the same, and so does a file that comes under two paths in a sandbox.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Print {
    length: u64,
    hash: u64,
}

impl Print {
    pub fn of(file: &[u8]) -> Self {
        let mut hasher = DefaultHasher::new();
        hasher.write(file);
        Self { length: file.len() as u64, hash: hasher.finish() }
    }
}

/// Which file it is, whatever it's called and whatever is in it by now. With its first moment, as a system can give the number of
/// a deleted file to a new one.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Identity(FileId, Option<SystemTime>);

impl Identity {
    pub fn of(file: &Path) -> Option<Self> {
        Some(Self(get_file_id(file).ok()?, fs::metadata(file).ok()?.created().ok()))
    }
}

/// The pictures that were opened since the app started, as files that nothing may be written over.
#[derive(Clone, Default)]
pub(crate) struct Originals {
    paths: Vec<PathBuf>,
    identities: Vec<Identity>,
    prints: Vec<Print>,
}

impl Originals {
    pub fn add(&mut self, path: Option<PathBuf>, identity: Option<Identity>, print: Option<Print>) {
        fn add<T: PartialEq>(all: &mut Vec<T>, one: Option<T>) {
            all.extend(one.filter(|one| !all.contains(one)));
        }
        add(&mut self.paths, path);
        add(&mut self.identities, identity);
        add(&mut self.prints, print);
    }

    fn have(&self, file: &Path) -> bool {
        let identity = Identity::of(file);
        // By the path, one that a program saved anew: that makes another file, in the same place.
        let is_there = |path: &PathBuf| Identity::of(path) == identity;
        if identity.as_ref().is_some_and(|it| self.identities.contains(it) || self.paths.iter().any(is_there)) {
            return true;
        }
        // Reads the whole file only if its length already fits.
        fs::metadata(file).is_ok_and(|about| self.prints.iter().any(|print| print.length == about.len()))
            && fs::read(file).is_ok_and(|bytes| self.prints.contains(&Print::of(&bytes)))
    }
}

/// Copies a result to a place that was chosen for it, over whatever is there, unless that is an original.
pub(crate) fn save(result: &Path, to: &Path, originals: &Originals) -> Result<(), NotSaved> {
    save_and(result, to, originals, || ())
}

/// `written` comes right before the file gets its place, for the tests.
fn save_and(result: &Path, to: &Path, originals: &Originals, written: impl FnOnce()) -> Result<(), NotSaved> {
    // Through a link to the file itself, or the link would be replaced and not the file.
    let to = &fs::canonicalize(to).unwrap_or_else(|_| to.to_owned());
    // First of all, so that a file which comes after the look at it is another one.
    let was_there = Identity::of(to);
    if originals.have(to) {
        return Err(NotSaved::IsTheOriginal);
    }
    let Some(before) = fs::metadata(to).ok() else {
        let file = write_beside(result, to, usual_permissions());
        written();
        return Ok(put_new(file, result, to)?);
    };
    let file = write_beside(result, to, Some(before.permissions()))?.ok_or(NotSaved::OnlyTheSystemCan)?;
    written();
    // Writing took its time, and another program may have put another file there. That one is nobody's to replace.
    if Identity::of(to) != was_there {
        return Err(NotSaved::Outdated);
    }
    file.persist(to).map_err(|failed| failed.error)?;
    Ok(())
}

/// The whole file, still without its name, to put it in its place in one step: a full disk or an app that ends leaves what was
/// there. Nothing if nothing may lie there, as in a sandbox that allows only the one file.
fn write_beside(result: &Path, to: &Path, permissions: Option<Permissions>) -> io::Result<Option<NamedTempFile>> {
    let mut beside = tempfile::Builder::new();
    if let Some(permissions) = permissions {
        beside.permissions(permissions);
    }
    let Ok(mut file) = beside.tempfile_in(to.parent().unwrap_or(Path::new("."))) else { return Ok(None) };
    io::copy(&mut File::open(result)?, &mut file)?;
    file.as_file().sync_all()?;
    Ok(Some(file))
}

/// Fails if there is a file by now.
fn put_new(file: io::Result<Option<NamedTempFile>>, result: &Path, to: &Path) -> io::Result<()> {
    match file?.map(|file| file.persist_noclobber(to)) {
        Some(Ok(_)) => Ok(()),
        // Not every file system can put a file somewhere only if nothing is there. Then it's written in its place.
        Some(Err(_)) | None => write_new(result, to),
    }
}

/// A temporary file is for its owner alone, unless told otherwise. The system takes away what its user doesn't want.
#[cfg(unix)]
fn usual_permissions() -> Option<Permissions> {
    Some(std::os::unix::fs::PermissionsExt::from_mode(0o666))
}

#[cfg(not(unix))]
fn usual_permissions() -> Option<Permissions> {
    None
}

/// Fails if there is a file.
fn write_new(result: &Path, to: &Path) -> io::Result<()> {
    let mut from = File::open(result)?;
    let mut file = OpenOptions::new().write(true).create_new(true).open(to)?;
    io::copy(&mut from, &mut file).and_then(|_| file.sync_all()).inspect_err(|_| {
        // Half a picture looks like a whole one in a list of files.
        let _ = fs::remove_file(to);
    })
}

/// Copies a result into a folder, under a name that nothing there has yet.
pub(crate) fn save_beside(result: &Path, folder: &Path) -> io::Result<PathBuf> {
    let part = |part: Option<&std::ffi::OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    let (name, ending) = (part(result.file_stem()), part(result.extension()));
    for number in 1.. {
        let name = if number == 1 { format!("{name}.{ending}") } else { format!("{name} ({number}).{ending}") };
        let to = folder.join(name);
        if to.exists() {
            continue;
        }
        match put_new(write_beside(result, &to, usual_permissions()), result, &to) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            written => return written.map(|()| to),
        }
    }
    unreachable!("no folder has that many files")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn original(path: PathBuf) -> Originals {
        let (identity, print) = (Identity::of(&path), Print::of(&fs::read(&path).unwrap()));
        let mut originals = Originals::default();
        originals.add(Some(path), identity, Some(print));
        originals
    }

    #[test]
    fn never_writes_over_an_original() {
        let folder = tempfile::tempdir().unwrap();
        let at = |name: &str| folder.path().join(name);
        fs::write(at("photo.jpg"), "the original").unwrap();
        fs::write(at("result.jpg"), "the result").unwrap();
        fs::hard_link(at("photo.jpg"), at("the same.jpg")).unwrap();
        fs::copy(at("photo.jpg"), at("seen by another way.jpg")).unwrap();
        let originals = original(at("photo.jpg"));
        for name in ["photo.jpg", "the same.jpg", "seen by another way.jpg"] {
            let saved = save(&at("result.jpg"), &at(name), &originals);
            assert!(matches!(saved, Err(NotSaved::IsTheOriginal)), "{name}");
        }
        fs::rename(at("photo.jpg"), at("new name.jpg")).unwrap();
        fs::remove_file(at("the same.jpg")).unwrap();
        assert!(matches!(save(&at("result.jpg"), &at("new name.jpg"), &originals), Err(NotSaved::IsTheOriginal)));
        assert_eq!(fs::read_to_string(at("new name.jpg")).unwrap(), "the original");
        // Changed by another program as well.
        fs::write(at("new name.jpg"), "changed").unwrap();
        assert!(matches!(save(&at("result.jpg"), &at("new name.jpg"), &originals), Err(NotSaved::IsTheOriginal)));
        // Saved anew by one that makes another file for it, in the old place.
        fs::write(at("photo.jpg"), "written anew").unwrap();
        assert!(matches!(save(&at("result.jpg"), &at("photo.jpg"), &originals), Err(NotSaved::IsTheOriginal)));
        save(&at("result.jpg"), &at("new.jpg"), &originals).unwrap();
        assert_eq!(fs::read_to_string(at("new.jpg")).unwrap(), "the result");
    }

    #[test]
    fn what_was_there_stays_until_the_new_file_is_whole() {
        let folder = tempfile::tempdir().unwrap();
        let to = folder.path().join("there.jpg");
        fs::write(&to, "from before").unwrap();
        assert!(save(Path::new("/nothing/here.png"), &to, &Originals::default()).is_err());
        assert_eq!(fs::read_to_string(&to).unwrap(), "from before");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_new_file_never_takes_the_place_of_one_that_came_meanwhile() {
        let folder = tempfile::tempdir().unwrap();
        let (result, to) = (folder.path().join("result.jpg"), folder.path().join("to.jpg"));
        fs::write(&result, "the result").unwrap();
        // Another program puts one there while the result is on its way.
        let comes = |is_new: bool| {
            let writing = || {
                if !is_new {
                    fs::remove_file(&to).unwrap();
                    fs::write(folder.path().join("other"), "takes the number of the deleted file").unwrap();
                }
                fs::write(&to, "came meanwhile").unwrap();
            };
            let saved = save_and(&result, &to, &Originals::default(), writing);
            assert_eq!(fs::read_to_string(&to).unwrap(), "came meanwhile");
            assert_eq!(
                fs::read_dir(folder.path()).unwrap().count(),
                if is_new { 2 } else { 3 },
                "nothing is left over"
            );
            saved
        };
        assert!(comes(true).is_err());
        assert!(matches!(comes(false), Err(NotSaved::Outdated)));
    }

    #[cfg(unix)]
    #[test]
    fn never_writes_into_a_file_that_is_there() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let (result, there) = (folder.path().join("result.jpg"), folder.path().join("closed/there.jpg"));
        fs::write(&result, "the result").unwrap();
        fs::create_dir(there.parent().unwrap()).unwrap();
        fs::write(&there, "from before").unwrap();
        let close = |mode| fs::set_permissions(there.parent().unwrap(), Permissions::from_mode(mode)).unwrap();
        // The file may be written, but nothing beside it, as in a sandbox.
        close(0o555);
        let saved = save(&result, &there, &Originals::default());
        close(0o755);
        assert!(matches!(saved, Err(NotSaved::OnlyTheSystemCan)), "{saved:?}");
        assert_eq!(fs::read_to_string(&there).unwrap(), "from before");
        assert!(write_new(&result, &there).is_err());
        assert_eq!(fs::read_to_string(&there).unwrap(), "from before");
    }

    #[cfg(unix)]
    #[test]
    fn a_saved_file_is_like_any_other() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let folder = tempfile::tempdir().unwrap();
        let at = |name: &str| folder.path().join(name);
        let mode = |name: &str| fs::metadata(at(name)).unwrap().permissions().mode() & 0o777;
        fs::write(at("result.jpg"), "the result").unwrap();
        save(&at("result.jpg"), &at("new.jpg"), &Originals::default()).unwrap();
        assert_eq!(mode("new.jpg"), mode("result.jpg"));
        fs::set_permissions(at("new.jpg"), Permissions::from_mode(0o640)).unwrap();
        symlink(at("new.jpg"), at("link.jpg")).unwrap();
        save(&at("result.jpg"), &at("link.jpg"), &Originals::default()).unwrap();
        assert!(at("link.jpg").is_symlink());
        assert_eq!(mode("new.jpg"), 0o640);
    }

    #[test]
    fn finds_a_free_name_in_a_folder() {
        let folder = tempfile::tempdir().unwrap();
        let results = tempfile::tempdir().unwrap();
        let result = results.path().join("a.b.png");
        fs::write(&result, "the result").unwrap();
        let names = [0; 3].map(|_| save_beside(&result, folder.path()).unwrap().file_name().unwrap().to_owned());
        assert_eq!(names, ["a.b.png", "a.b (2).png", "a.b (3).png"]);
    }

    #[test]
    fn leaves_no_half_file_behind() {
        let folder = tempfile::tempdir().unwrap();
        assert!(save_beside(Path::new("/nothing/here.png"), folder.path()).is_err());
        assert!(save(Path::new("/nothing/here.png"), &folder.path().join("a.png"), &Originals::default()).is_err());
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }
}
