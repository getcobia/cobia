// SPDX-License-Identifier: AGPL-3.0-or-later

//! The reader's bars, which slide off the edge they're on once they aren't needed, and say when the
//! pointer's over them.

use std::time::{Duration, Instant};

use iced_core::layout::{self, Layout};
use iced_core::widget::{Operation, Tree, tree};
use iced_core::{
    Event, Length, Rectangle, Renderer as _, Size, Theme, Vector, Widget, mouse, overlay, renderer, window,
};
use iced_widget::{Element, Renderer, Widget as _};

use crate::ui::motion::{GLIDE, lerp, progress};

const TIME: Duration = Duration::from_millis(280);

/// `content`, moved by `away` while it isn't `shown`.
pub fn slide<'a, Message: 'a>(
    content: Element<'a, Message>,
    shown: bool,
    away: Vector,
    still: bool,
    on_hover: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    Slide { content, shown, away, still, on_hover: Box::new(on_hover) }.boxed()
}

struct Slide<'a, Message> {
    content: Element<'a, Message>,
    shown: bool,
    away: Vector,
    still: bool,
    on_hover: Box<dyn Fn(bool) -> Message + 'a>,
}

struct State {
    shown: bool,
    /// Where it was (1 in place, 0 away) when it last changed, and when that was.
    from: f32,
    since: Option<Instant>,
    now: f32,
    over: bool,
}

impl<Message> iced_core::widget::Meta for Slide<'_, Message> {}

impl<Message> Widget<Message, Theme, Renderer> for Slide<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        let now = f32::from(self.shown);
        tree::State::new(State { shown: self.shown, from: now, since: None, now, over: false })
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_mut(&mut self.content));
        let state = tree.state.downcast_mut::<State>();
        if state.shown != self.shown {
            state.shown = self.shown;
            state.from = state.now;
            state.since = Some(Instant::now());
        }
    }

    fn size(&self) -> Size<Length> {
        self.content.size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        let size = self.content.size();
        layout::padded(tree, limits, size.width, size.height, 0, |tree, limits| {
            self.content.layout(tree, renderer, limits);
            tree.size
        });
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if self.shown {
            let (child, tree) = layout.iter_mut(&mut tree.children).next().expect("a bar");
            self.content.operate(tree, child, viewport, renderer, operation);
        }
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
        let state = tree.state.downcast_mut::<State>();
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let to = f32::from(self.shown);
            if let Some(since) = state.since {
                let t = if self.still { 1.0 } else { progress(since, TIME, *now) };
                state.now = lerp(state.from, to, GLIDE.at(t));
                if t >= 1.0 {
                    state.since = None;
                } else {
                    shell.request_redraw();
                }
            } else {
                state.now = to;
            }
        }
        let over = self.shown && cursor.is_over(layout.bounds());
        if over != state.over {
            state.over = over;
            shell.publish((self.on_hover)(over));
        }
        if !self.shown {
            return;
        }
        let (child, child_tree) = layout.iter_mut(&mut tree.children).next().expect("a bar");
        self.content.update(child_tree, event, child, cursor, renderer, shell, viewport);
        // A press between the buttons mustn't turn the page under it.
        if over && matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_) | mouse::Event::WheelScrolled { .. })) {
            shell.capture_event();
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
        let away = 1.0 - tree.state.downcast_ref::<State>().now;
        if away >= 0.999 {
            return;
        }
        let (child, tree) = layout.iter(&tree.children).next().expect("a bar");
        if away <= 0.001 {
            return self.content.draw(tree, renderer, theme, style, child, cursor, viewport);
        }
        let by = Vector::new(self.away.x * away, self.away.y * away);
        renderer.with_layer(*viewport, |renderer| {
            renderer.with_translation(by, |renderer| {
                self.content.draw(tree, renderer, theme, style, child, mouse::Cursor::Unavailable, &(*viewport - by));
            });
        });
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if !self.shown || !cursor.is_over(layout.bounds()) {
            return mouse::Interaction::None;
        }
        let (child, tree) = layout.iter(&tree.children).next().expect("a bar");
        self.content.mouse_interaction(tree, child, cursor, viewport, renderer).max(mouse::Interaction::Idle)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
        window: Size,
    ) -> Vec<overlay::Element<'b, Message, Theme, Renderer>> {
        let (child, tree) = layout.iter_mut(&mut tree.children).next().expect("a bar");
        self.content.overlay(tree, child, renderer, viewport, translation, window)
    }
}
