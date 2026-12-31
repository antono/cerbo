//! Read mode, outline, attachments, pictures, PDF and the zoom viewer.
//!
//! | Module | What |
//! |---|---|
//! | `page` | the rendered page: links, tasks, keys, what is selected |
//! | `outline` | the headings of the page, in the right panel |
//! | `attachments` | the files the page links to, in the right panel |
//! | `viewer` | the bar and the states that picture and PDF share |
//! | `image` | a picture |
//! | `pdf` | a PDF: `layout` places the pages, `worker` draws them |
//! | `paint` | the pattern behind clear pictures, and the picture viewer's sheet |
//! | `zoom` | a picture or a diagram over the whole window; `zoom_math` moves it |

mod attachments;
mod image;
mod outline;
mod page;
mod paint;
mod pdf;
mod viewer;
mod zoom;
mod zoom_math;

use cerbo_ui::{AppMsg, Area, AreaCx, AreaId, MainView, Panel, Slot, style};
use cerbo_ui_markdown::ImageSource;
use relm4::{Component, ComponentController};

/// Build the area's widgets. The app calls it once, at start.
pub fn launch(cx: AreaCx) -> Area {
    style::add(include_str!("preview.css"));
    page::contribute_help(&cx);
    let zoom = zoom::Zoom::builder().launch(cx.clone()).detach();
    let page = page::Page::builder().launch((cx.clone(), zoom.sender().clone())).detach();
    let outline = outline::Outline::builder().launch(cx.clone()).detach();
    let attachments = attachments::Attachments::builder().launch(cx.clone()).detach();
    let image = image::ImageViewer::builder().launch(cx.clone()).detach();
    let pdf = pdf::PdfViewer::builder().launch(cx).detach();

    let (to_page, to_files, to_zoom) = (page.sender().clone(), attachments.sender().clone(), zoom.sender().clone());
    Area::new(AreaId::Preview, move |msg| match msg {
        AppMsg::PreviewHeading { index } => to_page.emit(page::Msg::Heading(index)),
        AppMsg::RefreshAttachments => to_files.emit(attachments::Msg::Load),
        AppMsg::ZoomPicture { file, title } => to_zoom.emit(zoom::Msg::Picture(ImageSource::File(file), title)),
        AppMsg::ZoomSvg { svg, title } => to_zoom.emit(zoom::Msg::Svg(svg, title)),
        other => debug_assert!(false, "not for the preview: {other:?}"),
    })
    .part(Slot::Main(MainView::Preview), page.widget())
    .part(Slot::Main(MainView::Image), image.widget())
    .part(Slot::Main(MainView::Pdf), pdf.widget())
    .part(Slot::Panel(Panel::Attachments), attachments.widget())
    .part(Slot::Panel(Panel::Outline), outline.widget())
    .part(Slot::Cover, zoom.widget())
    .keep((page, outline, attachments))
    .keep((image, pdf, zoom))
}
