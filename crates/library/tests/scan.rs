use engine::{BeatGrid, Track, TrackId};
use library::{Entry, Index, Library, Summary, find, find_mixes};
use std::{env, fs, os::unix::fs::PermissionsExt as _};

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

    let [first, second] = <[_; 2]>::try_from(library.entries().unwrap()).unwrap();
    // One has unsteady beats, and the other has none.
    let grid = BeatGrid::new([0.1, 0.6, 1.3]);
    let track = Track::new(first.id, 2.0, [[0.0; 2]; 6], grid);
    library.record(&track).unwrap();
    let still = Track::new(second.id, 2.0, [[0.0; 2]; 4], None);
    library.record(&still).unwrap();
    library.replace(&find(&folder).unwrap()).unwrap();
    let summary = library.entries().unwrap()[0].summary.unwrap();
    assert_eq!(summary, Summary::of(&track));
    assert_eq!(summary.seconds, 3.0);
    for track in [track, still] {
        let outline = library.outline(track.id).unwrap().unwrap();
        assert!(outline.is_outline());
        assert_eq!((outline.id, outline.len()), (track.id, track.len()));
        assert_eq!(outline.sample_rate, track.sample_rate);
        assert_eq!(outline.grid, track.grid);
    }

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
    for gone in [&first, &second] {
        assert!(library.outline(gone.id).unwrap().is_none());
    }
    library
        .record(&Track::new(second.id, 2.0, [[0.0; 2]; 4], None))
        .unwrap();
    assert_eq!(titles(&library), ["one"]);
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn part_of_a_title_is_enough_if_only_one_has_it() {
    let entry = |id, title: &str| Entry {
        id: TrackId(id),
        path: title.into(),
        title: title.into(),
        summary: None,
    };
    let entries = [entry(1, "Tide"), entry(2, "Low Tide"), entry(3, "Low Sun")];
    let index = Index::new(&entries);
    let id = |title| index.titled(&entries, title).map(|entry| entry.id.0);
    assert_eq!(id("tide").unwrap(), 1);
    assert_eq!(id("SUN").unwrap(), 3);
    assert!(id("low").unwrap_err().to_string().contains("Low Sun"));
    assert!(id("high").is_err());
}

#[test]
fn folders_are_looked_through_to_the_bottom() {
    let folder = env::temp_dir().join(format!("open-dj-deep-{}", std::process::id()));
    let deep = folder.join("house/late/2024");
    let private = folder.join("private");
    fs::create_dir_all(&deep).unwrap();
    fs::create_dir_all(&private).unwrap();
    for name in ["song.flac", "Closing.DJ", "cover.png"] {
        fs::write(deep.join(name), "").unwrap();
    }
    fs::write(folder.join("opening.dj"), "").unwrap();
    // A loop, back to the top.
    std::os::unix::fs::symlink(&folder, deep.join("again")).unwrap();
    // An unreadable folder does not hide the rest.
    fs::set_permissions(&private, fs::Permissions::from_mode(0o000)).unwrap();

    let [song] = <[_; 1]>::try_from(find(&folder).unwrap()).unwrap();
    assert_eq!(song.path(), deep.join("song.flac"));
    let mixes = find_mixes(&folder).unwrap();
    let names = mixes.iter().map(|mix| mix.name.as_str());
    assert_eq!(
        names.collect::<Vec<_>>(),
        ["house/late/2024/Closing", "opening"]
    );
    assert_eq!(mixes[1].path, folder.join("opening.dj"));

    fs::set_permissions(&private, fs::Permissions::from_mode(0o755)).unwrap();
    let missing = folder.join("missing");
    assert!(find(&missing).is_err());
    assert!(find_mixes(&missing).is_err());
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn duplicate_titles_keep_library_order() {
    let entries = [9, 3].map(|id| Entry {
        id: TrackId(id),
        title: "Été".into(),
        path: id.to_string().into(),
        summary: None,
    });
    let index = Index::new(&entries);
    assert_eq!(index.titled(&entries, "ÉTÉ").unwrap().id, TrackId(9));
    assert!(index.titled(&entries, "té").is_err());
    assert_eq!(index.row(TrackId(3)), Some(1));
    assert_eq!(index.row(TrackId(8)), None);
}
