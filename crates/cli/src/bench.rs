use crate::{Script, session::Session};
use analysis::{decode, find_beats, read};
use anyhow::Context as _;
use engine::{
    Command, DeckCommand, DeckId, Engine, Frame, Moment, Output, Pace, Step, Timeline, Track,
    TrackId,
};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

/// Times what a user waits for or a machine must keep up with, on six-minute tracks.
pub fn bench(output: PathBuf) -> anyhow::Result<()> {
    let mut script = Script::new(output, None)?;
    script.line("library \"one, 124 bpm, 360 seconds\", \"two, 131 bpm, 360 seconds\"")?;

    let path = script.session().output().join("music/one.wav");
    let start = Instant::now();
    let track = Arc::new(read(TrackId(1), &path, None)?);
    report("load a six-minute WAV", start.elapsed());
    let start = Instant::now();
    let audio = decode(&path)?;
    report("  of which decoding", start.elapsed());
    let start = Instant::now();
    find_beats(&audio);
    report("  of which finding beats", start.elapsed());

    drop(audio);
    mixing(&track);
    catalog()?;

    let steps = long_mix(&track);
    let start = Instant::now();
    let timeline = Timeline::new(48_000.0, &steps);
    report("go through a 13 minute mix once", start.elapsed());
    let start = Instant::now();
    let way = timeline.way(steps.len(), 0.0).context("it never ends")?;
    timeline.go(&way, &steps);
    report("  then to its end", start.elapsed());

    let mut edited = steps.clone();
    let first = edited.len() - 1;
    edited[first] = Step::Wait(Moment::Seconds(3.0));
    let start = Instant::now();
    std::hint::black_box(Timeline::new(48_000.0, &edited));
    report("rebuild after editing the last wait", start.elapsed());
    let start = Instant::now();
    std::hint::black_box(timeline.revised(48_000.0, &edited, first));
    report("revise the last wait", start.elapsed());

    for line in [
        "click track 0",
        "click load on deck a",
        "click track 1",
        "click load on deck b",
    ] {
        script.line(line)?;
    }
    // A maximised window on a high-density screen.
    script.line("resize 1728 by 1080 at scale 2")?;
    time(script.session_mut(), "draw a frame, nothing moving")?;
    for line in [
        "click play on deck a",
        "click play on deck b",
        "click sync on deck b",
    ] {
        script.line(line)?;
    }
    time(script.session_mut(), "draw a frame, both decks playing")?;
    for line in [
        "grab left mixer edge",
        "move right 200 up 0 over 0.1 seconds",
        "release",
        "wait 0.3 seconds",
    ] {
        script.line(line)?;
    }
    time(script.session_mut(), "  with the mixer closed")
}

/// Two songs always playing, with something always moving.
fn long_mix(track: &Arc<Track>) -> Vec<Step> {
    let songs = (0..4).flat_map(|song| {
        let deck = [DeckId::A, DeckId::B][song % 2];
        let load = DeckCommand::Load(Arc::clone(track));
        let start = [load, DeckCommand::Sync(true), DeckCommand::Play(true)];
        let moves = (0..25).flat_map(move |bar| {
            let level = DeckCommand::Fader(f32::from(bar % 2 == 0), Pace::Beats(16.0));
            [
                Step::Deck(deck, level),
                Step::Wait(Moment::Seconds(780.0 / 100.0)),
            ]
        });
        let start = start.map(|command| Step::Deck(deck, command));
        start.into_iter().chain(moves)
    });
    songs.collect()
}

fn time(session: &mut Session, what: &str) -> anyhow::Result<()> {
    let mut times = session.time_frames(400)?;
    times.sort();
    report(what, times[times.len() / 2]);
    report("  slowest in a hundred", times[times.len() * 99 / 100]);
    Ok(())
}

fn report(what: &str, time: Duration) {
    println!("{what:36} {:9.3} ms", time.as_secs_f64() * 1_000.0);
}

fn mixing(track: &Arc<Track>) {
    let mut engine = Engine::new(48_000.0);
    let commands = DeckId::ALL.into_iter().flat_map(|id| {
        let load = DeckCommand::Load(Arc::clone(track));
        [load, DeckCommand::TogglePlay].map(|command| Command::Deck(id, command))
    });
    let sync = Command::Deck(DeckId::B, DeckCommand::ToggleSync);
    engine.render(
        commands.chain([sync]),
        Output {
            main: &mut [],
            cue: &mut [],
        },
    );
    let (mut main, mut cue) = ([Frame::default(); 512], [Frame::default(); 512]);
    let blocks = 5_000;
    let mut times = Vec::with_capacity(blocks);
    for _ in 0..blocks {
        let start = Instant::now();
        engine.render(
            [],
            Output {
                main: &mut main,
                cue: &mut cue,
            },
        );
        times.push(start.elapsed());
    }
    report(
        "mix 10.7 ms of two synced decks",
        times.iter().sum::<Duration>() / blocks as u32,
    );
    times.sort_unstable();
    for (label, rank) in [
        ("  p50", 500),
        ("  p95", 950),
        ("  p99", 990),
        ("  p99.9", 999),
        ("  maximum", 1000),
    ] {
        report(label, times[blocks * rank / 1000 - 1]);
    }
}

fn catalog() -> anyhow::Result<()> {
    let entries = (0..10_000)
        .map(|id| library::Entry {
            id: TrackId(id),
            title: format!("Artist - Song {id:05}"),
            path: PathBuf::new(),
            summary: None,
        })
        .collect::<Vec<_>>();
    let queries = entries.iter().step_by(100).collect::<Vec<_>>();
    let start = Instant::now();
    let index = library::Index::new(&entries);
    report("index 10,000 tracks", start.elapsed());
    let start = Instant::now();
    for entry in queries {
        std::hint::black_box(index.titled(&entries, &entry.title)?);
    }
    report("resolve 100 exact titles", start.elapsed());
    let start = Instant::now();
    for entry in &entries {
        std::hint::black_box(index.row(entry.id));
    }
    report("find 10,000 rows by track", start.elapsed());
    Ok(())
}
