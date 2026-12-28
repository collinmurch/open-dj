//! What macOS says of real files.

use desktop::{Desktop as _, Mac, Watch};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, channel},
    time::Duration,
};

/// The system may be busy.
const SOON: Duration = Duration::from_secs(10);
/// Long after it would have said so.
const NEVER: Duration = Duration::from_millis(700);

fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::remove_dir_all(&folder).ok();
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn watch(file: &Path) -> (Watch, Receiver<()>) {
    let (sender, news) = channel();
    let changed = Box::new(move || sender.send(()).unwrap());
    let watch = Mac::new(PathBuf::new()).watch(file, changed).unwrap();
    // What was done to it just before may still be news.
    while news.recv_timeout(NEVER).is_ok() {}
    (watch, news)
}

#[test]
fn a_file_is_heard_of_however_it_is_saved() {
    let folder = folder("saved");
    let (file, other) = (folder.join("Mix é.dj"), folder.join("deeper/other.dj"));
    fs::create_dir(folder.join("deeper")).unwrap();
    fs::write(&file, "one").unwrap();
    let (watch, news) = watch(&file);
    fs::write(&other, "nothing to do with it").unwrap();
    assert!(news.recv_timeout(NEVER).is_err());
    fs::write(&file, "two").unwrap();
    news.recv_timeout(SOON).unwrap();
    while news.recv_timeout(NEVER).is_ok() {}
    // Twice, as the first puts another file there.
    for text in ["three", "four"] {
        fs::write(&other, text).unwrap();
        fs::rename(&other, &file).unwrap();
        news.recv_timeout(SOON).unwrap();
        while news.recv_timeout(NEVER).is_ok() {}
    }
    drop(watch);
    fs::write(&file, "five").unwrap();
    // It has let go of what it would call.
    assert!(news.recv().is_err());
}

#[test]
fn a_link_leads_to_the_file_that_changes() {
    let (here, there) = (folder("link"), folder("linked"));
    let (link, file) = (here.join("link.dj"), there.join("mix.dj"));
    fs::write(&file, "one").unwrap();
    std::os::unix::fs::symlink(&file, &link).unwrap();
    let (_watch, news) = watch(&link);
    fs::write(&file, "two").unwrap();
    news.recv_timeout(SOON).unwrap();
}

#[test]
fn a_file_that_is_not_there_cannot_be_watched() {
    let file = folder("missing").join("mix.dj");
    assert!(
        Mac::new(PathBuf::new())
            .watch(&file, Box::new(|| {}))
            .is_err()
    );
}
