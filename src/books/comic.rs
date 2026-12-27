// SPDX-License-Identifier: AGPL-3.0-or-later

//! Comics and manga (CBZ): the pictures in a zip in reading order, one page each, with what its
//! ComicInfo.xml says, or else what the names of the file and its folder do. Positions in a comic
//! count its pages.

use std::cmp::Ordering;
use std::fs::File;
use std::io::{Cursor, Read, Seek};
use std::path::Path;
use std::sync::LazyLock;

use anyhow::{Context, bail};
use image::ImageReader;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use regex::Regex;
use zip::ZipArchive;

use super::Meta;
use super::document::{Block, Chapter, Document};
use super::markup::{attr, entity};

const PAGES: [&str; 7] = ["jpg", "jpeg", "png", "webp", "gif", "avif", "bmp"];

pub struct Comic {
    pub meta: Meta,
    pub document: Document,
}

/// What ComicInfo.xml says about one page, by its place in reading order.
#[derive(Debug, Default, Clone)]
struct PageInfo {
    image: usize,
    kind: Option<String>,
    bookmark: Option<String>,
    size: Option<(u32, u32)>,
}

#[derive(Debug, Default)]
struct Info {
    meta: Meta,
    /// It's called a webtoon, or something else that's drawn as a long strip.
    webtoon: bool,
    pages: Vec<PageInfo>,
}

/// Reads a comic; `measured` works out how big its pages are too, which takes a look into each.
pub fn open(path: &Path, measured: bool) -> anyhow::Result<Comic> {
    comic(archive(path)?, path, measured)
}

fn archive(path: &Path) -> anyhow::Result<ZipArchive<File>> {
    let mut file = File::open(path)?;
    let mut magic = [0; 6];
    let read = file.read(&mut magic)?;
    file.rewind()?;

    match &magic[..read] {
        [b'R', b'a', b'r', b'!', ..] => bail!("it's a RAR archive, which can't be read here; save it as a CBZ"),
        [b'7', b'z', 0xBC, 0xAF, 0x27, 0x1C] => {
            bail!("it's a 7-Zip archive, which can't be read here; save it as a CBZ")
        },
        _ => ZipArchive::new(file).context("it isn't a zip file"),
    }
}

fn comic<R: Read + Seek>(mut zip: ZipArchive<R>, path: &Path, measured: bool) -> anyhow::Result<Comic> {
    let pages = pages(&zip);
    let Some(first) = pages.first() else { bail!("there are no pictures in it") };
    zip.by_name(first).with_context(|| format!("its pages can't be read ({first})"))?;

    let info = info_file(&zip).and_then(|name| read(&mut zip, &name)).map(|xml| info(&super::fb2::text_of(&xml)));
    let Info { mut meta, webtoon, pages: described } = info.unwrap_or_default();
    let said = |i: usize| described.iter().find(|p| p.image == i);
    let mut blocks = Vec::with_capacity(pages.len());
    let mut sizes = Vec::with_capacity(pages.len());

    for (i, name) in pages.iter().enumerate() {
        let size = if measured { size(&mut zip, name).or_else(|| said(i)?.size) } else { None };
        sizes.extend(size);
        blocks.push(Block::page(i as u64, name.clone(), size));
    }

    let cover = described.iter().find(|p| p.kind.as_deref() == Some("FrontCover")).and_then(|p| pages.get(p.image));
    meta.cover = Some(cover.unwrap_or(first).clone());
    name_it(&mut meta, path);

    let marked =
        described.iter().filter(|p| p.image < pages.len()).filter_map(|p| Some((p.bookmark.clone()?, p.image)));
    let mut chapters: Vec<(String, usize)> = marked.collect();
    chapters.sort_by_key(|c| c.1);

    if chapters.is_empty() {
        chapters = folders(&pages);
    }

    if chapters.is_empty() {
        chapters = numbered(&pages);
    }

    let chapters =
        chapters.into_iter().map(|(title, i)| Chapter { title, block: i as u32, at: i as u64, depth: 0 }).collect();

    let strip = is_strip(webtoon, &sizes);
    let document = Document { length: pages.len() as u64, chapters, blocks, strip, ..Document::default() };
    Ok(Comic { meta, document })
}

/// A page as it is in the archive, or `None` for anything in it that isn't one.
pub fn page(path: &Path, name: &str) -> Option<Vec<u8>> {
    let mut zip = archive(path).ok()?;
    pages(&zip).iter().any(|p| p == name).then(|| read(&mut zip, name))?
}

/// The cover's name and bytes, reading the archive once.
pub fn cover(path: &Path) -> Option<(String, Vec<u8>)> {
    let mut zip = archive(path).ok()?;
    let pages = pages(&zip);
    let first = pages.first()?;
    let described = info_file(&zip)
        .and_then(|name| read(&mut zip, &name))
        .map(|xml| info(&super::fb2::text_of(&xml)).pages)
        .unwrap_or_default();
    let name = described
        .iter()
        .find(|p| p.kind.as_deref() == Some("FrontCover"))
        .and_then(|p| pages.get(p.image))
        .unwrap_or(first)
        .clone();
    let data = read(&mut zip, &name)?;
    Some((name, data))
}

fn names<R: Read + Seek>(zip: &ZipArchive<R>) -> Vec<String> {
    let hidden = |n: &str| n.split('/').any(|part| part.starts_with('.') || part == "__MACOSX");
    zip.file_names().flatten().map(|n| n.into_owned()).filter(|n| !n.ends_with('/') && !hidden(n)).collect()
}

/// The pictures in the archive, in reading order.
fn pages<R: Read + Seek>(zip: &ZipArchive<R>) -> Vec<String> {
    let mut out = names(zip);
    out.retain(|n| n.rsplit_once('.').is_some_and(|(_, ext)| PAGES.iter().any(|p| p.eq_ignore_ascii_case(ext))));
    out.sort_by(|a, b| natural(a, b));
    out
}

fn info_file<R: Read + Seek>(zip: &ZipArchive<R>) -> Option<String> {
    names(zip)
        .into_iter()
        .filter(|n| n.rsplit('/').next().is_some_and(|f| f.eq_ignore_ascii_case("comicinfo.xml")))
        .min_by_key(|n| n.matches('/').count())
}

fn read<R: Read + Seek>(zip: &mut ZipArchive<R>, name: &str) -> Option<Vec<u8>> {
    super::unzip(zip.by_name(name).ok()?).map_err(|e| tracing::warn!("{name}: {e}")).ok()
}

/// How big a page is, from as little of its start as says so.
fn size<R: Read + Seek>(zip: &mut ZipArchive<R>, name: &str) -> Option<(u32, u32)> {
    let mut file = zip.by_name(name).ok()?;
    let mut head = Vec::new();

    for more in [16 << 10, 240 << 10, 1 << 20] {
        let read = file.by_ref().take(more).read_to_end(&mut head).ok()?;

        if let Some(size) = dimensions(&head) {
            return Some(size);
        }

        if (read as u64) < more {
            break;
        }
    }

    None
}

/// Whether pages this big were drawn to be scrolled through. Webtoons are one tall picture an
/// episode, cut into pieces as wide as each other: at panels or wherever, or by WEBTOON into
/// 800x1280 ones. `webtoon` is whether it's called one, which printed volumes can be too.
fn is_strip(webtoon: bool, sizes: &[(u32, u32)]) -> bool {
    let most = |test: &dyn Fn(u32, u32) -> bool| sizes.iter().filter(|&&(w, h)| test(w, h)).count() * 2 > sizes.len();
    let tall = sizes.iter().filter(|&&(w, h)| u64::from(w) * 100 < u64::from(h) * 45).count();

    if tall * 3 > sizes.len() || most(&|w, h| (w, h) == (800, 1280)) {
        return true;
    }

    if webtoon {
        return !most(&|w, h| w > 1200 && (55..85).contains(&(u64::from(w) * 100 / u64::from(h))));
    }

    let Some(&(width, _)) = sizes.get(sizes.len() / 2) else { return false };
    let mut heights: Vec<u32> = sizes.iter().filter(|s| s.0 == width).map(|s| s.1).collect();
    heights.sort_unstable();
    let at = |tenths: usize| f64::from(heights[(heights.len() - 1) * tenths / 10]);
    heights.len() >= 6 && heights.len() * 4 > sizes.len() * 3 && at(9) > at(1) * 1.5
}

pub(crate) fn dimensions(head: &[u8]) -> Option<(u32, u32)> {
    let number = |at: usize| Some(u32::from_be_bytes(head.get(at..at + 4)?.try_into().ok()?));

    // AVIF keeps each picture's size in an `ispe` box, a grid's tiles as well as the whole of it.
    if head.get(4..8) == Some(b"ftyp") {
        let boxes = head.windows(4).enumerate().filter(|(_, w)| *w == b"ispe").map(|(i, _)| i);
        return boxes
            .filter_map(|i| number(i + 8).zip(number(i + 12)))
            .filter(|&(w, h)| w > 0 && h > 0)
            .max_by_key(|&(w, h)| u64::from(w) * u64::from(h));
    }

    ImageReader::new(Cursor::new(head))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
        .filter(|&(w, h)| w > 0 && h > 0)
}

/// Names compared as people read them: "page 2" before "page 10", whatever the case.
fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());

    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let number = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut digits = String::new();

                    while let Some(c) = it.next_if(char::is_ascii_digit) {
                        digits.push(c);
                    }

                    digits.trim_start_matches('0').to_string()
                };

                let (x, y) = (number(&mut a), number(&mut b));
                let order = x.len().cmp(&y.len()).then_with(|| x.cmp(&y));

                if order != Ordering::Equal {
                    return order;
                }
            },
            (Some(x), Some(y)) => {
                // Folders sort by their whole names, so "Ch 1/" comes before "Ch 1.5/".
                let key = |c: char| (c != '/', c.to_lowercase().next());
                let order = key(x).cmp(&key(y));

                if order != Ordering::Equal {
                    return order;
                }

                a.next();
                b.next();
            },
        }
    }
}

/// A chapter for each folder the pages are in, when they're in more than one.
fn folders(pages: &[String]) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    let mut last = None;

    for (i, p) in pages.iter().enumerate() {
        let here = p.rsplit_once('/').map(|(dir, _)| dir);

        if last != Some(here) {
            let title = here.and_then(|d| d.rsplit('/').next()).map(tidy).unwrap_or_default();
            out.push((title, i));
            last = Some(here);
        }
    }

    // Pages beside the folders are a cover and the like, before the first chapter.
    out.retain(|(title, _)| !title.is_empty());
    if out.len() < 2 { Vec::new() } else { out }
}

/// Chapters from the pages' own names, as in "Series - c015 (v03) - p001.jpg", when most say.
fn numbered(pages: &[String]) -> Vec<(String, usize)> {
    static CHAPTER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?:^|[\s_\-(\[])c(?:h(?:ap(?:ter)?)?)?[\s._]*0*(\d{1,4}(?:\.\d{1,2})?)(?:[^\d.]|$)").unwrap()
    });

    let mut out: Vec<(String, usize)> = Vec::new();
    let mut said = 0;

    for (i, p) in pages.iter().enumerate() {
        let name = p.rsplit('/').next().unwrap_or(p);
        let name = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
        let Some(c) = CHAPTER.captures(name) else { continue };
        let title = format!("Chapter {}", &c[1]);
        said += 1;

        if out.last().is_none_or(|(t, _)| *t != title) {
            out.push((title, i));
        }
    }

    if out.len() < 2 || said * 10 < pages.len() * 8 { Vec::new() } else { out }
}

/// A file or folder's name without what releases put around it: "Saga_007 (2012) [Digital]".
fn tidy(name: &str) -> String {
    static TAGS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[[^\]]*\]|\{[^}]*\}|\([^)]*\)").unwrap());

    let name = name.replace('_', " ");
    let bare = TAGS.replace_all(&name, " ");
    let bare = bare.split_whitespace().collect::<Vec<_>>().join(" ");
    let bare = bare.trim_matches(|c: char| c.is_whitespace() || matches!(c, '-' | '–' | ',' | '.'));
    if bare.is_empty() { name.trim().to_string() } else { bare.to_string() }
}

/// The language a release says it's in, as in "Dungeon Meshi v03 (2017) [EN].cbz".
fn spoken(name: &str) -> Option<&'static str> {
    static TAGS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\[({]\s*([^\])}]+?)\s*[\])}]").unwrap());
    const LANGUAGES: [(&str, &[&str]); 21] = [
        ("en", &["en", "eng", "english"]),
        ("ja", &["ja", "jp", "jpn", "japanese"]),
        ("ko", &["ko", "kr", "kor", "korean"]),
        ("zh", &["zh", "cn", "chi", "chs", "cht", "chinese"]),
        ("es", &["es", "esp", "spa", "spanish", "español"]),
        ("fr", &["fr", "fre", "fra", "french", "français"]),
        ("de", &["de", "ger", "deu", "german", "deutsch"]),
        ("it", &["it", "ita", "italian", "italiano"]),
        ("pt", &["pt", "por", "pt-br", "portuguese", "português"]),
        ("ru", &["ru", "rus", "russian"]),
        ("pl", &["pl", "pol", "polish"]),
        ("nl", &["nl", "dut", "nld", "dutch"]),
        ("tr", &["tr", "tur", "turkish"]),
        ("vi", &["vi", "vie", "vietnamese"]),
        ("id", &["id", "ind", "indonesian"]),
        ("th", &["th", "tha", "thai"]),
        ("ar", &["ar", "ara", "arabic"]),
        ("uk", &["uk", "ukr", "ukrainian"]),
        ("cs", &["cs", "cze", "ces", "czech"]),
        ("hu", &["hu", "hun", "hungarian", "magyar"]),
        ("sv", &["sv", "swe", "swedish"]),
    ];

    TAGS.captures_iter(name).find_map(|c| {
        let tag = c[1].to_lowercase();
        LANGUAGES.iter().find(|(_, names)| names.contains(&tag.as_str())).map(|(code, _)| *code)
    })
}

/// Which of its series a name says a comic is.
struct Numbered {
    series: String,
    /// How it says so: "Vol.", "Ch.", or "#".
    kind: &'static str,
    n: f64,
    /// The last one in it, when it's several in one.
    to: Option<f64>,
}

impl Numbered {
    fn title(&self, series: &str) -> String {
        let to = self.to.map(|to| format!("–{to}")).unwrap_or_default();
        format!("{}{to}", numbered_title(series, self.kind, self.n))
    }
}

fn number(name: &str) -> Option<Numbered> {
    static MARKED: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
        [
            ("Ch.", r"ch(?:apter|ap)?\.?\s*|\bc"),
            ("Vol.", r"vol(?:ume)?\.?\s*|\bbook\s+|\bv"),
            ("#", r"issue\s*#?|\bno\.\s*"),
        ]
        .map(|(kind, words)| {
            let re = format!(r"(?i)^(?P<series>.*?)[\s,:;.\-–—]*\b(?:{words})(?P<n>\d{{1,4}}(?:\.\d{{1,2}})?)(?:\s*[-–]\s*(?P<to>\d{{1,4}}))?(?:[^\d]|$)");
            (kind, Regex::new(&re).unwrap())
        })
        .into()
    });
    static BARE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?P<series>.*?)(?:^|[\s,:;.\-–—]+|\s*#\s*)(?P<n>\d{1,4}(?:\.\d{1,2})?)(?:\s*[-–]\s*(?P<to>\d{1,4})|\s+of\s+\d+)?$").unwrap()
    });
    static HASH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^(?P<series>.*?)[\s,:;.\-–—]*#\s*(?P<n>\d{1,4}(?:\.\d{1,2})?)(?:\s*[-–]\s*(?P<to>\d{1,4}))?(?:[^\d]|$)",
        )
        .unwrap()
    });

    let mut found = MARKED.iter().find_map(|(kind, re)| Some((*kind, re.captures(name)?)));

    if found.is_none() {
        found = HASH.captures(name).or_else(|| BARE.captures(name)).map(|c| ("#", c));
    }

    let (kind, c) = found?;
    let n: f64 = c["n"].parse().ok()?;

    // "Akira 1984" is a title and its year.
    if kind == "#" && (1900.0..2100.0).contains(&n) {
        return None;
    }

    // "Series v03 c015": the volume goes with the series.
    let series = MARKED
        .iter()
        .find_map(|(_, re)| re.captures(&c["series"]))
        .map_or_else(|| c["series"].to_string(), |c| c["series"].to_string());
    let to = c.name("to").and_then(|to| to.as_str().parse().ok()).filter(|to| *to > n);
    Some(Numbered { series: series.trim().to_string(), kind, n, to })
}

fn numbered_title(series: &str, kind: &str, n: f64) -> String {
    if kind == "#" { format!("{series} #{n}") } else { format!("{series}, {kind} {n}") }
}

/// Fills in what ComicInfo.xml left out from the file's name, or its folder's where that's only a
/// number: "Saga 007 (2012).cbz", "Dungeon Meshi/v03.cbz".
fn name_it(meta: &mut Meta, path: &Path) {
    let part = |p: Option<&std::ffi::OsStr>| p.map(|s| tidy(&s.to_string_lossy())).unwrap_or_default();
    if meta.language.is_none() {
        let names = [path.file_stem(), path.parent().and_then(Path::file_name)];
        meta.language = names.into_iter().flatten().find_map(|n| spoken(&n.to_string_lossy())).map(str::to_string);
    }

    let stem = part(path.file_stem());
    let folder = part(path.parent().and_then(Path::file_name));

    let guess = number(&stem).map(|g| if g.series.is_empty() { Numbered { series: folder, ..g } } else { g });
    let guess = guess.filter(|g| !g.series.is_empty());

    if let Some(series) = &meta.series {
        if meta.title.is_empty() {
            meta.title = guess.as_ref().map_or_else(|| series.clone(), |g| g.title(series));
        }

        meta.series_index = meta.series_index.or(guess.map(|g| g.n));

        return;
    }

    if let Some(guess) = guess {
        if meta.title.is_empty() {
            meta.title = guess.title(&guess.series);
        }

        meta.series_index = meta.series_index.or(Some(guess.n));
        meta.series = Some(guess.series);
    } else if meta.title.is_empty() {
        meta.title = stem;
    }
}

fn info(xml: &str) -> Info {
    let mut r = Reader::from_str(xml);
    let c = r.config_mut();
    c.check_end_names = false;
    c.allow_unmatched_ends = true;
    c.allow_dangling_amp = true;

    let mut out = Info::default();
    let mut text = String::new();
    let mut fields: Vec<(String, String)> = Vec::new();

    loop {
        match r.read_event() {
            Ok(Event::Eof) | Err(_) => break,
            Ok(Event::Start(e) | Event::Empty(e)) => {
                if e.local_name().as_ref().eq_ignore_ascii_case(b"page") {
                    out.pages.extend(page_info(&e));
                }

                text.clear();
            },
            Ok(Event::Text(t)) => text.push_str(&t.decode().unwrap_or_default()),
            Ok(Event::CData(t)) => text.push_str(&t.decode().unwrap_or_default()),
            Ok(Event::GeneralRef(g)) => text.push_str(&entity(&g.decode().unwrap_or_default()).unwrap_or_default()),
            Ok(Event::End(e)) => {
                let value = text.trim().to_string();
                text.clear();

                if !value.is_empty() {
                    fields.push((String::from_utf8_lossy(e.local_name().as_ref()).to_ascii_lowercase(), value));
                }
            },
            _ => {},
        }
    }

    let get = |name: &str| fields.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone());
    let list = |name: &str| -> Vec<String> {
        let value = get(name).unwrap_or_default();
        value.split([',', ';']).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect()
    };
    let m = &mut out.meta;

    m.title = get("title").unwrap_or_default();
    m.series = get("series");
    let issue: Option<f64> = get("number").and_then(|n| n.parse().ok());
    // Western comics put the year their run began here; manga, which volume it is.
    let volume = get("volume").and_then(|v| v.parse::<f64>().ok()).filter(|v| (0.0..1000.0).contains(v));
    m.series_index = issue.or(volume);

    if m.title.is_empty()
        && let Some(series) = &m.series
        && let Some(n) = m.series_index
    {
        m.title = numbered_title(series, if issue.is_some() { "#" } else { "Vol." }, n);
    }

    for role in ["writer", "penciller", "inker", "coverartist"] {
        for name in list(role) {
            if !m.authors.iter().any(|a| a.eq_ignore_ascii_case(&name)) {
                m.authors.push(name);
            }
        }

        // Whoever made it, not everyone who worked on it.
        if role == "penciller" && !m.authors.is_empty() {
            break;
        }
    }

    m.description = get("summary");
    m.publisher = get("publisher").or_else(|| get("imprint"));
    m.language = get("languageiso");
    m.isbn = get("gtin").and_then(|g| super::epub::isbn(&g));
    m.genres = list("genre");

    m.published = get("year").filter(|y| y.len() == 4 && y.bytes().all(|b| b.is_ascii_digit())).map(|y| {
        let part = |name: &str, max: u8| get(name).and_then(|v| v.parse::<u8>().ok()).filter(|n| (1..=max).contains(n));

        match (part("month", 12), part("day", 31)) {
            (Some(month), Some(day)) => format!("{y}-{month:02}-{day:02}"),
            (Some(month), None) => format!("{y}-{month:02}"),
            _ => y,
        }
    });

    out.webtoon = m.language.as_deref().is_some_and(|l| l.to_ascii_lowercase().starts_with("ko"))
        || ["format", "genre", "tags"].iter().flat_map(|name| list(name)).any(|tag| {
            let tag = tag.to_ascii_lowercase().replace('-', " ");
            ["webtoon", "manhwa", "long strip"].iter().any(|word| tag.contains(word))
        });
    out
}

fn page_info(e: &BytesStart) -> Option<PageInfo> {
    let dimension = |name: &str| attr(e, name).and_then(|v| v.trim().parse::<u32>().ok()).filter(|v| *v > 0);

    Some(PageInfo {
        image: attr(e, "image")?.trim().parse().ok()?,
        kind: attr(e, "type"),
        bookmark: attr(e, "bookmark").map(|b| b.trim().to_string()).filter(|b| !b.is_empty()),
        size: dimension("imagewidth").zip(dimension("imageheight")),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::Write;

    use image::ImageFormat;
    use zip::write::SimpleFileOptions;

    use super::*;

    pub(crate) fn picture(w: u32, h: u32, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 7) as u8, (y * 5) as u8, (x ^ y) as u8]))
            .write_to(&mut out, format)
            .unwrap();
        out.into_inner()
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        picture(w, h, ImageFormat::Png)
    }

    pub(crate) fn cbz(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));

        for (name, data) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }

        zip.finish().unwrap().into_inner()
    }

    fn read_as(path: &str, files: &[(&str, Vec<u8>)]) -> anyhow::Result<Comic> {
        comic(ZipArchive::new(Cursor::new(cbz(files))).unwrap(), Path::new(path), true)
    }

    fn chapters(c: &Comic) -> Vec<(&str, u64)> {
        c.document.chapters.iter().map(|c| (c.title.as_str(), c.at)).collect()
    }

    #[test]
    fn sorts_like_people_do() {
        let mut names = ["p10.jpg", "p2.jpg", "P1.jpg", "p02b.jpg", "cover.jpg"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["cover.jpg", "P1.jpg", "p2.jpg", "p02b.jpg", "p10.jpg"]);
        assert_eq!(natural("Vol 1/Ch 9/01.png", "Vol 1/Ch 10/01.png"), Ordering::Less);
        assert_eq!(natural("Ch 1/09.png", "Ch 1.5/01.png"), Ordering::Less);
    }

    #[test]
    fn reads_pages_in_order_with_their_sizes() {
        let c = read_as(
            "/x/Akira.cbz",
            &[
                ("010.webp", picture(40, 30, ImageFormat::WebP)),
                ("002.jpg", picture(600, 900, ImageFormat::Jpeg)),
                ("__MACOSX/._002.png", vec![0; 10]),
                (".hidden.png", png(1, 1)),
                ("notes.txt", b"scanned by someone".to_vec()),
                ("001.PNG", png(20, 30)),
            ],
        )
        .unwrap();

        let pages: Vec<_> = c.document.blocks.iter().map(|b| (b.at, b.src.as_deref().unwrap(), b.w, b.h)).collect();
        assert_eq!(
            pages,
            [
                (0, "001.PNG", Some(20), Some(30)),
                (1, "002.jpg", Some(600), Some(900)),
                (2, "010.webp", Some(40), Some(30))
            ]
        );
        assert_eq!(c.document.length, 3);
        assert_eq!(c.meta.cover.as_deref(), Some("001.PNG"));
        assert_eq!(c.meta.title, "Akira");
        assert!(c.document.chapters.is_empty() && !c.document.strip);
    }

    #[test]
    fn measures_pages_from_their_start() {
        for format in [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::WebP, ImageFormat::Gif] {
            let data = picture(1200, 1800, format);
            assert_eq!(dimensions(&data[..data.len().min(16 << 10)]), Some((1200, 1800)), "{format:?}");
        }

        let mut avif = b"\0\0\0\x1cftypavif\0\0\0\0".to_vec();
        for (w, h) in [(512u32, 512u32), (1400, 2000)] {
            avif.extend(b"\0\0\0\x14ispe\0\0\0\0");
            avif.extend(w.to_be_bytes());
            avif.extend(h.to_be_bytes());
        }
        assert_eq!(dimensions(&avif), Some((1400, 2000)));
        assert_eq!(dimensions(b"not a picture"), None);
    }

    #[test]
    fn malformed_zero_height_avif_is_ignored() {
        let mut avif = b"\0\0\0\x1cftypavif\0\0\0\0".to_vec();
        avif.extend(b"\0\0\0\x14ispe\0\0\0\0");
        avif.extend(1400u32.to_be_bytes());
        avif.extend(0u32.to_be_bytes());
        assert_eq!(dimensions(&avif), None);

        let xml = b"<ComicInfo><Genre>Webtoon</Genre></ComicInfo>".to_vec();
        let c = read_as("/x/Strip.cbz", &[("ComicInfo.xml", xml), ("01.avif", avif)]).unwrap();
        assert_eq!((c.document.blocks[0].w, c.document.blocks[0].h), (None, None));
        assert!(c.document.strip);
    }

    #[test]
    fn folders_are_chapters() {
        let c = read_as(
            "/x/a.cbz",
            &[
                ("Vol 1/cover.png", png(1, 1)),
                ("Vol 1/Chapter_10/01.png", png(1, 1)),
                ("Vol 1/Chapter_9/02.png", png(1, 1)),
                ("Vol 1/Chapter_9/01.png", png(1, 1)),
            ],
        )
        .unwrap();
        assert_eq!(chapters(&c), [("Chapter 9", 0), ("Chapter 10", 2), ("Vol 1", 3)]);

        let c = read_as("/x/a.cbz", &[("Pages/01.png", png(1, 1)), ("Pages/02.png", png(1, 1))]).unwrap();
        assert!(c.document.chapters.is_empty());
    }

    #[test]
    fn page_names_say_which_chapter() {
        let page = |c: &str, p: usize| format!("Dungeon Meshi - c{c} (v03) - p{p:03} [dig].jpg");
        let names: Vec<String> = [("015", 0), ("015", 1), ("016", 2), ("016.5", 3)].map(|(c, p)| page(c, p)).into();
        assert_eq!(numbered(&names), [("Chapter 15".into(), 0), ("Chapter 16".into(), 2), ("Chapter 16.5".into(), 3)]);
        let scans: Vec<String> = (0..9).map(|i| format!("scan{i}.jpg")).collect();
        assert!(numbered(&scans).is_empty());
    }

    #[test]
    fn comic_info_says_the_rest() {
        let xml = r#"<?xml version="1.0"?>
<ComicInfo xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
  <Series>Lanterns &amp; Rain</Series>
  <Volume>3</Volume>
  <Summary>Down &lt;deeper&gt;.</Summary>
  <Year>2016</Year><Month>8</Month>
  <Writer>Ada Vale</Writer>
  <Penciller>Ada Vale, Someone Else</Penciller>
  <Inker>A Third</Inker>
  <Publisher>Harbour</Publisher>
  <Genre>Fantasy, Comedy</Genre>
  <LanguageISO>en</LanguageISO>
  <Manga>YesAndRightToLeft</Manga>
  <Pages>
    <Page Image="0" ImageWidth="9" ImageHeight="9" />
    <Page Image="1" Type="FrontCover" Bookmark="Chapter 15: Red Dragon" />
    <Page Image="7" Bookmark="Not there" />
  </Pages>
</ComicInfo>"#;

        let files = [("ComicInfo.xml", xml.as_bytes().to_vec()), ("a.png", png(2, 3)), ("b.png", png(6, 4))];
        let c = read_as("/x/whatever 9.cbz", &files).unwrap();

        assert_eq!(c.meta.title, "Lanterns & Rain, Vol. 3");
        assert_eq!((c.meta.series.as_deref(), c.meta.series_index), (Some("Lanterns & Rain"), Some(3.0)));
        assert_eq!(c.meta.authors, ["Ada Vale", "Someone Else"]);
        assert_eq!(c.meta.description.as_deref(), Some("Down <deeper>."));
        assert_eq!(c.meta.published.as_deref(), Some("2016-08"));
        assert_eq!(c.meta.genres, ["Fantasy", "Comedy"]);
        assert_eq!(c.meta.cover.as_deref(), Some("b.png"));
        assert_eq!((c.document.blocks[0].w, c.document.blocks[0].h), (Some(2), Some(3)));
        assert_eq!(chapters(&c), [("Chapter 15: Red Dragon", 1)]);
    }

    #[test]
    fn webtoons_are_strips() {
        assert!(is_strip(false, &[(1000, 1500), (800, 9000), (800, 9000)]));
        assert!(is_strip(false, &[(800, 1280), (800, 1280), (800, 1280), (800, 410)]));
        assert!(is_strip(false, &[900, 1250, 700, 1500, 1100, 1600, 800].map(|h| (720, h))));
        assert!(!is_strip(false, &[(1000, 1500), (1000, 1500), (1000, 1500), (800, 9000)]));
        assert!(!is_strip(false, &[1500, 1490, 1510, 1500, 1495, 1500, 1500].map(|h| (1000, h))));
        assert!(!is_strip(false, &[(1000, 1500); 2]) && !is_strip(false, &[]));

        // Called one, but in pages as it was printed.
        assert!(is_strip(true, &[(720, 1000); 9]) && is_strip(true, &[]));
        assert!(!is_strip(true, &[(1400, 2000); 9]));

        let called = |fields: &str| info(&format!("<ComicInfo>{fields}</ComicInfo>")).webtoon;
        assert!(called("<Genre>Action, Webtoon</Genre>") && called("<Tags>Long-Strip; Magic</Tags>"));
        assert!(called("<Genre>Manhwa</Genre>") && called("<LanguageISO>ko</LanguageISO>"));
        assert!(!called("<Genre>Fantasy</Genre><LanguageISO>ja</LanguageISO><Manga>YesAndRightToLeft</Manga>"));
    }

    #[test]
    fn western_volumes_are_years() {
        let i = info("<ComicInfo><Series>Saga</Series><Volume>2012</Volume><Number>7</Number></ComicInfo>");
        assert_eq!((i.meta.title.as_str(), i.meta.series_index), ("Saga #7", Some(7.0)));
        let i = info("<ComicInfo><Series>Saga</Series><Volume>2012</Volume></ComicInfo>");
        assert_eq!((i.meta.title.as_str(), i.meta.series_index), ("", None));
    }

    #[test]
    fn names_say_the_series_and_number() {
        let named = |path: &str| {
            let mut m = Meta::default();
            name_it(&mut m, Path::new(path));
            (m.title, m.series, m.series_index)
        };
        let is = |title: &str, series: &str, n: f64| (title.to_string(), Some(series.to_string()), Some(n));

        assert_eq!(named("/x/Saga_007 (2012) (Digital) (Group).cbz"), is("Saga #7", "Saga", 7.0));
        assert_eq!(named("/x/Saga #7.cbz"), is("Saga #7", "Saga", 7.0));
        assert_eq!(named("/x/Bone 03 of 12.cbz"), is("Bone #3", "Bone", 3.0));
        assert_eq!(
            named("/x/Dungeon Meshi v03 (2017) [Digital].cbz"),
            is("Dungeon Meshi, Vol. 3", "Dungeon Meshi", 3.0)
        );
        assert_eq!(named("/x/Dr. Stone - Volume 4.cbz"), is("Dr. Stone, Vol. 4", "Dr. Stone", 4.0));
        assert_eq!(named("/x/Dungeon Meshi v03 c015.cbz"), is("Dungeon Meshi, Ch. 15", "Dungeon Meshi", 15.0));
        assert_eq!(named("/x/Dungeon Meshi [EN]/v03.cbz"), is("Dungeon Meshi, Vol. 3", "Dungeon Meshi", 3.0));
        assert_eq!(named("/x/Dungeon Meshi/Chapter 12.5.cbz"), is("Dungeon Meshi, Ch. 12.5", "Dungeon Meshi", 12.5));
        assert_eq!(named("/x/Dungeon Meshi/012.cbz"), is("Dungeon Meshi #12", "Dungeon Meshi", 12.0));
        assert_eq!(named("/x/Tide Girl ch. 1-12.cbz"), is("Tide Girl, Ch. 1–12", "Tide Girl", 1.0));
        assert_eq!(named("/x/Saga 001-006 (2013).cbz"), is("Saga #1–6", "Saga", 1.0));
        assert_eq!(named("/x/Akira.cbz"), ("Akira".into(), None, None));
        assert_eq!(named("/x/Metropolis 1949.cbz"), ("Metropolis 1949".into(), None, None));

        let language = |path: &str| {
            let mut m = Meta::default();
            name_it(&mut m, Path::new(path));
            m.language
        };
        assert_eq!(language("/x/Dungeon Meshi v03 (2017) [Digital] [EN].cbz").as_deref(), Some("en"));
        assert_eq!(language("/x/Dungeon Meshi (Japanese)/v03.cbz").as_deref(), Some("ja"));
        assert_eq!(language("/x/It Girl v01 (2017) (Group).cbz"), None);

        let mut m = Meta { series: Some("Saga".into()), ..Meta::default() };
        name_it(&mut m, Path::new("/x/saga-v02.cbz"));
        assert_eq!((m.title.as_str(), m.series_index), ("Saga, Vol. 2", Some(2.0)));
    }

    #[test]
    fn says_why_an_archive_cannot_be_read() {
        assert!(
            read_as("/x/a.cbz", &[("readme.txt", b"hi".to_vec())]).err().unwrap().to_string().contains("no pictures")
        );

        let path = std::env::temp_dir().join(format!("cobia-comic-{}.cbr", uuid::Uuid::new_v4()));
        std::fs::write(&path, b"Rar!\x1a\x07\x01\0").unwrap();
        let rar = open(&path, false).err().unwrap().to_string();
        std::fs::write(&path, cbz(&[("1.png", png(2, 3))])).unwrap();
        let zip = open(&path, true).unwrap();
        let pages = (page(&path, "1.png").is_some(), page(&path, "2.png").is_some());
        std::fs::remove_file(&path).unwrap();
        assert!(rar.contains("RAR"), "{rar}");
        assert_eq!(zip.document.length, 1);
        assert_eq!(pages, (true, false));
    }
}
