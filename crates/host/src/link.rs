use engine::{Command, DeckCommand, Engine, Output, Snapshot, Step, Track, TrackId};
use rtrb::{Consumer, Producer, RingBuffer};
use std::{fmt, sync::Arc, time::Instant};

const PENDING_COMMANDS: usize = 1024;
/// Engines that were taken over from and are still to be freed.
const LEFT_ENGINES: usize = 16;

/// Connects a user interface to an engine that something else will render.
pub fn link(sample_rate: f64) -> (Remote, Renderer) {
    let engine = Engine::new(sample_rate);
    let (sender, receiver) = RingBuffer::new(PENDING_COMMANDS);
    let (leaving, left) = RingBuffer::new(LEFT_ENGINES);
    let first = Published {
        snapshot: engine.snapshot(),
        sample_rate,
        at: None,
    };
    let (writer, reader) = triple_buffer::triple_buffer(&first);
    let remote = Remote {
        commands: sender,
        published: reader,
        sent: 0,
        tracks: Vec::new(),
        left,
    };
    let renderer = Renderer {
        engine,
        commands: receiver,
        published: writer,
        left: leaving,
        live: false,
    };
    (remote, renderer)
}

#[derive(Clone, Copy, Debug)]
struct Published {
    snapshot: Snapshot,
    sample_rate: f64,
    at: Option<Instant>,
}

/// The user interface's end.
#[derive(Debug)]
pub struct Remote {
    commands: Producer<Command>,
    published: triple_buffer::Output<Published>,
    sent: u64,
    /// Every track the engine has, once, until it has let go. Then only this holds it, and can free
    /// it, so the audio thread never does.
    tracks: Vec<Arc<Track>>,
    left: Consumer<Box<Engine>>,
}

/// The engine has stopped taking commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unresponsive;

impl fmt::Display for Unresponsive {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the audio engine is not responding")
    }
}

impl std::error::Error for Unresponsive {}

impl Remote {
    pub fn send(&mut self, command: Command) -> Result<(), Unresponsive> {
        if self.commands.is_abandoned() {
            return Err(Unresponsive);
        }
        match &command {
            Command::Deck(_, DeckCommand::Load(track))
            | Command::Later(Step::Deck(_, DeckCommand::Load(track))) => {
                self.keep(track);
            }
            Command::Become(engine) => engine.tracks().for_each(|track| self.keep(track)),
            _ => {}
        }
        self.commands.push(command).map_err(|_| Unresponsive)?;
        self.sent += 1;
        Ok(())
    }

    fn keep(&mut self, track: &Arc<Track>) {
        if !self.tracks.iter().any(|kept| Arc::ptr_eq(kept, track)) {
            self.tracks.push(track.clone());
        }
    }

    /// A track the engine still has.
    pub fn track(&self, id: TrackId) -> Option<Arc<Track>> {
        let mut latest = self.tracks.iter().rev();
        latest.find(|track| track.id == id).cloned()
    }

    /// The engine's state now. Between audio blocks, playheads are carried forward. Also frees what the
    /// engine has let go of, as this is asked often, and tracks are large.
    pub fn snapshot(&mut self) -> Snapshot {
        while self.left.pop().is_ok() {}
        self.tracks.retain(|track| Arc::strong_count(track) > 1);
        let Published { snapshot, at, .. } = *self.published.read();
        match at {
            Some(at) => snapshot.after(at.elapsed().as_secs_f64().min(0.05)),
            None => snapshot,
        }
    }

    /// Of the engine, in frames per second.
    pub fn sample_rate(&mut self) -> f64 {
        self.published.read().sample_rate
    }

    /// Whether `snapshot` reflects every command sent.
    pub fn is_settled(&mut self) -> bool {
        self.published.read().snapshot.commands == self.sent
    }
}

/// The audio end.
#[derive(Debug)]
pub struct Renderer {
    engine: Engine,
    commands: Consumer<Command>,
    published: triple_buffer::Input<Published>,
    left: Producer<Box<Engine>>,
    pub(crate) live: bool,
}

impl Renderer {
    pub(crate) fn set_sample_rate(&mut self, sample_rate: f64) {
        self.engine.set_sample_rate(sample_rate);
    }

    pub fn render(&mut self, output: Output<'_>) {
        let commands = std::iter::from_fn(|| self.commands.pop().ok());
        self.engine.render(commands, output);
        // With no room for it, it can wait where it is.
        if !self.left.is_full()
            && let Some(engine) = self.engine.take_left()
        {
            self.left.push(engine).ok();
        }
        self.published.write(Published {
            snapshot: self.engine.snapshot(),
            sample_rate: self.engine.sample_rate(),
            at: self.live.then(Instant::now),
        });
    }
}
