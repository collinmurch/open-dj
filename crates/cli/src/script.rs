use crate::{Session, facts, fixture::Fixture};
use anyhow::{Context as _, bail, ensure};
use app::{Control, Parser, without_comment};
use desktop::MediaKey;
use image::RgbaImage;
use std::{
    env, fs,
    path::{Path, PathBuf},
    thread,
};

/// Runs scripts one line at a time. `dj help` describes the language.
pub struct Script {
    session: Session,
    /// Approved screenshots to compare against, and whether to replace them.
    golden: Option<(PathBuf, bool)>,
    /// Where the mixes it performs are looked for.
    folder: PathBuf,
    /// Reads the lines that a mix may have too.
    parser: Parser,
}

impl Script {
    /// What scripts have besides the language of mixes: hands, devices and checks.
    pub const LANGUAGE: &str = "\
library NAME[:BPM[:SECONDS]]... fill the library with synthetic tracks; no BPM, a damaged file
                                _ in a name is a space, and / puts it in a folder
folder PATH                     fill the library from real music
perform PATH                    open a mix, as from the menu, and go on while it plays; PATH is from
                                where the script is
wait SECONDS                    let time pass
key KEY                         tap a key; `dj map` lists them; shift-KEY and alt-KEY hold that too
hold KEY SECONDS                hold a key down
press KEY                       press a key, and keep it down
lift KEY                        let that key up
swipe RIGHT UP SECONDS [shift]  slide two fingers on the trackpad by so many pixels, then lift them
hover CONTROL                   point at a control; `dj map` lists them
click CONTROL                   click a control
double CONTROL                  double click a control
drag CONTROL FRACTION           move a slider, 0 (left or bottom) to 1
grab CONTROL                    press the mouse on a control, and keep it down
move RIGHT UP SECONDS           move the pointer by so many pixels, taking that long
release                         let the mouse button up
drop FILE CONTROL               drop a file or a folder from the Finder on a control; FILE is from where
                                the script is, or a synthetic track as for `library`, with its BPM
bring FILE CONTROL              the same, but keep hold of it over the control, until `release`
media KEY                       press a media key: play, pause or play_pause
choose MENU > ITEM              choose from the menu bar, through any menus between
settings LINE[; LINE]...        save the settings as these lines, in another app, and come back; {here}
                                is where the script is, and {output} what is made as it runs
plug NAME[:CHANNELS]            connect a sound device
unplug NAME                     disconnect a sound device
resize WIDTH HEIGHT [SCALE]     resize the window; SCALE is 2 on a Retina display
restart                         quit and open again
expect FACT OP VALUE            OP is == != < > or ~ with a tolerance: expect a.bpm ~ 128 0.1
state                           print every fact
shot NAME [CONTROL]...          save a screenshot, of only the part of the window with those controls
                                if there are any";

    pub fn new(output: PathBuf, golden: Option<(PathBuf, bool)>) -> anyhow::Result<Self> {
        Ok(Self {
            session: Session::new(output)?,
            golden,
            folder: PathBuf::new(),
            parser: Parser::for_scripts(),
        })
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn session_mut(&mut self) -> &mut Session {
        &mut self.session
    }

    /// Runs every line, then saves the recordings. A failure also saves the final screen and state.
    pub fn run(&mut self, name: &str, source: &str) -> anyhow::Result<()> {
        let lines = source.lines().enumerate().collect::<Vec<_>>();
        // Lines of a mix are performed together, as in the app, to keep time.
        let mut parts = lines.chunk_by(|(_, one), (_, next)| !is_own(one) && !is_own(next));
        let result = parts.try_for_each(|part| {
            let says = |(_, line): &&(usize, &str)| !without_comment(line).trim().is_empty();
            let (number, line) = part.iter().find(says).unwrap_or(&part[0]);
            self.part(part)
                .with_context(|| format!("{name}:{}: {line}", number + 1))
        });
        self.session.save_recordings()?;
        if let Err(error) = result {
            let output = self.session.output().to_owned();
            self.session
                .screenshot(&[])?
                .save(output.join("failure.png"))?;
            return Err(error.context(format!("evidence is in {}", output.display())));
        }
        Ok(())
    }

    /// Runs one line, to its end.
    pub fn line(&mut self, line: &str) -> anyhow::Result<()> {
        self.part(&[(0, line)])
    }

    /// Runs a line that only scripts have, or numbered lines that mixes have too.
    fn part(&mut self, lines: &[(usize, &str)]) -> anyhow::Result<()> {
        if let [(_, line)] = lines
            && is_own(line)
        {
            return self.act(without_comment(line).trim());
        }
        let lines = self.parser.parse(lines.iter().copied())?;
        if lines.is_empty() {
            return Ok(());
        }
        self.session.perform(lines)
    }

    /// Does what one line says, of those that only scripts have.
    fn act(&mut self, line: &str) -> anyhow::Result<()> {
        let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
        let words = rest.split_whitespace().collect::<Vec<_>>();
        match (verb, words.as_slice()) {
            ("key", [key]) => {
                self.session.key_down(key)?;
                self.session.key_up(key)
            }
            ("hold", [key, seconds]) => {
                self.session.key_down(key)?;
                self.session.wait(seconds.parse()?)?;
                self.session.key_up(key)
            }
            ("press", [key]) => self.session.key_down(key),
            ("lift", [key]) => self.session.key_up(key),
            ("swipe", [right, up, seconds, shift @ ..]) if matches!(shift, [] | ["shift"]) => {
                let distance = (right.parse()?, up.parse()?);
                self.session
                    .swipe(distance, seconds.parse()?, !shift.is_empty())
            }
            ("hover", [control]) => self.session.hover(control.parse()?),
            ("click", [control]) => self.session.click(control.parse()?, 1),
            ("double", [control]) => self.session.click(control.parse()?, 2),
            ("grab", [control]) => self.session.grab(control.parse()?),
            ("move", [right, up, seconds]) => {
                let distance = (right.parse()?, up.parse()?);
                self.session.move_by(distance, seconds.parse()?)
            }
            ("release", []) => self.session.release(),
            ("bring" | "drop", [file, control]) => {
                let path = match file.contains(':') {
                    true => self.session.make_track(&Fixture::parse(file)?)?,
                    false => self.folder.join(file),
                };
                self.session.bring_file(path, control.parse()?)?;
                match verb {
                    "drop" => self.session.release(),
                    _ => Ok(()),
                }
            }
            ("media", [key]) => self.session.press_media_key(match *key {
                "play" => MediaKey::Play,
                "pause" => MediaKey::Pause,
                "play_pause" => MediaKey::PlayPause,
                _ => bail!("no media key {key}"),
            }),
            ("choose", [_, ..]) => {
                let names = rest.split('>').map(str::trim).collect::<Vec<_>>();
                self.session.choose(&names)
            }
            ("drag", [control, fraction]) => {
                self.session.slide(control.parse()?, fraction.parse()?)
            }
            (_, words) => self.act_around(verb, words, rest),
        }
    }

    /// What is not done to the interface, but around it.
    fn act_around(&mut self, verb: &str, words: &[&str], rest: &str) -> anyhow::Result<()> {
        match (verb, words) {
            ("library", fixtures @ [_, ..]) => {
                let fixtures = fixtures.iter().map(|text| Fixture::parse(text));
                self.session
                    .make_library(&fixtures.collect::<anyhow::Result<Vec<_>>>()?)
            }
            ("folder", [_, ..]) => self.session.open_folder(rest.as_ref()),
            ("settings", _) => {
                let here = env::current_dir()?.join(&self.folder);
                let text = rest
                    .replace("{here}", &here.to_string_lossy())
                    .replace("{output}", &self.session.output().to_string_lossy())
                    .replace("; ", "\n");
                self.session.change_settings(&text)
            }
            ("plug", [device]) => {
                let (name, channels) = device.split_once(':').unwrap_or((device, "2"));
                self.session.stage().plug(name, channels.parse()?);
                Ok(())
            }
            ("unplug", [name]) => self.session.stage().unplug(name),
            ("restart", []) => self.session.restart(),
            ("resize", [width, height, scale @ ..]) if scale.len() < 2 => {
                let scale = scale.first().map_or(Ok(1.0), |scale| scale.parse())?;
                self.session.resize(width.parse()?, height.parse()?, scale)
            }
            ("perform", [_, ..]) => self.session.play_mix(&self.folder.join(rest)),
            ("wait", [seconds]) => self.session.wait(seconds.parse()?),
            ("expect", [_, ..]) => facts::check(&self.session.facts()?, rest),
            ("state", []) => {
                for (name, fact) in self.session.facts()? {
                    println!("{name} = {fact}");
                }
                Ok(())
            }
            ("shot", [name, controls @ ..]) => {
                let controls = controls.iter().map(|control| control.parse());
                self.shot(name, &controls.collect::<anyhow::Result<Vec<_>>>()?)
            }
            _ => bail!("not understood; the language is:\n{}", Self::LANGUAGE),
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

/// Whether only scripts have such a line.
fn is_own(line: &str) -> bool {
    let verb = without_comment(line).split_whitespace().next();
    let mut own = Script::LANGUAGE.lines();
    verb.is_some() && own.any(|line| line.split(' ').next() == verb)
}

/// What scripts are run for, besides what they expect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    /// To see what they do.
    Run,
    /// The same, with a film of it.
    Film,
    /// Their screenshots must match the approved ones.
    Check,
    /// They replace the approved ones.
    Bless,
}

/// Runs script files side by side, each in its own folder of `output`.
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
