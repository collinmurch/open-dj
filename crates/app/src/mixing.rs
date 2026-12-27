//! The words for mixing: what can be said of a song or of all that is heard, and what that is for the
//! engine.

use crate::{Control, DeckControl};
use engine::{DeckCommand, DeckId, Pace, Step, range};
use language::{Form, Holds, Level, Moves, Package, Place, Say, Scale, Thing, Value};

pub(crate) const NAME: &str = "mixing";

const PLAY: &str = "play";
const STOP: &str = "stop";
const JUMP: &str = "jump to MARK";
const LOOP: &str = "loop LENGTH";
const LOOP_OFF: &str = "loop off";
const ROLL: &str = "roll LENGTH for LENGTH";
const CUE: &str = "cue at TIME";
const PUT: &str = "CONTROL to VALUE";
const MOVE: &str = "CONTROL to VALUE over LENGTH";
const HOLD: &str = "CONTROL to VALUE for LENGTH";

/// What all songs go at, in beats per minute.
const TEMPO: &str = "tempo";
static BPM: Scale = Scale {
    unit: "",
    range: 60.0..=200.0,
    is_signed: false,
    decimals: 2,
    names: &[],
};

/// What a song has of its own to move. Its tempo is that of the mix.
fn sliders(deck: DeckId) -> impl Iterator<Item = (DeckControl, Control)> {
    let own = DeckControl::ALL.into_iter();
    own.filter(|own| *own != DeckControl::Tempo)
        .map(move |own| (own, Control::Deck(deck, own)))
        .filter(|(_, control)| control.rest().is_some())
}

const fn form(
    places: &'static [Place],
    pattern: &'static str,
    example: &'static str,
    about: &'static str,
    moves: Moves,
) -> Form {
    Form {
        places,
        pattern,
        about,
        example,
        moves,
    }
}

const FORMS: [Form; 13] = [
    form(
        &[Place::Setting],
        CUE,
        "cue at 2:25",
        "start from the beat nearest that time",
        Moves::Nothing,
    ),
    form(
        &[Place::Song],
        PLAY,
        "play",
        "start it from where it is, on the beat of what plays",
        Moves::Nothing,
    ),
    form(
        &[Place::Song],
        STOP,
        "stop",
        "stop it where it is",
        Moves::Nothing,
    ),
    form(
        &[Place::Song],
        JUMP,
        "jump to verse",
        "go on from the beat of one of its marks",
        Moves::Nothing,
    ),
    form(
        &[Place::Setting, Place::Song],
        LOOP,
        "loop 1 bar",
        "go round that much again and again, from here or from its cue",
        Moves::Nothing,
    ),
    form(
        &[Place::Song],
        LOOP_OFF,
        "loop off",
        "go on from the loop",
        Moves::Nothing,
    ),
    form(
        &[Place::Song],
        ROLL,
        "roll 1/2 beat for 1 bar",
        "go round that much for a while, then go on from where it would have been without",
        Moves::ThereAndBack,
    ),
    form(
        &[Place::Setting, Place::Song],
        PUT,
        "low to -6db",
        "put a slider there",
        Moves::There,
    ),
    form(
        &[Place::Song],
        MOVE,
        "low to off over 2 bars",
        "take that long to move it there",
        Moves::There,
    ),
    form(
        &[Place::Song],
        HOLD,
        "low to off for 1 beat",
        "put it there, and after that long back to where it was last put",
        Moves::ThereAndBack,
    ),
    form(
        &[Place::Moment],
        PUT,
        "tempo to 127.5",
        "the same of the whole mix. A song goes at half or double the tempo if that is nearer its own",
        Moves::There,
    ),
    form(
        &[Place::Moment],
        MOVE,
        "crossfader to b over 2 bars",
        "take that long to move it there",
        Moves::There,
    ),
    form(
        &[Place::Moment],
        HOLD,
        "crossfader to b for 1 beat",
        "put it there, and after that long back to where it was last put",
        Moves::ThereAndBack,
    ),
];

pub(crate) fn package() -> Package {
    let thing = |places, name: &str, scale, rest| Thing {
        places,
        name: name.into(),
        holds: Holds::Amount(scale),
        rest,
    };
    let slider = |places, name: &str, control: Control| {
        Some(thing(places, name, control.scale()?, control.rest()))
    };
    let of_a_song = sliders(DeckId::A)
        .filter_map(|(own, control)| slider(&[Place::Setting, Place::Song], own.name(), control));
    let of_all = [thing(&[Place::Moment], TEMPO, &BPM, None)];
    let crossfader = slider(&[Place::Moment], "crossfader", Control::Crossfader);
    Package {
        name: NAME,
        forms: FORMS.to_vec(),
        things: of_all
            .into_iter()
            .chain(crossfader)
            .chain(of_a_song)
            .collect(),
    }
}

/// What the engine is told, and what to watch while it happens.
pub(crate) struct Move {
    pub(crate) step: Step,
    pub(crate) controls: Vec<Control>,
    pub(crate) pace: Pace,
}

/// What a line does, of a song on `deck` or of the whole mix. What it does only for a while is undone by
/// `back`.
pub(crate) fn begin(say: &Say, deck: Option<DeckId>) -> Result<Move, &'static str> {
    let of_deck = |control, command, pace| {
        let deck = deck.ok_or("it is of a song")?;
        Ok(Move {
            step: Step::Deck(deck, command),
            controls: vec![Control::Deck(deck, control)],
            pace,
        })
    };
    let at_once = |control, command| of_deck(control, command, Pace::AT_ONCE);
    match (say.pattern, say.values.as_slice()) {
        (PLAY, []) => at_once(DeckControl::Play, DeckCommand::Play(true)),
        (STOP, []) => at_once(DeckControl::Play, DeckCommand::Play(false)),
        (CUE, [Value::Time(time)]) => at_once(DeckControl::Cue, DeckCommand::CueBeat(*time)),
        (JUMP, [Value::Time(time)]) => at_once(DeckControl::Overview, DeckCommand::SeekBeat(*time)),
        (LOOP_OFF, []) => at_once(DeckControl::Loop, DeckCommand::Loop(None)),
        (LOOP, [Value::Length(beats)]) => {
            let command = DeckCommand::Loop(Some(round(*beats)?));
            at_once(DeckControl::Loop, command)
        }
        (ROLL, [Value::Length(beats), Value::Length(long)]) => of_deck(
            DeckControl::Loop,
            DeckCommand::Roll(Some(round(*beats)?)),
            Pace::Beats(*long),
        ),
        (PUT | MOVE | HOLD, [Value::Control(name), Value::Level(level), long @ ..]) => {
            let mut moved = slide(
                name,
                level,
                deck,
                long.first().filter(|_| say.pattern == MOVE),
            )?;
            if let (HOLD, [Value::Length(beats)]) = (say.pattern, long) {
                moved.pace = Pace::Beats(*beats);
            }
            Ok(moved)
        }
        _ => Err("it does nothing here"),
    }
}

/// Undoes what was only for a while. A slider goes back to `level`.
pub(crate) fn back(
    say: &Say,
    deck: Option<DeckId>,
    level: Option<&Level>,
) -> Result<Move, &'static str> {
    match (say.values.first(), level, deck) {
        (Some(Value::Control(name)), Some(level), _) => slide(name, level, deck, None),
        (_, _, Some(deck)) => Ok(Move {
            step: Step::Deck(deck, DeckCommand::Roll(None)),
            controls: vec![Control::Deck(deck, DeckControl::Loop)],
            pace: Pace::AT_ONCE,
        }),
        _ => Err("it cannot go back"),
    }
}

fn round(beats: f64) -> Result<f64, &'static str> {
    let is_loop = range::LOOP.contains(&beats);
    is_loop
        .then_some(beats)
        .ok_or("a loop is from 1/32 beat to 16 bars long")
}

fn slide(
    name: &str,
    level: &Level,
    deck: Option<DeckId>,
    over: Option<&Value>,
) -> Result<Move, &'static str> {
    let pace = match over {
        Some(Value::Length(beats)) => Pace::Beats(*beats),
        _ => Pace::AT_ONCE,
    };
    let Level::Amount(amount, scale) = level else {
        return Err("it does not slide");
    };
    if deck.is_none() && name == TEMPO {
        return Ok(Move {
            step: Step::Bpm(*amount, pace),
            controls: DeckId::ALL
                .map(|deck| Control::Deck(deck, DeckControl::Tempo))
                .into(),
            pace,
        });
    }
    let control = deck.map_or(Some(Control::Crossfader), |deck| Control::on(deck, name));
    let control = control.ok_or("it does not slide")?;
    if over.is_some() && matches!(control, Control::Deck(_, DeckControl::Key)) {
        return Err("the key only changes at once, so say it without `over`");
    }
    if matches!(control, Control::Deck(_, DeckControl::Key)) && amount.fract() != 0.0 {
        return Err("a key is whole semitones away");
    }
    let step = control.step(scale.fraction(*amount) as f32, pace);
    Ok(Move {
        step: step.ok_or("it does not slide")?,
        controls: vec![control],
        pace,
    })
}

/// Where everything is on a deck that has just been given a song, but for its tempo, which loading sees to.
pub(crate) fn at_rest(deck: DeckId) -> impl Iterator<Item = Step> {
    sliders(deck)
        .filter_map(|(_, control)| control.step(control.resting_fraction()?, Pace::AT_ONCE))
}
