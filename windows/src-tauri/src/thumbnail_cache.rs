//! Bounded in-memory thumbnail cache mirroring macOS `ThumbnailCache.swift`.
//!
//! Decodes image records on demand to <= 420px PNG data URLs so the History Panel
//! does not serialize full-resolution PNG payloads across IPC on every update.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use uuid::Uuid;

use crate::platform::format_helpers::decode_thumbnail_png;

pub const MAXIMUM_THUMBNAIL_PIXEL_SIZE: u32 = 420;
const MAX_CACHED_THUMBNAILS: usize = 128;

pub struct ThumbnailCache {
    inner: Mutex<CacheInner>,
}

struct CacheInner {
    entries: HashMap<Uuid, String>,
    order: VecDeque<Uuid>,
}

impl Default for ThumbnailCache {
    fn default() -> Self {
        Self::new()
    }
}

impl ThumbnailCache {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(CacheInner {
                entries: HashMap::new(),
                order: VecDeque::new(),
            }),
        }
    }

    pub fn get(&self, id: &Uuid) -> Option<String> {
        let guard = self.inner.lock().ok()?;
        guard.entries.get(id).cloned()
    }

    pub fn get_or_decode(&self, id: Uuid, image_bytes: &[u8]) -> Option<String> {
        if let Some(cached) = self.get(&id) {
            return Some(cached);
        }

        let png_bytes = decode_thumbnail_png(image_bytes, MAXIMUM_THUMBNAIL_PIXEL_SIZE)?;
        let data_url = format!(
            "data:image/png;base64,{}",
            BASE64_STANDARD.encode(&png_bytes)
        );

        if let Ok(mut guard) = self.inner.lock() {
            if !guard.entries.contains_key(&id) {
                while guard.order.len() >= MAX_CACHED_THUMBNAILS {
                    if let Some(oldest) = guard.order.pop_front() {
                        guard.entries.remove(&oldest);
                    }
                }
                guard.order.push_back(id);
                guard.entries.insert(id, data_url.clone());
            }
        }

        Some(data_url)
    }

    pub fn evict(&self, ids: &[Uuid]) {
        if let Ok(mut guard) = self.inner.lock() {
            for id in ids {
                if guard.entries.remove(id).is_some() {
                    guard.order.retain(|existing| existing != id);
                }
            }
        }
    }

    pub fn clear(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.entries.clear();
            guard.order.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, ImageBuffer, ImageFormat, Rgba};
    use std::io::Cursor;

    fn sample_png(width: u32, height: u32) -> Vec<u8> {
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_pixel(width, height, Rgba([10, 200, 100, 255]));
        let mut cursor = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(img)
            .write_to(&mut cursor, ImageFormat::Png)
            .unwrap();
        cursor.into_inner()
    }

    #[test]
    fn test_thumbnail_cache_resizes_and_evicts() {
        let cache = ThumbnailCache::new();
        let id = Uuid::new_v4();
        let png = sample_png(840, 420);

        let url = cache.get_or_decode(id, &png).expect("thumbnail");
        assert!(url.starts_with("data:image/png;base64,"));
        assert_eq!(cache.get(&id).as_deref(), Some(url.as_str()));

        // Verify resized dimensions <= 420
        let b64 = url.strip_prefix("data:image/png;base64,").unwrap();
        let decoded_bytes = BASE64_STANDARD.decode(b64).unwrap();
        let decoded = image::load_from_memory(&decoded_bytes).unwrap();
        assert_eq!(decoded.width(), 420);
        assert_eq!(decoded.height(), 210);

        cache.evict(&[id]);
        assert!(cache.get(&id).is_none());
    }
}
