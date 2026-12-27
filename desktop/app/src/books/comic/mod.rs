// SPDX-License-Identifier: AGPL-3.0-or-later

//! Comics and manga (`web/src/books/comic`): a page at a time, two facing pages, or a long strip,
//! with positions that count pages.

pub mod load;
pub mod model;
mod scrubber;
mod slide;
mod stage;
pub mod view;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced_core::keyboard::{Key, Modifiers, key};
use iced_core::{Point, Size, Vector};
use iced_widget::image::Handle;
use load::{Had, Loaded};
use model::{Appearance, Chosen, Kept, Layout, Page, Prefs};
use scrubber::Hover;

use super::model::{Chapter, Document};
use crate::browsing::model::Book;
use crate::route::Route;

pub const GRID: &str = "comic-pages";
const MAX_ZOOM: f32 = 5.0;
/// How long the bars stay once the pointer rests.
const LINGER: Duration = Duration::from_millis(2600);
/// Where on the screen the page of a strip being read is, from its top.
const LINE: f32 = 0.35;
/// The room under a strip for what comes after it.
const AFTER: f32 = 420.0;
/// Pages kept on either side of the one being read.
const KEEP: usize = 8;
/// How many thumbnails are kept decoded at once.
const MAX_THUMBS: usize = 96;
/// How many screens past the one on it a strip's pages are got.
const AHEAD: usize = 6;
/// How long a picture may take to get to the GPU, with nothing drawn for it until it has.
const UPLOAD: Duration = Duration::from_millis(600);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    Contents,
    Settings,
}

#[derive(Debug, Clone)]
pub enum Message {
    /// How big the stage is, and how many pixels there are to one of its own.
    Room(Size, f32),
    /// One view on (1) or back (-1), the way the book reads.
    Turn(i32),
    /// To a view, or past the last one for what comes after it.
    Go(usize),
    Page(usize),
    /// Shows or hides the bars.
    Tap(Point),
    Poke(Point),
    /// The pointer's over a bar, which keeps them there.
    Held(bool),
    /// In or out by a factor, keeping what's at a point (from the middle of the stage) where it is.
    Zoom(f32, Point),
    Whole,
    Pan(Vector),
    /// Down a strip, or a page taller than the screen.
    Scroll(f32),
    /// Down by this much of the screen, or to the next view when there's no more of this one.
    Step(f32),
    Picture(usize, Result<Loaded, ()>),
    Retry(usize),
    SeeThumb(usize),
    Thumb(usize, Option<Handle>),
    Hover(Option<Hover>),
    Drag(Option<usize>),
    Menu(Option<Menu>),
    Grid(bool),
    Layout(Layout),
    Rtl(bool),
    Cover(bool),
    Look(Appearance),
    /// The next in its series, and it in each language there is.
    Series(Option<Book>, Vec<Book>),
    Edition(i64),
    Fullscreen,
    Leave(Route),
}

/// What the app does about a message, beyond what the comic has changed itself.
#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    Fullscreen,
    Leave(Route),
    /// It in another language, at the page being read.
    Edition(i64, usize),
}

/// How far in, and where to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zoom {
    pub z: f32,
    pub x: f32,
    pub y: f32,
}

impl Zoom {
    const WHOLE: Self = Self { z: 1.0, x: 0.0, y: 0.0 };
}

#[derive(Default)]
pub struct Picture {
    pub handle: Option<Handle>,
    /// What it was drawn as before, and until when that's kept.
    prior: Option<(Handle, Instant)>,
    /// As it came, to draw it again at another size.
    had: Had,
    /// How many pixels wide it's drawn, and is in the file.
    width: u32,
    full: u32,
    pending: bool,
    pub failed: bool,
}

impl Picture {
    /// What's drawn for it, the last on top.
    pub fn layers(&self) -> impl Iterator<Item = &Handle> {
        let prior = self.prior.as_ref().filter(|(_, until)| Instant::now() < *until).map(|(handle, _)| handle);
        prior.into_iter().chain(&self.handle)
    }
}

/// A picture to get: a page this many pixels wide, or a small one of it.
pub enum Want {
    Page { page: usize, width: u32, had: Had },
    Thumb { page: usize, width: u32 },
}

pub struct Comic {
    id: Option<i64>,
    key: String,
    path: Option<PathBuf>,
    kept: Kept,
    pub pages: Vec<Page>,
    pub chapters: Vec<Chapter>,
    length: usize,
    /// Whether it was drawn as one long strip.
    strip: bool,
    pub prefs: Prefs,
    pub views: Vec<Vec<usize>>,
    /// The page being read, and (in a strip) how far down it.
    pub page: usize,
    into: f32,
    /// Past the last page, or at the bottom of a strip.
    pub ended: bool,
    pub room: Size,
    pub scale: f32,
    pub zoom: Zoom,
    /// How far down a strip, or a page taller than the screen.
    pub y: f32,
    /// Counts the times it's gone somewhere without sliding there.
    pub jumps: u64,
    tops: Vec<f32>,
    pub pictures: HashMap<usize, Picture>,
    pub thumbs: HashMap<usize, Handle>,
    asked: HashSet<usize>,
    seen: Vec<usize>,
    grid_at: Option<usize>,
    pub hover: Option<Hover>,
    pub drag: Option<usize>,
    pub menu: Option<Menu>,
    pub grid: bool,
    pointer: Instant,
    cursor: Point,
    held: bool,
    /// Where the pointer was when the bars were put away, to not bring them back at once.
    hushed: Option<Point>,
    pub next: Option<Book>,
    pub editions: Vec<Book>,
}

impl Comic {
    /// Opens `doc` where it was left; `path` is where how comics are read is kept.
    pub fn new(id: i64, series: Option<&str>, doc: &Document, position: usize, path: Option<PathBuf>) -> Self {
        let pages = model::pages(doc);
        let page = if position >= doc.length { 0 } else { position.min(pages.len().saturating_sub(1)) };
        let mut comic = Self {
            id: Some(id),
            key: model::key(id, series),
            kept: path.as_deref().map(Kept::load).unwrap_or_default(),
            path,
            chapters: doc.chapters.clone(),
            length: doc.length,
            strip: doc.strip,
            prefs: Prefs::new(Default::default(), doc.strip),
            views: Vec::new(),
            page,
            into: 0.0,
            ended: false,
            room: Size::ZERO,
            scale: 1.0,
            zoom: Zoom::WHOLE,
            y: 0.0,
            jumps: 0,
            tops: Vec::new(),
            pictures: HashMap::new(),
            thumbs: HashMap::new(),
            asked: HashSet::new(),
            seen: Vec::new(),
            grid_at: None,
            hover: None,
            drag: None,
            menu: None,
            grid: false,
            pointer: Instant::now(),
            cursor: Point::ORIGIN,
            held: false,
            hushed: None,
            next: None,
            editions: Vec::new(),
            pages,
        };
        comic.lay_out();
        comic
    }

    pub fn id(&self) -> Option<i64> {
        self.id
    }

    pub fn is_strip(&self) -> bool {
        self.prefs.layout == Layout::Strip
    }

    /// Whether it's turned right to left; a strip only goes down.
    pub fn rtl(&self) -> bool {
        self.prefs.rtl && !self.is_strip()
    }

    pub fn look(&self) -> Appearance {
        self.kept.look
    }

    pub fn view(&self) -> usize {
        model::view_of(&self.views, self.page)
    }

    /// The view on screen, or one past the last for what comes after it.
    pub fn at(&self) -> usize {
        if self.ended && !self.is_strip() { self.views.len() } else { self.view() }
    }

    /// The last of what `at` can be.
    pub fn last(&self) -> usize {
        if self.is_strip() { self.views.len().saturating_sub(1) } else { self.views.len() }
    }

    pub fn position(&self) -> usize {
        match (self.is_strip(), self.ended) {
            (true, false) => self.page,
            (_, true) => self.length,
            (false, false) => model::position_at(&self.views, self.view(), self.length),
        }
    }

    pub fn chapter(&self, page: usize) -> Option<&Chapter> {
        self.chapters.iter().take_while(|c| c.block <= page).last()
    }

    pub fn label(&self) -> String {
        if self.is_strip() {
            model::label(&[self.page])
        } else {
            self.views.get(self.view()).map(|v| model::label(v)).unwrap_or_default()
        }
    }

    pub fn bars(&self) -> bool {
        self.menu.is_some()
            || self.drag.is_some()
            || self.held
            || self.hushed.is_none() && self.pointer.elapsed() < LINGER
    }

    /// Whether the bars are about to go, so frames have to keep coming until they have.
    pub fn animating(&self) -> bool {
        self.pointer.elapsed() < LINGER + Duration::from_millis(400)
    }

    /// Lays the pages out again, staying where it's read to.
    fn lay_out(&mut self) {
        let chosen = self.kept.chosen.get(&self.key).copied().unwrap_or_default();
        self.prefs = Prefs::new(chosen, self.strip);
        self.views = model::views(&self.pages, self.prefs);
        self.zoom = Zoom::WHOLE;
        self.jumps += 1;
        self.tops.clear();
        if self.is_strip() {
            let width = self.strip_width();
            let mut y = 0.0;
            for page in &self.pages {
                self.tops.push(y);
                y += (width / page.aspect).round();
            }
            self.tops.push(y);
            self.place();
        } else {
            self.y = 0.0;
        }
    }

    pub fn strip_width(&self) -> f32 {
        self.look().width.of(self.room.width).round()
    }

    /// The pages of a strip with where each one's top and bottom are, down it.
    pub fn strip_pages(&self) -> impl Iterator<Item = (usize, f32, f32)> {
        self.tops.windows(2).enumerate().map(|(i, w)| (i, w[0], w[1]))
    }

    /// Where the last page of a strip ends.
    pub fn bottom(&self) -> f32 {
        self.tops.last().copied().unwrap_or(0.0)
    }

    /// Scrolls a strip to the page being read.
    fn place(&mut self) {
        let Some(w) = self.tops.get(self.page..=self.page + 1) else { return };
        let line = if self.into > 0.0 { self.room.height * LINE } else { 0.0 };
        self.y = (w[0] + self.into * (w[1] - w[0]) - line).clamp(0.0, self.furthest());
    }

    /// The furthest down there is to scroll.
    fn furthest(&self) -> f32 {
        if self.is_strip() {
            return (self.bottom() + AFTER.max(self.room.height * 0.6) - self.room.height).max(0.0);
        }
        (self.box_of(self.view()).1 - self.room.height).max(0.0)
    }

    /// How big a view's pages are drawn, before zooming.
    pub fn box_of(&self, view: usize) -> (Vec<f32>, f32) {
        let Some(view) = self.views.get(view) else { return (Vec::new(), 0.0) };
        model::fitted(&self.pages, view, self.look().fit, self.room, self.scale)
    }

    fn scroll_to(&mut self, y: f32) {
        self.y = y.clamp(0.0, self.furthest());
        if !self.is_strip() || self.pages.is_empty() {
            return;
        }
        let line = self.y + self.y.min(self.room.height * LINE);
        let page = self.tops.partition_point(|top| *top <= line).saturating_sub(1).min(self.pages.len() - 1);
        let (top, bottom) = (self.tops[page], self.tops[page + 1]);
        self.page = page;
        self.into = ((line - top) / (bottom - top).max(1.0)).clamp(0.0, 1.0);
        self.ended = self.room.height > 0.0 && self.y + self.room.height >= self.bottom() - 8.0;
    }

    fn go(&mut self, to: usize) {
        self.zoom = Zoom::WHOLE;
        if to >= self.views.len() {
            if !self.is_strip() {
                self.ended = true;
            }
            return;
        }
        let from = self.at();
        self.ended = false;
        self.page = self.views[to][0];
        self.into = 0.0;
        self.y = 0.0;
        if self.is_strip() {
            self.place();
            let y = self.y;
            self.scroll_to(y);
            // The line it's read along may still be on the page before a short one.
            (self.page, self.into) = (to, 0.0);
        }
        if from.abs_diff(to) > 1 {
            self.jumps += 1;
        }
    }

    fn clamp(&self, zoom: Zoom) -> Zoom {
        if zoom.z <= 1.02 || self.is_strip() || self.ended {
            return Zoom::WHOLE;
        }
        let (widths, height) = self.box_of(self.view());
        let reach = |size: f32, room: f32| ((size * zoom.z - room) / 2.0).max(0.0);
        let x = reach(widths.iter().sum(), self.room.width);
        let y = reach(height.min(self.room.height), self.room.height);
        Zoom { z: zoom.z, x: zoom.x.clamp(-x, x), y: zoom.y.clamp(-y, y) }
    }

    fn choose(&mut self, change: impl FnOnce(&mut Chosen)) {
        change(self.kept.chosen.entry(self.key.clone()).or_default());
        self.lay_out();
        self.keep();
    }

    fn keep(&self) {
        if let Some(path) = &self.path {
            self.kept.save(path);
        }
    }

    pub fn update(&mut self, message: Message) -> Option<Out> {
        match message {
            Message::Room(room, scale) => {
                if self.room != room || self.scale != scale {
                    (self.room, self.scale) = (room, scale);
                    self.lay_out();
                }
            },
            Message::Turn(by) => {
                if let Some(to) = self.at().checked_add_signed(by as isize)
                    && to <= self.last()
                {
                    self.go(to);
                }
            },
            Message::Go(view) => {
                self.drag = None;
                self.go(view);
            },
            Message::Page(page) => {
                self.menu = None;
                self.grid = false;
                self.go(model::view_of(&self.views, page));
            },
            Message::Tap(at) => {
                self.cursor = at;
                if self.bars() {
                    self.hushed = Some(at);
                } else {
                    self.hushed = None;
                    self.pointer = Instant::now();
                }
            },
            Message::Poke(at) => {
                self.cursor = at;
                if self.hushed.is_none_or(|from| from.distance(at) > 12.0) {
                    self.hushed = None;
                    self.pointer = Instant::now();
                }
            },
            Message::Held(held) => self.held = held,
            Message::Zoom(by, at) => {
                let from = self.zoom;
                let z = (from.z * by).clamp(1.0, MAX_ZOOM);
                let k = z / from.z;
                self.zoom = self.clamp(Zoom { z, x: at.x - (at.x - from.x) * k, y: at.y - (at.y - from.y) * k });
                if self.zoom.z > 1.0 && from.z <= 1.0 {
                    self.hushed = Some(self.cursor);
                }
            },
            Message::Whole => self.zoom = Zoom::WHOLE,
            Message::Pan(by) => {
                self.zoom = self.clamp(Zoom { x: self.zoom.x + by.x, y: self.zoom.y + by.y, ..self.zoom });
            },
            Message::Scroll(by) => self.scroll_to(self.y + by),
            Message::Step(by) => {
                let room = if by > 0.0 { self.furthest() - self.y } else { self.y };
                if self.is_strip() || !self.ended && self.zoom.z <= 1.0 && room > 4.0 {
                    self.scroll_to(self.y + by * self.room.height);
                } else {
                    return self.update(Message::Turn(by.signum() as i32));
                }
            },
            Message::Picture(page, result) => self.arrived(page, result),
            Message::Retry(page) => {
                self.pictures.remove(&page);
            },
            Message::SeeThumb(page) => self.seen.push(page),
            Message::Thumb(page, handle) => match handle {
                Some(handle) if self.asked.contains(&page) => _ = self.thumbs.insert(page, handle),
                Some(_) => {},
                None => _ = self.asked.remove(&page),
            },
            Message::Hover(hover) => self.hover = hover,
            Message::Drag(view) => self.drag = view,
            Message::Menu(menu) => self.menu = menu,
            Message::Grid(open) => {
                self.grid = open;
                if !open {
                    self.grid_at = None;
                }
                self.menu = None;
            },
            Message::Layout(layout) => self.choose(|c| c.layout = Some(layout)),
            Message::Rtl(rtl) => self.choose(|c| c.rtl = Some(rtl)),
            Message::Cover(cover) => self.choose(|c| c.cover = Some(cover)),
            Message::Look(look) => {
                self.kept.look = look;
                self.lay_out();
                self.keep();
            },
            Message::Series(next, editions) => (self.next, self.editions) = (next, editions),
            Message::Edition(id) => return Some(Out::Edition(id, self.page)),
            Message::Fullscreen => return Some(Out::Fullscreen),
            Message::Leave(route) => return Some(Out::Leave(route)),
        }
        None
    }

    fn arrived(&mut self, page: usize, result: Result<Loaded, ()>) {
        let Some(picture) = self.pictures.get_mut(&page) else { return };
        picture.pending = false;
        let Ok(loaded) = result else {
            picture.failed = picture.handle.is_none();
            picture.had.rough = None;
            return;
        };
        picture.width = loaded.width;
        picture.full = loaded.full.0;
        picture.prior = picture.handle.replace(loaded.handle).map(|handle| (handle, Instant::now() + UPLOAD));
        picture.had = Had { bytes: Some(loaded.bytes), rough: loaded.rough };
        let (w, h) = loaded.full;
        if let Some(p) = self.pages.get_mut(page)
            && !p.known
        {
            p.known = true;
            p.aspect = w as f32 / h.max(1) as f32;
            let zoom = self.zoom;
            self.lay_out();
            self.zoom = self.clamp(zoom);
        }
    }

    /// The pictures to get now: the pages on screen, then the ones around them, and small ones for
    /// the grid and the scrubber.
    pub fn wants(&mut self) -> Vec<Want> {
        let mut out = Vec::new();
        if self.room.width <= 0.0 || self.pages.is_empty() {
            return out;
        }
        let view = self.view();
        // What's on screen, then what's turned to next, then further on: each once the last is
        // here.
        let mut near: Vec<(usize, usize, f32)> = Vec::new();
        if self.is_strip() {
            let width = self.strip_width();
            let far = |top: f32, bottom: f32| {
                let away = (top - self.y - self.room.height).max(self.y - bottom).max(0.0);
                (away / self.room.height.max(1.0)).ceil() as usize
            };
            near.extend(
                self.strip_pages().map(|(i, top, bottom)| (far(top, bottom), i, width)).filter(|n| n.0 < AHEAD),
            );
            near.sort_by_key(|n| n.0);
        } else {
            for (tier, n, zoom) in [(0, 0, self.zoom.z), (1, 1, 1.0), (1, -1, 1.0), (2, 2, 1.0), (2, 3, 1.0)] {
                let Some(v) = view.checked_add_signed(n).filter(|v| *v < self.views.len()) else { continue };
                let (widths, _) = self.box_of(v);
                near.extend(self.views[v].iter().zip(widths).map(|(&i, w)| (tier, i, w * zoom)));
            }
        }
        let laid_out: HashSet<usize> = near.iter().map(|n| n.1).collect();
        let (mut waiting, mut small) = (None, Vec::new());
        for (tier, page, width) in near {
            if waiting.is_some_and(|w| w < tier) {
                break;
            }
            let width = ((width * self.scale).round() as u32).max(1);
            let picture = self.pictures.entry(page).or_default();
            picture.prior.take_if(|(_, until)| *until <= Instant::now());
            // Drawn again only when it'd look different: blurred if it's too small, rough if far
            // too big.
            let sharp = picture.width >= picture.full || picture.width as f32 >= width as f32 * 0.98;
            let fits = picture.handle.is_some()
                && picture.had.rough.is_none()
                && sharp
                && picture.width as f32 <= width as f32 * 1.6;
            if picture.handle.is_none() && !picture.failed {
                waiting.get_or_insert(tier);
            }
            if picture.pending || picture.failed || fits {
                continue;
            }
            // A small one is here sooner, to show in the meantime.
            if picture.handle.is_none() {
                small.push(page);
            }
            picture.pending = true;
            out.push(Want::Page { page, width, had: picture.had.clone() });
        }
        let here = self.page;
        self.pictures.retain(|page, picture| picture.pending || laid_out.contains(page) || page.abs_diff(here) <= KEEP);

        let peek: Vec<usize> = self
            .drag
            .or(self.hover.map(|h| h.view))
            .and_then(|v| self.views.get(v))
            .into_iter()
            .flatten()
            .copied()
            .collect();
        if let Some(&last) = self.seen.last() {
            self.grid_at = Some(last);
        }
        small.extend(self.seen.drain(..).chain(peek.iter().copied()));
        for page in small {
            if page < self.pages.len() && self.asked.insert(page) {
                let wide = if self.pages[page].is_wide() { 2.0 } else { 1.0 };
                out.push(Want::Thumb { page, width: (180.0 * wide * self.scale.min(2.0)) as u32 });
            }
        }
        let mut anchors = vec![self.page];
        anchors.extend(peek);
        if self.grid {
            anchors.extend(self.grid_at);
        }
        self.trim_thumbs(&anchors);
        out
    }

    fn trim_thumbs(&mut self, anchors: &[usize]) {
        if self.asked.len() <= MAX_THUMBS && self.thumbs.len() <= MAX_THUMBS {
            return;
        }
        let dist = |page: usize| anchors.iter().map(|&a| page.abs_diff(a)).min().unwrap_or(0);
        let mut keep: Vec<usize> = self.asked.iter().copied().collect();
        keep.sort_unstable_by_key(|&page| (dist(page), page));
        keep.truncate(MAX_THUMBS);
        let keep: HashSet<usize> = keep.into_iter().collect();
        self.asked.retain(|page| keep.contains(page));
        self.thumbs.retain(|page, _| keep.contains(page));
    }

    pub fn key(&self, key: &Key, modifiers: Modifiers, fullscreen: bool) -> Option<Message> {
        if modifiers.control() || modifiers.alt() || modifiers.logo() {
            return None;
        }
        let escape = matches!(key, Key::Named(key::Named::Escape));
        if self.grid {
            return (escape || matches!(key.as_ref(), Key::Character("p" | "P"))).then_some(Message::Grid(false));
        }
        if self.menu.is_some() {
            return escape.then_some(Message::Menu(None));
        }
        let way = if self.rtl() { -1 } else { 1 };
        match key.as_ref() {
            Key::Named(key::Named::ArrowRight) => Some(Message::Turn(way)),
            Key::Named(key::Named::ArrowLeft) => Some(Message::Turn(-way)),
            Key::Named(key::Named::Space) => Some(Message::Step(if modifiers.shift() { -0.85 } else { 0.85 })),
            Key::Named(key::Named::PageDown) => Some(Message::Step(0.85)),
            Key::Named(key::Named::PageUp) => Some(Message::Step(-0.85)),
            Key::Named(key::Named::ArrowDown) => Some(Message::Step(0.25)),
            Key::Named(key::Named::ArrowUp) => Some(Message::Step(-0.25)),
            Key::Named(key::Named::Home) => Some(Message::Go(0)),
            Key::Named(key::Named::End) => Some(Message::Go(self.views.len().saturating_sub(1))),
            Key::Character("+" | "=") => Some(Message::Zoom(1.5, Point::ORIGIN)),
            Key::Character("-") => Some(Message::Zoom(1.0 / 1.5, Point::ORIGIN)),
            Key::Character("0") => Some(Message::Whole),
            Key::Character("f" | "F") => Some(Message::Fullscreen),
            Key::Character("p" | "P") => Some(Message::Grid(true)),
            Key::Named(key::Named::Escape) if self.zoom.z > 1.0 => Some(Message::Whole),
            Key::Named(key::Named::Escape) if fullscreen => Some(Message::Fullscreen),
            Key::Named(key::Named::Escape) if self.ended && !self.is_strip() => Some(Message::Turn(-1)),
            _ => None,
        }
    }
}

#[cfg(debug_assertions)]
impl Comic {
    /// A comic with its pages already here, for the snapshot renderer (`--scene comic`).
    pub fn preview(doc: &Document, position: usize, page: impl Fn(usize) -> Handle) -> Self {
        let mut comic = Self::new(0, None, doc, position, None);
        for i in 0..comic.pages.len() {
            let handle = page(i);
            let Handle::Rgba { width, .. } = handle else { continue };
            comic.thumbs.insert(i, handle.clone());
            comic.pictures.insert(i, Picture { handle: Some(handle), width, full: width, ..Picture::default() });
        }
        comic
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    const ROOM: Size = Size::new(1400.0, 900.0);

    fn document(sizes: &[(u32, u32)], strip: bool) -> Document {
        let blocks: Vec<_> = sizes
            .iter()
            .enumerate()
            .map(|(at, (w, h))| serde_json::json!({"k":"img","at":at,"src":format!("{at}.jpg"),"w":w,"h":h}))
            .collect();
        serde_json::from_value(serde_json::json!({
            "length": sizes.len(), "strip": strip, "blocks": blocks,
            "chapters": [{"title":"One","block":1,"at":1,"depth":0},{"title":"Two","block":5,"at":5,"depth":0}],
        }))
        .unwrap()
    }

    /// Read two pages at a time, unless it's a strip.
    fn comic(sizes: &[(u32, u32)], strip: bool, position: usize, room: Size) -> Comic {
        let mut comic = Comic::new(1, Some("Lanterns"), &document(sizes, strip), position, None);
        assert_eq!(comic.prefs.layout, if strip { Layout::Strip } else { Layout::Single });
        if !strip {
            comic.update(Message::Layout(Layout::Double));
        }
        comic.update(Message::Room(room, 1.0));
        comic
    }

    fn press(comic: &mut Comic, key: key::Named) {
        let message = comic.key(&Key::Named(key), Modifiers::empty(), false).unwrap();
        comic.update(message);
    }

    #[test]
    fn turns_the_way_it_reads_and_ends_after_the_last_page() {
        let mut manga = comic(&[(700, 1000); 8], false, 0, ROOM);
        manga.update(Message::Rtl(true));
        assert_eq!(manga.label(), "1");
        press(&mut manga, key::Named::ArrowLeft);
        assert_eq!((manga.label().as_str(), manga.position()), ("2–3", 1));
        press(&mut manga, key::Named::ArrowRight);
        assert_eq!(manga.position(), 0);
        press(&mut manga, key::Named::ArrowRight);
        assert_eq!(manga.at(), 0);
        press(&mut manga, key::Named::End);
        assert_eq!((manga.label().as_str(), manga.position(), manga.ended), ("8", 8, false));
        press(&mut manga, key::Named::Space);
        assert!(manga.ended && manga.at() == manga.last());
        press(&mut manga, key::Named::Space);
        assert_eq!((manga.at(), manga.position()), (manga.last(), 8));
        press(&mut manga, key::Named::Escape);
        assert!(!manga.ended);

        let mut western = comic(&[(700, 1000); 8], false, 0, ROOM);
        press(&mut western, key::Named::ArrowRight);
        assert_eq!(western.position(), 1);
    }

    #[test]
    fn opens_where_it_was_left_and_a_finished_one_at_the_start() {
        assert_eq!(comic(&[(700, 1000); 8], false, 4, ROOM).label(), "4–5");
        assert_eq!(comic(&[(700, 1000); 8], false, 8, ROOM).label(), "1");
    }

    #[test]
    fn layouts_keep_the_page() {
        let mut c = comic(&[(700, 1000); 8], false, 0, ROOM);
        c.update(Message::Page(5));
        assert_eq!(c.label(), "6–7");
        c.update(Message::Layout(Layout::Single));
        assert_eq!(c.label(), "6");
        c.update(Message::Layout(Layout::Strip));
        assert_eq!((c.label().as_str(), c.y), ("6", c.tops[5]));
        c.update(Message::Look(Appearance { width: model::StripWidth::Narrow, ..c.look() }));
        assert_eq!((c.label().as_str(), c.y), ("6", c.tops[5]));
        c.update(Message::Layout(Layout::Double));
        c.update(Message::Cover(false));
        assert_eq!(c.label(), "5–6");
    }

    #[test]
    fn strips_scroll_to_the_end() {
        let mut c = comic(&[(800, 4000); 3], true, 0, ROOM);
        c.update(Message::Rtl(true));
        assert!(c.is_strip() && !c.rtl());
        c.update(Message::Scroll(c.tops[1] - 100.0));
        assert_eq!((c.page, c.position()), (1, 1));
        let into = c.into;
        c.update(Message::Room(Size::new(1000.0, 900.0), 1.0));
        assert!(c.page == 1 && (c.into - into).abs() < 0.01);
        c.update(Message::Scroll(1e6));
        assert!(c.ended && c.position() == 3);
        assert_eq!(c.y, c.furthest());
        c.update(Message::Go(0));
        assert_eq!((c.y, c.position()), (0.0, 0));
        for page in 0..3 {
            c.update(Message::Go(page));
            assert_eq!(c.position(), page);
        }
    }

    #[test]
    fn a_page_taller_than_the_screen_scrolls_before_it_turns() {
        let mut c = comic(&[(700, 1000); 4], false, 0, ROOM);
        c.update(Message::Layout(Layout::Single));
        c.update(Message::Look(Appearance { fit: model::Fit::Width, ..c.look() }));
        press(&mut c, key::Named::Space);
        assert!(c.at() == 0 && c.y > 700.0);
        for _ in 0..3 {
            press(&mut c, key::Named::Space);
        }
        assert_eq!((c.at(), c.y > 0.0), (1, true));
        press(&mut c, key::Named::ArrowRight);
        assert_eq!((c.at(), c.y), (2, 0.0));
    }

    #[test]
    fn zoom_stays_on_the_page_and_goes_when_it_turns() {
        let mut c = comic(&[(700, 1000); 4], false, 0, ROOM);
        c.update(Message::Zoom(2.5, Point::new(100.0, 0.0)));
        // What's under the pointer would move past the page's edge, so it stops there.
        assert_eq!(c.zoom, Zoom { z: 2.5, x: -87.5, y: 0.0 });
        c.update(Message::Pan(Vector::new(9000.0, -9000.0)));
        assert_eq!((c.zoom.x, c.zoom.y), ((630.0 * 2.5 - 1400.0) / 2.0, -(900.0 * 2.5 - 900.0) / 2.0));
        c.update(Message::Zoom(100.0, Point::ORIGIN));
        assert_eq!(c.zoom.z, MAX_ZOOM);
        c.update(Message::Turn(1));
        assert_eq!(c.zoom, Zoom::WHOLE);
    }

    fn loaded(width: u32, full: (u32, u32)) -> Loaded {
        let handle = Handle::from_rgba(1, 1, vec![0; 4]);
        Loaded { handle, bytes: Arc::new(Vec::new()), rough: None, width, full }
    }

    fn asked(wants: Vec<Want>) -> Vec<(usize, u32)> {
        let page = |want| match want {
            Want::Page { page, width, .. } => Some((page, width)),
            Want::Thumb { .. } => None,
        };
        wants.into_iter().filter_map(page).collect()
    }

    #[test]
    fn pages_near_the_one_read_are_fetched_once_at_the_size_shown() {
        let mut c = comic(&[(1400, 2000); 30], false, 0, ROOM);
        for pages in [vec![0], vec![1, 2], vec![3, 4, 5, 6], vec![]] {
            let wants = asked(c.wants());
            assert_eq!(wants, pages.into_iter().map(|page| (page, 630)).collect::<Vec<_>>());
            assert!(asked(c.wants()).is_empty());
            for (page, width) in wants {
                c.update(Message::Picture(page, Ok(loaded(width, (1400, 2000)))));
            }
        }

        c.update(Message::Zoom(2.0, Point::ORIGIN));
        assert_eq!(asked(c.wants()), [(0, 1260)]);
        c.update(Message::Picture(0, Ok(loaded(1260, (1400, 2000)))));
        c.update(Message::Zoom(2.0, Point::ORIGIN));
        let whole = asked(c.wants());
        c.update(Message::Picture(0, Ok(loaded(1400, (1400, 2000)))));
        assert_eq!((whole, asked(c.wants())), (vec![(0, 2520)], vec![]));

        c.update(Message::Page(20));
        c.wants();
        assert!(!c.pictures.contains_key(&0) && c.pictures.contains_key(&20));
    }

    #[test]
    fn a_page_that_failed_waits_to_be_asked_for_again() {
        let mut c = comic(&[(700, 1000); 1], false, 0, ROOM);
        assert_eq!(asked(c.wants()).len(), 1);
        c.update(Message::Picture(0, Err(())));
        assert!(c.pictures[&0].failed && asked(c.wants()).is_empty());
        c.update(Message::Retry(0));
        assert_eq!(asked(c.wants()).len(), 1);
    }

    #[test]
    fn choices_are_kept_for_the_series() {
        let dir = crate::test_support::Directory::new("comic-choices");
        let path = dir.0.join("comics.json");
        let open = |id, series| Comic::new(id, series, &document(&[(700, 1000); 4], false), 0, Some(path.clone()));
        let mut c = open(1, Some("Lanterns"));
        c.update(Message::Rtl(true));
        c.update(Message::Layout(Layout::Double));
        assert_eq!(open(2, Some("LANTERNS")).prefs, c.prefs);
        assert_eq!(open(2, None).prefs, Prefs::new(Default::default(), false));
    }

    #[test]
    fn the_bars_stay_while_something_in_them_is_used() {
        let mut c = comic(&[(700, 1000); 4], false, 0, ROOM);
        assert!(c.bars());
        c.update(Message::Tap(Point::new(700.0, 400.0)));
        assert!(!c.bars());
        c.update(Message::Poke(Point::new(702.0, 401.0)));
        assert!(!c.bars());
        c.update(Message::Poke(Point::new(760.0, 401.0)));
        assert!(c.bars());
        c.pointer = Instant::now().checked_sub(LINGER * 2).unwrap();
        assert!(!c.bars());
        c.update(Message::Menu(Some(Menu::Settings)));
        assert!(c.bars());
    }

    #[test]
    fn zooming_hushes_bars_at_the_window_pointer_and_thumbs_stay_bounded() {
        let mut c = comic(&[(700, 1000); 200], false, 0, ROOM);
        c.update(Message::Poke(Point::new(700.0, 400.0)));
        c.update(Message::Zoom(2.0, Point::new(0.0, -50.0)));
        assert!(!c.bars());
        c.update(Message::Poke(Point::new(703.0, 402.0)));
        assert!(!c.bars());
        c.update(Message::Poke(Point::new(760.0, 402.0)));
        assert!(c.bars());

        c.update(Message::Grid(true));
        for page in 0..160 {
            c.update(Message::SeeThumb(page));
            for want in c.wants() {
                if let Want::Thumb { page, .. } = want {
                    c.update(Message::Thumb(page, Some(Handle::from_rgba(1, 1, vec![0; 4]))));
                }
            }
        }
        assert!(c.thumbs.len() <= MAX_THUMBS);
        assert!(c.asked.len() <= MAX_THUMBS);
    }
}
