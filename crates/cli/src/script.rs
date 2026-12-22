use crate::{Options, Session, facts, fixture::Fixture};
use anyhow::{Context as _, bail, ensure};
use image::RgbaImage;
use std::path::PathBuf;

/// Runs scripts one line at a time. `dj help` describes the language.
pub struct Script {
    session: Session,
    /// Approved screenshots to compare against, and whether to replace them.
    golden: Option<(PathBuf, bool)>,
}

impl Script {
    pub const LANGUAGE: &str = "\
library NAME[:BPM[:SECONDS]]... fill the library with synthetic tracks; no BPM, a damaged file
folder PATH                     fill the library from real music
key KEY                         tap a key; `dj map` lists them
hold KEY SECONDS                hold a key down
click CONTROL                   click a control; `dj map` lists them
drag CONTROL FRACTION           move a slider, 0 (left or bottom) to 1
resize WIDTH HEIGHT             resize the window
wait SECONDS                    let time pass
expect FACT OP VALUE            OP is == != < > or ~ with a tolerance: expect a.bpm ~ 128 0.1
state                           print every fact
shot NAME                       save a screenshot";

    pub fn new(options: Options, golden: Option<(PathBuf, bool)>) -> anyhow::Result<Self> {
        Ok(Self {
            session: Session::new(options)?,
            golden,
        })
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    /// Runs every line, then saves the recordings. A failure also saves the final screen and state.
    pub fn run(&mut self, name: &str, source: &str) -> anyhow::Result<()> {
        let result = source.lines().enumerate().try_for_each(|(index, line)| {
            self.line(line)
                .with_context(|| format!("{name}:{}: {line}", index + 1))
        });
        self.session.save_recordings()?;
        if let Err(error) = result {
            let output = self.session.output().to_owned();
            self.session
                .screenshot()?
                .save(output.join("failure.png"))?;
            return Err(error.context(format!("evidence is in {}", output.display())));
        }
        Ok(())
    }

    pub fn line(&mut self, line: &str) -> anyhow::Result<()> {
        let line = line.split('#').next().unwrap_or_default().trim();
        let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
        let words = rest.split_whitespace().collect::<Vec<_>>();
        match (verb, words.as_slice()) {
            ("", _) => Ok(()),
            ("library", fixtures @ [_, ..]) => {
                let fixtures = fixtures.iter().map(|text| Fixture::parse(text));
                self.session
                    .make_library(&fixtures.collect::<anyhow::Result<Vec<_>>>()?)
            }
            ("folder", [_, ..]) => self.session.open_folder(rest.as_ref()),
            ("key", [key]) => {
                self.session.key_down(key)?;
                self.session.key_up(key)
            }
            ("hold", [key, seconds]) => {
                self.session.key_down(key)?;
                self.session.wait(seconds.parse()?)?;
                self.session.key_up(key)
            }
            ("click", [control]) => self.session.click(control.parse()?),
            ("drag", [control, fraction]) => self.session.drag(control.parse()?, fraction.parse()?),
            ("resize", [width, height]) => self.session.resize(width.parse()?, height.parse()?),
            ("wait", [seconds]) => self.session.wait(seconds.parse()?),
            ("expect", [_, ..]) => facts::check(&self.session.facts()?, rest),
            ("state", []) => {
                for (name, fact) in self.session.facts()? {
                    println!("{name} = {fact}");
                }
                Ok(())
            }
            ("shot", [name]) => self.shot(name),
            _ => bail!("not understood; the language is:\n{}", Self::LANGUAGE),
        }
    }

    fn shot(&mut self, name: &str) -> anyhow::Result<()> {
        let shot = self.session.screenshot()?;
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
        let changed = compare(&golden, &shot)?;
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

/// `None` when the images match, allowing for rounding between machines.
fn compare(golden: &RgbaImage, shot: &RgbaImage) -> anyhow::Result<Option<RgbaImage>> {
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
