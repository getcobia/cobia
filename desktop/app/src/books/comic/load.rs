// SPDX-License-Identifier: AGPL-3.0-or-later

//! Gets a comic's pages and draws them at the size they're shown: the GPU only blends neighbouring
//! pixels, which breaks up a scan's fine lines and tones when it's shown much smaller.

use std::io::Cursor;
use std::sync::Arc;

use iced_widget::image::Handle;
use image::DynamicImage;
use image::imageops::FilterType;

use crate::api::Api;

/// The largest page fetched, and the most memory one may take to decode.
const LIMIT: usize = 96 << 20;
const DECODED: u64 = 768 << 20;

#[derive(Debug, Clone)]
pub struct Loaded {
    pub handle: Handle,
    pub bytes: Arc<Vec<u8>>,
    /// The page as it is in the file, while `handle` is it unscaled and it's yet to be drawn at
    /// the size it's shown: that takes much longer than decoding it.
    pub rough: Option<Arc<DynamicImage>>,
    /// How many pixels wide `handle` is.
    pub width: u32,
    /// How big the page is in the file.
    pub full: (u32, u32),
}

/// What there is of a page already.
#[derive(Debug, Clone, Default)]
pub struct Had {
    pub bytes: Option<Arc<Vec<u8>>>,
    pub rough: Option<Arc<DynamicImage>>,
}

/// The page at `path`, to show `width` pixels wide: as it is at first, then once more from what
/// that `had`, drawn at that size.
pub async fn page(api: &Api, path: &str, width: u32, had: Had) -> Result<Loaded, ()> {
    if let Some(bytes) = had.bytes {
        return match had.rough {
            Some(rough) => scale(rough, bytes, width).await.ok_or(()),
            None => decode(bytes, width).await.ok_or(()),
        };
    }
    if let Some(bytes) = fetch(api, path).await
        && let Some(loaded) = decode(bytes, width).await
    {
        return Ok(loaded);
    }
    // A format the app can't decode (AVIF): the server can, and makes a JPEG of it.
    let bytes = fetch(api, &format!("{path}?size=2048")).await.ok_or(())?;
    decode(bytes, width).await.ok_or(())
}

/// The page at `path` made small by the server.
pub async fn thumb(api: &Api, path: &str, width: u32) -> Option<Handle> {
    decode(fetch(api, &format!("{path}?size={width}")).await?, u32::MAX).await.map(|loaded| loaded.handle)
}

async fn fetch(api: &Api, path: &str) -> Option<Arc<Vec<u8>>> {
    let mut response = api.media(path).ok()?.send().await.ok()?.error_for_status().ok()?;
    let mut bytes = Vec::with_capacity(response.content_length().unwrap_or(0).min(LIMIT as u64) as usize);
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > LIMIT {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    Some(Arc::new(bytes))
}

fn handle(picture: DynamicImage) -> Handle {
    let rgba = picture.into_rgba8();
    Handle::from_rgba(rgba.width(), rgba.height(), rgba.into_raw())
}

async fn decode(bytes: Arc<Vec<u8>>, width: u32) -> Option<Loaded> {
    tokio::task::spawn_blocking(move || {
        let mut reader = image::ImageReader::new(Cursor::new(bytes.as_slice())).with_guessed_format().ok()?;
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(DECODED);
        reader.limits(limits);
        let picture = reader.decode().ok()?;
        let full = (picture.width(), picture.height());
        let rough = (width < full.0).then(|| Arc::new(picture.clone()));
        Some(Loaded { handle: handle(picture), bytes, rough, width: full.0, full })
    })
    .await
    .ok()
    .flatten()
}

async fn scale(rough: Arc<DynamicImage>, bytes: Arc<Vec<u8>>, width: u32) -> Option<Loaded> {
    tokio::task::spawn_blocking(move || {
        let full = (rough.width(), rough.height());
        let width = width.clamp(1, full.0);
        let height = (u64::from(full.1) * u64::from(width) / u64::from(full.0)).max(1) as u32;
        let picture = rough.resize_exact(width, height, FilterType::CatmullRom);
        Loaded { handle: handle(picture), bytes, rough: None, width, full }
    })
    .await
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_come_as_they_are_then_at_the_size_shown() {
        let mut bytes = Cursor::new(Vec::new());
        image::GrayImage::new(300, 450).write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        let bytes = Arc::new(bytes.into_inner());
        let size = |loaded: &Loaded| match loaded.handle {
            Handle::Rgba { width, height, .. } => (width, height),
            _ => panic!("not decoded"),
        };
        let whole = crate::test_support::run(decode(bytes.clone(), 900)).unwrap();
        assert!(size(&whole) == (300, 450) && whole.rough.is_none());

        let first = crate::test_support::run(decode(bytes.clone(), 100)).unwrap();
        assert_eq!((size(&first), first.width, first.full), ((300, 450), 300, (300, 450)));
        let then = crate::test_support::run(scale(first.rough.unwrap(), bytes, 100)).unwrap();
        assert_eq!((size(&then), then.width, then.full), ((100, 150), 100, (300, 450)));
        assert!(then.rough.is_none());
        assert!(crate::test_support::run(decode(Arc::new(b"not a picture".to_vec()), 100)).is_none());
    }
}
