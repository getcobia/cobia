// SPDX-License-Identifier: AGPL-3.0-or-later

//! A book's page, and the header it shares with a series' (`book.$id.tsx`).

use iced_widget::{column, row};

use super::library::{book_tile_in, many_languages, related};
use super::*;
use crate::books;
use crate::ui::icon::icon;

const NAME: ty::Size = ty::Size { px: 44.0, line: 48.5 };

/// What's at the top of a book's page or a series'.
pub(super) struct Header<'a> {
    pub cover: Option<&'a str>,
    pub label: String,
    pub name: &'a str,
    pub authors: String,
    pub facts: Vec<View<'a>>,
    pub progress: Option<(f32, String)>,
    pub actions: Vec<View<'a>>,
}

pub(super) fn header<'a>(b: &'a Browsing, header: Header<'a>, look: &Look) -> View<'a> {
    let Header { cover, label, name, authors, facts, progress: at, actions } = header;
    let picture = cover.and_then(|path| b.images.picture(path));
    let arrived = picture.and_then(|p| match p {
        crate::images::Picture::Ready(_, at) => *at,
        _ => None,
    });
    let handle = cover.and_then(|path| b.images.get(path)).cloned();
    let mut art =
        iced_widget::Stack::with_children([crate::ui::tilt::art(handle, 16.0, 1.5, look).arrived(arrived).boxed()]);
    if cover.is_none() {
        art = art.push(container(icon(Icon::BookOpen, 40.0).color(look.ink_3)).center(Fill).boxed());
    }
    let mut meta = Row::<View<'a>>::new().spacing(14).align_y(Alignment::Center);
    if !authors.is_empty() {
        meta = meta.push(text(authors, ty::SM, look.ink).font(MEDIUM).boxed());
    }
    let mut words = Column::<View<'a>>::new().width(Fill);
    if !label.is_empty() {
        words = words.push(
            container(text(label.to_uppercase(), ty::XS, look.ink_3).font(MEDIUM))
                .padding(Padding { bottom: 6.0, ..Padding::ZERO })
                .boxed(),
        );
    }
    words = words
        .push(container(text(name, NAME, look.ink).font(SEMIBOLD)).width(Fill.max(820)).boxed())
        .push(container(meta.extend(facts).wrap()).padding(Padding { top: 12.0, ..Padding::ZERO }).boxed());
    if let Some((value, label)) = at {
        words = words.push(
            container(
                row![container(progress(Some(value), look.ink, look)).width(320), text(label, ty::XS, look.ink_2)]
                    .spacing(12)
                    .align_y(Alignment::Center),
            )
            .padding(Padding { top: 20.0, ..Padding::ZERO })
            .boxed(),
        );
    }
    words = words.push(container(line(actions)).padding(Padding { top: 24.0, bottom: 4.0, ..Padding::ZERO }).boxed());
    container(row![watch_image(b, cover, container(art).width(224).boxed()), words].spacing(36).align_y(Alignment::End))
        .padding(Padding { top: 40.0, bottom: 44.0, ..Padding::ZERO })
        .boxed()
}

pub(super) fn plural(n: impl std::fmt::Display + PartialEq<i64>, of: &str) -> String {
    let s = if n == 1 { "" } else { "s" };
    format!("{n} {of}{s}")
}

pub(super) fn book<'a>(app: &'a App, id: i64, look: &Look) -> View<'a> {
    let (b, shown, generation) = (&app.browsing, &app.books, app.session.generation);
    let say = move |message| AppMessage::Books(generation, message);
    let Some(book) = shown.about(id) else {
        let Some(error) = shown.error.as_deref().filter(|e| !e.is_empty()) else { return skeleton(look) };
        return column![
            layout::empty(error, None, look),
            container(button("Try again", look).on_press(say(books::Message::Retry)).boxed()).center_x(Fill)
        ]
        .boxed();
    };
    let card = &book.card;
    let comic = card.is_comic();
    let reading = card.reading.as_ref();
    let finished = reading.is_some_and(|r| r.finished);
    let started = reading.filter(|r| !r.finished && r.position > 0.0);
    let pages = if comic { Some(card.length as f64) } else { book.pages };

    let mut facts: Vec<View<'a>> = [
        card.year.map(|y| y.to_string()),
        (book.chapter_count > 0).then(|| plural(book.chapter_count as i64, "chapter")),
        pages.filter(|n| *n > 0.0).map(|n| plural(n as i64, "page")),
        Some(match card.format.as_str() {
            "CBZ" => "Comic book".into(),
            "FB2" => "FictionBook".into(),
            "TXT" => "Plain text".into(),
            other => other.into(),
        }),
    ]
    .into_iter()
    .flatten()
    .map(|fact| text(fact, ty::SM, look.ink_2).boxed())
    .collect();
    if let Some(rating) = book.rating {
        facts.push(
            row![
                icon(Icon::Star, 14.0).color(look.warn).filled(),
                text(format!("{:.1}", rating / 2.0), ty::SM, look.ink_2)
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .boxed(),
        );
    }

    let verb = match (started.is_some(), finished) {
        (true, _) => "Continue reading",
        (_, true) => "Read again",
        _ => "Read",
    };
    let mut actions = vec![
        button(verb, look)
            .primary()
            .large()
            .icon(Icon::BookOpen)
            .on_press(AppMessage::Navigate(Route::Read(card.id as u64, None)))
            .boxed(),
        button(if finished { "Mark not started" } else { "Mark read" }, look)
            .large()
            .icon(if finished { Icon::Undo2 } else { Icon::Check })
            .on_press_maybe((!shown.busy).then(|| say(books::Message::Finish(!finished))))
            .boxed(),
    ];
    if shown.can_edit {
        actions.push(
            button("Refresh details", look)
                .plain()
                .large()
                .icon(Icon::RotateCw)
                .on_press_maybe((!shown.busy).then(|| say(books::Message::Refresh)))
                .boxed(),
        );
    }

    let mut page = column![header(
        b,
        Header {
            cover: card.cover.as_deref(),
            label: [card.series.clone(), card.volume()].into_iter().flatten().collect::<Vec<_>>().join(" · "),
            name: &card.title,
            authors: card.byline(),
            facts,
            progress: started.map(|r| {
                let label = if comic {
                    format!("Page {} of {}", r.position as i64 + 1, card.length)
                } else {
                    format!("{}%", (r.progress * 100.0).floor() as i64)
                };
                (r.progress as f32, label)
            }),
            actions,
        },
        look
    )]
    .width(Fill);
    if let Some(notice) = &shown.notice {
        page = page.push(
            container(text(notice, ty::SM, look.danger)).padding(Padding { bottom: 24.0, ..Padding::ZERO }).boxed(),
        );
    }
    if let Some(description) = book.description.as_deref().filter(|d| !d.trim().is_empty()) {
        page = page.push(
            container(text(description, ty::S15, look.ink_2).line_height(iced_core::text::LineHeight::Relative(1.625)))
                .width(Fill.max(760))
                .padding(Padding { bottom: 24.0, ..Padding::ZERO })
                .boxed(),
        );
    }
    if !book.genres.is_empty() {
        let genres = book.genres.iter().map(|genre| badge(genre.clone(), Tone::Quiet, look));
        page = page.push(
            container(Row::with_children(genres).spacing(6).wrap())
                .padding(Padding { bottom: 28.0, ..Padding::ZERO })
                .boxed(),
        );
    }

    let previews = shown.previews();
    if comic && !previews.is_empty() {
        let here = started.map(|r| r.position as usize);
        let tiles = previews
            .map(|i| {
                let on = here == Some(i);
                let art = crate::ui::tilt::art(shown.thumbs.get(&i).cloned(), 10.0, 1.43, look);
                let number = text((i + 1).to_string(), ty::XS, if on { look.ink } else { look.ink_3 });
                let number = if on { number.font(MEDIUM) } else { number };
                container(
                    card_button(look)
                        .content(column![art, container(number).center_x(Fill)].spacing(6))
                        .on_press(say(books::Message::Page(i)))
                        .boxed(),
                )
                .width(116)
                .boxed()
            })
            .collect();
        page = page.push(section("Pages", shelf(b, format!("book/{id}/pages"), tiles, look), look));
    }
    if !comic && !shown.quotes().is_empty() {
        page = page.push(section("Quotes", books::quotes(shown, look).map(say).boxed(), look));
    }
    if let Some((name, others)) =
        b.data(&Key::Books(card.library.clone())).and_then(|shelf| related(card, &shelf.books))
    {
        let many = many_languages(std::iter::once(card).chain(others.iter().copied()));
        let tiles =
            others.into_iter().map(|other| container(book_tile_in(b, other, many, look)).width(152).boxed()).collect();
        page = page.push(section(name, shelf(b, format!("book/{id}/related"), tiles, look), look));
    }

    let size = if book.size >= 1_000_000 {
        format!("{:.1} MB", book.size as f64 / 1e6)
    } else {
        format!("{} KB", (book.size / 1000).max(1))
    };
    let about = [
        book.publisher.clone(),
        book.published.as_ref().map(|at| format!("Published {at}")),
        crate::player::tracks::language(card.language.as_deref()).map(|l| l.into_owned()),
        book.isbn.as_ref().map(|n| format!("ISBN {n}")),
        Some(size),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    let mut about = row![text(about, ty::XS, look.ink_3)].spacing(8).align_y(Alignment::Center);
    if let Some(url) = &book.provider_url {
        let source = match book.provider.as_deref() {
            Some("apple-books") => "Details from Apple Books",
            Some("open-library") => "Details from Open Library",
            _ => "Where its details are from",
        };
        about =
            about.push(button(source, look).plain().small().on_press(say(books::Message::Link(url.clone()))).boxed());
    }
    page.push(about.boxed()).boxed()
}
