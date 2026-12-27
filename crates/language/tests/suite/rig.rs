//! A small language to test with: some mixing, and a package that has a block and something for a moment.

use language::{Does, Form, Grammar, Holds, Line, Mix, Moves, Package, Place, Scale, Thing};

static DB: Scale = Scale {
    unit: "db",
    range: -26.0..=6.0,
    is_signed: true,
    decimals: 1,
    names: &[("off", -26.0), ("flat", 0.0)],
};
static KEY: Scale = Scale {
    unit: " semitones",
    range: -12.0..=12.0,
    is_signed: true,
    decimals: 0,
    names: &[],
};
static BPM: Scale = Scale {
    unit: "",
    range: 20.0..=300.0,
    is_signed: false,
    decimals: 2,
    names: &[],
};

pub fn form(places: &'static [Place], pattern: &'static str, example: &'static str) -> Form {
    Form {
        places,
        pattern,
        about: "",
        example,
        moves: match pattern {
            _ if pattern.ends_with("for LENGTH") => Moves::ThereAndBack,
            _ if pattern.starts_with("CONTROL to") => Moves::There,
            _ => Moves::Nothing,
        },
    }
}

pub fn thing(places: &'static [Place], name: &str, holds: Holds, rest: Option<f64>) -> Thing {
    Thing {
        places,
        name: name.into(),
        holds,
        rest,
    }
}

pub fn mixing() -> Package {
    use Place::{Moment, Setting, Song};
    Package {
        name: "mixing",
        forms: vec![
            form(&[Song], "play", "play"),
            form(&[Song], "stop", "stop"),
            form(&[Song], "jump to MARK", "jump to verse"),
            form(&[Song, Setting], "loop LENGTH", "loop 1 beat"),
            form(&[Song], "loop off", "loop off"),
            form(&[Song], "roll LENGTH for LENGTH", "roll 1/2 beat for 1 bar"),
            form(&[Setting], "cue at TIME", "cue at 2:25"),
            form(&[Song, Setting], "CONTROL to VALUE", "low to -6db"),
            form(
                &[Song],
                "CONTROL to VALUE over LENGTH",
                "low to -6db over 2 bars",
            ),
            form(
                &[Song],
                "CONTROL to VALUE for LENGTH",
                "low to -6db for 2 bars",
            ),
            form(&[Moment], "CONTROL to VALUE", "tempo to 127.5"),
            form(
                &[Moment],
                "CONTROL to VALUE over LENGTH",
                "tempo to 127.5 over 1 bar",
            ),
            form(
                &[Moment],
                "CONTROL to VALUE for LENGTH",
                "tempo to 127.5 for 1 bar",
            ),
        ],
        things: vec![
            thing(&[Song, Setting], "low", Holds::Amount(&DB), Some(0.0)),
            thing(&[Song, Setting], "key", Holds::Amount(&KEY), Some(0.0)),
            thing(&[Moment], "tempo", Holds::Amount(&BPM), None),
        ],
    }
}

/// It has a `tempo` too, which is nothing to do with the one for mixing.
pub fn lab() -> Package {
    use Place::{Block, Left, Moment};
    Package {
        name: "lab",
        forms: vec![
            form(&[Left], "test TEXT", "test \"A song starts\""),
            form(
                &[Block, Moment],
                "expect CONTROL == VALUE",
                "expect loop on deck a == off",
            ),
            form(&[Block, Moment], "expect no CONTROL", "expect no row 3"),
            form(&[Block], "look at CONTROL, ...", "look at row 3, tempo"),
            form(&[Block], "tempo TEXT", "tempo \"fast\""),
            form(&[Block], "wait DURATION", "wait 1.5 seconds"),
            form(&[Block], "move NUMBER by NUMBER", "move -40 by 0.5"),
        ],
        things: vec![
            thing(&[Block, Moment], "loop on deck a", Holds::Length, None),
            thing(&[Block, Moment], "play on deck a", Holds::Switch, None),
            thing(&[Block, Moment], "position on deck a", Holds::Time, None),
            thing(&[Block, Moment], "message", Holds::Text, None),
            thing(&[Block, Moment], "row N", Holds::Nothing, None),
            thing(&[Block, Moment], "tempo", Holds::Amount(&BPM), None),
        ],
    }
}

pub fn grammar() -> Grammar {
    Grammar::new(mixing(), vec![lab()]).unwrap()
}

pub fn read(text: &str) -> Result<Mix, language::Error> {
    Mix::read(text, &grammar())
}

/// What happens, and when: the beats since the last `at`, and then what is said, if anything.
pub fn told(text: &str) -> Vec<String> {
    tell(&read(text).unwrap_or_else(|error| panic!("{error}")))
}

pub fn tell(mix: &Mix) -> Vec<String> {
    let mut beats = 0.0;
    let told = |line: &Line| {
        let song = |song: Option<usize>| {
            song.map_or(String::new(), |song| format!("{}.", mix.songs[song].name))
        };
        let what = match &line.does {
            Does::Prepare(song) => format!("prepare {}", mix.songs[*song].name),
            Does::At(at) => {
                beats = 0.0;
                at.map_or("start".into(), |(song, time)| {
                    format!("{} at {time}", mix.songs[song].name)
                })
            }
            Does::Wait { beats: more, .. } => {
                beats += more;
                return None;
            }
            Does::Say(say) => {
                let values = say.values.iter().map(|value| format!(" {value}"));
                let first = say.pattern.split(' ').next().unwrap();
                format!("{}{first}{}", song(say.song), values.collect::<String>())
            }
            Does::Back(say, level) => {
                let level = level
                    .as_ref()
                    .map_or(String::new(), |level| format!(" to {level}"));
                format!("{}back{level}", song(say.song))
            }
            Does::Block(say, says) => format!("{} of {}", say.package, says.len()),
        };
        Some(format!("{beats} {what}"))
    };
    mix.lines.iter().filter_map(told).collect()
}
