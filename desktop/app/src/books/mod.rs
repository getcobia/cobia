// SPDX-License-Identifier: AGPL-3.0-or-later

//! Native book details, character-based reading positions, and quotes.

mod article;
pub mod comic;
pub mod model;
mod view;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use iced_core::keyboard::{Key, Modifiers, key};
use iced_core::widget::operation::scrollable::AbsoluteOffset;
use iced_core::widget::operation::{self, Animation};
use iced_widget::image::Handle;
use model::{Document, Range};
use serde::Deserialize;
pub use view::{quotes, view};

use crate::api::{self, Api};
use crate::app::{Effect, Message as AppMessage};
use crate::platform::{Current, Desktop};
use crate::route::Route;
pub const SCROLL: &str = "book-reader";
/// How many of a comic's pages its own page shows.
const PREVIEWS: usize = 24;
const SIZES: [f32; 8] = [15.0, 16.0, 17.0, 18.0, 20.0, 22.0, 24.0, 27.0];

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Detail {
    #[serde(flatten)]
    pub card: crate::browsing::model::Book,
    pub description: Option<String>,
    pub publisher: Option<String>,
    pub published: Option<String>,
    pub isbn: Option<String>,
    pub genres: Vec<String>,
    pub chapter_count: usize,
    pub pages: Option<f64>,
    pub rating: Option<f64>,
    pub size: u64,
    pub provider: Option<String>,
    pub provider_url: Option<String>,
    pub cover_tint: Option<String>,
    pub content: String,
    pub files: String,
    pub file: String,
    pub quotes: Vec<Quote>,
}
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Quote {
    pub id: i64,
    pub name: String,
    pub mine: bool,
    pub can_manage: bool,
    pub link: Option<String>,
    pub owner: crate::clips::model::Person,
    pub quote: Option<QuoteText>,
}
#[derive(Debug, Clone, Default, Deserialize)]
pub struct QuoteText {
    pub text: String,
    pub range: Option<Range>,
}
impl Quote {
    pub fn range(&self) -> Option<Range> {
        self.quote.as_ref()?.range
    }
}
#[derive(Deserialize)]
struct BookData {
    book: Option<Detail>,
}
#[derive(Deserialize)]
struct Shelf {
    books: Vec<crate::browsing::model::Book>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Detail(i64, Result<Arc<Detail>, api::Error>),
    Document(i64, Result<Arc<Document>, api::Error>),
    Image(i64, String, Option<Handle>),
    Images(Vec<usize>),
    /// A small picture of a comic's page, for the comic's own.
    Thumb(i64, usize, Option<Handle>),
    /// Reads a comic from one of its pages.
    Page(usize),
    Scrolled(f32, f32),
    Viewport(f32),
    LaidOut,
    Jump(usize),
    Follow(usize),
    CloseSupplement,
    Step(f32),
    TextSize(i32),
    Focus,
    Poke,
    Contents,
    Quotes,
    /// What's selected, and where it ended once it's been made (none while it's being dragged).
    Select(Range, Option<usize>),
    ClearSelection,
    Note(String),
    SaveQuote,
    OpenQuote(i64),
    DeleteQuote(i64),
    ManageQuote(i64),
    CopySelection,
    CopyQuote(i64),
    Link(String),
    Finish(bool),
    Refresh,
    Retry,
    Save(i64),
    Saved(i64, i64, Result<(), api::Error>),
    Changed(i64, Result<(), api::Error>),
    Back,
    Comic(i64, comic::Message),
}

pub struct Books {
    generation: u64,
    pub id: Option<i64>,
    api: Option<Api>,
    pub detail: Option<Arc<Detail>>,
    /// The book shown before, which stays on screen while its page is left.
    left: Option<Arc<Detail>>,
    pub document: Option<Arc<Document>>,
    pub error: Option<String>,
    pub notice: Option<String>,
    pub position: usize,
    known: usize,
    observed_ms: i64,
    pub offset: f32,
    pub viewport: f32,
    pub focused: bool,
    pub contents: bool,
    pub supplement: Option<usize>,
    pub show_quotes: bool,
    pub selection: Option<Range>,
    pub menu: Option<usize>,
    pub note: String,
    pub opened_quote: Option<i64>,
    quote_anchor: Option<i64>,
    pending_quote: Option<i64>,
    pub busy: bool,
    pub can_quote: bool,
    pub can_edit: bool,
    text_size: f32,
    pub images: HashMap<String, Handle>,
    pub image_requests: HashSet<String>,
    pub thumbs: HashMap<usize, Handle>,
    thumbs_asked: bool,
    /// The page to open a book at, when it isn't where it was left.
    open_at: Option<(i64, usize)>,
    pub metrics: Arc<Mutex<article::Metrics>>,
    loading: bool,
    reading: bool,
    pointer: Instant,
    pub comic: Option<comic::Comic>,
    /// Whether what's being read is a comic, kept while its next one loads.
    paged: bool,
    pub fullscreen: bool,
}
impl Default for Books {
    fn default() -> Self {
        let size = crate::paths::config_dir()
            .and_then(|p| std::fs::read_to_string(p.join("reader-size")).ok())
            .and_then(|s| s.parse().ok())
            .filter(|n| SIZES.contains(n))
            .unwrap_or(18.0);
        Self {
            generation: 0,
            id: None,
            api: None,
            detail: None,
            left: None,
            document: None,
            error: None,
            notice: None,
            position: 0,
            known: 0,
            observed_ms: 0,
            offset: 0.0,
            viewport: 700.0,
            focused: false,
            contents: false,
            supplement: None,
            show_quotes: false,
            selection: None,
            menu: None,
            note: String::new(),
            opened_quote: None,
            quote_anchor: None,
            pending_quote: None,
            busy: false,
            can_quote: false,
            can_edit: false,
            text_size: size,
            images: HashMap::new(),
            image_requests: HashSet::new(),
            thumbs: HashMap::new(),
            thumbs_asked: false,
            open_at: None,
            metrics: Default::default(),
            loading: false,
            reading: false,
            pointer: Instant::now(),
            comic: None,
            paged: false,
            fullscreen: false,
        }
    }
}
impl Books {
    fn anchor(&self) -> f32 {
        if self.focused { self.viewport * 0.18 } else { 12.0 }
    }

    pub fn size(&self) -> f32 {
        self.text_size
    }

    pub fn idle(&self) -> bool {
        self.pointer.elapsed() >= Duration::from_millis(2600)
    }

    pub fn animating(&self) -> bool {
        self.focused && !self.idle() || self.comic.as_ref().is_some_and(comic::Comic::animating)
    }

    /// Whether a comic has the whole window.
    pub fn paged(&self) -> bool {
        self.reading && self.paged
    }

    /// Whether the window's controls are in the way of the pages.
    pub fn bare(&self) -> bool {
        self.comic.as_ref().is_some_and(|comic| !comic.bars() && !comic.ended && !comic.grid)
    }

    /// What's known about book `id`, if it's this one or the one before it.
    pub fn about(&self, id: i64) -> Option<&Detail> {
        [&self.detail, &self.left].into_iter().flatten().map(Arc::as_ref).find(|book| book.card.id == id)
    }

    /// The pages of a comic its own page shows: from a little before the one it's at.
    pub fn previews(&self) -> std::ops::Range<usize> {
        let count = self.document.as_ref().map_or(0, |doc| doc.blocks.len());
        let from = self.position.saturating_sub(2).min(count.saturating_sub(PREVIEWS));
        if self.detail.as_ref().is_some_and(|b| b.card.is_comic()) { from..(from + PREVIEWS).min(count) } else { 0..0 }
    }

    pub fn quotes(&self) -> &[Quote] {
        self.detail.as_ref().map_or(&[], |b| b.quotes.as_slice())
    }

    pub fn follow(&mut self, generation: u64, route: &Route, api: &Api, effects: &mut Vec<Effect>) {
        let (id, reading, quote) = match route {
            Route::Book(id) => (Some(*id as i64), false, None),
            Route::Read(id, quote) => (Some(*id as i64), true, *quote),
            _ => (None, false, None),
        };
        if !reading && self.reading {
            // The book's page shows where it's been read to: once that's saved, or now if it is.
            let saved = self.position == self.known;
            self.flush(effects);
            if saved && id == self.id {
                self.reload(effects);
            }
            self.focused = false;
            self.thumbs_asked = false;
            if self.comic.take().is_some() && self.fullscreen {
                effects.push(Effect::Window(crate::chrome::Action::Fullscreen(false)));
            }
        }
        self.reading = reading;
        if self.generation != generation || self.id != id {
            self.flush(effects);
            let size = self.text_size;
            let (paged, fullscreen) = (self.paged && reading, self.fullscreen);
            let left = self.detail.take().or(self.left.take()).filter(|_| self.generation == generation);
            *self = Self {
                generation,
                id,
                api: Some(api.clone()),
                text_size: size,
                reading,
                paged,
                fullscreen,
                left,
                open_at: self.open_at.take(),
                ..Self::default()
            };
            if id.is_some() {
                self.reload(effects);
            }
        }
        let wanted = reading || self.detail.as_ref().is_some_and(|b| b.card.is_comic());
        if wanted && self.detail.is_some() && self.document.is_none() && !self.loading && self.error.is_none() {
            self.load_document(effects);
        }
        if !reading && !self.thumbs_asked && !self.previews().is_empty() {
            self.thumbs_asked = true;
            self.fetch_thumbs(effects);
        }
        if reading && self.paged && self.comic.is_none() {
            self.open_comic(effects);
        }
        if self.quote_anchor != quote {
            self.quote_anchor = quote;
            self.pending_quote = quote;
        }
        if self.document.is_some()
            && self.detail.is_some()
            && let Some(id) = self.pending_quote.take()
            && let Some(range) = self.quotes().iter().find(|quote| quote.id == id).and_then(Quote::range)
        {
            self.update(Message::Jump(range.start), effects);
            self.update(Message::OpenQuote(id), effects);
        }
    }

    fn request(&self, effects: &mut Vec<Effect>, future: impl std::future::Future<Output = Message> + Send + 'static) {
        let generation = self.generation;
        effects.push(Effect::Request(Box::pin(async move { AppMessage::Books(generation, future.await) })));
    }

    pub fn reload(&self, effects: &mut Vec<Effect>) {
        let (Some(id), Some(api)) = (self.id, self.api.clone()) else { return };
        self.request(effects, async move {
            let result = api
                .request_data::<api::ReaderBook, BookData>(api::reader_book::Variables { id })
                .await
                .and_then(|r| r.book.map(Arc::new).ok_or_else(|| api::Error::message("This book isn't here anymore.")));
            Message::Detail(id, result)
        });
    }

    fn load_document(&mut self, effects: &mut Vec<Effect>) {
        let (Some(id), Some(api), Some(book)) = (self.id, self.api.clone(), self.detail.as_ref()) else { return };
        let path = book.content.clone();
        self.loading = true;
        self.request(effects, async move {
            let result = async {
                let mut response = api
                    .media(&path)?
                    .send()
                    .await
                    .map_err(|_| api::Error::message("Couldn't load this book. Try again."))?;
                if !response.status().is_success() {
                    return Err(api::Error::message("This book can't be read. Try refreshing it."));
                }
                let mut bytes = Vec::new();
                while let Some(chunk) =
                    response.chunk().await.map_err(|_| api::Error::message("The book download stopped."))?
                {
                    if bytes.len() + chunk.len() > 64 * 1024 * 1024 {
                        return Err(api::Error::message("This book is too large to open."));
                    }
                    bytes.extend_from_slice(&chunk);
                }
                serde_json::from_slice::<Document>(&bytes)
                    .map(Arc::new)
                    .map_err(|_| api::Error::message("The book content could not be read."))
            }
            .await;
            Message::Document(id, result)
        });
    }

    fn open_comic(&mut self, effects: &mut Vec<Effect>) {
        let (Some(book), Some(document)) = (self.detail.clone(), self.document.as_ref()) else { return };
        let kept = if cfg!(test) { None } else { crate::paths::config_dir().map(|dir| dir.join("comics.json")) };
        let card = &book.card;
        self.comic = Some(comic::Comic::new(card.id, card.series.as_deref(), document, self.position, kept));
        if let (Some(_), Some(api)) = (&card.series, self.api.clone()) {
            let id = card.id;
            self.request(effects, async move {
                let library = book.card.library.clone();
                let books = api.request_data::<api::ReaderShelf, Shelf>(api::reader_shelf::Variables { library }).await;
                let books = books.map(|shelf| shelf.books).unwrap_or_default();
                let next = comic::model::next_in_series(&book.card, &books);
                Message::Comic(id, comic::Message::Series(next, comic::model::editions(&book.card, &books)))
            });
        }
    }

    fn update_comic(&mut self, message: comic::Message, effects: &mut Vec<Effect>) -> Option<Route> {
        let comic = self.comic.as_mut()?;
        if let comic::Message::Series(Some(next), _) = &message
            && let Some(cover) = next.cover.clone()
        {
            self.fetch_image("next".into(), cover, effects);
            return self.comic.as_mut().and_then(|comic| comic.update(message)).and(None);
        }
        let opened = matches!(message, comic::Message::Grid(true)).then(|| comic::view::grid_offset(comic));
        let out = comic.update(message);
        // Nothing's been laid out to be on the last page of until it knows how much room it has.
        let position = (comic.room.width > 0.0).then(|| comic.position());
        if let Some(y) = opened {
            effects.push(Effect::Operate(Box::new(operation::scrollable::scroll_to(
                comic::GRID.into(),
                AbsoluteOffset { x: None, y: Some(y) },
                Animation::Instant,
            ))));
        }
        self.fetch_pages(effects);
        if let Some(position) = position {
            self.save_position(position, effects);
        }
        match out {
            Some(comic::Out::Fullscreen) => {
                effects.push(Effect::Window(crate::chrome::Action::Fullscreen(!self.fullscreen)));
                None
            },
            Some(comic::Out::Leave(route)) => Some(route),
            Some(comic::Out::Edition(id, page)) => {
                self.open_at = Some((id, page));
                Some(Route::Read(id as u64, None))
            },
            None => None,
        }
    }

    fn fetch_thumbs(&self, effects: &mut Vec<Effect>) {
        let (Some(id), Some(api), Some(doc), Some(book)) = (self.id, &self.api, &self.document, &self.detail) else {
            return;
        };
        for page in self.previews().filter(|i| !self.thumbs.contains_key(i)) {
            let Some(src) = &doc.blocks[page].src else { continue };
            let (api, path) = (api.clone(), model::file_url(&book.files, src));
            self.request(effects, async move { Message::Thumb(id, page, comic::load::thumb(&api, &path, 240).await) });
        }
    }

    fn fetch_pages(&mut self, effects: &mut Vec<Effect>) {
        let (Some(id), Some(comic), Some(api), Some(book)) =
            (self.id, &mut self.comic, self.api.clone(), self.detail.clone())
        else {
            return;
        };
        let wants: Vec<_> = comic
            .wants()
            .into_iter()
            .map(|want| {
                let page = match &want {
                    comic::Want::Page { page, .. } | comic::Want::Thumb { page, .. } => *page,
                };
                (model::file_url(&book.files, &comic.pages[page].src), want)
            })
            .collect();
        for (path, want) in wants {
            let api = api.clone();
            self.request(effects, async move {
                Message::Comic(
                    id,
                    match want {
                        comic::Want::Page { page, width, had } => {
                            comic::Message::Picture(page, comic::load::page(&api, &path, width, had).await)
                        },
                        comic::Want::Thumb { page, width } => {
                            comic::Message::Thumb(page, comic::load::thumb(&api, &path, width).await)
                        },
                    },
                )
            });
        }
    }

    fn scroll(&self, y: f32, effects: &mut Vec<Effect>) {
        effects.push(Effect::Operate(Box::new(operation::scrollable::scroll_to(
            SCROLL.into(),
            AbsoluteOffset { x: None, y: Some(y.max(0.0)) },
            Animation::Instant,
        ))));
    }

    fn observe(&mut self, position: usize) {
        self.position = position;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64;
        self.observed_ms = now.max(self.observed_ms + 1);
    }

    fn save_position(&mut self, position: usize, effects: &mut Vec<Effect>) {
        if position != self.position {
            self.observe(position);
            let revision = self.observed_ms;
            self.request(effects, async move {
                tokio::time::sleep(Duration::from_millis(1500)).await;
                Message::Save(revision)
            });
        }
    }

    pub fn flush(&mut self, effects: &mut Vec<Effect>) {
        let (Some(id), Some(api)) = (self.id, self.api.clone()) else { return };
        if self.position == self.known {
            return;
        }
        let position = self.position;
        self.known = position;
        let at = self.observed_ms;
        self.request(effects, async move {
            let save =
                || api.request::<api::ReaderSave>(api::reader_save::Variables { id, position: position as i64, at });
            let result = match save().await {
                Err(_) => {
                    tokio::time::sleep(Duration::from_millis(1500)).await;
                    save().await
                },
                ok => ok,
            };
            Message::Saved(id, at, result.map(|_| ()))
        });
    }

    fn changed(
        &self,
        effects: &mut Vec<Effect>,
        future: impl std::future::Future<Output = Result<(), api::Error>> + Send + 'static,
    ) {
        let Some(id) = self.id else { return };
        self.request(effects, async move { Message::Changed(id, future.await) });
    }

    pub fn update(&mut self, message: Message, effects: &mut Vec<Effect>) -> Option<Route> {
        match message {
            Message::Detail(id, _)
            | Message::Document(id, _)
            | Message::Image(id, _, _)
            | Message::Thumb(id, _, _)
            | Message::Saved(id, _, _)
            | Message::Changed(id, _)
            | Message::Comic(id, _)
                if Some(id) != self.id =>
            {
                return None;
            },
            Message::Detail(_, result) => match result {
                Ok(book) => {
                    if self.detail.is_none() || !self.reading {
                        self.position =
                            book.card.reading.as_ref().filter(|r| !r.finished).map_or(0, |r| r.position as usize);
                        self.known = self.position;
                    }
                    if let Some((_, page)) = self.open_at.take_if(|(id, _)| *id == book.card.id) {
                        self.observe(page);
                    }
                    if let Some(path) = &book.card.cover {
                        self.fetch_image("cover".into(), path.clone(), effects);
                    }
                    self.paged = book.card.is_comic();
                    self.detail = Some(book);
                    self.error = None;
                },
                Err(e) => self.error = Some(e.message),
            },
            Message::Document(_, result) => {
                self.loading = false;
                match result {
                    Ok(doc) => {
                        self.position = self.position.min(doc.length);
                        self.document = Some(doc);
                        self.error = None;
                    },
                    Err(e) => self.error = Some(e.message),
                }
            },
            Message::Image(_, key, handle) => {
                if let Some(handle) = handle {
                    self.images.insert(key, handle);
                }
            },
            Message::Images(indices) => {
                if let (Some(doc), Some(detail)) = (&self.document, &self.detail) {
                    let paths: Vec<_> = indices
                        .into_iter()
                        .take(4)
                        .filter_map(|i| {
                            doc.blocks
                                .get(i)?
                                .src
                                .as_ref()
                                .map(|src| (i.to_string(), model::file_url(&detail.files, src)))
                        })
                        .collect();
                    for (key, path) in paths {
                        self.fetch_image(key, path, effects);
                    }
                }
            },
            Message::Thumb(_, page, handle) => self.thumbs.extend(handle.map(|handle| (page, handle))),
            Message::Page(page) => {
                self.observe(page);
                return self.id.map(|id| Route::Read(id as u64, None));
            },
            Message::Viewport(height) => self.viewport = height,
            Message::Scrolled(y, height) => {
                self.offset = y;
                self.viewport = height;
                if let Some(doc) = &self.document {
                    let position = self.metrics.lock().unwrap().position(doc, y, height, self.anchor());
                    self.save_position(position, effects);
                }
            },
            Message::LaidOut => {
                if let Some(doc) = &self.document {
                    let (fits, y) = {
                        let metrics = self.metrics.lock().unwrap();
                        (metrics.fits(self.viewport), metrics.y(doc, self.position))
                    };
                    if self.reading && fits {
                        self.save_position(doc.length, effects);
                    } else {
                        self.scroll(y - self.anchor(), effects);
                    }
                }
            },
            Message::Follow(block) => {
                let Some(doc) = self.document.clone() else { return None };
                if let Some(target) = doc.blocks.get(block) {
                    return self.update(Message::Jump(target.at), effects);
                }
                if let Some(passage) = doc.supplement(block) {
                    self.supplement = Some(block);
                    self.contents = false;
                    self.show_quotes = false;
                    effects.push(Effect::Operate(Box::new(operation::scrollable::scroll_to(
                        "book-supplement".into(),
                        AbsoluteOffset { x: None, y: Some(0.0) },
                        Animation::Instant,
                    ))));
                    if let Some(detail) = self.detail.clone() {
                        for (i, b) in passage.iter().enumerate() {
                            if let Some(src) = &b.src {
                                self.fetch_image((block + i).to_string(), model::file_url(&detail.files, src), effects);
                            }
                        }
                    }
                }
            },
            Message::CloseSupplement => self.supplement = None,
            Message::Jump(position) => {
                self.supplement = None;
                if let Some(doc) = &self.document {
                    let position = position.min(doc.length);
                    self.selection = None;
                    self.contents = false;
                    self.show_quotes = false;
                    let y = self.metrics.lock().unwrap().y(doc, position);
                    self.observe(position);
                    self.scroll(y - self.anchor(), effects);
                    self.flush(effects);
                }
            },
            Message::Step(by) => self.scroll(self.offset + self.viewport * by, effects),
            Message::TextSize(by) => {
                let i = SIZES.iter().position(|n| *n == self.text_size).unwrap_or(3) as i32;
                self.text_size = SIZES[(i + by).clamp(0, 7) as usize];
                if let Some(dir) = crate::paths::config_dir() {
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::fs::write(dir.join("reader-size"), self.text_size.to_string());
                }
            },
            Message::Focus => {
                self.focused = !self.focused;
                self.pointer = Instant::now();
            },
            Message::Poke => self.pointer = Instant::now(),
            Message::Contents => {
                self.supplement = None;
                self.contents = !self.contents;
                self.show_quotes = false;
            },
            Message::Quotes => {
                self.supplement = None;
                self.show_quotes = !self.show_quotes;
                self.contents = false;
            },
            Message::Select(range, at) => {
                self.selection = Some(range);
                self.menu = at;
                self.opened_quote = None;
            },
            Message::ClearSelection => {
                self.selection = None;
                self.opened_quote = None;
                self.note.clear();
            },
            Message::Note(note) => self.note = note,
            Message::CopySelection => {
                if let (Some(doc), Some(range)) = (&self.document, self.selection) {
                    effects.push(Effect::Copy(doc.text_of(range)));
                }
            },
            Message::CopyQuote(id) => {
                if let Some(quote) = self.quotes().iter().find(|q| q.id == id).and_then(|q| q.quote.as_ref()) {
                    effects.push(Effect::Copy(quote.text.clone()));
                }
            },
            Message::OpenQuote(id) => {
                self.opened_quote = Some(id);
                self.show_quotes = true;
                self.contents = false;
                self.selection = None;
            },
            Message::ManageQuote(id) => return Some(Route::Clip(id as u64)),
            Message::SaveQuote => {
                if !self.can_quote || self.busy {
                    return None;
                }
                if let (Some(api), Some(book_id), Some(range)) = (self.api.clone(), self.id, self.selection) {
                    if range.end <= range.start || range.end - range.start > model::QUOTE_LENGTH {
                        self.notice = Some("Select between 1 and 3000 characters.".into());
                        return None;
                    }
                    self.busy = true;
                    let name = self.note.clone();
                    self.changed(effects, async move {
                        api.request::<api::ReaderQuote>(api::reader_quote::Variables {
                            input: api::reader_quote::NewQuote {
                                book_id,
                                start: range.start as i64,
                                end: range.end as i64,
                                name,
                                public: false,
                                recipients: vec![],
                            },
                        })
                        .await
                        .map(|_| ())
                    });
                }
            },
            Message::DeleteQuote(id) => {
                if !self.quotes().iter().any(|q| q.id == id && q.can_manage) || self.busy {
                    return None;
                }
                if let Some(api) = self.api.clone() {
                    self.busy = true;
                    self.changed(effects, async move {
                        api.request::<api::ReaderDeleteQuote>(api::reader_delete_quote::Variables { id })
                            .await
                            .map(|_| ())
                    });
                }
            },
            Message::Finish(finished) => {
                if let (Some(api), Some(id)) = (self.api.clone(), self.id) {
                    self.busy = true;
                    self.changed(effects, async move {
                        api.request::<api::ReaderFinished>(api::reader_finished::Variables { id, finished })
                            .await
                            .map(|_| ())
                    });
                }
            },
            Message::Refresh => {
                if let (Some(api), Some(id)) = (self.api.clone(), self.id) {
                    self.busy = true;
                    self.changed(effects, async move {
                        api.request::<api::ReaderRefresh>(api::reader_refresh::Variables { id }).await.map(|_| ())
                    });
                }
            },
            Message::Retry => {
                self.error = None;
                if self.detail.is_none() {
                    self.reload(effects);
                } else {
                    self.load_document(effects);
                }
            },
            Message::Save(revision) if revision == self.observed_ms => self.flush(effects),
            Message::Save(_) => {},
            Message::Saved(_, at, Err(error)) if at == self.observed_ms => {
                self.known = usize::MAX;
                self.notice = Some(format!("Progress wasn't saved: {}", error.message));
            },
            Message::Saved(_, _, Ok(())) if !self.reading => self.reload(effects),
            Message::Saved(_, _, _) => {},
            Message::Changed(_, result) => {
                self.busy = false;
                match result {
                    Ok(()) => {
                        self.selection = None;
                        self.note.clear();
                        self.reload(effects);
                    },
                    Err(e) => self.notice = Some(e.message),
                }
            },
            Message::Link(link) => {
                if let Ok(url) = url::Url::parse(&link) {
                    if matches!(url.scheme(), "http" | "https") {
                        self.request(effects, async move {
                            let _ = Current::open_url(link).await;
                            Message::Poke
                        });
                    }
                }
            },
            Message::Back => return self.id.map(|id| Route::Book(id as u64)),
            Message::Comic(_, message) => return self.update_comic(message, effects),
        }
        None
    }

    fn fetch_image(&mut self, key: String, path: String, effects: &mut Vec<Effect>) {
        if !self.image_requests.insert(key.clone()) {
            return;
        }
        let (Some(api), Some(id)) = (self.api.clone(), self.id) else { return };
        self.request(effects, async move {
            let handle = match crate::images::fetch(&api, &path).await {
                Some(bytes) => crate::images::decode(bytes).await,
                None => None,
            };
            Message::Image(id, key, handle)
        });
    }

    pub fn key(&self, key: &Key, modifiers: Modifiers) -> Option<Message> {
        if modifiers.control() || modifiers.alt() || modifiers.logo() {
            return None;
        }
        if self.paged() {
            let id = self.id?;
            return self.comic.as_ref()?.key(key, modifiers, self.fullscreen).map(|m| Message::Comic(id, m));
        }
        match key.as_ref() {
            Key::Character("f" | "F") => Some(Message::Focus),
            Key::Named(key::Named::Escape) if self.supplement.is_some() => Some(Message::CloseSupplement),
            Key::Named(key::Named::Escape) if self.selection.is_some() || self.opened_quote.is_some() => {
                Some(Message::ClearSelection)
            },
            Key::Named(key::Named::Escape) if self.focused => Some(Message::Focus),
            Key::Character("+" | "=") => Some(Message::TextSize(1)),
            Key::Character("-") => Some(Message::TextSize(-1)),
            Key::Named(key::Named::PageDown | key::Named::ArrowRight | key::Named::Space) => {
                Some(Message::Step(if modifiers.shift() { -0.85 } else { 0.85 }))
            },
            Key::Named(key::Named::PageUp | key::Named::ArrowLeft) => Some(Message::Step(-0.85)),
            Key::Named(key::Named::ArrowDown) => Some(Message::Step(0.08)),
            Key::Named(key::Named::ArrowUp) => Some(Message::Step(-0.08)),
            Key::Named(key::Named::Home) => Some(Message::Jump(0)),
            Key::Named(key::Named::End) => self.document.as_ref().map(|doc| Message::Jump(doc.length)),
            _ => None,
        }
    }
}

#[cfg(debug_assertions)]
impl Books {
    /// A comic being read, for the snapshot renderer.
    pub fn preview(&mut self, scene: &str) {
        let blocks = (0..18).map(|at| serde_json::json!({"k":"img","at":at,"src":"page","w":1000,"h":1500}));
        let document: Document = serde_json::from_value(serde_json::json!({
            "length": 18, "blocks": blocks.collect::<Vec<_>>(),
            "chapters": [{"title":"Chapter 1: The harbour","block":1,"at":1,"depth":0},{"title":"Chapter 2: Every light is a name","block":9,"at":9,"depth":0}],
        }))
        .expect("preview comic");
        let mut comic = comic::Comic::preview(&document, 5, |i| crate::ui::gallery::artwork(i as u32));
        _ = comic.update(comic::Message::Layout(comic::model::Layout::Double));
        match scene {
            "comic-pages" => _ = comic.update(comic::Message::Grid(true)),
            "comic-settings" => _ = comic.update(comic::Message::Menu(Some(comic::Menu::Settings))),
            "comic-end" => _ = comic.update(comic::Message::Go(usize::MAX)),
            _ => {},
        }
        self.thumbs = (0..18).map(|i| (i, crate::ui::gallery::artwork(i as u32))).collect();
        self.document = Some(Arc::new(document));
        let card = serde_json::json!({"id":21,"library":"Books","title":"Paper Lanterns, Vol. 1","authors":["Mira Vale"],"series":"Paper Lanterns","seriesIndex":1,"format":"CBZ","length":18});
        let mut detail = card.clone();
        detail["coverTint"] = "150 90 170".into();
        detail["genres"] = serde_json::json!(["Fantasy", "Drama"]);
        detail["cover"] = "poster".into();
        detail["reading"] = serde_json::json!({"position":4,"progress":0.22,"finished":false,"updatedAt":1});
        self.detail = Some(Arc::new(serde_json::from_value(detail).expect("preview book")));
        let mut next = card;
        next["title"] = "Paper Lanterns, Vol. 2".into();
        comic.update(comic::Message::Series(serde_json::from_value(next).ok(), Vec::new()));
        self.images.insert("next".into(), crate::ui::gallery::artwork(4));
        self.id = Some(21);
        self.position = 4;
        self.reading = scene != "book";
        self.paged = true;
        self.comic = Some(comic);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn document() -> Arc<Document> {
        let mut blocks = Vec::new();
        let mut at = 0;
        for i in 0..120 {
            let text = if i == 0 {
                "A quiet morning".to_owned()
            } else {
                "The light fell through the open window. We walked beside the river, talking about the books we had read. ".repeat(3)
            };
            blocks.push(serde_json::json!({"k": if i == 0 { "h" } else { "p" }, "at": at, "l": 1, "s": [{"t": text}]}));
            at += text.chars().count();
        }
        Arc::new(serde_json::from_value(serde_json::json!({"length": at, "chapters": [{"title":"A quiet morning","block":0,"at":0,"depth":0}],"blocks":blocks})).unwrap())
    }
    #[test]
    fn only_a_failure_for_the_latest_observation_marks_progress_unsaved() {
        let mut books = Books { id: Some(1), ..Books::default() };
        books.observe(25);
        let old = books.observed_ms;
        books.observe(10);
        assert!(books.observed_ms > old);
        books.known = 10;
        let failure = |at| Message::Saved(1, at, Err(api::Error::message("offline")));
        books.update(failure(old), &mut Vec::new());
        assert_eq!(books.known, 10);
        assert!(books.notice.is_none());
        books.update(failure(books.observed_ms), &mut Vec::new());
        assert_ne!(books.known, books.position);
    }

    #[test]
    fn following_a_note_preserves_progress_until_the_return_link() {
        let doc = serde_json::from_value(serde_json::json!({
            "length": 4, "chapters": [], "blocks": [{"k":"p","at":0}],
            "supplements": [[{"k":"p","at":4,"s":[{"t":"back","to":0}]}]]
        }))
        .unwrap();
        let mut books = Books { position: 2, document: Some(Arc::new(doc)), ..Books::default() };
        let mut effects = Vec::new();
        books.update(Message::Follow(1), &mut effects);
        assert_eq!(books.position, 2);
        assert_eq!(books.supplement, Some(1));
        books.update(Message::Follow(0), &mut effects);
        assert_eq!(books.position, 0);
        assert_eq!(books.supplement, None);
    }

    #[test]
    fn a_comic_takes_the_window_and_saves_the_page_it_is_on() {
        let mut books = Books::default();
        let api = Api::new("http://localhost:9876/".parse().unwrap(), None).unwrap();
        let mut effects = vec![];
        let route = Route::Read(1, None);
        books.follow(0, &route, &api, &mut effects);
        assert!(!books.paged());
        let card = crate::browsing::model::Book { id: 1, format: "CBZ".into(), length: 6, ..Default::default() };
        books.update(Message::Detail(1, Ok(Arc::new(Detail { card, ..Detail::default() }))), &mut effects);
        assert!(books.paged());
        let pages = (0..6).map(|at| serde_json::json!({"k":"img","at":at,"src":"p.jpg","w":700,"h":1000}));
        let doc = serde_json::json!({"length":6,"chapters":[],"blocks":pages.collect::<Vec<_>>()});
        books.update(Message::Document(1, Ok(Arc::new(serde_json::from_value(doc).unwrap()))), &mut effects);
        books.follow(0, &route, &api, &mut effects);

        let room = comic::Message::Room(iced_core::Size::new(800.0, 900.0), 1.0);
        books.update(Message::Comic(99, comic::Message::Page(3)), &mut effects);
        assert_eq!(books.comic.as_ref().unwrap().page, 0);
        books.update(Message::Comic(1, room), &mut effects);
        assert_eq!((books.position, books.known), (0, 0));
        let right = Key::Named(key::Named::ArrowRight);
        let turn = books.key(&right, Modifiers::empty()).unwrap();
        books.update(turn, &mut effects);
        assert_eq!(books.position, 1);

        books.fullscreen = true;
        effects.clear();
        books.follow(0, &Route::Book(1), &api, &mut effects);
        assert!(books.comic.is_none() && !books.paged() && books.known == 1);
        assert!(effects.iter().any(|e| matches!(e, Effect::Window(crate::chrome::Action::Fullscreen(false)))));
        assert!(books.key(&right, Modifiers::empty()).is_some());
    }

    #[test]
    fn stale_book_responses_cannot_replace_the_current_document() {
        let mut books = Books { id: Some(2), ..Books::default() };
        books.update(Message::Document(1, Ok(document())), &mut Vec::new());
        assert!(books.document.is_none());
        books.update(Message::Document(2, Ok(document())), &mut Vec::new());
        assert!(books.document.is_some());
    }

    #[test]
    fn a_book_that_fits_is_saved_as_complete_without_scrolling() {
        let doc = document();
        let mut books = Books { id: Some(1), document: Some(doc.clone()), reading: true, ..Books::default() };
        let mut effects = vec![];
        books.update(Message::Viewport(500.0), &mut effects);
        for height in [0.0, 501.0] {
            books.metrics.lock().unwrap().total = height;
            books.update(Message::LaidOut, &mut effects);
            assert_eq!(books.position, 0);
            assert!(matches!(effects.pop(), Some(Effect::Operate(_))));
        }

        books.metrics.lock().unwrap().total = 500.0;
        books.update(Message::LaidOut, &mut effects);
        assert_eq!(books.position, doc.length);
        assert!(matches!(effects.pop(), Some(Effect::Request(_))));
        books.update(Message::LaidOut, &mut effects);
        assert!(effects.is_empty());
    }

    #[test]
    fn reader_deep_links_open_the_quote_once_when_the_book_is_ready() {
        let mut books = Books::default();
        let api = Api::new("http://localhost:9876/".parse().unwrap(), None).unwrap();
        let mut effects = vec![];
        let route = Route::parse("/read/1?quote=42").unwrap();
        books.follow(0, &route, &api, &mut effects);
        let quote = |id, start| Quote {
            id,
            quote: Some(QuoteText { range: Some(Range { start, end: start + 5 }), ..QuoteText::default() }),
            ..Quote::default()
        };
        let detail = Detail { quotes: vec![quote(41, 12), quote(42, 30)], ..Detail::default() };
        books.update(Message::Detail(1, Ok(Arc::new(detail))), &mut effects);
        books.follow(0, &route, &api, &mut effects);
        assert_eq!(books.opened_quote, None);

        books.update(Message::Document(1, Ok(document())), &mut effects);
        books.follow(0, &route, &api, &mut effects);
        assert_eq!(books.position, 30);
        assert_eq!(books.opened_quote, Some(42));
        assert!(books.show_quotes);

        books.update(Message::ClearSelection, &mut effects);
        books.follow(0, &route, &api, &mut effects);
        assert_eq!(books.opened_quote, None);
        books.follow(0, &Route::Read(1, Some(41)), &api, &mut effects);
        assert_eq!(books.position, 12);
        assert_eq!(books.opened_quote, Some(41));
    }
    #[test]
    fn selection_and_keyboard_navigation_use_character_positions() {
        let mut books = Books { id: Some(1), document: Some(document()), ..Books::default() };
        let mut effects = Vec::new();
        books.update(Message::Select(Range { start: 0, end: 14 }, Some(13)), &mut effects);
        books.update(Message::CopySelection, &mut effects);
        assert!(matches!(&effects[0], Effect::Copy(text) if text == "A quiet mornin"));
        assert!(
            matches!(books.key(&Key::Named(key::Named::End), Modifiers::empty()), Some(Message::Jump(n)) if n == books.document.as_ref().unwrap().length)
        );
        assert!(books.key(&Key::Character("f".into()), Modifiers::CTRL).is_none());
        books.update(Message::Jump(usize::MAX), &mut effects);
        assert_eq!(books.position, books.document.as_ref().unwrap().length);
    }
}
