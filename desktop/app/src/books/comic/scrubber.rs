// SPDX-License-Identifier: AGPL-3.0-or-later

//! Where in a comic a view is: press or drag along it, or rest on it for a look at the pages there.
//! It runs the way the book does.

use iced_core::layout::{self, Layout};
use iced_core::widget::{Tree, tree};
use iced_core::{Border, Color, Event, Length, Rectangle, Size, Theme, Widget, mouse, renderer};
use iced_widget::Renderer;

use super::Message;
use super::model::{along, view_along};

const HEIGHT: f32 = 36.0;

/// The view under the pointer, and where that is along the scrubber.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hover {
    pub view: usize,
    pub x: f32,
    pub width: f32,
}

pub struct Scrubber {
    pub count: usize,
    pub at: usize,
    /// The views chapters start in.
    pub chapters: Vec<usize>,
    pub rtl: bool,
    pub ink: Color,
    pub under: Color,
}

#[derive(Default)]
struct State {
    over: bool,
    dragging: Option<usize>,
}

impl Scrubber {
    fn view(&self, bounds: Rectangle, x: f32) -> usize {
        view_along((x - bounds.x) / bounds.width.max(1.0), self.count, self.rtl)
    }
}

impl iced_core::widget::Meta for Scrubber {}

impl Widget<Message, Theme, Renderer> for Scrubber {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(HEIGHT))
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) {
        tree.size = layout::atomic(limits, Length::Fill, HEIGHT);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        shell: &mut iced_core::Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let state = tree.state.downcast_mut::<State>();
        let hover = |x: f32| {
            let view = self.view(bounds, x);
            Message::Hover(Some(Hover {
                view,
                x: along(view, self.count, self.rtl) * bounds.width,
                width: bounds.width,
            }))
        };
        match event {
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let over = cursor.is_over(bounds);
                if over || state.dragging.is_some() {
                    shell.publish(hover(position.x));
                } else if state.over {
                    shell.publish(Message::Hover(None));
                }
                state.over = over;
                if state.dragging.is_some() {
                    let view = self.view(bounds, position.x);
                    state.dragging = Some(view);
                    shell.publish(Message::Drag(Some(view)));
                }
            },
            Event::Mouse(mouse::Event::CursorLeft) if state.over && state.dragging.is_none() => {
                state.over = false;
                shell.publish(Message::Hover(None));
            },
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(position) = cursor.position_over(bounds) {
                    let view = self.view(bounds, position.x);
                    state.dragging = Some(view);
                    shell.publish(hover(position.x));
                    shell.publish(Message::Drag(Some(view)));
                    shell.capture_event();
                }
            },
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(view) = state.dragging.take() {
                    shell.publish(Message::Go(view));
                    if !cursor.is_over(bounds) {
                        state.over = false;
                        shell.publish(Message::Hover(None));
                    }
                    shell.capture_event();
                }
            },
            _ => {},
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        use iced_core::Renderer as _;
        let bounds = layout.bounds();
        let state = tree.state.downcast_ref::<State>();
        let active = state.over || state.dragging.is_some();
        let track = if active { 6.0 } else { 4.0 };
        let y = bounds.center_y() - track / 2.0;
        let quad = |x: f32, width: f32, radius: f32| renderer::Quad {
            bounds: Rectangle { x, y, width: width.max(0.0), height: track },
            border: Border::default().rounded(radius),
            ..renderer::Quad::default()
        };
        let x = bounds.x + along(state.dragging.unwrap_or(self.at), self.count, self.rtl) * bounds.width;
        renderer.fill_quad(quad(bounds.x, bounds.width, track / 2.0), self.ink.scale_alpha(0.15));
        let read = if self.rtl { (x, bounds.x + bounds.width - x) } else { (bounds.x, x - bounds.x) };
        renderer.fill_quad(quad(read.0, read.1, track / 2.0), self.ink);
        for &view in self.chapters.iter().filter(|view| **view > 0) {
            let x = bounds.x + along(view, self.count, self.rtl) * bounds.width;
            renderer.fill_quad(quad(x - 1.0, 2.0, 0.0), self.under);
        }
        let size = if state.dragging.is_some() { 15.0 } else { 12.0 };
        let knob = renderer::Quad {
            bounds: Rectangle { x: x - size / 2.0, y: bounds.center_y() - size / 2.0, width: size, height: size },
            border: Border::default().rounded(size / 2.0),
            ..renderer::Quad::default()
        };
        renderer.fill_quad(knob, self.ink);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) || tree.state.downcast_ref::<State>().dragging.is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }
}
