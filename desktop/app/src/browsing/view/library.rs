// SPDX-License-Identifier: AGPL-3.0-or-later

use iced_widget::{column, row};

use super::book::{Header, plural};
use super::*;

pub(super) fn library<'a>(b: &'a Browsing, route: &Route, name: &'a str, look: &Look) -> View<'a> {
    if b.libraries().iter().any(|l| l.name == name && l.kind == "BOOKS") {
        return books(b, name, None, look);
    }
    let key = Key::Library(name.into());
    let Some(d) = b.data(&key) else { return pending(b, &key, look) };
    let cards = d.library.as_ref().map_or(&[][..], |l| l.titles.as_slice());
    let filter = b.filter.get(route).map_or("all", String::as_str);
    let mut list: Vec<_> = cards
        .iter()
        .filter(|c| {
            let done = c.video_count > 0 && c.watched_count >= c.video_count;
            let started = c.watched_count > 0 || c.progress.is_some();
            match filter {
                "watching" => started && !done,
                "unwatched" => !started,
                "watched" => done,
                _ => true,
            }
        })
        .collect();
    let newest = b.newest.contains(route);
    if newest {
        list.sort_by_key(|c| std::cmp::Reverse(c.year.unwrap_or(0)));
    } else {
        list.sort_by_key(|c| c.name.to_lowercase());
    }
    let count = list.len();
    let filters = row![
        segmented(
            filter,
            &[("all", "All"), ("watching", "Watching"), ("unwatched", "Not started"), ("watched", "Watched")],
            move |v| msg(b, Message::Filter(v.into())),
            look
        ),
        space().width(Fill),
        segmented(newest, &[(false, "A–Z"), (true, "Newest")], move |v| msg(b, Message::Sort(v)), look)
    ]
    .align_y(Alignment::Center);
    column![
        page_title(
            name,
            Some(
                container(text(
                    format!("{} title{}", cards.len(), if cards.len() == 1 { "" } else { "s" }),
                    ty::SM,
                    look.ink_3
                ))
                .padding(Padding { bottom: 4.0, ..Padding::ZERO })
                .boxed()
            ),
            look
        ),
        container(filters).padding(Padding { bottom: 28.0, ..Padding::ZERO }),
        if count == 0 {
            layout::empty(
                if cards.is_empty() { "This library is empty" } else { "Nothing matches this filter" },
                None,
                look,
            )
        } else {
            let l = *look;
            layout::virtual_poster_grid(count, ty::S13.line + ty::XS.line + 8.0, move |i| poster(b, list[i], None, &l))
        }
    ]
    .boxed()
}

fn current_book<'a>(books: &[&'a Book]) -> Option<&'a Book> {
    // Read in one language, it's read.
    let finished = |b: &Book| b.is_finished() || books.iter().any(|o| o.is_finished() && o.is_edition_of(b));
    books
        .iter()
        .filter(|b| b.reading.as_ref().is_some_and(|r| !r.finished && r.position > 0.0))
        .max_by_key(|b| b.reading.as_ref().map_or(0, |r| r.updated_at))
        .copied()
        .or_else(|| {
            let last = books.iter().rposition(|b| finished(b));
            books.iter().skip(last.map_or(0, |i| i + 1)).find(|b| !finished(b)).copied()
        })
        .or_else(|| books.iter().find(|b| !finished(b)).copied())
        .or_else(|| books.first().copied())
}
pub(super) fn many_languages<'a>(books: impl IntoIterator<Item = &'a Book>) -> bool {
    books.into_iter().map(Book::spoken).collect::<std::collections::HashSet<_>>().len() > 1
}

/// A book's cover and what's under it: how far in, or which it is and whose.
pub(super) fn book_tile<'a>(b: &'a Browsing, book: &'a Book, look: &Look) -> View<'a> {
    book_tile_in(b, book, false, look)
}

pub(super) fn book_tile_in<'a>(b: &'a Browsing, book: &'a Book, show_language: bool, look: &Look) -> View<'a> {
    let language = show_language.then(|| crate::player::tracks::language(book.language.as_deref())).flatten();
    let caption = match (language, book.progress()) {
        (Some(language), Some(progress)) => format!("{language} · {progress}"),
        (Some(language), None) => language.into_owned(),
        (None, Some(progress)) => progress,
        (None, None) => {
            let about: Vec<_> =
                book.volume().into_iter().chain(Some(book.byline())).filter(|s| !s.is_empty()).collect();
            if about.is_empty() { "Not started".into() } else { about.join(" · ") }
        },
    };
    tile(b, book, &[], book.title.as_str().into(), caption, Route::Book(book.id as u64), look)
}

/// A series as one tile: the book it's at, on top of the next two.
fn series_tile<'a>(b: &'a Browsing, library: &str, series: &'a str, books: &[&'a Book], look: &Look) -> View<'a> {
    let current = current_book(books).expect("a nonempty shelf");
    let behind: Vec<_> = books.iter().copied().filter(|b| b.id != current.id).take(2).collect();
    let read = books.iter().filter(|b| b.reading.as_ref().is_some_and(|r| r.finished)).count();
    let count = format!("{} books", books.len());
    let caption = if current.reading.as_ref().is_some_and(|r| !r.finished && r.position > 0.0) {
        current.volume().into_iter().chain(current.progress()).collect::<Vec<_>>().join(" · ")
    } else if read == books.len() {
        format!("{count} · Read")
    } else if read > 0 {
        format!("{count} · {read} read")
    } else {
        [count, current.byline()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
    };
    let route = Route::Series { library: library.to_owned(), series: series.to_owned() };
    tile(b, current, &behind, series.into(), caption, route, look)
}

fn tile<'a>(
    b: &'a Browsing,
    book: &'a Book,
    behind: &[&'a Book],
    name: std::borrow::Cow<'a, str>,
    caption: String,
    route: Route,
    look: &Look,
) -> View<'a> {
    let cover = |book: &'a Book| book.cover.as_deref().and_then(|p| b.images.get(p));
    let arrived = book.cover.as_deref().and_then(|p| b.images.picture(p)).and_then(|p| match p {
        crate::images::Picture::Ready(_, at) => *at,
        _ => None,
    });
    let reading = book.reading.as_ref().filter(|r| !r.finished && r.position > 0.0);
    let poster = media::poster(
        media::Poster {
            name,
            picture: cover(book),
            arrived,
            caption,
            progress: reading.map(|r| r.progress as f32),
            behind: behind.iter().map(|book| cover(book)).collect(),
            corner: None,
        },
        AppMessage::Navigate(route),
        look,
    );
    let poster = watch_image(b, book.cover.as_deref(), poster);
    behind.iter().fold(poster, |tile, book| watch_image(b, book.cover.as_deref(), tile))
}

/// What else there is to read beside `book`: the rest of its series, or more by whoever wrote it,
/// or just more of its library.
pub(super) fn related<'a>(book: &Book, all: &'a [Book]) -> Option<(String, Vec<&'a Book>)> {
    let others = |keep: &dyn Fn(&Book) -> bool| {
        let mut books: Vec<_> = all.iter().filter(|b| b.id != book.id && keep(b)).collect();
        books.truncate(24);
        books
    };
    let series = book.series.as_ref().map(|series| {
        let same = |b: &Book| b.series.as_ref().is_some_and(|s| s.to_lowercase() == series.to_lowercase());
        (format!("More in {series}"), others(&same))
    });
    let author = book.authors.first().map(|a| (format!("More by {a}"), others(&|b| b.authors.contains(a))));
    let library = Some((format!("More in {}", book.library), others(&|_| true)));
    [series, author, library].into_iter().flatten().find(|(_, books)| !books.is_empty())
}

/// Books as they're shelved: a series with two or more of them is one stack, where the first is.
fn group_books(books: Vec<&Book>) -> Vec<(Option<&str>, Vec<&Book>)> {
    let mut groups: Vec<(Option<&str>, Vec<&Book>)> = Vec::new();
    let mut indices = std::collections::HashMap::new();
    for book in books {
        if let Some(series) = &book.series {
            let index = *indices.entry(series.to_ascii_lowercase()).or_insert(groups.len());
            if let Some((name, members)) = groups.get_mut(index) {
                *name = members[0].series.as_deref();
                members.push(book);
                continue;
            }
        }
        groups.push((None, vec![book]));
    }
    for (series, members) in &mut groups {
        if members.len() < 2 {
            *series = None;
        }
        members.sort_by(|a, b| {
            a.series_index.unwrap_or(f64::INFINITY).total_cmp(&b.series_index.unwrap_or(f64::INFINITY))
        });
    }
    groups
}

pub(super) fn books<'a>(b: &'a Browsing, name: &str, series: Option<&str>, look: &Look) -> View<'a> {
    let key = Key::Books(name.into());
    let Some(d) = b.data(&key) else { return pending(b, &key, look) };
    let route = Route::Library(name.into());
    let filter = b.filter.get(&route).map_or("all", String::as_str);
    let sort = b.book_sort.get(&route).map_or("title", String::as_str);
    let mut books = d
        .books
        .iter()
        .filter(|book| {
            series.map_or_else(
                || match filter {
                    "reading" => book.reading.as_ref().is_some_and(|r| !r.finished && r.position > 0.0),
                    "read" => book.reading.as_ref().is_some_and(|r| r.finished),
                    "unread" => !book.reading.as_ref().is_some_and(|r| r.finished || r.position > 0.0),
                    _ => true,
                },
                |s| book.series.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(s)),
            )
        })
        .collect::<Vec<_>>();
    if series.is_some() {
        books.sort_by(|a, b| {
            a.series_index.unwrap_or(f64::INFINITY).total_cmp(&b.series_index.unwrap_or(f64::INFINITY))
        });
    } else if sort == "author" {
        books.sort_by_key(|b| b.authors.first().and_then(|a| a.split_whitespace().last()).unwrap_or("").to_lowercase());
    } else if sort == "added" {
        books.sort_by_key(|b| std::cmp::Reverse(b.added_at));
    }
    let mut page = Column::<View<'a>>::new().width(Fill);
    if series.is_none() {
        let count = text(plural(d.books.len() as i64, "book"), ty::SM, look.ink_3);
        let count = container(count).padding(Padding { bottom: 4.0, ..Padding::ZERO }).boxed();
        page = page.push(page_title(name, Some(count), look)).push(
            container(
                row![
                    segmented(
                        filter,
                        &[("all", "All"), ("reading", "Reading"), ("unread", "Not started"), ("read", "Read")],
                        move |v| msg(b, Message::Filter(v.into())),
                        look
                    ),
                    space().width(Fill),
                    segmented(
                        sort,
                        &[("title", "A–Z"), ("author", "Author"), ("added", "Newest")],
                        move |v| msg(b, Message::BookSort(v.into())),
                        look
                    )
                ]
                .align_y(Alignment::Center),
            )
            .padding(Padding { bottom: 28.0, ..Padding::ZERO })
            .boxed(),
        );
    }
    if books.is_empty() {
        return page
            .push(layout::empty(
                if series.is_some() {
                    "This series isn't here anymore"
                } else if d.books.is_empty() {
                    "This library is empty"
                } else {
                    "Nothing matches this filter"
                },
                None,
                look,
            ))
            .boxed();
    }
    let l = *look;
    let height = ty::S13.line + ty::XS.line + 8.0;
    if series.is_none() {
        let groups = group_books(books);
        let library = name.to_owned();
        return page
            .push(layout::virtual_poster_grid(groups.len(), height, move |i| match &groups[i] {
                (Some(series), members) => series_tile(b, &library, series, members, &l),
                (None, members) => book_tile(b, members[0], &l),
            }))
            .boxed();
    }
    let current = current_book(&books).expect("a nonempty shelf");
    let read = books.iter().filter(|b| b.reading.as_ref().is_some_and(|r| r.finished)).count();
    let started = current.reading.as_ref().is_some_and(|r| !r.finished && r.position > 0.0);
    let mut authors: Vec<String> = Vec::new();
    for author in books.iter().flat_map(|b| &b.authors) {
        if !authors.contains(author) {
            authors.push(author.clone());
        }
    }
    let mut facts = vec![text(plural(books.len() as i64, "book"), ty::SM, look.ink_2).boxed()];
    if read > 0 {
        let words = if read == books.len() { "All read".to_owned() } else { format!("{read} read") };
        facts.push(text(words, ty::SM, look.ink_2).boxed());
    }
    let verb = if started {
        "Continue"
    } else if read == books.len() {
        "Read again"
    } else {
        "Read"
    };
    let share = read as f32 / books.len() as f32;
    let header = Header {
        cover: current.cover.as_deref(),
        label: "Series".into(),
        name: current.series.as_deref().unwrap_or_default(),
        authors: Book { authors, ..Book::default() }.byline(),
        facts,
        progress: (0.0 < share && share < 1.0).then(|| (share, format!("{}%", (share * 100.0) as i64))),
        actions: vec![
            button([verb.to_owned()].into_iter().chain(current.volume()).collect::<Vec<_>>().join(" "), look)
                .primary()
                .large()
                .icon(Icon::BookOpen)
                .on_press(AppMessage::Navigate(Route::Read(current.id as u64, None)))
                .boxed(),
        ],
    };
    let many = many_languages(books.iter().copied());
    let grid = layout::virtual_poster_grid(books.len(), height, move |i| {
        let book = books[i];
        let language = crate::player::tracks::language(book.language.as_deref()).filter(|_| many);
        let name = book.volume().unwrap_or_else(|| book.title.clone());
        let name = [name].into_iter().chain(language.map(|l| l.into_owned())).collect::<Vec<_>>().join(" · ");
        let caption = book.progress().unwrap_or_else(|| "Not started".into());
        tile(b, book, &[], name.into(), caption, Route::Book(book.id as u64), &l)
    });
    page.push(super::book::header(b, header, look)).push(section("Books", grid, look)).boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn series_follow_the_filtered_order_and_keep_the_current_cover() {
        let mut books = [Some("Orbit"), None, Some("Other"), Some("ORBIT"), Some("other"), Some("orbit")]
            .into_iter()
            .enumerate()
            .map(|(i, name)| Book { id: i as i64, series: name.map(str::to_owned), ..Default::default() })
            .collect::<Vec<_>>();
        books[3].reading = Some(Reading { position: 1.0, ..Default::default() });
        let groups = group_books(books.iter().collect());
        assert_eq!(
            groups.iter().map(|(name, members)| (*name, members.len())).collect::<Vec<_>>(),
            [(Some("Orbit"), 3), (None, 1), (Some("Other"), 2)]
        );
        assert_eq!(groups[1].1[0].id, 1);
        assert_eq!(current_book(&groups[0].1).unwrap().id, 3);

        let filtered = group_books(vec![&books[5], &books[2], &books[0]]);
        assert_eq!(filtered[0].0, Some("orbit"));
        assert_eq!(filtered[0].1.iter().map(|b| b.id).collect::<Vec<_>>(), [5, 0]);
        assert_eq!(filtered[1].0, None);
        assert_eq!(filtered[1].1[0].id, 2);
    }

    #[test]
    fn continues_the_most_recently_read_volume_then_moves_past_the_last_finished_one() {
        let mut books = (1..=3).map(|id| Book { id, ..Default::default() }).collect::<Vec<_>>();
        books[0].reading = Some(Reading { position: 100.0, updated_at: 10, ..Default::default() });
        books[1].reading = Some(Reading { position: 20.0, updated_at: 20, ..Default::default() });
        assert_eq!(current_book(&books.iter().collect::<Vec<_>>()).unwrap().id, 2);
        books[0].reading.as_mut().unwrap().finished = true;
        books[1].reading.as_mut().unwrap().finished = true;
        assert_eq!(current_book(&books.iter().collect::<Vec<_>>()).unwrap().id, 3);
    }
}
