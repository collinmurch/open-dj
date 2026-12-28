//! Divides the window between its panes. `panes.rs` draws them.

use crate::{tabs, theme::HAIRLINE};
use gpui::{Pixels, Point, Size};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const BAR: f32 = 40.0;

const LEAST_DECK_HEIGHT: f32 = 180.0;
/// Any narrower, and button labels meet their keys.
const LEAST_DECK_WIDTH: f32 = 326.0;
const LEAST_LIBRARY: f32 = tabs::LEAST_HEIGHT;
/// For the list beside the tabs.
const LEAST_LIST: f32 = 480.0;
/// How close an edge must come to its original place to snap to it.
const SNAP: f32 = 10.0;

/// A part of the window that can be resized and closed. The decks get the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pane {
    /// Both moving waveforms. Its size is the height of each.
    Waveforms,
    Mixer,
    /// The tabs and their lists. Its size is the height of the decks above it, so that the library
    /// grows with the window.
    Library,
    /// The tabs, within the library.
    Sidebar,
}

/// Everything that differs between panes, except their largest size.
struct Rule {
    usual: f32,
    least: f32,
    /// Change of size per pixel that an edge is pulled outwards.
    growth: f32,
}

impl Pane {
    const ALL: [Self; 4] = [Self::Waveforms, Self::Mixer, Self::Library, Self::Sidebar];

    fn rule(self) -> Rule {
        let (usual, least, growth) = match self {
            Self::Waveforms => (110.0, 32.0, 0.5),
            // Both sides move together, so the decks stay equally wide.
            Self::Mixer => (536.0, 498.0, 2.0),
            Self::Library => (270.0, LEAST_DECK_HEIGHT, -1.0),
            Self::Sidebar => (168.0, 110.0, 1.0),
        };
        Rule {
            usual,
            least,
            growth,
        }
    }

    pub fn edges(self) -> impl Iterator<Item = Edge> {
        Edge::ALL
            .into_iter()
            .filter(move |edge| edge.pane() == self)
    }

    /// The space it takes at this size, including the lines at its edges.
    fn extent(self, size: f32) -> f32 {
        match self {
            // The decks have a line between them even without it.
            Self::Mixer => size + 2.0 * HAIRLINE,
            _ if size == 0.0 => 0.0,
            Self::Waveforms => 2.0 * (size + HAIRLINE),
            Self::Library | Self::Sidebar => size + HAIRLINE,
        }
    }

    /// The least space its content needs. Smaller while opening or closing, it is clipped.
    pub fn least_inside(self) -> f32 {
        match self {
            Self::Waveforms => self.extent(self.rule().least) - HAIRLINE,
            Self::Library => LEAST_LIBRARY,
            Self::Mixer | Self::Sidebar => self.rule().least,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

impl Side {
    /// Whether an edge on this side is vertical.
    pub fn is_upright(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    /// How much of a movement is outwards.
    fn outward(self, by: Point<Pixels>) -> f32 {
        f32::from(match self {
            Self::Top => -by.y,
            Self::Bottom => by.y,
            Self::Left => -by.x,
            Self::Right => by.x,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Edge {
    Waveforms,
    /// Between the decks and the library.
    Decks,
    MixerLeft,
    MixerRight,
    Sidebar,
}

impl Edge {
    pub const ALL: [Self; 5] = [
        Self::Waveforms,
        Self::Decks,
        Self::MixerLeft,
        Self::MixerRight,
        Self::Sidebar,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Waveforms => "waveforms edge",
            Self::Decks => "decks edge",
            Self::MixerLeft => "left mixer edge",
            Self::MixerRight => "right mixer edge",
            Self::Sidebar => "sidebar edge",
        }
    }

    pub fn pane(self) -> Pane {
        match self {
            Self::Waveforms => Pane::Waveforms,
            Self::Decks => Pane::Library,
            Self::MixerLeft | Self::MixerRight => Pane::Mixer,
            Self::Sidebar => Pane::Sidebar,
        }
    }

    pub fn side(self) -> Side {
        match self {
            Self::Waveforms => Side::Bottom,
            Self::Decks => Side::Top,
            Self::MixerLeft => Side::Left,
            Self::MixerRight | Self::Sidebar => Side::Right,
        }
    }
}

/// What the user has asked of a pane. A closed one keeps its size for reopening.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Asked {
    size: f32,
    is_open: bool,
}

/// The panes that the user has changed. Sizes that do not fit a small window are kept, and come
/// back when it grows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Layout(BTreeMap<Pane, Asked>);

/// `least` wins if the two disagree.
fn within(size: f32, least: f32, most: f32) -> f32 {
    size.min(most).max(least).round()
}

fn height(window: Size<Pixels>) -> f32 {
    f32::from(window.height) - BAR
}

impl Layout {
    fn asked(&self, pane: Pane) -> Asked {
        let usual = || Asked {
            size: pane.rule().usual,
            is_open: true,
        };
        self.0.get(&pane).copied().unwrap_or_else(usual)
    }

    /// The largest size that leaves enough for the rest.
    fn most(&self, pane: Pane, window: Size<Pixels>) -> f32 {
        let library = match self.asked(Pane::Library).is_open {
            true => Pane::Library.extent(LEAST_LIBRARY),
            false => 0.0,
        };
        match pane {
            Pane::Waveforms => {
                let room = height(window) - library - LEAST_DECK_HEIGHT;
                (room / 2.0 - HAIRLINE).floor()
            }
            Pane::Mixer => f32::from(window.width) - 2.0 * (LEAST_DECK_WIDTH + HAIRLINE),
            Pane::Library => {
                let waveforms = self.fit_one(Pane::Waveforms, window);
                height(window) - Pane::Waveforms.extent(waveforms) - library
            }
            Pane::Sidebar => f32::from(window.width) - LEAST_LIST - HAIRLINE,
        }
    }

    fn fit_one(&self, pane: Pane, window: Size<Pixels>) -> f32 {
        match self.asked(pane) {
            Asked { is_open: false, .. } => 0.0,
            Asked { size, .. } => within(size, pane.rule().least, self.most(pane, window)),
        }
    }

    pub fn fit(&self, window: Size<Pixels>) -> Panes {
        let mut panes = Panes {
            sizes: Pane::ALL.map(|pane| match pane {
                // It gets what the others leave.
                Pane::Library => 0.0,
                _ => self.fit_one(pane, window),
            }),
            height: height(window),
        };
        if self.is_open(Pane::Library) {
            let decks = self.fit_one(Pane::Library, window);
            let library = (panes.decks() - decks - HAIRLINE).max(1.0);
            panes.sizes[Pane::Library as usize] = library;
        }
        panes
    }

    /// Resizes a pane that was `from` when its edge was grabbed, now pulled `by`. Snaps to its
    /// original size, and closes well below its smallest.
    pub fn pull(&mut self, edge: Edge, from: f32, by: Point<Pixels>, window: Size<Pixels>) {
        let pane = edge.pane();
        let rule = pane.rule();
        self.open(pane);
        let most = self.most(pane, window);
        let mut size = from + edge.side().outward(by) * rule.growth;
        if (size - rule.usual).abs() <= SNAP * rule.growth.abs() {
            size = rule.usual;
        }
        let is_open = match pane {
            Pane::Library => size < most + LEAST_LIBRARY / 2.0,
            _ => size >= rule.least / 2.0,
        };
        let size = match is_open {
            true => within(size, rule.least, most),
            false => self.asked(pane).size,
        };
        self.0.insert(pane, Asked { size, is_open });
    }

    pub fn is_open(&self, pane: Pane) -> bool {
        self.asked(pane).is_open
    }

    pub fn open(&mut self, pane: Pane) {
        let asked = self.asked(pane);
        self.0.insert(
            pane,
            Asked {
                is_open: true,
                ..asked
            },
        );
    }

    pub fn reset(&mut self, pane: Pane) {
        self.0.remove(&pane);
    }
}

/// Each pane's size in the window, or 0 if closed.
#[derive(Clone, Copy, Debug)]
pub struct Panes {
    sizes: [f32; Pane::ALL.len()],
    /// What they and the decks share.
    height: f32,
}

impl Panes {
    pub fn is_open(&self, pane: Pane) -> bool {
        self.size(pane) > 0.0
    }

    /// The space inside it, or for the waveforms, inside each.
    pub fn size(&self, pane: Pane) -> f32 {
        self.sizes[pane as usize]
    }

    /// The space it takes, down or across the window.
    pub fn extent(&self, pane: Pane) -> f32 {
        pane.extent(self.size(pane))
    }

    fn decks(&self) -> f32 {
        self.height - self.extent(Pane::Waveforms) - self.extent(Pane::Library)
    }

    /// The size that dragging an edge changes.
    pub fn size_at(&self, edge: Edge) -> f32 {
        match edge.pane() {
            Pane::Library => self.decks(),
            pane => self.size(pane),
        }
    }

    /// Part of the way from these to others.
    pub fn toward(&self, to: &Self, along: f32) -> Self {
        let between = |pane| {
            let (from, to) = (self.size(pane), to.size(pane));
            (from + (to - from) * along).round()
        };
        Self {
            sizes: Pane::ALL.map(between),
            height: to.height,
        }
    }
}
