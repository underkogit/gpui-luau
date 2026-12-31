//! Image decoding for the `Image` widget: PNG/JPEG/BMP via the `image`
//! crate, SVG rasterized with `resvg` (shapes only, no text/fonts).
//!
//! The loader is registered once on the egui context (see `app.rs`); egui
//! caches decoded images per uri, so decoding happens at most once per file.

use std::sync::Arc;

use eframe::egui::load::{ImageLoadResult, ImageLoader, ImagePoll, LoadError, SizeHint};
use eframe::egui::ColorImage;

/// Decode raw image bytes into a [`ColorImage`].
///
/// `size_hint` scales the raster target (SVG rasterizes at the natural
/// viewBox size times the scale factor; raster formats keep their texel size).
pub fn decode(bytes: &[u8], uri: &str, size_hint: &SizeHint) -> Option<Arc<ColorImage>> {
    let scale = match size_hint {
        SizeHint::Scale(s) => s.clone().into_inner(),
        _ => 1.0,
    };
    if uri.to_ascii_lowercase().ends_with(".svg") {
        let tree = resvg::usvg::Tree::from_data(bytes, &resvg::usvg::Options::default()).ok()?;
        let size = tree.size();
        let w = (size.width() * scale).ceil().max(1.0) as u32;
        let h = (size.height() * scale).ceil().max(1.0) as u32;
        let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
        let sx = w as f32 / size.width();
        let sy = h as f32 / size.height();
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::from_scale(sx, sy),
            &mut pixmap.as_mut(),
        );
        Some(Arc::new(ColorImage::from_rgba_unmultiplied(
            [w as usize, h as usize],
            pixmap.data(),
        )))
    } else {
        let img = image::load_from_memory(bytes).ok()?;
        let rgba = img.to_rgba8();
        Some(Arc::new(ColorImage::from_rgba_unmultiplied(
            [rgba.width() as usize, rgba.height() as usize],
            rgba.as_ref(),
        )))
    }
}

/// egui image loader for local files: any extension the decoders above know
/// (`.png`, `.jpg`, `.jpeg`, `.bmp`, `.svg`).
pub struct RawLoader;

impl ImageLoader for RawLoader {
    fn id(&self) -> &str {
        "luau_ui::RawLoader"
    }

    fn load(&self, ctx: &eframe::egui::Context, uri: &str, size_hint: SizeHint) -> ImageLoadResult {
        let path = uri.strip_prefix("file://").unwrap_or(uri);
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => return Err(LoadError::Loading(format!("read {path}: {e}"))),
        };
        match decode(&bytes, uri, &size_hint) {
            Some(image) => {
                // Wake the ui so the ready texture is picked up this frame.
                ctx.request_repaint();
                Ok(ImagePoll::Ready { image })
            }
            None => Err(LoadError::Loading(format!("decode {uri}"))),
        }
    }

    fn forget(&self, _uri: &str) {
        // Files on disk; egui's own cache handles invalidation on reload.
    }

    fn forget_all(&self) {}

    fn byte_size(&self) -> usize {
        0
    }
}
