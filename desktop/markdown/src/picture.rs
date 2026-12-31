//! Pictures and drawings as textures, decoded off the main thread.

use crate::cache::Cache;
use crate::context::ImageSource;
use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageReader};
use resvg::{tiny_skia, usvg};
use std::cell::{Cell, RefCell};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, SystemTime};

/// A decoded picture.
#[derive(Debug, Clone)]
pub struct Picture {
    pub texture: gdk::Texture,
    /// Its own size in pixels; the texture may be smaller.
    pub width: u32,
    pub height: u32,
}

/// More would be a mistake or an attack.
const MAX_BYTES: u64 = 64 * 1024 * 1024;
const MAX_SIDE: u32 = 16_384;

/// The fonts of the system, found once, on the worker that needs them first.
static FONTS: LazyLock<usvg::FontdbResolver> = LazyLock::new(usvg::FontdbResolver::system);

fn svg_tree(svg: &[u8]) -> Result<usvg::Tree, String> {
    let options = usvg::Options { font_family: "Adwaita Sans".into(), ..Default::default() };
    let mut resolvers = usvg::Resolvers { font: &*FONTS, ..Default::default() };
    // A drawing from elsewhere must not read files of this computer.
    resolvers.image_href.resolve_string = Box::new(|_, _, _| None);
    usvg::Tree::from_data(svg, &options, &resolvers).map_err(|e| e.to_string())
}

struct Pixels {
    bytes: Vec<u8>,
    width: u32,
    height: u32,
    premultiplied: bool,
}

impl Pixels {
    fn texture(self) -> gdk::Texture {
        let format =
            if self.premultiplied { gdk::MemoryFormat::R8g8b8a8Premultiplied } else { gdk::MemoryFormat::R8g8b8a8 };
        let (w, h) = (self.width, self.height);
        let bytes = glib::Bytes::from_owned(self.bytes);
        gdk::MemoryTexture::new(w as i32, h as i32, format, &bytes, w as usize * 4).into()
    }
}

/// Draw at `scale`, less if it would be larger than `max` on a side.
fn draw(tree: &usvg::Tree, scale: f32, max: u32) -> Result<Pixels, String> {
    let size = tree.size();
    let scale = scale.min(max as f32 / size.width().max(size.height()));
    let side = |v: f32| ((v * scale).ceil() as u32).clamp(1, max);
    let (width, height) = (side(size.width()), side(size.height()));
    let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or("The drawing has no size")?;
    resvg::render(tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Ok(Pixels { bytes: pixmap.take(), width, height, premultiplied: true })
}

/// A drawing that is made again at any size, for a zoom that stays sharp.
#[derive(Clone)]
pub struct Drawing(Arc<usvg::Tree>);

impl Drawing {
    /// Slow: call it on a worker.
    pub fn parse(svg: &[u8]) -> Result<Self, String> {
        Ok(Self(Arc::new(svg_tree(svg)?)))
    }

    /// Read a file if it is a drawing; `None` for any other picture.
    pub fn read(path: &Path) -> Result<Option<Self>, String> {
        let failed = |e: std::io::Error| e.to_string();
        if std::fs::metadata(path).map_err(failed)?.len() > MAX_BYTES {
            return Ok(None);
        }
        let bytes = std::fs::read(path).map_err(failed)?;
        let known = image::guess_format(&bytes).is_ok();
        if known || !looks_like_svg(&bytes) { Ok(None) } else { Self::parse(&bytes).map(Some) }
    }

    /// Its own width and height.
    pub fn size(&self) -> (f64, f64) {
        let size = self.0.size();
        (size.width() as f64, size.height() as f64)
    }

    /// Draw a part of it: at `scale`, `width` x `height` pixels from the point
    /// `x`, `y`, which are pixels too. Slow as well.
    pub fn draw_part(&self, scale: f64, (x, y): (f64, f64), width: u32, height: u32) -> Result<gdk::Texture, String> {
        let (width, height) = (width.clamp(1, MAX_SIDE), height.clamp(1, MAX_SIDE));
        let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or("The drawing has no size")?;
        let place = tiny_skia::Transform::from_scale(scale as f32, scale as f32).post_translate(-x as f32, -y as f32);
        resvg::render(&self.0, place, &mut pixmap.as_mut());
        Ok(Pixels { bytes: pixmap.take(), width, height, premultiplied: true }.texture())
    }
}

/// Draw an SVG text at `scale`; also gives its own size.
pub(crate) fn draw_svg(svg: &str, scale: f64) -> Result<(gdk::Texture, f64, f64), String> {
    let tree = svg_tree(svg.as_bytes())?;
    let size = tree.size();
    Ok((draw(&tree, scale as f32, MAX_SIDE / 2)?.texture(), size.width() as f64, size.height() as f64))
}

fn looks_like_svg(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(1024)];
    bytes.starts_with(&[0x1f, 0x8b]) || String::from_utf8_lossy(head).contains("<svg")
}

fn decode(bytes: Vec<u8>, max: u32) -> Result<(Pixels, u32, u32), String> {
    let reader = ImageReader::new(Cursor::new(&bytes)).with_guessed_format().map_err(|e| e.to_string())?;
    if reader.format().is_none() && looks_like_svg(&bytes) {
        let tree = svg_tree(&bytes)?;
        let (w, h) = (tree.size().width(), tree.size().height());
        // Twice its size, so that it stays sharp on a dense screen.
        return Ok((draw(&tree, 2.0, max)?, w.ceil() as u32, h.ceil() as u32));
    }
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let orientation = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    image.apply_orientation(orientation);
    let (width, height) = (image.width(), image.height());
    if width.max(height) > max {
        image = image.thumbnail(max, max);
    }
    let image = image.into_rgba8();
    let (w, h) = image.dimensions();
    Ok((Pixels { bytes: image.into_raw(), width: w, height: h, premultiplied: false }, width, height))
}

/// The pictures of an animated GIF or WebP file, and how long each one stays.
pub struct Animation(Vec<(gdk::Texture, Duration)>);

/// All its pictures together; a longer one stands still.
const MAX_FRAMES: usize = 256 * 1024 * 1024;

impl Animation {
    /// `None` for a file that does not move, or not in a way Cerbo can show.
    pub async fn load(path: PathBuf, max: u32) -> Option<Self> {
        let kind = path.extension()?.to_str()?.to_lowercase();
        if !matches!(kind.as_str(), "gif" | "webp") {
            return None;
        }
        gtk::gio::spawn_blocking(move || Self::read(&path, max)).await.ok().flatten()
    }

    fn read(path: &Path, max: u32) -> Option<Self> {
        if std::fs::metadata(path).ok()?.len() > MAX_BYTES {
            return None;
        }
        let bytes = Cursor::new(std::fs::read(path).ok()?);
        let frames = match ImageReader::new(bytes.clone()).with_guessed_format().ok()?.format()? {
            image::ImageFormat::Gif => image::codecs::gif::GifDecoder::new(bytes).ok()?.into_frames(),
            image::ImageFormat::WebP => {
                let decoder = image::codecs::webp::WebPDecoder::new(bytes).ok()?;
                if !decoder.has_animation() {
                    return None;
                }
                decoder.into_frames()
            }
            _ => return None,
        };
        let (mut all, mut weight) = (Vec::new(), 0);
        for frame in frames {
            let frame = frame.ok()?;
            let stays = match Duration::from(frame.delay()) {
                // As browsers do: such a value means "not said".
                short if short < Duration::from_millis(20) => Duration::from_millis(100),
                said => said,
            };
            let mut picture = DynamicImage::ImageRgba8(frame.into_buffer());
            if picture.width().max(picture.height()) > max {
                picture = picture.thumbnail(max, max);
            }
            let picture = picture.into_rgba8();
            let (width, height) = picture.dimensions();
            weight += width as usize * height as usize * 4;
            if weight > MAX_FRAMES {
                return None;
            }
            all.push((Pixels { bytes: picture.into_raw(), width, height, premultiplied: false }.texture(), stays));
        }
        (all.len() > 1).then_some(Self(all))
    }

    /// Give `show` one picture after the other while `widget` is on screen,
    /// until it answers `false`. It stands still for a person who turned
    /// animations off.
    pub fn play(self, widget: &impl IsA<gtk::Widget>, show: impl Fn(&gdk::Texture) -> bool + 'static) {
        let (now, since) = (Cell::new(0), Cell::new(None));
        widget.add_tick_callback(move |widget, clock| {
            if !widget.settings().is_gtk_enable_animations() {
                return glib::ControlFlow::Continue;
            }
            let time = clock.frame_time();
            let start = since.get().unwrap_or(time);
            since.set(Some(start));
            let stays = self.0[now.get()].1.as_micros() as i64;
            if time - start >= stays {
                now.set((now.get() + 1) % self.0.len());
                since.set(Some(time));
                if !show(&self.0[now.get()].0) {
                    return glib::ControlFlow::Break;
                }
            }
            glib::ControlFlow::Continue
        });
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    source: ImageSource,
    /// Of a file, so that a changed picture is read again.
    stamp: Option<(SystemTime, u64)>,
    max: u32,
}

thread_local! {
    /// By bytes of the textures.
    static KNOWN: RefCell<Cache<Key, Picture>> = RefCell::new(Cache::new(128 * 1024 * 1024));
}

fn stamp(path: &PathBuf) -> Result<(SystemTime, u64), String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    Ok((meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), meta.len()))
}

/// Load a picture from a file or the web, at most `max` pixels on a side.
pub async fn load_picture(source: ImageSource, max: u32) -> Result<Picture, String> {
    let stamp = match &source {
        ImageSource::File(path) => {
            let path = path.clone();
            Some(gtk::gio::spawn_blocking(move || stamp(&path)).await.map_err(|_| "The file could not be read")??)
        }
        ImageSource::Web(_) => None,
        _ => return Err("There is no picture at this address".into()),
    };
    let key = Key { source, stamp, max: max.min(MAX_SIDE) };
    if let Some(known) = KNOWN.with_borrow_mut(|k| k.get(&key)) {
        return Ok(known);
    }
    let work = key.clone();
    let load = move || -> Result<Picture, String> {
        let bytes = match &work.source {
            ImageSource::File(_) if work.stamp.is_some_and(|s| s.1 > MAX_BYTES) => Err("The file is too large".into()),
            ImageSource::File(path) => std::fs::read(path).map_err(|e| e.to_string()),
            ImageSource::Web(url) => cerbo_core::http::fetch_bytes(url, MAX_BYTES).map(|r| r.0),
            _ => unreachable!("returned above"),
        }?;
        let (pixels, width, height) = decode(bytes, work.max)?;
        Ok(Picture { texture: pixels.texture(), width, height })
    };
    let picture =
        gtk::gio::spawn_blocking(load).await.unwrap_or_else(|_| Err("The picture could not be decoded".into()))?;
    let weight = picture.texture.width() as usize * picture.texture.height() as usize * 4;
    KNOWN.with_borrow_mut(|k| k.put(key, picture.clone(), weight));
    Ok(picture)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        DynamicImage::new_rgba8(w, h).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn large_pictures_are_made_smaller_but_keep_their_size() {
        let (pixels, w, h) = decode(png(274, 137), 100).unwrap();
        assert_eq!((w, h, pixels.width, pixels.height), (274, 137, 100, 50));
        let (pixels, ..) = decode(png(27, 13), 100).unwrap();
        assert_eq!((pixels.width, pixels.height), (27, 13));
    }

    #[test]
    fn pictures_of_every_usual_format_are_read() {
        use image::ImageFormat::*;
        for format in [Png, Jpeg, Gif, WebP, Bmp, Ico] {
            let mut out = Cursor::new(Vec::new());
            let picture =
                if format == Jpeg { DynamicImage::new_rgb8(137, 20) } else { DynamicImage::new_rgba8(137, 20) };
            picture.write_to(&mut out, format).unwrap();
            let (_, width, height) = decode(out.into_inner(), 1000).unwrap_or_else(|e| panic!("{format:?}: {e}"));
            assert_eq!((width, height), (137, 20), "{format:?}");
        }
    }

    /// `image` can only read this one, so the picture is a file: 137 x 20, blue.
    #[test]
    fn an_avif_picture_is_read() {
        let (pixels, width, height) = decode(include_bytes!("../data/blue.avif").to_vec(), 1000).unwrap();
        assert_eq!((width, height, pixels.width, pixels.height), (137, 20, 137, 20));
        let [r, g, b, a] = pixels.bytes[..4] else { panic!("no pixel") };
        assert!(r < 80 && g < 130 && b > 180 && a == 255, "{r} {g} {b} {a}");
    }

    #[test]
    fn a_moving_picture_gives_all_its_frames() {
        let folder = tempfile::tempdir().unwrap();
        let write = |name: &str, frames: &[u32]| {
            let path = folder.path().join(name);
            let mut gif = image::codecs::gif::GifEncoder::new(std::fs::File::create(&path).unwrap());
            for delay in frames {
                let picture = image::RgbaImage::from_pixel(137, 10, image::Rgba([*delay as u8, 0, 0, 255]));
                let delay = image::Delay::from_numer_denom_ms(*delay, 1);
                gif.encode_frame(image::Frame::from_parts(picture, 0, 0, delay)).unwrap();
            }
            drop(gif);
            path
        };
        let moving = Animation::read(&write("a.gif", &[200, 0]), 100).unwrap();
        let stays: Vec<_> = moving.0.iter().map(|f| f.1.as_millis()).collect();
        assert_eq!(stays, [200, 100]);
        assert_eq!(moving.0[0].0.width(), 100);
        assert!(Animation::read(&write("b.gif", &[200]), 100).is_none());
    }

    #[test]
    fn drawings_and_broken_files() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="137" height="10"><rect width="9" height="9"/>
            <image href="/etc/hostname" width="5" height="5"/></svg>"#;
        let (pixels, w, h) = decode(svg.into(), 1000).unwrap();
        assert_eq!((w, h, pixels.width, pixels.height), (137, 10, 274, 20));
        assert!(decode(b"no picture".to_vec(), 100).is_err());
        assert!(decode(b"version https://git-lfs.github.com/spec/v1\n".to_vec(), 100).is_err());
    }
}
