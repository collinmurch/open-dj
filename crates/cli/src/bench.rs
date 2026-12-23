use crate::{Script, session::Session};
use analysis::{analyze, decode, find_beats};
use engine::{Command, DeckCommand, DeckId, Engine, Frame, Output, TrackId};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

/// Times the things a user waits for or a machine must keep up with, on six-minute tracks.
pub fn bench(output: PathBuf) -> anyhow::Result<()> {
    let mut script = Script::new(output, None)?;
    script.line("library one:124:360 two:131:360")?;

    let path = script.session().output().join("music/one.wav");
    let start = Instant::now();
    let analyzed = analyze(TrackId(1), &path)?;
    report("load a six-minute WAV", start.elapsed());
    let start = Instant::now();
    let audio = decode(&path)?;
    report("  of which decoding", start.elapsed());
    let start = Instant::now();
    find_beats(&audio);
    report("  of which finding beats", start.elapsed());

    let mut engine = Engine::new(48_000.0);
    let commands = DeckId::ALL.into_iter().flat_map(|id| {
        let load = DeckCommand::Load(Arc::clone(&analyzed.track));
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
    let start = Instant::now();
    for _ in 0..blocks {
        engine.render(
            [],
            Output {
                main: &mut main,
                cue: &mut cue,
            },
        );
    }
    report("mix 10.7 ms of two synced decks", start.elapsed() / blocks);

    for line in ["click row.0", "click a.load", "click row.1", "click b.load"] {
        script.line(line)?;
    }
    // A maximised window on a high-density screen.
    script.line("resize 1728 1080 2")?;
    time(script.session_mut(), "draw a frame, nothing moving")?;
    for line in ["click a.play", "click b.play", "click b.sync"] {
        script.line(line)?;
    }
    time(script.session_mut(), "draw a frame, both decks playing")?;
    for line in ["grab edge.mixer_left", "move 200 0 0.1", "release"] {
        script.line(line)?;
    }
    time(script.session_mut(), "  with the mixer closed")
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
