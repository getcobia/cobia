// SPDX-License-Identifier: AGPL-3.0-or-later

//! How a comic's pages are laid out, as `packages/shared/src/comics.ts` has it for the other apps:
//! one at a time, two side by side as they face each other in print, or one long strip.

use std::collections::BTreeMap;
use std::path::Path;

use iced_core::Size;
use serde::{Deserialize, Serialize};

use crate::books::model::Document;
use crate::browsing::model::Book;

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub src: String,
    /// Width over height, or a printed page's until it's known.
    pub aspect: f32,
    pub known: bool,
}

impl Page {
    /// Wider than it's tall: two pages printed as one, which is shown on its own.
    pub fn is_wide(&self) -> bool {
        self.aspect > 1.15
    }
}

pub fn pages(doc: &Document) -> Vec<Page> {
    doc.blocks
        .iter()
        .filter(|b| b.k == "img")
        .filter_map(|b| {
            let size = b.w.zip(b.h).filter(|&(w, h)| w > 0 && h > 0);
            let aspect = size.map_or(0.7, |(w, h)| w as f32 / h as f32);
            Some(Page { src: b.src.clone()?, aspect, known: size.is_some() })
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    Single,
    Double,
    Strip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    #[default]
    Screen,
    Width,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Backdrop {
    #[default]
    Theme,
    Black,
    White,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StripWidth {
    Narrow,
    #[default]
    Normal,
    Wide,
    Full,
}

impl StripWidth {
    pub fn of(self, room: f32) -> f32 {
        match self {
            Self::Narrow => room.min(512.0),
            Self::Normal => room.min(720.0),
            Self::Wide => room.min(960.0),
            Self::Full => room,
        }
    }
}

/// How pages look, in every comic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub fit: Fit,
    pub backdrop: Backdrop,
    pub width: StripWidth,
}

/// What someone chose for a series; the rest is left to what suits it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Chosen {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<Layout>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rtl: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<bool>,
}

/// How a comic is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prefs {
    pub layout: Layout,
    pub rtl: bool,
    /// The first page is on its own, so the ones after it pair up as they were printed.
    pub cover: bool,
}

impl Prefs {
    /// A page at a time from left to right, or down a `strip`, until someone chooses otherwise.
    pub fn new(chosen: Chosen, strip: bool) -> Self {
        Self {
            layout: chosen.layout.unwrap_or(if strip { Layout::Strip } else { Layout::Single }),
            rtl: chosen.rtl.unwrap_or(false),
            cover: chosen.cover.unwrap_or(true),
        }
    }
}

/// What a comic's choices are kept under: its series, or itself when it's in none.
pub fn key(id: i64, series: Option<&str>) -> String {
    series.map_or_else(|| format!("book.{id}"), |s| format!("series.{}", s.to_lowercase()))
}

/// Every choice made on this computer, as `comics.json` keeps them.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub look: Appearance,
    pub chosen: BTreeMap<String, Chosen>,
}

impl Kept {
    pub fn load(path: &Path) -> Self {
        std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) {
        let write = || -> std::io::Result<()> {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let bytes = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
            let tmp = path.with_extension("json.tmp");
            std::fs::write(&tmp, bytes)?;
            std::fs::rename(&tmp, path)
        };
        if let Err(error) = write() {
            tracing::warn!("can't keep how comics are read: {error}");
        }
    }
}

/// The pages as they're seen, one view at a time: each a page, or two that face each other.
pub fn views(pages: &[Page], prefs: Prefs) -> Vec<Vec<usize>> {
    if prefs.layout != Layout::Double {
        return (0..pages.len()).map(|i| vec![i]).collect();
    }
    let mut out = Vec::new();
    let mut i = 0;
    if prefs.cover && !pages.is_empty() {
        out.push(vec![0]);
        i = 1;
    }
    while i < pages.len() {
        if pages[i].is_wide() || pages.get(i + 1).is_none_or(Page::is_wide) {
            out.push(vec![i]);
            i += 1;
        } else {
            out.push(vec![i, i + 1]);
            i += 2;
        }
    }
    out
}

/// Which of `views` has `page` in it.
pub fn view_of(views: &[Vec<usize>], page: usize) -> usize {
    views.partition_point(|v| v[0] <= page).saturating_sub(1)
}

/// The position reading is at with `view` on screen: its first page, or the end once it's the last.
pub fn position_at(views: &[Vec<usize>], view: usize, length: usize) -> usize {
    match views.get(view) {
        Some(v) if view + 1 < views.len() => v[0],
        _ if views.is_empty() => 0,
        _ => length,
    }
}

/// "12", or "12–13" for two pages side by side, counted from 1.
pub fn label(view: &[usize]) -> String {
    match view {
        [] => String::new(),
        [one] => (one + 1).to_string(),
        [first, .., last] => format!("{}–{}", first + 1, last + 1),
    }
}

/// The book numbered after `book` in its series, if there's one: in its own language, if that's
/// here.
pub fn next_in_series(book: &Book, books: &[Book]) -> Option<Book> {
    let (series, at) = (book.series.as_ref()?.to_lowercase(), book.series_index?);
    let order = |b: &&Book| (b.spoken() != book.spoken(), b.series_index.unwrap_or(f64::MAX));
    books
        .iter()
        .filter(|b| b.id != book.id && b.series.as_ref().is_some_and(|s| s.to_lowercase() == series))
        .filter(|b| b.series_index.is_some_and(|n| n > at))
        .min_by(|a, b| {
            let (a, b) = (order(a), order(b));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        })
        .cloned()
}

/// `book` in each language it's here in, itself among them, or none when that's the only one.
pub fn editions(book: &Book, books: &[Book]) -> Vec<Book> {
    let mut out = vec![book.clone()];
    for other in books.iter().filter(|b| b.id != book.id && b.is_edition_of(book)) {
        if out.iter().all(|b| b.spoken() != other.spoken()) {
            out.push(other.clone());
        }
    }
    if out.len() < 2 {
        return Vec::new();
    }
    out.sort_by_key(|b| b.spoken().unwrap_or_else(|| "~".into()));
    out
}

/// How far along a scrubber `view` is, from the left: it runs the way the book does.
pub fn along(view: usize, count: usize, rtl: bool) -> f32 {
    let f = if count > 1 { (view as f32 / (count - 1) as f32).min(1.0) } else { 0.0 };
    if rtl { 1.0 - f } else { f }
}

/// The view a scrubber is at `at` along it, from the left.
pub fn view_along(at: f32, count: usize, rtl: bool) -> usize {
    let f = at.clamp(0.0, 1.0);
    ((if rtl { 1.0 - f } else { f }) * count.saturating_sub(1) as f32).round() as usize
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    Left,
    Middle,
    Right,
}

/// What a click does: the sides turn the page that way, the middle shows or hides the bars.
pub fn zone(x: f32, width: f32) -> Zone {
    match x / width.max(1.0) {
        at if at < 0.3 => Zone::Left,
        at if at > 0.7 => Zone::Right,
        _ => Zone::Middle,
    }
}

/// How big a view's pages are drawn in `room`: each one's width, and their height. Whole pixels at
/// `scale`, so facing pages meet without a seam.
pub fn fitted(pages: &[Page], view: &[usize], fit: Fit, room: Size, scale: f32) -> (Vec<f32>, f32) {
    let total: f32 = view.iter().map(|&i| pages[i].aspect).sum();
    let whole = |v: f32| (v * scale).floor() / scale;
    let across = room.width / total.max(0.01);
    let height = whole(if fit == Fit::Width { across } else { across.min(room.height) });
    (view.iter().map(|&i| whole(pages[i].aspect * height)).collect(), height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(aspect: f32) -> Page {
        Page { src: String::new(), aspect, known: true }
    }

    fn double(aspects: &[f32], cover: bool) -> Vec<Vec<usize>> {
        let pages: Vec<_> = aspects.iter().copied().map(page).collect();
        views(&pages, Prefs { layout: Layout::Double, rtl: false, cover })
    }

    #[test]
    fn spreads_match_the_other_apps() {
        assert_eq!(double(&[0.7; 5], true), [vec![0], vec![1, 2], vec![3, 4]]);
        assert_eq!(double(&[0.7; 4], true), [vec![0], vec![1, 2], vec![3]]);
        assert_eq!(double(&[0.7; 4], false), [vec![0, 1], vec![2, 3]]);
        assert_eq!(double(&[0.7, 0.7, 2.0, 0.7, 0.7], true), [vec![0], vec![1], vec![2], vec![3, 4]]);
        assert!(double(&[], true).is_empty());

        let all = double(&[0.7, 0.7, 0.7, 2.0, 0.7, 0.7], true);
        assert_eq!([0, 1, 2, 3, 4, 5, 99].map(|i| view_of(&all, i)), [0, 1, 1, 2, 3, 3, 3]);
        assert_eq!(view_of(&[], 3), 0);
        assert_eq!([0, 1, 2, 3, 9].map(|v| position_at(&all, v, 6)), [0, 1, 3, 6, 6]);
        assert_eq!(position_at(&[], 0, 0), 0);
    }

    #[test]
    fn scrubbers_run_the_way_the_book_does() {
        assert_eq!((along(0, 11, false), along(0, 11, true)), (0.0, 1.0));
        for rtl in [true, false] {
            for v in 0..11 {
                assert_eq!(view_along(along(v, 11, rtl), 11, rtl), v);
            }
        }
        assert_eq!(view_along(-3.0, 11, false), 0);
        assert_eq!((view_along(0.5, 0, true), along(0, 1, false)), (0, 0.0));
    }

    #[test]
    fn suits_the_comic_until_someone_chooses() {
        let page = Prefs { layout: Layout::Single, rtl: false, cover: true };
        assert_eq!(Prefs::new(Chosen::default(), false), page);
        assert_eq!(Prefs::new(Chosen::default(), true), Prefs { layout: Layout::Strip, ..page });
        let chosen = Chosen { layout: Some(Layout::Double), rtl: Some(true), cover: None };
        assert_eq!(Prefs::new(chosen, true), Prefs { layout: Layout::Double, rtl: true, cover: true });
    }

    #[test]
    fn choices_are_kept_for_a_series() {
        assert_eq!(key(4, Some("Paper Lanterns")), key(9, Some("paper lanterns")));
        let dir = crate::test_support::Directory::new("comics");
        let path = dir.0.join("config/comics.json");
        assert_eq!(Kept::load(&path), Kept::default());
        let mut kept = Kept::default();
        kept.look.backdrop = Backdrop::Black;
        kept.chosen.insert(key(4, None), Chosen { layout: Some(Layout::Strip), rtl: Some(true), cover: None });
        kept.save(&path);
        assert_eq!(Kept::load(&path), kept);
    }

    #[test]
    fn the_next_in_a_series_is_the_one_numbered_after() {
        let book = |id, series: Option<&str>, n| Book {
            id,
            series: series.map(str::to_owned),
            series_index: n,
            ..Book::default()
        };
        let all = vec![
            book(1, Some("Lanterns"), Some(1.0)),
            book(3, Some("lanterns"), Some(3.0)),
            book(2, Some("Lanterns"), Some(2.0)),
            book(9, Some("Other"), Some(2.0)),
            book(5, Some("Lanterns"), None),
        ];
        let next = |book: &Book| next_in_series(book, &all).map(|b| b.id);
        assert_eq!([0, 2, 1, 4].map(|i| next(&all[i])), [Some(2), Some(3), None, None]);
        assert_eq!(next(&book(7, None, Some(1.0))), None);
    }

    #[test]
    fn a_series_in_two_languages_is_read_in_one_of_them() {
        let book = |id, n, language: Option<&str>| Book {
            id,
            series: Some("Lanterns".into()),
            series_index: Some(n),
            language: language.map(str::to_owned),
            ..Book::default()
        };
        let all = [
            book(1, 1.0, Some("en-US")),
            book(2, 1.0, Some("ja")),
            book(3, 2.0, Some("ja")),
            book(4, 2.0, Some("en")),
            book(5, 3.0, Some("ja")),
        ];
        let ids = |i: usize| editions(&all[i], &all).iter().map(|b| b.id).collect::<Vec<_>>();
        assert_eq!([ids(0), ids(2), ids(4)], [vec![1, 2], vec![4, 3], vec![]]);
        let next = |i: usize| next_in_series(&all[i], &all).map(|b| b.id);
        assert_eq!([next(0), next(1), next(3), next(4)], [Some(4), Some(3), Some(5), None]);
    }

    #[test]
    fn facing_pages_fill_the_room_without_a_seam() {
        let pages = [page(0.7), page(0.7)];
        let (widths, height) = fitted(&pages, &[0, 1], Fit::Screen, Size::new(1400.0, 900.0), 1.5);
        assert_eq!(height, 900.0);
        assert!(widths.iter().all(|w| (w * 1.5).fract() == 0.0), "{widths:?}");
        let (widths, height) = fitted(&pages, &[0], Fit::Width, Size::new(700.0, 500.0), 1.0);
        assert!((widths[0] - 700.0).abs() <= 1.0 && (height - 1000.0).abs() <= 1.0);
    }
}
