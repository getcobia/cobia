// SPDX-License-Identifier: AGPL-3.0-or-later

use iced_core::Length::Fill;
use iced_core::{Alignment, Padding};
use iced_widget::{Column, Element, Row, Stack, Widget, column, container, image, row, scrollable};

use super::article::Article;
use super::{Books, Message, SCROLL, model};
use crate::ui::Look;
use crate::ui::controls::{button, icon_button, input, panel};
use crate::ui::icon::Icon;
use crate::ui::text::{self as ty, text};

/// The reader; a book's own page is with the library's (`browsing/view/book.rs`).
pub fn view<'a>(books: &'a Books, insets: (f32, f32), look: &Look) -> Element<'a, Message> {
    if let (Some(comic), Some(book)) = (&books.comic, &books.detail) {
        let cover = books.images.get(if comic.next.is_some() { "next" } else { "cover" });
        let notice = books.notice.as_deref();
        return super::comic::view::view(comic, book, cover, notice, insets, books.fullscreen, look);
    }
    let Some(book) = &books.detail else {
        return container(
            column![
                text(books.error.as_deref().filter(|s| !s.is_empty()).unwrap_or("Loading book…"), ty::BASE, look.ink_2),
                button("Try again", look).on_press(Message::Retry).boxed()
            ]
            .spacing(12),
        )
        .center(Fill)
        .boxed();
    };
    let pct = books.document.as_ref().map_or(0, |doc| model::percent(books.position, doc.length));
    let mut main = Column::new();
    if !books.focused {
        let chapter = books
            .document
            .as_ref()
            .and_then(|doc| doc.chapter_at(books.position))
            .map(|c| c.title.as_str())
            .unwrap_or("");
        let header = row![
            icon_button(Icon::ChevronLeft, "Back to book", Some(Message::Back), look),
            column![text(&book.card.title, ty::SM, look.ink).font(ty::MEDIUM), text(chapter, ty::XS, look.ink_3)]
                .width(Fill),
            text(format!("{pct}%"), ty::XS, look.ink_3),
            icon_button(Icon::Quote, "Quotes", Some(Message::Quotes), look),
            icon_button(Icon::BookOpen, "Contents", Some(Message::Contents), look),
            icon_button(Icon::Minus, "Smaller text (-)", Some(Message::TextSize(-1)), look),
            text(format!("{:.0}", books.size()), ty::SM, look.ink_2),
            icon_button(Icon::Plus, "Larger text (+)", Some(Message::TextSize(1)), look),
            icon_button(Icon::Maximize, "Focus (F)", Some(Message::Focus), look)
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .padding(Padding { top: 8.0, right: 118.0, bottom: 8.0, left: 12.0 });
        main = main.push(header.boxed());
    }
    if let Some(notice) = &books.notice {
        main = main.push(container(text(notice, ty::SM, look.danger)).padding([8, 24]).boxed());
    }
    let menu = books.selection.filter(|_| books.menu.is_some()).map(|range| {
        let count = range.end.saturating_sub(range.start);
        let mut actions = row![button("Copy", look).small().on_press(Message::CopySelection).boxed()]
            .spacing(4)
            .align_y(Alignment::Center);
        if books.can_quote && count > model::QUOTE_LENGTH {
            actions = actions.push(text("Too long to quote", ty::XS, look.ink_3).boxed());
        } else if books.can_quote {
            actions = actions
                .push(
                    container(
                        input("quote-note", &books.note, "Add a note", Message::Note, look)
                            .on_submit(Message::SaveQuote)
                            .boxed(),
                    )
                    .width(200)
                    .boxed(),
                )
                .push(
                    button("Quote", look)
                        .small()
                        .primary()
                        .on_press_maybe((!books.busy && count > 0).then_some(Message::SaveQuote))
                        .boxed(),
                );
        }
        panel(actions, 12.0, look).padding(4).boxed()
    });
    let article: Element<'a, Message> = if books.document.is_some() {
        Article { books, menu, ink: look.ink, secondary: look.ink_2, highlight: look.highlight }.boxed()
    } else {
        let message = books.error.as_deref().filter(|s| !s.is_empty()).unwrap_or("Opening book…");
        container(
            column![text(message, ty::BASE, look.ink_2), button("Try again", look).on_press(Message::Retry).boxed()]
                .spacing(12),
        )
        .padding(48)
        .boxed()
    };
    let reader = scrollable(article)
        .id(SCROLL)
        .height(Fill)
        .width(Fill)
        .on_scroll(|s| Message::Scrolled(s.viewport.absolute_offset().y, s.viewport.bounds.height));
    let mut body = Row::new().push(reader.boxed()).height(Fill);
    if let Some(start) = books.supplement
        && let Some(passage) = books.document.as_ref().and_then(|doc| doc.supplement(start))
    {
        let mut list = Column::new().spacing(12).padding(16);
        for (i, block) in passage.iter().enumerate() {
            if let Some(handle) = books.images.get(&(start + i).to_string()) {
                list = list.push(image(handle.clone()).width(Fill).boxed());
            }
            let spans = block
                .s
                .iter()
                .map(|s| {
                    let link = s.to.map(Message::Follow).or_else(|| s.href.clone().map(Message::Link));
                    let span = iced_widget::span(&*s.t).color(look.ink).underline(link.is_some()).link_maybe(link);
                    if block.k == "h" || s.f & model::BOLD != 0 { span.font(ty::SEMIBOLD) } else { span }
                })
                .collect::<Vec<_>>();
            list = list.push(
                iced_widget::rich_text::<Message, _, _>(spans)
                    .size(books.size())
                    .on_link_click(|message| message)
                    .boxed(),
            );
        }
        body = body.push(
            column![
                button("Back to book", look).on_press(Message::CloseSupplement).boxed(),
                scrollable(list).id("book-supplement").height(Fill).boxed()
            ]
            .width(340)
            .boxed(),
        );
    } else if books.contents {
        let mut list = column![text("Contents", ty::LG, look.ink).font(ty::SEMIBOLD)].spacing(8).padding(20);
        if let Some(doc) = &books.document {
            for chapter in &doc.chapters {
                list = list.push(
                    container(
                        button(chapter.title.clone(), look)
                            .plain()
                            .fill()
                            .on_press(Message::Jump(
                                books
                                    .document
                                    .as_ref()
                                    .and_then(|doc| doc.blocks.get(chapter.block))
                                    .map_or(chapter.at, |b| b.at),
                            ))
                            .boxed(),
                    )
                    .padding(Padding { left: chapter.depth.min(8) as f32 * 12.0, ..Padding::ZERO })
                    .boxed(),
                );
            }
        }
        body = body.push(scrollable(list).width(300).height(Fill).boxed());
    } else if books.show_quotes {
        body = body.push(
            scrollable(
                column![text("Quotes", ty::LG, look.ink).font(ty::SEMIBOLD), quotes(books, look)]
                    .spacing(16)
                    .padding(20),
            )
            .width(320)
            .height(Fill)
            .boxed(),
        );
    }
    main = main.push(body.boxed()).height(Fill);
    let main: Element<'a, Message> = main.boxed();
    if books.focused && !books.idle() {
        Stack::with_children([
            main,
            container(icon_button(Icon::Minimize, "Leave focus (F / Esc)", Some(Message::Focus), look))
                .align_right(Fill)
                .padding(Padding { top: 56.0, right: 16.0, bottom: 16.0, left: 16.0 })
                .boxed(),
        ])
        .height(Fill)
        .width(Fill)
        .boxed()
    } else {
        main
    }
}

pub fn quotes<'a>(books: &'a Books, look: &Look) -> Element<'a, Message> {
    let mut list = Column::new().spacing(16);
    if books.quotes().is_empty() {
        list = list.push(text("Select text in the reader to save a quote.", ty::SM, look.ink_3).boxed());
    }
    for quote in books.quotes() {
        let Some(q) = &quote.quote else { continue };
        let mut card =
            column![text(&q.text, ty::SM, look.ink).line_height(iced_core::text::LineHeight::Relative(1.6))].spacing(8);
        if !quote.name.is_empty() {
            card = card.push(text(&quote.name, ty::SM, look.ink_2).boxed());
        }
        card = card.push(
            text(if quote.mine { "You".to_string() } else { quote.owner.username.clone() }, ty::XS, look.ink_3).boxed(),
        );
        let mut actions = row![
            button("Copy", look).small().plain().on_press(Message::CopyQuote(quote.id)).boxed(),
            button("Manage", look).small().plain().on_press(Message::ManageQuote(quote.id)).boxed()
        ]
        .spacing(4);
        if let Some(range) = q.range {
            actions = actions.push(button("Go to", look).small().on_press(Message::Jump(range.start)).boxed());
        }
        if quote.can_manage {
            actions = actions.push(
                icon_button(
                    Icon::Trash2,
                    "Delete quote",
                    (!books.busy).then_some(Message::DeleteQuote(quote.id)),
                    look,
                )
                .boxed(),
            );
        }
        if let Some(link) = &quote.link {
            actions =
                actions.push(button("Open link", look).small().plain().on_press(Message::Link(link.clone())).boxed());
        }
        card = card.push(actions.boxed());
        list = list.push(
            container(card)
                .padding(12)
                .width(Fill)
                .style({
                    let line = if books.opened_quote == Some(quote.id) { look.accent } else { look.line };
                    move |_| container::Style {
                        border: iced_core::Border { width: 1.0, color: line, radius: 10.0.into() },
                        ..Default::default()
                    }
                })
                .boxed(),
        );
    }
    list.width(Fill).boxed()
}
