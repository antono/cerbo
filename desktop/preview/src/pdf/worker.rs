//! Poppler on a thread of its own: a document must stay on one, and a page
//! may take long.

use gtk::gdk;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

#[derive(Debug)]
pub enum Job {
    /// Open this file and forget the one before. The number comes back with
    /// every answer.
    Open(u64, PathBuf),
    /// Draw these pages, the first one first. It replaces an older request.
    Draw { scale: f64, pages: Vec<usize> },
    Close,
}

#[derive(Debug)]
pub enum Answer {
    /// The size of each page in points.
    Opened(u64, Result<Vec<(f64, f64)>, String>),
    Page { number: u64, index: usize, scale: f64, texture: gdk::Texture },
}

pub fn start(answer: impl Fn(Answer) + Send + 'static) -> Sender<Job> {
    let (jobs, inbox) = channel();
    let started = std::thread::Builder::new().name("pdf".into()).spawn(move || run(&inbox, &answer));
    if let Err(e) = started {
        eprintln!("Error: start the PDF thread: {e}");
    }
    jobs
}

fn run(inbox: &Receiver<Job>, answer: &dyn Fn(Answer)) {
    let mut open: Option<(u64, engine::Document)> = None;
    let mut wanted: (f64, Vec<usize>) = (1.0, Vec::new());
    loop {
        // Between two pages: a newer request replaces what is left.
        let next = if wanted.1.is_empty() { inbox.recv().ok() } else { inbox.try_recv().ok() };
        match next {
            Some(Job::Open(number, path)) => {
                (open, wanted.1) = (None, Vec::new());
                match engine::Document::open(&path) {
                    Ok(document) => {
                        answer(Answer::Opened(number, Ok(document.sizes())));
                        open = Some((number, document));
                    }
                    Err(e) => answer(Answer::Opened(number, Err(e))),
                }
            }
            Some(Job::Draw { scale, mut pages }) => {
                pages.reverse();
                wanted = (scale, pages);
            }
            Some(Job::Close) => (open, wanted.1) = (None, Vec::new()),
            None if wanted.1.is_empty() => return,
            None => {
                let (Some(index), Some((number, document))) = (wanted.1.pop(), &open) else {
                    wanted.1.clear();
                    continue;
                };
                match document.draw(index, wanted.0) {
                    Ok(texture) => answer(Answer::Page { number: *number, index, scale: wanted.0, texture }),
                    Err(e) => eprintln!("Error: draw page {} of a PDF: {e}", index + 1),
                }
            }
        }
    }
}

#[cfg(feature = "pdf")]
mod engine {
    use gtk::prelude::*;
    use gtk::{cairo, gdk, gio, glib};
    use std::path::Path;

    /// No page needs more; at zoom 3 only a part of it is in view.
    const MAX_SIDE: f64 = 8192.0;

    pub struct Document(poppler::Document);

    impl Document {
        pub fn open(path: &Path) -> Result<Self, String> {
            let uri = gio::File::for_path(path).uri();
            poppler::Document::from_file(&uri, None).map(Self).map_err(|e| e.message().to_string())
        }

        pub fn sizes(&self) -> Vec<(f64, f64)> {
            (0..self.0.n_pages()).map(|i| self.0.page(i).map_or((595.0, 842.0), |p| p.size())).collect()
        }

        pub fn draw(&self, index: usize, scale: f64) -> Result<gdk::Texture, String> {
            let failed = |e: cairo::Error| e.to_string();
            let page = self.0.page(index as i32).ok_or("there is no such page")?;
            let (w, h) = page.size();
            let scale = scale.min(MAX_SIDE / w.max(h).max(1.0));
            let side = |v: f64| (v * scale).round().max(1.0) as i32;
            let (width, height) = (side(w), side(h));
            let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).map_err(failed)?;
            {
                let paper = cairo::Context::new(&surface).map_err(failed)?;
                // hig: a PDF page is paper; the file has only the ink
                paper.set_source_rgb(1.0, 1.0, 1.0);
                paper.paint().map_err(failed)?;
                paper.scale(width as f64 / w, height as f64 / h);
                page.render(&paper);
            }
            let stride = surface.stride() as usize;
            let data = surface.data().map_err(|e| e.to_string())?;
            // Cairo writes native words, of which the blue byte is the lowest.
            let format = if cfg!(target_endian = "little") {
                gdk::MemoryFormat::B8g8r8a8Premultiplied
            } else {
                gdk::MemoryFormat::A8r8g8b8Premultiplied
            };
            Ok(gdk::MemoryTexture::new(width, height, format, &glib::Bytes::from(&data[..]), stride).upcast())
        }
    }
}

/// Without Poppler the viewer says so; the file still opens in another program.
#[cfg(not(feature = "pdf"))]
mod engine {
    use gtk::gdk;
    use std::path::Path;

    pub enum Document {}

    impl Document {
        pub fn open(_: &Path) -> Result<Self, String> {
            Err("this build of Cerbo has no PDF support".into())
        }

        pub fn sizes(&self) -> Vec<(f64, f64)> {
            match *self {}
        }

        pub fn draw(&self, _: usize, _: f64) -> Result<gdk::Texture, String> {
            match *self {}
        }
    }
}
