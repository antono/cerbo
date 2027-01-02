//! The viewer of image attachments.

use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbruno_shell::{Colors, Event, Shell, Target, Viewer, message, object_header, widgets};
use rune::{Cursor, Cx, El, Image, Pixels, ScrollSpec, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Kit, KitCx};

use crate::address::Address;
use crate::known::{self, Attachment, ON_THE_SERVER, is_picture, known};
use crate::zoom;

pub const VIEWER: Viewer = Viewer {
    id: "image",
    fits: |s, target| picture(s, target).map(|_| 0),
    view,
    header: Some(header),
    tabs: &["links", "agent", "history"],
};

/// Free around a picture that is fitted into the view.
const MARGIN: f32 = 20.0;

pub struct Pictures {
    /// At its own size instead of fitted.
    full: bool,
    /// Behind the picture, so that one sees where it lets through.
    squares: Pixels,
}

impl Default for Pictures {
    fn default() -> Pictures {
        let [light, dark] = [[0x80, 0x80, 0x80, 0x18], [0x80, 0x80, 0x80, 0x38]];
        let rgba = [light, dark, dark, light].concat();
        Pictures {
            full: false,
            squares: Pixels::from_rgba(2, 2, rgba),
        }
    }
}

fn picture<'a>(s: &'a Shell, target: &Target) -> Option<&'a ObjectEntry> {
    let entry = s.objects().entry(target.uuid()?)?;
    let name = entry.file.as_deref().unwrap_or(&entry.title);
    let is_attachment = entry.object_type == ObjectType::Attachment;
    (is_attachment && is_picture(name)).then_some(entry)
}

pub fn on_event(s: &mut Shell, event: &Event) {
    if let Event::Opened(_) = event {
        s.get_mut::<Pictures>().full = false;
    }
}

/// The open attachment and its picture, once both are known.
fn shown(s: &Shell) -> Option<(&Attachment, Option<Image>)> {
    let uuid = s.target().uuid()?;
    let attachment = known(s).attachment(uuid)?;
    let address = Address::Object(uuid.to_owned());
    Some((attachment, known::picture(s, &address, None)))
}

fn header(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let image = shown(s).and_then(|(_, image)| image);
    let size = image.as_ref().and_then(Image::intrinsic_size);
    let buttons = size.map(|[w, h]| {
        let button = |label: &str| Button::new(label).variant(ButtonVariant::Ghost);
        let full = s.get::<Pictures>().full;
        // A tap on the picture does the same, and the title needs the room.
        let fullscreen =
            (!k.touch_controls()).then(|| button("Fullscreen").on_press(fullscreen).build(&k));
        let always = [
            text(format!("{w} × {h}"))
                .key("read-image-size")
                .font(k.ty.text_small)
                .color(k.c.text_muted),
            button(if full { "Fit" } else { "100%" })
                .on_press(|s: &mut Shell| {
                    let pictures = s.get_mut::<Pictures>();
                    pictures.full = !pictures.full;
                })
                .build(&k),
        ];
        always.into_iter().chain(fullscreen)
    });
    object_header(s, cx, buttons.into_iter().flatten().collect())
}

fn fullscreen(s: &mut Shell, tx: &mut Tx) {
    let open = shown(s).and_then(|(attachment, image)| {
        Some((image?, attachment.path.clone(), attachment.title.clone()))
    });
    if let Some((image, path, title)) = open {
        zoom::open_image(s, image, Some(path), &title, tx);
    }
}

fn view(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let room = cx.layout_size("read-image");
    let label = s.target().uuid().map_or("", |uuid| s.objects().label(uuid));
    let body = match shown(s) {
        Some((attachment, _)) if attachment.not_downloaded => message(
            &k,
            &format!("{label} is not downloaded: {ON_THE_SERVER}"),
            "",
        ),
        Some((_, Some(image))) if image.error().is_some() => {
            message(&k, "This image cannot be shown.", "")
        }
        Some((_, Some(image))) => drawn(s, &image, label, room, &k),
        // The files of the vault were not looked at yet.
        _ => el(),
    };
    col()
        .key("read-image")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(body)
}

fn drawn(s: &Shell, image: &Image, label: &str, room: Option<[f32; 2]>, k: &Kit) -> El {
    let ([w, h], Some(room)) = (image.intrinsic_size().unwrap_or([0.0, 0.0]), room) else {
        return el();
    };
    let pictures = s.get::<Pictures>();
    let fit = |i: usize, size: f32| (room[i] - 2.0 * MARGIN).max(1.0) / size.max(1.0);
    let scale = match pictures.full {
        true => 1.0,
        false => fit(0, w).min(fit(1, h)).min(1.0),
    };
    let picture = el()
        .key("read-image-picture")
        .role("img")
        .label(label.to_owned())
        .size(w * scale, h * scale)
        .hit_slop(widgets::slop(k, w.min(h) * scale))
        .pixels(image.pixels())
        .cursor(Cursor::ZoomIn)
        .on_press(fullscreen);
    let squares = row()
        .pixels_tile(&pictures.squares, [16.0, 16.0])
        .border(1.0, k.c.border_muted)
        .child(picture);
    let page = col()
        .key("read-image-scroll")
        .fill(k.ext::<Colors>().editor)
        .w_full()
        .h_full();
    match pictures.full {
        true => page
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .scroll_x()
            .child(row().padding(MARGIN).child(squares)),
        false => page.center().child(squares),
    }
}
