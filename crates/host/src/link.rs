use engine::{Command, DeckCommand, Engine, Output, Snapshot, Track};
use rtrb::{Consumer, Producer, RingBuffer};
use std::{fmt, sync::Arc, time::Instant};

const PENDING_COMMANDS: usize = 1024;

/// Connects a user interface to an engine that something else will render.
pub fn link(sample_rate: f64) -> (Remote, Renderer) {
    let engine = Engine::new(sample_rate);
    let (sender, receiver) = RingBuffer::new(PENDING_COMMANDS);
    let first = Published {
        snapshot: engine.snapshot(),
        at: None,
    };
    let (writer, reader) = triple_buffer::triple_buffer(&first);
    let remote = Remote {
        commands: sender,
        published: reader,
        sent: 0,
        tracks: Vec::new(),
    };
    let renderer = Renderer {
        engine,
        commands: receiver,
        published: writer,
        live: false,
    };
    (remote, renderer)
}

#[derive(Clone, Copy, Debug)]
struct Published {
    snapshot: Snapshot,
    at: Option<Instant>,
}

/// The user interface's end.
#[derive(Debug)]
pub struct Remote {
    commands: Producer<Command>,
    published: triple_buffer::Output<Published>,
    sent: u64,
    /// Keeps tracks alive until the engine drops its handle, so the audio thread never frees one.
    tracks: Vec<Arc<Track>>,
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
        if let Command::Deck(_, DeckCommand::Load(track)) = &command {
            self.tracks.retain(|track| Arc::strong_count(track) > 1);
            self.tracks.push(track.clone());
        }
        self.commands.push(command).map_err(|_| Unresponsive)?;
        self.sent += 1;
        Ok(())
    }

    /// The engine's state now. Between audio blocks, playheads are carried forward.
    pub fn snapshot(&mut self) -> Snapshot {
        let Published { snapshot, at } = *self.published.read();
        match at {
            Some(at) => snapshot.after(at.elapsed().as_secs_f64().min(0.05)),
            None => snapshot,
        }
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
    pub(crate) live: bool,
}

impl Renderer {
    pub(crate) fn set_sample_rate(&mut self, sample_rate: f64) {
        self.engine.set_sample_rate(sample_rate);
    }

    pub fn render(&mut self, output: Output<'_>) {
        let commands = std::iter::from_fn(|| self.commands.pop().ok());
        self.engine.render(commands, output);
        self.published.write(Published {
            snapshot: self.engine.snapshot(),
            at: self.live.then(Instant::now),
        });
    }
}
