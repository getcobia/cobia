// SPDX-License-Identifier: AGPL-3.0-or-later

//! Gets a comic's pages and draws them at the size they're shown: the GPU only blends neighbouring
//! pixels, which breaks up a scan's fine lines and tones when it's shown much smaller.

use std::io::Cursor;
use std::sync::Arc;

use iced_widget::image::Handle;
use image::imageops::FilterType;

use crate::api::Api;

/// The largest page fetched, and the most memory one may take to decode.
const LIMIT: usize = 96 << 20;
const DECODED: u64 = 768 << 20;

#[derive(Debug, Clone)]
pub struct Loaded {
    pub handle: Handle,
    pub bytes: Arc<Vec<u8>>,
    /// How many pixels wide `handle` is.
    pub width: u32,
    /// How big the page is in the file.
    pub full: (u32, u32),
}

/// The page at `path`, drawn `width` pixels wide (or as it is, when that's smaller), from `bytes`
/// if it's been fetched already.
pub async fn page(api: &Api, path: &str, width: u32, bytes: Option<Arc<Vec<u8>>>) -> Result<Loaded, ()> {
    if let Some(bytes) = bytes {
        return draw(bytes, width).await.ok_or(());
    }
    if let Some(bytes) = fetch(api, path).await
        && let Some(loaded) = draw(bytes, width).await
    {
        return Ok(loaded);
    }
    // A format the app can't decode (AVIF): the server can, and makes a JPEG of it.
    let bytes = fetch(api, &format!("{path}?size=2048")).await.ok_or(())?;
    draw(bytes, width).await.ok_or(())
}

/// The page at `path` made small by the server.
pub async fn thumb(api: &Api, path: &str, width: u32) -> Option<Handle> {
    let bytes = fetch(api, &format!("{path}?size={width}")).await?;
    draw(bytes, width.max(64) * 2).await.map(|loaded| loaded.handle)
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

async fn draw(bytes: Arc<Vec<u8>>, width: u32) -> Option<Loaded> {
    tokio::task::spawn_blocking(move || {
        let mut reader = image::ImageReader::new(Cursor::new(bytes.as_slice())).with_guessed_format().ok()?;
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(DECODED);
        reader.limits(limits);
        let mut picture = reader.decode().ok()?;
        let full = (picture.width(), picture.height());
        if width < full.0 {
            let height = (u64::from(full.1) * u64::from(width) / u64::from(full.0)).max(1) as u32;
            picture = picture.resize_exact(width, height, FilterType::CatmullRom);
        }
        let rgba = picture.into_rgba8();
        let width = rgba.width();
        Some(Loaded { handle: Handle::from_rgba(width, rgba.height(), rgba.into_raw()), bytes, width, full })
    })
    .await
    .ok()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_are_drawn_no_bigger_than_they_are() {
        let mut bytes = Cursor::new(Vec::new());
        image::GrayImage::new(300, 450).write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        let bytes = Arc::new(bytes.into_inner());
        for (asked, size) in [(100, (100, 150)), (900, (300, 450))] {
            let loaded = crate::test_support::run(draw(bytes.clone(), asked)).unwrap();
            let Handle::Rgba { width, height, .. } = loaded.handle else { panic!("not decoded") };
            assert_eq!(((width, height), loaded.width, loaded.full), (size, size.0, (300, 450)));
        }
        assert!(crate::test_support::run(draw(Arc::new(b"not a picture".to_vec()), 100)).is_none());
    }
}
