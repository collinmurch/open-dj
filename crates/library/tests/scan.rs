use library::{Library, Summary, find};
use std::{env, fs};

#[test]
fn rescanning_keeps_analysis_until_a_file_changes_or_goes() {
    let folder = env::temp_dir().join(format!("open-dj-scan-{}", std::process::id()));
    fs::create_dir_all(folder.join("inner")).unwrap();
    fs::write(folder.join("one.wav"), "1").unwrap();
    fs::write(folder.join("inner/two.MP3"), "2").unwrap();
    fs::write(folder.join("cover.png"), "3").unwrap();

    let mut library = Library::open(&folder.join("library.db")).unwrap();
    let titles = |library: &Library| {
        let entries = library.entries().unwrap().into_iter();
        entries.map(|entry| entry.title).collect::<Vec<_>>()
    };
    library.replace(&find(&folder).unwrap()).unwrap();
    assert_eq!(titles(&library), ["one", "two"]);

    let summary = Summary {
        seconds: 60.0,
        bpm: Some(128.0),
    };
    let first = library.entries().unwrap()[0].clone();
    library.record(first.id, summary).unwrap();
    library.replace(&find(&folder).unwrap()).unwrap();
    assert_eq!(library.entries().unwrap()[0].summary, Some(summary));

    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    fs::File::options()
        .write(true)
        .open(&first.path)
        .unwrap()
        .set_modified(later)
        .unwrap();
    fs::remove_file(folder.join("inner/two.MP3")).unwrap();
    library.replace(&find(&folder).unwrap()).unwrap();
    assert_eq!(library.entries().unwrap()[0].summary, None);
    assert_eq!(titles(&library), ["one"]);
    fs::remove_dir_all(folder).unwrap();
}
