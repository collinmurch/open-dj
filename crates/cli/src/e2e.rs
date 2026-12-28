//! What scripts can say besides mixing: hands, devices and checks. Mixes have it once they `import
//! e2e`.

use app::Control;
use language::{Form, Grammar, Holds, Moves, Package, Place, Thing};

use crate::facts;

pub const TEST: &str = "test TEXT";
pub const LIBRARY: &str = "library TEXT, ...";
pub const FOLDER: &str = "folder TEXT";
pub const PERFORM: &str = "perform TEXT";
pub const EDIT: &str = "edit TEXT to TEXT";
pub const SETTINGS: &str = "settings TEXT, ...";
pub const PLUG: &str = "plug TEXT";
pub const PLUG_WITH: &str = "plug TEXT with NUMBER outputs";
pub const UNPLUG: &str = "unplug TEXT";
pub const RESIZE: &str = "resize NUMBER by NUMBER";
pub const RESIZE_AT: &str = "resize NUMBER by NUMBER at scale NUMBER";
pub const RESTART: &str = "restart";
pub const WAIT: &str = "wait DURATION";
pub const KEY: &str = "key TEXT";
pub const PRESS: &str = "press TEXT";
pub const LIFT: &str = "lift TEXT";
pub const HOLD: &str = "hold TEXT for DURATION";
pub const SWIPE: &str = "swipe right NUMBER up NUMBER over DURATION";
pub const SWIPE_SHIFT: &str = "swipe right NUMBER up NUMBER over DURATION with shift";
pub const SWIPE_STAY: &str = "swipe right NUMBER up NUMBER over DURATION and stay";
pub const MOVE: &str = "move right NUMBER up NUMBER over DURATION";
pub const HOVER: &str = "hover CONTROL";
pub const CLICK: &str = "click CONTROL";
pub const RIGHT_CLICK: &str = "right click CONTROL";
pub const DOUBLE_CLICK: &str = "double click CONTROL";
pub const GRAB: &str = "grab CONTROL";
pub const RELEASE: &str = "release";
pub const DRAG: &str = "drag CONTROL to VALUE";
pub const DROP: &str = "drop TEXT on CONTROL";
pub const BRING: &str = "bring TEXT on CONTROL";
pub const MEDIA_PLAY: &str = "media play";
pub const MEDIA_PAUSE: &str = "media pause";
pub const MEDIA_TOGGLE: &str = "media toggle";
pub const CHOOSE: &str = "choose TEXT, ...";
pub const EXPECT: &str = "expect CONTROL";
pub const EXPECT_NO: &str = "expect no CONTROL";
pub const EXPECT_IS: &str = "expect CONTROL == VALUE";
pub const EXPECT_NEAR: &str = "expect CONTROL == VALUE within NUMBER";
pub const EXPECT_NOT: &str = "expect CONTROL != VALUE";
pub const EXPECT_LESS: &str = "expect CONTROL < VALUE";
pub const EXPECT_MORE: &str = "expect CONTROL > VALUE";
pub const STATE: &str = "state";
pub const SHOT: &str = "shot TEXT";
pub const SHOT_OF: &str = "shot TEXT of CONTROL, ...";

const fn form(pattern: &'static str, example: &'static str, about: &'static str) -> Form {
    Form {
        places: &[Place::Block],
        pattern,
        about,
        example,
        moves: Moves::Nothing,
    }
}

/// Takes no time, so it is allowed in a mix too.
const fn check(pattern: &'static str, example: &'static str, about: &'static str) -> Form {
    Form {
        places: &[Place::Block, Place::Moment],
        ..form(pattern, example, about)
    }
}

const FORMS: [Form; 44] = [
    Form {
        places: &[Place::Left],
        ..form(
            TEST,
            "test \"A song starts on the beat\"",
            "once all before it has happened, do what is under it, one thing after another",
        )
    },
    form(
        LIBRARY,
        "library \"Low Tide, 120 bpm, 40 seconds\", \"Damaged\"",
        "fill the library with made up songs. One with only a title is a damaged file, and one \
         whose title has a / is in a folder",
    ),
    form(
        FOLDER,
        "folder \"/Music\"",
        "fill the library with real music",
    ),
    form(
        PERFORM,
        "perform \"mixes/cuts.dj\"",
        "open a mix, as from the menu, and go on while it plays. It is found from where the script is, \
         and copied, so that it can be edited",
    ),
    form(
        EDIT,
        "edit \"over 1 bar\" to \"over 2 bars\"",
        "change these words, which are there once, in the file last opened in the text editor, and save it",
    ),
    form(
        SETTINGS,
        "settings \"mixes.lead_time = 2\"",
        "save these lines as the settings, in another app, and come back. {here} is where the \
         script is, and {output} is what is made as it runs",
    ),
    form(
        PLUG,
        "plug \"Headset\"",
        "connect a sound device, with two outputs",
    ),
    form(
        PLUG_WITH,
        "plug \"Mixer\" with 4 outputs",
        "connect a larger one",
    ),
    form(UNPLUG, "unplug \"Headset\"", "disconnect a sound device"),
    form(RESIZE, "resize 1280 by 800", "resize the window"),
    form(
        RESIZE_AT,
        "resize 1280 by 800 at scale 2",
        "the same on another display; Retina is 2",
    ),
    form(RESTART, "restart", "quit, and open again"),
    form(WAIT, "wait 1.5 seconds", "let time go by"),
    form(
        KEY,
        "key \"shift-5\"",
        "tap a key; `dj map` lists them. shift- and alt- hold that too. Whatever is held, a left \
         hand must be able to hold it",
    ),
    form(
        PRESS,
        "press \"space\"",
        "press a key, and keep it down. shift and alt are keys too",
    ),
    form(LIFT, "lift \"space\"", "let that key up"),
    form(
        HOLD,
        "hold \"1\" for 1 second",
        "keep a key down for a while",
    ),
    form(
        SWIPE,
        "swipe right 0 up -60 over 0.2 seconds",
        "slide two fingers on the trackpad by so many pixels, and lift them",
    ),
    form(
        SWIPE_SHIFT,
        "swipe right 40 up 0 over 2 seconds with shift",
        "the same with the shift key down",
    ),
    form(
        SWIPE_STAY,
        "swipe right 40 up 0 over 0.1 seconds and stay",
        "the same, but leave the fingers on the trackpad until the end of another swipe",
    ),
    form(
        MOVE,
        "move right 6 up 0 over 0.1 seconds",
        "move the pointer by so many pixels",
    ),
    form(HOVER, "hover track 2", "point at a control"),
    form(CLICK, "click play on deck a", "click a control"),
    form(
        RIGHT_CLICK,
        "right click performance tab",
        "click a control with the other mouse button",
    ),
    form(
        DOUBLE_CLICK,
        "double click track 0",
        "double click a control",
    ),
    form(
        GRAB,
        "grab waveform on deck a",
        "press the mouse on a control, and keep it down",
    ),
    form(RELEASE, "release", "let the mouse button up"),
    form(
        DRAG,
        "drag low on deck a to flat",
        "move a slider with the mouse",
    ),
    form(
        DROP,
        "drop \"mixes/cuts.dj\" on deck a",
        "drop a file or a folder from the Finder on a control. It is found from where the script \
         is, unless it is a made up song as for `library`, with its bpm",
    ),
    form(
        BRING,
        "bring \"mixes/cuts.dj\" on deck a",
        "the same, but keep hold of it",
    ),
    form(MEDIA_PLAY, "media play", "press that media key"),
    form(MEDIA_PAUSE, "media pause", "press that media key"),
    form(
        MEDIA_TOGGLE,
        "media toggle",
        "press the media key that plays or pauses",
    ),
    form(
        CHOOSE,
        "choose \"View\", \"Music\"",
        "choose from the menu bar, by the names on the way",
    ),
    check(EXPECT, "expect line 3", "it is there to be seen"),
    check(
        EXPECT_NO,
        "expect no line 3",
        "it is not there, or has nothing to show",
    ),
    check(
        EXPECT_IS,
        "expect low on deck a == flat",
        "it shows this, to as many digits as it shows. In a mix, that is once all else of the moment \
         has begun",
    ),
    check(
        EXPECT_NEAR,
        "expect position on deck a == 0:07.5 within 0.1",
        "it is no further from this than that, in the same unit, or in seconds or beats",
    ),
    check(
        EXPECT_NOT,
        "expect low on deck a != flat",
        "it shows something else",
    ),
    check(EXPECT_LESS, "expect peak on main < 0.1%", "it is less"),
    check(EXPECT_MORE, "expect peak on main > 10%", "it is more"),
    form(STATE, "state", "print all that there is to expect"),
    form(
        SHOT,
        "shot \"playing\"",
        "save a screenshot, which is compared with the approved one",
    ),
    form(
        SHOT_OF,
        "shot \"playing\" of deck a, deck b",
        "the same, of only the part of the window with these in it",
    ),
];

pub fn package() -> Package {
    let thing = |name: String, holds| Thing {
        places: &[Place::Block, Place::Moment],
        name,
        holds,
        rest: None,
    };
    let numbered = Control::NUMBERED.map(|name| thing(name.into(), Holds::Text));
    let controls = Control::all().map(|control| thing(control.to_string(), facts::holds(control)));
    let others = facts::others().map(|(name, holds)| thing(name, holds));
    Package {
        name: "e2e",
        forms: FORMS.to_vec(),
        things: numbered.into_iter().chain(controls).chain(others).collect(),
    }
}

pub fn grammar() -> anyhow::Result<Grammar> {
    app::grammar(vec![package()]).map_err(anyhow::Error::msg)
}
