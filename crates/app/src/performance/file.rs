//! Opens the file of a mix, and hears of every change to it for as long as the mix is performed.

use super::revising::Revision;
use crate::{DjView, Mix, page::Page};
use anyhow::Context as _;
use futures_channel::mpsc;
use gpui::{AppContext as _, Context, Task};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

const TOLD: Duration = Duration::from_secs(3);

/// Where the mix being performed is written.
pub(crate) struct File {
    path: PathBuf,
    /// What it says now, if the mix does not go so yet.
    pub(super) revision: Option<Revision>,
    /// The mix was past its end when the rest of it was taken away, which may only be for now.
    pub(super) is_cut_short: bool,
    /// Lasts for as long as it is worth saying that the mix goes as the file now says.
    told: Option<Task<()>>,
    _following: Task<()>,
}

impl File {
    /// Nor is it worth saying any more that one was taken in.
    pub(super) fn forget_revision(&mut self) {
        (self.revision, self.told) = (None, None);
    }

    /// Says for a while that the mix goes as its file says.
    pub(super) fn tell_taken_in(&mut self, cx: &mut Context<DjView>) {
        self.told = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(TOLD).await;
            view.update(cx, |view, cx| {
                if let Some(file) = view.file_mut() {
                    file.told = None;
                }
                cx.notify();
            })
            .ok();
        }));
    }

    pub(super) fn is_told(&self) -> bool {
        self.told.is_some()
    }
}

fn read(path: &Path) -> anyhow::Result<String> {
    #[expect(clippy::disallowed_methods, reason = "it is in the background")]
    let text = fs::read_to_string(path);
    text.with_context(|| name(path))
}

fn parse(path: &Path, text: &str) -> anyhow::Result<Mix> {
    Mix::parse(text).with_context(|| name(path))
}

fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

impl DjView {
    /// Gets the mix in a file ready on the decks, to be played from its start.
    pub fn load_mix(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.open_mix(path, true, cx);
    }

    pub fn play_mix(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.open_mix(path, false, cx);
    }

    fn open_mix(&mut self, path: PathBuf, waits: bool, cx: &mut Context<Self>) {
        cx.add_recent_document(&path);
        let read = cx.background_spawn(async move {
            let text = read(&path)?;
            let mix = parse(&path, &text)?;
            anyhow::Ok((path, text, mix))
        });
        cx.spawn(async move |view, cx| {
            let mix = read.await;
            view.update(cx, |view, cx| match mix {
                Ok((path, text, mix)) => {
                    let title = path.file_stem().unwrap_or_default().to_string_lossy();
                    let page = Page::new(title.into_owned().into(), &mix);
                    let file = File {
                        revision: None,
                        is_cut_short: false,
                        told: None,
                        _following: view.follow_file(path.clone(), text, cx),
                        path,
                    };
                    view.start_performing(Some((page, file)), mix.lines, waits, cx);
                }
                Err(error) => view.report(error, cx),
            })
            .ok();
        })
        .detach();
    }

    /// `text` is what it said when it was last read.
    fn follow_file(&self, path: PathBuf, mut text: String, cx: &mut Context<Self>) -> Task<()> {
        let (sender, mut news) = mpsc::unbounded();
        let desktop = self.system.desktop.clone();
        let watch = cx.background_spawn({
            let path = path.clone();
            async move {
                let changed = move || _ = sender.unbounded_send(());
                desktop.watch(&path, Box::new(changed))
            }
        });
        cx.spawn(async move |view, cx| {
            let _watch = match watch.await {
                Ok(watch) => watch,
                Err(error) => {
                    view.update(cx, |view, cx| view.report(error, cx)).ok();
                    return;
                }
            };
            // Read at once, as it may have changed before it was watched.
            loop {
                let path = path.clone();
                let reading = cx.background_spawn(async move {
                    // One that is gone may be about to be replaced.
                    let new = read(&path).ok().filter(|new| *new != text);
                    let mix = new.as_ref().map(|new| parse(&path, new));
                    (new.unwrap_or(text), mix)
                });
                let mix;
                (text, mix) = reading.await;
                if let Some(mix) = mix
                    && view.update(cx, |view, cx| view.revise(mix, cx)).is_err()
                {
                    return;
                }
                if news.recv().await.is_err() {
                    return;
                }
            }
        })
    }

    fn file_mut(&mut self) -> Option<&mut File> {
        self.performance.as_mut()?.file.as_mut()
    }

    /// Opens the mix being performed in a text editor.
    pub(crate) fn edit_mix(&mut self, cx: &mut Context<Self>) {
        if let Some(file) = self.file_mut() {
            let path = file.path.clone();
            self.edit(path, cx);
        }
    }
}
