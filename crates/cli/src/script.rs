use crate::{Session, e2e, expect, fixture::Fixture};
use anyhow::{Context as _, bail, ensure};
use app::{Act, Control, Line, Mix};
use desktop::MediaKey;
use image::RgbaImage;
use language::{Grammar, Say, Value};
use std::{
    env, fs,
    path::{Path, PathBuf},
    thread,
};

/// Runs scripts: mixes that `import e2e`. `dj help` describes the language.
pub struct Script {
    session: Session,
    /// Approved screenshots, and whether to replace them.
    golden: Option<(PathBuf, bool)>,
    /// Where to look for the mixes it performs.
    folder: PathBuf,
    grammar: Grammar,
}

impl Script {
    /// Goes before a script that is a single test, whose lines are indented under it.
    pub const HEAD: &str = "import e2e\n\ne2e.test \"By hand\"\n";

    pub fn new(output: PathBuf, golden: Option<(PathBuf, bool)>) -> anyhow::Result<Self> {
        Ok(Self {
            session: Session::new(output)?,
            golden,
            folder: PathBuf::new(),
            grammar: e2e::grammar()?,
        })
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn session_mut(&mut self) -> &mut Session {
        &mut self.session
    }

    /// Runs a script, then saves the recordings. A failure also saves the final screen, and keeps
    /// the tracks.
    pub fn run(&mut self, name: &str, source: &str) -> anyhow::Result<()> {
        let result = self.run_all_of(source);
        self.session.save_recordings()?;
        if let Err(error) = result {
            let output = self.session.output().to_owned();
            self.session
                .screenshot(&[])?
                .save(output.join("failure.png"))?;
            let error = error.context(name.to_owned());
            return Err(error.context(format!("evidence is in {}", output.display())));
        }
        self.session.delete_tracks()
    }

    /// Runs one line, as if in a test.
    pub fn line(&mut self, line: &str) -> anyhow::Result<()> {
        self.run_all_of(&format!("{}  {line}\n", Self::HEAD))
    }

    fn run_all_of(&mut self, source: &str) -> anyhow::Result<()> {
        let mix = Mix::parse_with(source, &self.grammar)?;
        let wrong = |row: usize| {
            let line = mix.text.get(row).map_or("", |line| line.trim());
            format!("line {}: {line}", row + 1)
        };
        let is_block = |line: &Line| matches!(line.act, Act::Block(..));
        // Everything between tests is performed together, to keep time as in the app.
        for part in mix
            .lines
            .chunk_by(|one, next| !is_block(one) && !is_block(next))
        {
            if let [
                Line {
                    act: Act::Block(_, says),
                    ..
                },
            ] = part
            {
                for say in says {
                    self.act(say).with_context(|| wrong(say.row))?;
                }
                continue;
            }
            let check = |session: &Session, line: &Line| match &line.act {
                Act::Say(say) => {
                    expect::check(&session.facts()?, say).with_context(|| wrong(say.row))
                }
                _ => Ok(()),
            };
            let row = part.first().map_or(0, |line| line.row);
            let performed = self.session.perform(part, check);
            performed.with_context(|| format!("performing from line {}", row + 1))?;
        }
        Ok(())
    }

    fn act(&mut self, say: &Say) -> anyhow::Result<()> {
        let session = &mut self.session;
        match (say.pattern, say.values.as_slice()) {
            (e2e::KEY, [Value::Text(key)]) => {
                session.key_down(key)?;
                session.key_up(key)
            }
            (e2e::HOLD, [Value::Text(key), long]) => {
                session.key_down(key)?;
                session.wait(session.seconds(long)?)?;
                session.key_up(key)
            }
            (e2e::PRESS, [Value::Text(key)]) => session.key_down(key),
            (e2e::LIFT, [Value::Text(key)]) => session.key_up(key),
            (
                e2e::SWIPE | e2e::SWIPE_SHIFT | e2e::SWIPE_STAY,
                [Value::Number(right), Value::Number(up), long],
            ) => {
                let distance = (*right as f32, *up as f32);
                let has_shift = say.pattern == e2e::SWIPE_SHIFT;
                let stays = say.pattern == e2e::SWIPE_STAY;
                session.swipe(distance, session.seconds(long)?, has_shift, stays)
            }
            (e2e::MOVE, [Value::Number(right), Value::Number(up), long]) => {
                session.move_by((*right as f32, *up as f32), session.seconds(long)?)
            }
            (e2e::HOVER, [Value::Control(name)]) => session.hover(name.parse()?),
            (e2e::CLICK, [Value::Control(name)]) => session.click(name.parse()?, 1),
            (e2e::DOUBLE_CLICK, [Value::Control(name)]) => session.click(name.parse()?, 2),
            (e2e::RIGHT_CLICK, [Value::Control(name)]) => session.right_click(name.parse()?),
            (e2e::GRAB, [Value::Control(name)]) => session.grab(name.parse()?),
            (e2e::RELEASE, []) => session.release(),
            (e2e::DRAG, [Value::Control(name), Value::Level(level)]) => {
                session.slide(name.parse()?, level)
            }
            (e2e::BRING | e2e::DROP, [Value::Text(file), Value::Control(name)]) => {
                let path = match file.contains(',') {
                    true => session.make_track(&Fixture::parse(file)?)?,
                    false => self.folder.join(file),
                };
                session.bring_file(path, name.parse()?)?;
                match say.pattern {
                    e2e::DROP => session.release(),
                    _ => Ok(()),
                }
            }
            (e2e::MEDIA_PLAY, []) => session.press_media_key(MediaKey::Play),
            (e2e::MEDIA_PAUSE, []) => session.press_media_key(MediaKey::Pause),
            (e2e::MEDIA_TOGGLE, []) => session.press_media_key(MediaKey::PlayPause),
            (e2e::CHOOSE, names) => session.choose(&texts(names)),
            _ => self.act_around(say),
        }
    }

    /// Acts on what is around the interface.
    fn act_around(&mut self, say: &Say) -> anyhow::Result<()> {
        let session = &mut self.session;
        match (say.pattern, say.values.as_slice()) {
            (e2e::LIBRARY, songs) => {
                let songs = texts(songs).into_iter().map(Fixture::parse);
                session.make_library(&songs.collect::<anyhow::Result<Vec<_>>>()?)
            }
            (e2e::FOLDER, [Value::Text(folder)]) => session.open_folder(folder.as_ref()),
            (e2e::SETTINGS, lines) => {
                let here = env::current_dir()?.join(&self.folder);
                let text = texts(lines).join("\n");
                let text = text
                    .replace("{here}", &here.to_string_lossy())
                    .replace("{output}", &session.output().to_string_lossy());
                session.change_settings(&text)
            }
            (e2e::PLUG, [Value::Text(name)]) => {
                session.stage().plug(name, 2);
                Ok(())
            }
            (e2e::PLUG_WITH, [Value::Text(name), Value::Number(outputs)]) => {
                ensure!(
                    (1.0..=64.0).contains(outputs) && outputs.fract() == 0.0,
                    "a device has from 1 to 64 outputs"
                );
                session.stage().plug(name, *outputs as u16);
                Ok(())
            }
            (e2e::UNPLUG, [Value::Text(name)]) => session.stage().unplug(name),
            (e2e::RESTART, []) => session.restart(),
            (
                e2e::RESIZE | e2e::RESIZE_AT,
                [Value::Number(width), Value::Number(height), scale @ ..],
            ) => {
                let scale = match scale {
                    [Value::Number(scale)] => *scale as f32,
                    _ => 1.0,
                };
                let is_size = |size: &f64| (1.0..=10_000.0).contains(size);
                ensure!(
                    is_size(width) && is_size(height) && scale > 0.0,
                    "a window has a size"
                );
                session.resize(*width as f32, *height as f32, scale)
            }
            (e2e::PERFORM, [Value::Text(path)]) => {
                let copy = session.copy_mix(&self.folder.join(path))?;
                session.play_mix(&copy)
            }
            (e2e::EDIT, [Value::Text(words), Value::Text(others)]) => session.edit(words, others),
            (e2e::WAIT, [long]) => session.wait(session.seconds(long)?),
            (e2e::STATE, []) => {
                for (name, shown) in session.facts()? {
                    let shown = shown.map_or_else(String::new, |level| format!(" == {level}"));
                    println!("{name}{shown}");
                }
                Ok(())
            }
            (e2e::SHOT, [Value::Text(name)]) => self.shot(name, &[]),
            (e2e::SHOT_OF, [Value::Text(name), controls @ ..]) => {
                let controls = controls.iter().map(|control| control.to_string().parse());
                self.shot(name, &controls.collect::<anyhow::Result<Vec<_>>>()?)
            }
            _ => expect::check(&session.facts()?, say),
        }
    }

    fn shot(&mut self, name: &str, controls: &[Control]) -> anyhow::Result<()> {
        let shot = self.session.screenshot(controls)?;
        let path = self.session.output().join(format!("{name}.png"));
        shot.save(&path)?;
        println!("{}", path.display());
        let Some((folder, bless)) = &self.golden else {
            return Ok(());
        };
        let approved = folder.join(format!("{name}.png"));
        if *bless {
            std::fs::create_dir_all(folder)?;
            shot.save(&approved)?;
            return Ok(());
        }
        let golden = image::open(&approved)
            .with_context(|| format!("no approved {name}; look at the shot, then `make bless`"))?
            .into_rgba8();
        let changed = difference(&golden, &shot)?;
        if let Some(difference) = changed {
            let path = self.session.output().join(format!("{name}.diff.png"));
            difference.save(&path)?;
            bail!(
                "{name} looks different; changes are red in {}",
                path.display()
            );
        }
        Ok(())
    }
}

fn texts(values: &[Value]) -> Vec<&str> {
    let texts = values.iter().filter_map(|value| match value {
        Value::Text(text) => Some(text.as_str()),
        _ => None,
    });
    texts.collect()
}

/// Why scripts are run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    Run,
    /// With a film of each.
    Film,
    /// To compare screenshots with the approved ones.
    Check,
    /// To replace the approved screenshots.
    Bless,
}

/// Runs script files in parallel, each in its own folder of `output`.
pub fn run_all(scripts: &[impl AsRef<Path> + Sync], output: &Path, aim: Aim) -> anyhow::Result<()> {
    let run = |path: &Path| {
        let name = path.file_stem().unwrap_or_default();
        let source =
            fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let golden = matches!(aim, Aim::Check | Aim::Bless)
            .then(|| (path.with_extension("golden"), aim == Aim::Bless));
        let mut script = Script::new(output.join(name), golden)?;
        if aim == Aim::Film {
            script.session.begin_film()?;
        }
        script.folder = path.parent().unwrap_or(Path::new("")).to_owned();
        script.run(&path.to_string_lossy(), &source)?;
        println!("ok {}", name.display());
        anyhow::Ok(())
    };
    let failures = thread::scope(|scope| {
        let running = scripts
            .iter()
            .map(|path| scope.spawn(move || run(path.as_ref())))
            .collect::<Vec<_>>();
        running
            .into_iter()
            .filter_map(|script| match script.join() {
                Ok(result) => result.err(),
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .map(|error| format!("{error:?}"))
            .collect::<Vec<_>>()
    });
    ensure!(failures.is_empty(), "{}", failures.join("\n\n"));
    Ok(())
}

/// `None` when the images match, allowing for rounding between machines.
fn difference(golden: &RgbaImage, shot: &RgbaImage) -> anyhow::Result<Option<RgbaImage>> {
    const TOLERANCE: u8 = 8;
    const PIXELS: usize = 20;
    ensure!(
        golden.dimensions() == shot.dimensions(),
        "the screenshot size changed"
    );
    let mut difference = shot.clone();
    let mut changed = 0;
    for ((a, b), out) in golden
        .pixels()
        .zip(shot.pixels())
        .zip(difference.pixels_mut())
    {
        if a.0.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) > TOLERANCE) {
            changed += 1;
            *out = image::Rgba([255, 0, 0, 255]);
        } else {
            out.0 = out.0.map(|value| value / 3);
            out.0[3] = 255;
        }
    }
    Ok((changed > PIXELS).then_some(difference))
}
