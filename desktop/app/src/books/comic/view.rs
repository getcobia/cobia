// SPDX-License-Identifier: AGPL-3.0-or-later

use iced_core::Length::Fill;
use iced_core::{Alignment, Border, Padding, Vector};
use iced_widget::{Column, Element, Stack, Widget, column, container, image, row, scrollable, space};

use super::model::{Appearance, Backdrop, Fit, Layout, StripWidth, label, view_of};
use super::scrubber::Scrubber;
use super::slide::slide;
use super::stage::Stage;
use super::{Comic, GRID, Menu, Message};
use crate::books::{Detail, Message as BookMessage};
use crate::browsing::model::Book;
use crate::route::Route;
use crate::ui::controls::{button, divider, icon_button, menu_item, panel, segmented_fill, toggle};
use crate::ui::icon::{Icon, icon};
use crate::ui::popover::{Align, Place, Sheet, popover};
use crate::ui::pressable::{Appearance as Pressed, Status, pressable};
use crate::ui::squircle::{Paint, squircle};
use crate::ui::text::{self as ty, inherit, text, truncate};
use crate::ui::{Look, layout, visible};

const BAR: f32 = 48.0;
const DOCK: f32 = 52.0;
const DOCK_WIDTH: f32 = 672.0;
const CONTENTS: Sheet = Sheet { radius: 14.0, padding: 6.0, width: 320.0 };
const SETTINGS: Sheet = Sheet { radius: 14.0, padding: 12.0, width: 304.0 };

/// The reader, leaving `insets` clear at either end of its top bar for the window's controls.
pub fn view<'a>(
    comic: &'a Comic,
    book: &'a Detail,
    cover: Option<&'a image::Handle>,
    notice: Option<&'a str>,
    insets: (f32, f32),
    fullscreen: bool,
    look: &Look,
) -> Element<'a, BookMessage> {
    let look = &Look { over_pages: true, ..*look };
    let still = look.reduce_motion;
    let bars = comic.bars();
    let end = end(comic, book, cover, look);
    let stage = Stage { comic, end, look: *look }.boxed().map(BookMessage::Comic).boxed();
    let held = |over| BookMessage::Comic(Message::Held(over));

    let mut top = Column::new().push(top_bar(comic, book, insets, fullscreen, look)).width(Fill);
    if let Some(notice) = notice {
        let canvas = look.canvas;
        top = top.push(
            container(text(notice, ty::SM, look.danger))
                .center_x(Fill)
                .padding([8, 24])
                .style(move |_| container::Style { background: Some(canvas.into()), ..Default::default() })
                .boxed(),
        );
    }
    let top = slide(top.boxed(), bars || comic.ended, Vector::new(0.0, -BAR - 8.0), still, held);
    let dock =
        slide(dock(comic, look).map(BookMessage::Comic).boxed(), bars, Vector::new(0.0, DOCK + 32.0), still, held);
    let dock = container(dock).center_x(Fill).align_bottom(Fill).padding([20, 12]);

    let mut layers = vec![stage, dock.boxed()];
    if let Some(peek) = peek(comic, look) {
        layers.push(peek.map(BookMessage::Comic).boxed());
    }
    if let Some(hint) = hint(comic, look) {
        layers.push(hint);
    }
    layers.push(top);
    if comic.grid {
        layers.push(grid(comic, insets, look).map(BookMessage::Comic).boxed());
    }
    Stack::with_children(layers).width(Fill).height(Fill).boxed()
}

/// A bar across the top, as the text reader's.
fn bar<'a>(content: Element<'a, BookMessage>, insets: (f32, f32), look: &Look) -> Element<'a, BookMessage> {
    let clear = |inset: f32| if inset > 0.0 { inset + 12.0 } else { 12.0 };
    let content = container(content).height(BAR).center_y(BAR).padding(Padding {
        left: clear(insets.0),
        right: clear(insets.1),
        ..Padding::ZERO
    });
    column![squircle(content, 0.0, look).fill(look.canvas).material(look.material_bar()).width(Fill), divider(look)]
        .boxed()
}

fn top_bar<'a>(
    comic: &'a Comic,
    book: &'a Detail,
    insets: (f32, f32),
    fullscreen: bool,
    look: &Look,
) -> Element<'a, BookMessage> {
    let l = *look;
    let subtitle =
        comic.chapter(comic.page).map_or_else(|| book.card.authors.join(", "), |chapter| chapter.title.clone());
    let menu = |menu: Menu| Message::Menu((comic.menu != Some(menu)).then_some(menu));
    let mut tools =
        row![container(text(format!("{} / {}", comic.label(), comic.pages.len()), ty::XS, look.ink_2)).padding([0, 8])]
            .spacing(4)
            .align_y(Alignment::Center);
    if !comic.chapters.is_empty() {
        tools = tools.push(popover(
            icon_button(Icon::List, "Contents", Some(menu(Menu::Contents)), look),
            comic.menu == Some(Menu::Contents),
            move || contents(comic, &l),
            CONTENTS,
            Place::Below(Align::End),
            Message::Menu(None),
            look,
        ));
    }
    let full = if fullscreen { (Icon::Minimize, "Leave full screen (F)") } else { (Icon::Maximize, "Full screen (F)") };
    let tools = tools
        .push(icon_button(Icon::LayoutGrid, "Pages (P)", Some(Message::Grid(true)), look))
        .push(popover(
            icon_button(Icon::SlidersHorizontal, "Reading settings", Some(menu(Menu::Settings)), look),
            comic.menu == Some(Menu::Settings),
            move || settings(comic, &l),
            SETTINGS,
            Place::Below(Align::End),
            Message::Menu(None),
            look,
        ))
        .push(icon_button(full.0, full.1, Some(Message::Fullscreen), look));
    let mut titles = column![truncate(&book.card.title, ty::S13, look.ink).font(ty::MEDIUM)];
    if !subtitle.is_empty() {
        titles = titles.push(truncate(subtitle, ty::XS, look.ink_2).boxed());
    }
    let content = row![
        icon_button(Icon::ChevronLeft, "Back to the book", Some(BookMessage::Back), look),
        titles.width(Fill),
        tools.boxed().map(BookMessage::Comic)
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    bar(content.boxed(), insets, look)
}

fn dock<'a>(comic: &Comic, look: &Look) -> Element<'a, Message> {
    let (rtl, at) = (comic.rtl(), comic.at());
    let turn = |by: i32, label: &'a str, glyph| {
        let there = if by > 0 { at < comic.last() } else { at > 0 };
        icon_button(glyph, label, there.then_some(Message::Turn(by)), look)
    };
    let (left, right) =
        if rtl { ((1, "Next page"), (-1, "Previous page")) } else { ((-1, "Previous page"), (1, "Next page")) };
    let content = row![
        turn(left.0, left.1, Icon::ChevronLeft),
        Scrubber {
            count: comic.views.len(),
            at: at.min(comic.views.len().saturating_sub(1)),
            chapters: comic.chapters.iter().map(|c| view_of(&comic.views, c.block)).collect(),
            rtl,
            ink: look.ink,
            under: look.float,
        }
        .boxed(),
        turn(right.0, right.1, Icon::ChevronRight),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    squircle(container(content).center_y(DOCK).padding([0, 10]), DOCK / 2.0, look)
        .round()
        .fill(look.float)
        .material(look.material())
        .edge()
        .lift()
        .width(Fill.max(DOCK_WIDTH))
        .boxed()
}

/// The pages under the pointer on the scrubber, over it.
fn peek<'a>(comic: &'a Comic, look: &Look) -> Option<Element<'a, Message>> {
    const HEIGHT: f32 = 160.0;
    let hover = comic.hover.filter(|_| comic.bars() && comic.menu.is_none())?;
    let view = comic.views.get(hover.view)?;
    let mut pages: Vec<Element<'a, Message>> = view
        .iter()
        .map(|page| {
            let width = (comic.pages[*page].aspect * HEIGHT).clamp(48.0, 288.0);
            match comic.thumbs.get(page) {
                Some(handle) => {
                    image(handle.clone()).width(width).height(HEIGHT).content_fit(iced_core::ContentFit::Cover).boxed()
                },
                None => {
                    let raised = look.raised;
                    container(space().width(width).height(HEIGHT))
                        .style(move |_| container::Style { background: Some(raised.into()), ..Default::default() })
                        .boxed()
                },
            }
        })
        .collect();
    if comic.rtl() {
        pages.reverse();
    }
    let width: f32 = view.iter().map(|p| (comic.pages[*p].aspect * HEIGHT).clamp(48.0, 288.0)).sum();
    let mut content = column![iced_widget::Row::with_children(pages), text(label(view), ty::XS, look.ink)]
        .spacing(4)
        .align_x(Alignment::Center);
    if let Some(chapter) = comic.chapter(view[0]) {
        content = content.push(container(truncate(&chapter.title, ty::XS2, look.ink_2)).center_x(Fill).boxed());
    }
    let total = width.max(140.0) + 12.0;
    let card = panel(content, 12.0, look).padding(6).width(total);
    // The dock's middle is the stage's, and the scrubber's middle is the dock's.
    let from = (comic.room.width - hover.width) / 2.0 + hover.x - total / 2.0;
    let left = from.clamp(8.0, (comic.room.width - total - 8.0).max(8.0));
    Some(
        container(card)
            .width(Fill)
            .align_bottom(Fill)
            .padding(Padding { left, bottom: 20.0 + DOCK + 14.0, ..Padding::ZERO })
            .boxed(),
    )
}

/// Says which way it reads when that isn't the usual one, as it's opened.
fn hint<'a>(comic: &Comic, look: &Look) -> Option<Element<'a, BookMessage>> {
    let t = comic.opened.elapsed().as_secs_f32();
    if !comic.rtl() || t > 3.2 {
        return None;
    }
    let alpha = ((3.2 - t) / 0.5).min(1.0);
    let ink = look.ink_2.scale_alpha(alpha);
    let fill = look.float.scale_alpha(0.92 * alpha);
    let content = row![icon(Icon::ArrowLeft, 14.0).color(ink), text("Reads right to left", ty::XS, ink)]
        .spacing(8)
        .align_y(Alignment::Center);
    Some(
        container(container(content).padding([6, 14]).style(move |_| container::Style {
            background: Some(fill.into()),
            border: Border::default().rounded(14),
            ..Default::default()
        }))
        .center_x(Fill)
        .padding(Padding { top: BAR + 24.0, ..Padding::ZERO })
        .boxed(),
    )
}

fn contents<'a>(comic: &'a Comic, look: &Look) -> Element<'a, Message> {
    let here = comic.chapter(comic.page).map(|c| c.block);
    let list = comic.chapters.iter().map(|chapter| {
        let on = here == Some(chapter.block);
        let name = truncate(&chapter.title, ty::SM, if on { look.ink } else { look.ink_2 });
        let line = row![container(name).width(Fill), text(format!("p. {}", chapter.block + 1), ty::XS2, look.ink_3)]
            .spacing(12)
            .align_y(Alignment::Center);
        menu_item(None, line, None, on, Some(Message::Page(chapter.block)), look)
    });
    let height = (comic.room.height * 0.7).max(200.0);
    container(scrollable(Column::with_children(list).width(Fill))).height(iced_core::Length::Shrink.max(height)).boxed()
}

fn settings<'a>(comic: &Comic, look: &Look) -> Element<'a, Message> {
    let kept = comic.look();
    let setting = |name: &'a str, control: Element<'a, Message>| {
        column![text(name, ty::SM, look.ink), control].spacing(4).width(Fill).boxed()
    };
    let mut list = column![setting(
        "Layout",
        segmented_fill(
            comic.prefs.layout,
            &[(Layout::Single, "One page"), (Layout::Double, "Two pages"), (Layout::Strip, "Strip")],
            Message::Layout,
            look,
        ),
    )]
    .spacing(12)
    .width(Fill);
    if comic.is_strip() {
        list = list.push(setting(
            "Strip width",
            segmented_fill(
                kept.width,
                &[
                    (StripWidth::Narrow, "Narrow"),
                    (StripWidth::Normal, "Normal"),
                    (StripWidth::Wide, "Wide"),
                    (StripWidth::Full, "Full"),
                ],
                move |width| Message::Look(Appearance { width, ..kept }),
                look,
            ),
        ));
    } else {
        list = list
            .push(setting(
                "Direction",
                segmented_fill(
                    comic.prefs.rtl,
                    &[(false, "Left to right"), (true, "Right to left")],
                    Message::Rtl,
                    look,
                ),
            ))
            .push(setting(
                "Fit to",
                segmented_fill(
                    kept.fit,
                    &[(Fit::Screen, "Screen"), (Fit::Width, "Width")],
                    move |fit| Message::Look(Appearance { fit, ..kept }),
                    look,
                ),
            ));
    }
    list = list.push(setting(
        "Background",
        segmented_fill(
            kept.backdrop,
            &[(Backdrop::Theme, "Theme"), (Backdrop::Black, "Black"), (Backdrop::White, "White")],
            move |backdrop| Message::Look(Appearance { backdrop, ..kept }),
            look,
        ),
    ));
    if comic.prefs.layout == Layout::Double {
        list = list.push(divider(look)).push(
            row![
                column![
                    text("First page on its own", ty::SM, look.ink),
                    text("Change this if spreads don't line up.", ty::XS, look.ink_2)
                ]
                .width(Fill),
                toggle(comic.prefs.cover, Message::Cover, look)
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .boxed(),
        );
    }
    list.boxed()
}

/// What comes after the last page: the next in the series, when there's one.
fn end<'a>(comic: &'a Comic, book: &'a Detail, cover: Option<&'a image::Handle>, look: &Look) -> Element<'a, Message> {
    let next = comic.next.as_ref();
    let shown: &Book = next.unwrap_or(&book.card);
    let art = crate::ui::tilt::art(cover.cloned(), 8.0, 1.5, look).flat();
    let mut words = column![
        text(if next.is_some() { "Up next" } else { "The end" }, ty::XS, look.ink_3),
        text(&shown.title, ty::S15, look.ink).font(ty::MEDIUM),
    ]
    .spacing(4)
    .width(Fill);
    if let Some(next) = next.filter(|b| b.length > 0) {
        words = words.push(text(format!("{} pages", next.length), ty::XS, look.ink_3).boxed());
    }
    let mut actions = Column::new().spacing(8).width(Fill);
    if let Some(next) = next {
        actions = actions.push(
            button("Read on", look)
                .primary()
                .large()
                .icon(Icon::BookOpen)
                .fill()
                .on_press(Message::Leave(Route::Read(next.id as u64, None)))
                .boxed(),
        );
    }
    let actions = actions.push(
        row![
            button("Start over", look).icon(Icon::RotateCcw).fill().on_press(Message::Go(0)).boxed(),
            button("Book details", look).fill().on_press(Message::Leave(Route::Book(book.card.id as u64))).boxed()
        ]
        .spacing(8)
        .boxed(),
    );
    let content =
        column![row![container(art).width(96).height(144), words].spacing(16).align_y(Alignment::Center), actions]
            .spacing(20);
    panel(content, 20.0, look).padding(20).width(352).boxed()
}

/// Every page small, a chapter at a time, to go straight to one.
fn grid<'a>(comic: &'a Comic, insets: (f32, f32), look: &Look) -> Element<'a, Message> {
    let l = *look;
    let clear = |inset: f32| if inset > 0.0 { inset + 12.0 } else { 12.0 };
    let head = row![
        text("Pages", ty::S13, look.ink).font(ty::MEDIUM),
        container(text(comic.pages.len().to_string(), ty::S13, look.ink_3)).width(Fill),
        icon_button(Icon::X, "Close (Esc)", Some(Message::Grid(false)), look)
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let head = container(head).center_y(BAR).padding(Padding {
        left: clear(insets.0) + 8.0,
        right: clear(insets.1),
        ..Padding::ZERO
    });

    let mut starts: Vec<usize> = std::iter::once(0).chain(comic.chapters.iter().map(|c| c.block)).collect();
    starts.retain(|start| *start < comic.pages.len());
    starts.sort_unstable();
    starts.dedup();
    let current: &[usize] = if comic.is_strip() {
        std::slice::from_ref(&comic.page)
    } else {
        comic.views.get(comic.view()).map_or(&[], Vec::as_slice)
    };
    let mut list = Column::new().spacing(20).width(Fill);
    for (n, &start) in starts.iter().enumerate() {
        let to = starts.get(n + 1).copied().unwrap_or(comic.pages.len());
        if let Some(chapter) = comic.chapters.iter().find(|c| c.block == start) {
            list = list.push(text(&chapter.title, ty::SM, look.ink).font(ty::MEDIUM).boxed());
        }
        list = list.push(layout::virtual_grid(to - start, ty::XS.line + 14.0, comic.rtl(), move |i| {
            let page = start + i;
            tile(comic, page, current.contains(&page), &l)
        }));
    }
    let canvas = look.canvas;
    let body = container(list).padding(Padding { top: 24.0, right: 24.0, bottom: 48.0, left: 24.0 });
    // Presses anywhere on it stay on it.
    iced_widget::opaque(
        container(column![head, divider(look), scrollable(body).id(GRID).height(Fill).width(Fill)])
            .width(Fill)
            .height(Fill)
            .style(move |_| container::Style { background: Some(canvas.into()), ..Default::default() }),
    )
    .boxed()
}

fn tile<'a>(comic: &'a Comic, page: usize, on: bool, look: &Look) -> Element<'a, Message> {
    let l = *look;
    let art = layout::aspect(crate::ui::tilt::art(comic.thumbs.get(&page).cloned(), 8.0, 1.5, look).flat(), 2.0 / 3.0);
    let number = container(inherit((page + 1).to_string(), ty::XS)).center_x(Fill);
    let content = column![art, number].spacing(4);
    let tile = pressable(content, 10.0, look, move |status| {
        let over = matches!(status, Status::Hovered | Status::Pressed);
        Pressed {
            paint: Paint {
                fill: if on { Some(l.press) } else { over.then_some(l.hover) },
                ring: on.then_some(l.accent),
                ..Paint::NONE
            },
            ink: if on || over { l.ink } else { l.ink_3 },
        }
    })
    .padding(5)
    .width(Fill)
    .on_press(Message::Page(page));
    visible::visible(tile.boxed(), page.to_string(), Message::SeeThumb(page))
}

/// How far down the grid to start, for the page being read to be in sight.
pub fn grid_offset(comic: &Comic) -> f32 {
    let width = comic.room.width - 48.0;
    let columns = (((width + 20.0) / 172.0).floor() as usize).max(1);
    let tile = (width - 20.0 * (columns - 1) as f32) / columns as f32;
    let row = tile * 1.5 + ty::XS.line + 14.0;
    let mut y = 24.0;
    let mut starts: Vec<usize> = std::iter::once(0).chain(comic.chapters.iter().map(|c| c.block)).collect();
    starts.sort_unstable();
    starts.dedup();
    for (n, &start) in starts.iter().enumerate() {
        if comic.chapters.iter().any(|c| c.block == start) {
            y += ty::SM.line + 20.0;
        }
        let to = starts.get(n + 1).copied().unwrap_or(comic.pages.len());
        if comic.page < to {
            y += ((comic.page - start) / columns) as f32 * (row + 28.0);
            break;
        }
        y += (to - start).div_ceil(columns) as f32 * (row + 28.0) - 28.0 + 20.0;
    }
    (y + row / 2.0 - (comic.room.height - BAR) / 2.0).max(0.0)
}
