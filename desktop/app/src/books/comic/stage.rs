// SPDX-License-Identifier: AGPL-3.0-or-later

//! The pages: turned by sliding one view over to the next, or scrolled as a strip, with what comes
//! after the last one.

use std::time::{Duration, Instant};

use iced_core::layout::{self, Layout};
use iced_core::text::{self, Renderer as _};
use iced_core::widget::{Tree, tree};
use iced_core::{
    Background, Color, Event, Font, Gradient, Length, Pixels, Point, Radians, Rectangle, Renderer as _, Size, Theme,
    Vector, Widget, alignment, gradient, keyboard, mouse, renderer, window,
};
use iced_widget::{Element, Renderer};

use super::model::{Backdrop, Zone, zone};
use super::{AFTER, Comic, Message};
use crate::ui::Look;
use crate::ui::motion::{GLIDE, lerp, progress};

const TURN: Duration = Duration::from_millis(260);
/// How far the pointer moves before a press isn't a click.
const SLOP: f32 = 6.0;
/// How much of a wheel's turning turns a page, and how long a swipe may coast on after it has.
const NOTCH: f32 = 50.0;
const COAST: Duration = Duration::from_millis(900);

pub struct Stage<'a> {
    pub comic: &'a Comic,
    /// What comes after the last page.
    pub end: Element<'a, Message>,
    pub look: Look,
}

struct State {
    /// The view (and fraction of one) shown, sliding from `from` to `to` since `since`.
    shown: f32,
    from: f32,
    to: f32,
    since: Option<Instant>,
    jumps: u64,
    /// How far down it's shown scrolled, catching up with where it's scrolled to.
    y: f32,
    then: Option<Instant>,
    press: Option<(Point, bool)>,
    click: Option<mouse::Click>,
    modifiers: keyboard::Modifiers,
    wheel: f32,
    turned: Option<Instant>,
    wheeled: Option<Instant>,
}

impl Stage<'_> {
    fn way(&self) -> f32 {
        if self.comic.rtl() { -1.0 } else { 1.0 }
    }

    fn backdrop(&self) -> Option<Color> {
        match self.comic.look().backdrop {
            Backdrop::Theme => None,
            Backdrop::Black => Some(Color::BLACK),
            Backdrop::White => Some(Color::WHITE),
        }
    }

    /// The view on screen's pages in a stage at `bounds`, as they're zoomed and scrolled.
    fn boxes(&self, view: usize, bounds: Rectangle, x: f32, y: f32) -> Vec<(usize, Rectangle)> {
        let comic = self.comic;
        let (widths, height) = comic.box_of(view);
        let zoom = if view == comic.at() { comic.zoom } else { super::Zoom::WHOLE };
        let width: f32 = widths.iter().sum();
        let top = if height > bounds.height { bounds.y - y } else { bounds.y + (bounds.height - height) / 2.0 };
        let whole = Rectangle { x: bounds.x + x + (bounds.width - width) / 2.0, y: top, width, height };
        let middle = bounds.center();
        // Zoomed around the middle of the stage, on whole pixels.
        let at = |px: f32, py: f32| {
            let snap = |v: f32| (v * comic.scale).round() / comic.scale;
            Point::new(
                snap(middle.x + (px - middle.x) * zoom.z + zoom.x),
                snap(middle.y + (py - middle.y) * zoom.z + zoom.y),
            )
        };
        let mut left = if comic.rtl() { whole.x + whole.width } else { whole.x };
        let mut out = Vec::new();
        for (&page, width) in comic.views[view].iter().zip(widths) {
            let from = if comic.rtl() { left - width } else { left };
            left = if comic.rtl() { from } else { left + width };
            let (a, b) = (at(from, whole.y), at(from + width, whole.y + height));
            out.push((page, Rectangle::new(a, Size::new(b.x - a.x, b.y - a.y))));
        }
        out
    }

    /// The pages drawn now, with where each is, and the views that have two.
    fn placed(&self, state: &State, bounds: Rectangle) -> (Vec<(usize, Rectangle)>, Vec<Rectangle>) {
        let comic = self.comic;
        if comic.is_strip() {
            let width = comic.strip_width();
            let x = bounds.x + ((bounds.width - width) / 2.0).round();
            let top = bounds.y - (state.y * comic.scale).round() / comic.scale;
            let pages = comic
                .strip_pages()
                .map(|(i, from, to)| (i, Rectangle { x, y: top + from, width, height: to - from }))
                .filter(|(_, r)| r.y < bounds.y + bounds.height && r.y + r.height > bounds.y)
                .collect();
            return (pages, Vec::new());
        }
        let (mut pages, mut pairs) = (Vec::new(), Vec::new());
        for view in state.shown.floor().max(0.0) as usize..=state.shown.ceil().max(0.0) as usize {
            if view >= comic.views.len() {
                continue;
            }
            let x = self.way() * (view as f32 - state.shown) * bounds.width;
            let y = if view == comic.at() { state.y } else { 0.0 };
            let boxes = self.boxes(view, bounds, x, y);
            if let [(_, a), (_, b)] = boxes[..] {
                pairs.push(a.union(&b));
            }
            pages.extend(boxes);
        }
        (pages, pairs)
    }

    /// Whether what comes after the last page can be pressed.
    fn at_end(&self) -> bool {
        self.comic.ended
    }
}

impl iced_core::widget::Meta for Stage<'_> {}

impl Widget<Message, Theme, Renderer> for Stage<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        let at = self.comic.at() as f32;
        tree::State::new(State {
            shown: at,
            from: at,
            to: at,
            since: None,
            jumps: self.comic.jumps,
            y: self.comic.y,
            then: None,
            press: None,
            click: None,
            modifiers: keyboard::Modifiers::default(),
            wheel: 0.0,
            turned: None,
            wheeled: None,
        })
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_mut(&mut self.end));
        let state = tree.state.downcast_mut::<State>();
        let at = self.comic.at() as f32;
        let jumped = state.jumps != self.comic.jumps || self.look.reduce_motion;
        state.jumps = self.comic.jumps;
        if jumped {
            (state.shown, state.from, state.to, state.since) = (at, at, at, None);
            state.y = self.comic.y;
        } else if state.to != at {
            (state.from, state.to, state.since) = (state.shown, at, Some(Instant::now()));
            if !self.comic.is_strip() {
                state.y = self.comic.y;
            }
        }
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        tree.size = layout::atomic(limits, Length::Fill, Length::Fill);
        let room = tree.size;
        let child = &mut tree.children[0];
        self.end.layout(child, renderer, &layout::Limits::new(Size::ZERO, room));
        let x = (room.width - child.size.width) / 2.0;
        child.translation = if self.comic.is_strip() {
            let after = AFTER.max(room.height * 0.6);
            Vector::new(x, self.comic.bottom() - self.comic.y + ((after - child.size.height) / 2.0).min(72.0))
        } else {
            Vector::new(x, (room.height - child.size.height) / 2.0)
        };
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        shell: &mut iced_core::Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let comic = self.comic;
        let state = tree.state.downcast_mut::<State>();

        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let scale = renderer.scale().map_or(1.0, |scale| scale.total());
            if comic.room != bounds.size() || comic.scale != scale {
                shell.publish(Message::Room(bounds.size(), scale));
            }
            if let Some(since) = state.since {
                let t = progress(since, TURN, *now);
                state.shown = lerp(state.from, state.to, GLIDE.at(t));
                if t >= 1.0 {
                    state.since = None;
                }
                shell.request_redraw();
            }
            if state.y != comic.y {
                let dt =
                    state.then.map_or(1.0 / 60.0, |then| now.saturating_duration_since(then).as_secs_f32().min(0.1));
                state.y += (comic.y - state.y) * (1.0 - (-dt * 16.0).exp());
                if (state.y - comic.y).abs() < 0.4 {
                    state.y = comic.y;
                }
                state.then = Some(*now);
                shell.request_redraw();
            } else {
                state.then = None;
            }
        }
        if let Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) = event {
            state.modifiers = *modifiers;
        }

        if self.at_end() {
            let (child, end) = layout.iter_mut(&mut tree.children).next().expect("the end");
            self.end.update(end, event, child, cursor, renderer, shell, viewport);
            if shell.is_event_captured() {
                return;
            }
        }
        let state = tree.state.downcast_mut::<State>();
        let middle = |p: Point| Point::new(p.x - bounds.center_x(), p.y - bounds.center_y());

        match event {
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                shell.publish(Message::Poke(*position));
                if let Some((from, moved)) = &mut state.press {
                    if from.distance(*position) > SLOP {
                        *moved = true;
                    }
                    if *moved && comic.zoom.z > 1.0 {
                        shell.publish(Message::Pan(*position - *from));
                        *from = *position;
                    }
                }
            },
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(position) = cursor.position_over(bounds) {
                    state.press = Some((position, false));
                    shell.capture_event();
                }
            },
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let Some((from, moved)) = state.press.take() else { return };
                if moved {
                    return;
                }
                let click = mouse::Click::new(from, mouse::Button::Left, state.click);
                state.click = Some(click);
                let twice = click.kind() == mouse::click::Kind::Double;
                let failed = self.placed(state, bounds).0.into_iter().find(|(page, r)| {
                    r.contains(from) && comic.pictures.get(page).is_some_and(|picture| picture.failed)
                });
                if let Some((page, _)) = failed {
                    shell.publish(Message::Retry(page));
                    return;
                }
                let zone = if comic.is_strip() || comic.zoom.z > 1.0 || comic.ended {
                    Zone::Middle
                } else {
                    zone(from.x - bounds.x, bounds.width)
                };
                let way = self.way() as i32;
                match zone {
                    Zone::Left => shell.publish(Message::Turn(-way)),
                    Zone::Right => shell.publish(Message::Turn(way)),
                    Zone::Middle if twice && !comic.is_strip() && !comic.ended => {
                        shell.publish(if comic.zoom.z > 1.0 {
                            Message::Whole
                        } else {
                            Message::Zoom(2.5, middle(from))
                        });
                    },
                    Zone::Middle => shell.publish(Message::Tap(from)),
                }
            },
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let Some(position) = cursor.position_over(bounds) else { return };
                let (x, y) = match *delta {
                    mouse::ScrollDelta::Lines { x, y } => (x * 60.0, y * 60.0),
                    mouse::ScrollDelta::Pixels { x, y } => (x, y),
                };
                shell.capture_event();
                if state.modifiers.command() && !comic.is_strip() {
                    shell.publish(Message::Zoom((y / 250.0).exp(), middle(position)));
                } else if comic.zoom.z > 1.0 {
                    shell.publish(Message::Pan(Vector::new(x, y)));
                } else if comic.is_strip() || !comic.ended && comic.box_of(comic.view()).1 > bounds.height + 1.0 {
                    shell.publish(Message::Scroll(-y));
                } else {
                    let now = Instant::now();
                    let quiet = state.wheeled.is_none_or(|then| now - then > Duration::from_millis(150));
                    if quiet {
                        state.wheel = 0.0;
                    }
                    state.wheeled = Some(now);
                    // A swipe of a touchpad turns one page, however long it coasts; a wheel, one a
                    // notch.
                    let notch = matches!(delta, mouse::ScrollDelta::Lines { .. });
                    let rest = if notch { Duration::from_millis(160) } else { COAST };
                    if state.turned.is_some_and(|then| now - then < rest) && (notch || !quiet) {
                        return;
                    }
                    state.wheel -= if x.abs() > y.abs() { x * self.way() } else { y };
                    if state.wheel.abs() >= NOTCH {
                        shell.publish(Message::Turn(state.wheel.signum() as i32));
                        state.wheel = 0.0;
                        state.turned = Some(now);
                    }
                }
            },
            _ => {},
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced_core::image::Renderer as _;
        let bounds = layout.bounds();
        let state = tree.state.downcast_ref::<State>();
        let look = &self.look;
        let comic = self.comic;
        let quad = |bounds: Rectangle| renderer::Quad { bounds, ..renderer::Quad::default() };
        let Some(clip) = bounds.intersection(viewport) else { return };
        renderer.with_layer(clip, |renderer| {
            if let Some(color) = self.backdrop() {
                renderer.fill_quad(quad(bounds), color);
            }
            let (pages, pairs) = self.placed(state, bounds);
            if !comic.is_strip() {
                for (_, page) in &pages {
                    renderer.fill_quad(quad(page.expand(1.0)), look.line_strong);
                }
            }
            for (page, r) in &pages {
                let picture = comic.pictures.get(page);
                let failed = picture.is_some_and(|p| p.failed);
                renderer.fill_quad(quad(*r), look.raised);
                // Nothing's drawn for a picture until it's on the GPU, so what's there of the page
                // is drawn under it.
                let small = comic.thumbs.get(page).filter(|_| !failed);
                let mut drawn = false;
                for handle in small.into_iter().chain(picture.into_iter().flat_map(super::Picture::layers)) {
                    renderer.draw_image(iced_core::image::Image::new(handle), *r, clip);
                    drawn = true;
                }
                if drawn {
                    continue;
                }
                let number = page + 1;
                let content =
                    if failed { format!("Page {number} didn't load. Click to try again.") } else { number.to_string() };
                let middle = r.intersection(&bounds).unwrap_or(*r).center();
                renderer.fill_text(
                    text::Text {
                        content,
                        bounds: Size::new(r.width, 40.0),
                        size: Pixels(14.0),
                        line_height: text::LineHeight::default(),
                        font: Font::DEFAULT,
                        align_x: text::Alignment::Center,
                        align_y: alignment::Vertical::Center,
                        shaping: text::Shaping::Basic,
                        wrapping: text::Wrapping::Word,
                        ellipsis: text::Ellipsis::None,
                        hint_factor: None,
                    },
                    middle,
                    if failed { look.ink_2 } else { look.ink_3 },
                    clip,
                );
            }
            // The fold between facing pages.
            if !pairs.is_empty() {
                renderer.with_layer(clip, |renderer| {
                    for (pair, first) in pairs.iter().zip(pages.iter().filter(|(p, _)| self.first_of_two(*p))) {
                        let fold = if comic.rtl() { first.1.x } else { first.1.x + first.1.width };
                        let width = pair.width * 0.05;
                        let clear = Color::TRANSPARENT;
                        let stops = gradient::Linear::new(Radians(std::f32::consts::FRAC_PI_2))
                            .add_stop(0.0, clear)
                            .add_stop(0.5, Color::BLACK.scale_alpha(0.11))
                            .add_stop(1.0, clear);
                        renderer.fill_quad(
                            quad(Rectangle { x: fold - width / 2.0, y: pair.y, width, height: pair.height }),
                            Background::Gradient(Gradient::Linear(stops)),
                        );
                    }
                });
            }
        });

        let (child, end) = layout.iter(&tree.children).next().expect("the end");
        let by = if comic.is_strip() {
            Vector::new(0.0, comic.y - state.y)
        } else {
            Vector::new(self.way() * (comic.views.len() as f32 - state.shown) * bounds.width, 0.0)
        };
        if (child.bounds() + by).intersection(&clip).is_some() {
            let cursor = if self.at_end() { cursor } else { mouse::Cursor::Unavailable };
            renderer.with_layer(clip, |renderer| {
                if by == Vector::ZERO {
                    self.end.draw(end, renderer, theme, style, child, cursor, viewport);
                } else {
                    renderer.with_translation(by, |renderer| {
                        self.end.draw(end, renderer, theme, style, child, cursor, &(*viewport - by));
                    });
                }
            });
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        if !cursor.is_over(layout.bounds()) {
            return mouse::Interaction::None;
        }
        if self.at_end() {
            let (child, end) = layout.iter(&tree.children).next().expect("the end");
            let over = self.end.mouse_interaction(end, child, cursor, viewport, renderer);
            if over != mouse::Interaction::None {
                return over;
            }
        }
        if self.comic.zoom.z > 1.0 {
            return if state.press.is_some() { mouse::Interaction::Grabbing } else { mouse::Interaction::Grab };
        }
        if !self.comic.bars() { mouse::Interaction::Hidden } else { mouse::Interaction::None }
    }
}

impl Stage<'_> {
    fn first_of_two(&self, page: usize) -> bool {
        matches!(self.comic.views.get(super::model::view_of(&self.comic.views, page)), Some(v) if v.len() == 2 && v[0] == page)
    }
}
