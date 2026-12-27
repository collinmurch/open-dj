//! Lists of rows that scroll, and the bar that says where in them one is.

use crate::{
    Control, DjView,
    layout::Pane,
    motion::{Glide, Glow, Motion},
    pointer::Grip,
    tabs::Tab,
    theme,
};
use gpui::{
    Context, MouseButton, MouseDownEvent, Pixels, Point, UniformListScrollHandle, div, point,
    prelude::*, px,
};

/// Above the first row, and below the last.
pub const MARGIN: f32 = 6.0;
/// How much of the pane's edge answers to a pointer that reaches for the bar.
const BAR: f32 = 12.0;
const LEAST_THUMB: f32 = 28.0;

/// How far a list is scrolled.
#[derive(Clone)]
pub struct Scroll {
    pub handle: UniformListScrollHandle,
    row: f32,
    rows: usize,
    /// How much of it there is room for.
    height: f32,
    /// Where it is going by itself.
    glide: Option<Glide>,
    /// A row to bring just into sight.
    wanted: Option<usize>,
    /// Where it was when last drawn.
    drawn: f32,
}

impl Scroll {
    /// Of rows this high.
    pub fn new(row: Pixels) -> Self {
        Self {
            handle: UniformListScrollHandle::new(),
            row: row.into(),
            rows: 0,
            height: 0.0,
            glide: None,
            wanted: None,
            drawn: 0.0,
        }
    }

    fn list(&self) -> gpui::ScrollHandle {
        self.handle.0.borrow().base_handle.clone()
    }

    /// How much is out of sight above.
    pub fn top(&self) -> f32 {
        -f32::from(self.list().offset().y)
    }

    fn length(&self) -> f32 {
        self.rows as f32 * self.row + 2.0 * MARGIN
    }

    /// As far as it goes.
    fn most(&self) -> f32 {
        (self.length() - self.height).max(0.0)
    }

    fn put(&self, top: f32) {
        let top = top.clamp(0.0, self.most());
        self.list().set_offset(point(px(0.0), px(-top)));
    }

    /// Whether it is going somewhere by itself.
    pub fn is_gliding(&self) -> bool {
        self.glide.is_some()
    }

    /// To be called before drawing. Returns whether it has moved since the last time.
    pub fn advance(&mut self, rows: usize, height: f32, motion: &Motion) -> bool {
        (self.rows, self.height) = (rows, height);
        if let Some(glide) = self.glide {
            let place = glide.place(motion);
            self.put(place);
            if place == glide.goal() {
                self.glide = None;
            }
        }
        if let Some(row) = self.wanted.take() {
            let above = row as f32 * self.row;
            let below = above + self.row + 2.0 * MARGIN - self.height;
            self.put(self.top().min(above).max(below));
        }
        let top = self.top();
        let has_moved = top != self.drawn;
        self.drawn = top;
        has_moved
    }

    /// Someone has taken hold of it.
    pub fn stop(&mut self) {
        self.glide = None;
    }

    pub fn shows(&self, row: usize) -> bool {
        let above = MARGIN + row as f32 * self.row - self.top();
        above > -self.row / 2.0 && above + self.row / 2.0 < self.height
    }

    /// How far down a row is in the middle.
    fn centered(&self, row: usize) -> f32 {
        let middle = MARGIN + (row as f32 + 0.5) * self.row;
        (middle - self.height / 2.0).clamp(0.0, self.most())
    }

    /// Whether bringing a row to the middle goes up.
    pub fn is_above(&self, row: usize) -> bool {
        self.centered(row) < self.top()
    }

    /// Brings a row to the middle.
    pub fn center(&mut self, row: usize, motion: &Motion) {
        let top = self.centered(row);
        let mut glide = Glide::at(self.top());
        glide.go(top, motion);
        self.glide = Some(glide);
    }

    /// Brings a row just into sight, at once, as keys can go through many.
    pub fn reveal(&mut self, row: usize) {
        self.stop();
        self.wanted = Some(row);
    }

    /// Where the bar's thumb begins, and how long it is. `None` if everything is in sight.
    fn thumb(&self) -> Option<(f32, f32)> {
        let most = self.most();
        if most <= 0.0 || self.height <= LEAST_THUMB {
            return None;
        }
        let long = (self.height * self.height / self.length()).max(LEAST_THUMB);
        let along = (self.top() / most).clamp(0.0, 1.0);
        Some(((self.height - long) * along, long))
    }
}

impl DjView {
    /// The list in the bottom pane.
    fn scroll(&self) -> &Scroll {
        match (self.tab(), self.page()) {
            (Tab::Performance, Some(page)) => &page.scroll,
            (Tab::Mixes, _) => &self.mixes.list.scroll,
            _ => &self.music.list.scroll,
        }
    }

    fn scroll_mut(&mut self) -> &mut Scroll {
        let tab = self.tab();
        let performance = self.performance.as_mut();
        match (
            tab,
            performance.and_then(|performance| performance.page.as_mut()),
        ) {
            (Tab::Performance, Some(page)) => &mut page.scroll,
            (Tab::Mixes, _) => &mut self.mixes.list.scroll,
            _ => &mut self.music.list.scroll,
        }
    }

    pub fn has_scrollbar(&self) -> bool {
        self.arrangement.is_open(Pane::Library) && self.scroll().thumb().is_some()
    }

    pub(crate) fn drag_scrollbar(
        &mut self,
        offset: f32,
        pointer: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(bar) = self.bounds_of(Control::Scrollbar) else {
            return;
        };
        let scroll = self.scroll_mut();
        if let Some((_, long)) = scroll.thumb() {
            let begins = f32::from(pointer.y - bar.top()) - offset;
            scroll.stop();
            scroll.put(begins / (scroll.height - long).max(1.0) * scroll.most());
        }
        self.scrolled_by_hand(cx);
    }

    /// Whoever scrolls the text of a mix may be looking at another part of it.
    pub(crate) fn scrolled_by_hand(&mut self, cx: &mut Context<Self>) {
        self.scroll_mut().stop();
        if self.tab() == Tab::Performance
            && let Some(page) = self.page_mut()
        {
            page.is_scrolled_by_hand = true;
        }
        cx.notify();
    }

    /// Where the list is, over its right edge. `mark` is a row to point out.
    pub(crate) fn scrollbar(
        &self,
        has_moved: bool,
        mark: Option<usize>,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let scroll = self.scroll();
        let (begins, long) = scroll.thumb()?;
        let control = Control::Scrollbar;
        let is_held = matches!(self.pointer.grip(), Some(Grip::Scrollbar { .. }));
        let is_reached = is_held || self.pointer.is_on(control);
        if has_moved {
            self.motion.keep_moving();
        }
        // As the system's own do, unless the user has set them to stay.
        let stays = !cx.should_auto_hide_scrollbars();
        let glow = Glow::Scrolled;
        let glow = self
            .motion
            .glow(control, glow, stays || has_moved || is_reached);
        let breadth = if is_reached { 8.0 } else { 6.0 };
        let color = match is_reached {
            true => theme::muted(),
            false => theme::handle(),
        };
        let thumb = div()
            .absolute()
            .right(px(2.0))
            .top(px(begins + 2.0))
            .w(px(breadth))
            .h(px(long - 4.0))
            .rounded_full()
            .bg(color.opacity(glow));
        let mark = mark.map(|row| {
            let along = (MARGIN + (row as f32 + 0.5) * scroll.row) / scroll.length();
            div()
                .absolute()
                .right(px(2.0))
                .top(px(along * scroll.height - 1.0))
                .w(px(breadth))
                .h(px(2.0))
                .bg(theme::text().opacity(glow))
        });
        let bar = self
            .area(control, cx)
            .absolute()
            .top_0()
            .right_0()
            .w(px(BAR))
            .h(px(scroll.height))
            .block_mouse_except_scroll()
            .child(thumb)
            .children(mark)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event: &MouseDownEvent, _, cx| {
                    let Some(bar) = view.bounds_of(control) else {
                        return;
                    };
                    let Some((begins, long)) = view.scroll().thumb() else {
                        return;
                    };
                    let at = f32::from(event.position.y - bar.top());
                    // Beside the thumb, it comes to the pointer.
                    let is_on = (begins..begins + long).contains(&at);
                    let offset = if is_on { at - begins } else { long / 2.0 };
                    view.pointer.take(Grip::Scrollbar { offset });
                    view.drag_scrollbar(offset, event.position, cx);
                }),
            );
        Some(bar)
    }
}
