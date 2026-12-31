//! The widgets over the text: pictures, tables, and the boxes of tasks. Only
//! those near what is visible exist.

use super::Inner;
use super::doc::BlockKey;
use super::holder::Holder;
use super::looks::BELOW;
use adw::prelude::*;
use cerbo_ui_markdown::{Live, Look, Overlay, OverlayKind, TableGrid, Task};
use gtk::{gdk, graphene};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::rc::Rc;

/// A picture is never higher than this many times the text size.
const HIGHEST: f64 = 28.0;
/// Above and below a picture or table.
const GAP: f64 = 6.0;
/// Above every line: with it a line is 1.6 times as high as its letters.
const PLAIN: f64 = 6.0;

struct Block {
    holder: Holder,
    /// Keeps the headers of the table working.
    _grid: Option<TableGrid>,
}

struct Box {
    holder: Holder,
    check: gtk::CheckButton,
    task: Rc<Cell<Option<Task>>>,
}

#[derive(Default)]
pub struct Blocks {
    shown: RefCell<HashMap<BlockKey, Block>>,
    tasks: RefCell<Vec<Box>>,
    /// Holders out of use, see [`Holder`].
    idle: RefCell<Vec<Holder>>,
    /// How high each was, by its content: the room it gets while it is away.
    heights: RefCell<HashMap<u64, i32>>,
    /// The languages of code were loaded once.
    pub languages: Cell<bool>,
}

fn is_block(o: &Overlay) -> bool {
    matches!(o.what, OverlayKind::Image { .. } | OverlayKind::Table(_))
}

/// Whether the widget stands in place of its text rather than below it.
fn replaces(o: &Overlay, selection: &Range<usize>) -> bool {
    match o.what {
        OverlayKind::Image { alone, .. } => {
            alone && !(selection.start <= o.reveal.end && selection.end >= o.reveal.start)
        }
        _ => true,
    }
}

/// The place of `o` in the one list that [`super::Doc::keys`] numbers.
fn index_of(live: &Live, o: &Overlay) -> usize {
    (std::ptr::from_ref(o) as usize - live.overlays.as_ptr() as usize) / size_of::<Overlay>()
}

impl Blocks {
    /// Take all widgets away, for another page or other links.
    pub fn clear(&self) {
        for (_, block) in self.shown.take() {
            self.retire(block);
        }
    }

    pub fn forget_sizes(&self) {
        self.heights.borrow_mut().clear();
    }

    fn retire(&self, block: Block) {
        block.holder.set_visible(false);
        block.holder.set_child(None);
        self.idle.borrow_mut().push(block.holder);
    }

    /// The room to keep between the lines, so that the widgets fit: above the
    /// line that a widget stands in place of, or above the one after the line
    /// it stands below.
    pub fn rooms(&self, live: &Live, selection: &Range<usize>, view: &Inner) -> Vec<(Range<usize>, Look)> {
        let all = 0..live.text().len() + 1;
        let row = view.row_height();
        let gap = (GAP * view.factor()).round() as i32;
        let keys = view.doc.borrow().keys();
        let mut rooms: BTreeMap<usize, i32> = BTreeMap::new();
        let last = live.lines.len() - 1;
        // A line that is hidden as a whole has no room; the table it belongs
        // to ends in one that has.
        let after = |line: usize| {
            let start = live.lines[line];
            let table = live.overlays(selection, &all).find(|o| {
                matches!(o.what, OverlayKind::Table(_)) && o.range.contains(&start) && replaces(o, selection)
            });
            table.map_or(line, |o| last_line(live, o))
        };
        for o in live.overlays(selection, &all).filter(|o| is_block(o)) {
            let Some(key) = keys[index_of(live, o)] else { continue };
            let height = self.heights.borrow().get(&key.0).copied().unwrap_or_else(|| guess(o, live, view));
            let line = last_line(live, o);
            if replaces(o, selection) {
                *rooms.entry(line).or_default() += (height + 2 * gap - row).max(0);
            } else if line < last {
                *rooms.entry(after(line + 1)).or_insert_with(|| view.plain()) += height + gap;
            } else {
                *rooms.entry(last + 1).or_default() += height + gap;
            }
        }
        let whole = |line: usize| live.lines[line]..live.lines.get(line + 1).copied().unwrap_or(live.text().len());
        rooms
            .into_iter()
            .map(|(line, height)| match line {
                line if line > last => (whole(last), Look::Room(height as u32 | BELOW)),
                line => (whole(line), Look::Room(height as u32)),
            })
            .collect()
    }
}

fn first_line(live: &Live, o: &Overlay) -> usize {
    live.line_of(o.range.start)
}

fn last_line(live: &Live, o: &Overlay) -> usize {
    live.line_of(o.range.end.max(o.range.start + 1) - 1)
}

/// About how high a widget will be that was never made.
fn guess(o: &Overlay, live: &Live, view: &Inner) -> i32 {
    let row = f64::from(view.row_height());
    let height = match o.what {
        OverlayKind::Table(_) => {
            let rows = live.text()[o.range.clone()].lines().count().saturating_sub(1);
            rows as f64 * (row + 13.0) + 2.0
        }
        _ => 72.0 * view.factor(),
    };
    height.round() as i32
}

/// The byte of a label's shown text at a point. `GtkLabel` knows its link only
/// after the pointer has moved over it.
fn index_at(label: &gtk::Label, at: graphene::Point) -> Option<usize> {
    let (left, top) = label.layout_offsets();
    let to_pango = |n: f32, from: i32| (n as i32 - from) * gtk::pango::SCALE;
    let (inside, index, _) = label.layout().xy_to_index(to_pango(at.x(), left), to_pango(at.y(), top));
    inside.then_some(index as usize)
}

/// The address of the link around byte `index` of what `markup` shows.
fn href_at(markup: &str, index: usize) -> Option<&str> {
    let (mut rest, mut shown, mut link) = (markup, 0, None);
    while !rest.is_empty() {
        let next = match rest.as_bytes()[0] {
            b'<' => {
                let end = rest.find('>')? + 1;
                if let Some(href) = rest.strip_prefix("<a href=\"") {
                    link = href.split('"').next();
                } else if rest.starts_with("</a>") {
                    link = None;
                }
                end
            }
            first => {
                // An entity stands for one of the five signs of XML.
                let length = if first == b'&' { rest.find(';')? + 1 } else { rest.chars().next()?.len_utf8() };
                shown += if first == b'&' { 1 } else { length };
                if shown > index {
                    return link;
                }
                length
            }
        };
        rest = &rest[next..];
    }
    None
}

impl Inner {
    pub fn plain(&self) -> i32 {
        (PLAIN * self.factor()).round() as i32
    }

    /// How high a line of plain text is, without what is above and below it.
    pub fn row_height(&self) -> i32 {
        let metrics = self.text.pango_context().metrics(None, None);
        (metrics.ascent() + metrics.descent()) / gtk::pango::SCALE
    }

    /// Put the widgets where the text left room for them.
    pub fn place(self: &Rc<Self>) {
        // A widget that turns out higher or lower than thought needs other
        // tags, and those move what comes after it.
        for _ in 0..3 {
            let rect = self.text.visible_rect();
            if !self.text.is_mapped() || rect.height() <= 1 || self.doc.borrow().is_stale() {
                return;
            }
            let visible = self.visible_lines();
            let far = self.coloured.borrow().clone();
            if visible.start < far.start || visible.end > far.end {
                self.schedule();
            }
            if !self.place_once(&rect) {
                return;
            }
            self.refresh();
        }
    }

    /// Whether a size was not what the text left room for.
    fn place_once(self: &Rc<Self>, rect: &gdk::Rectangle) -> bool {
        let doc = self.doc.borrow().clone();
        let live = doc.live();
        let selection = self.revealed.borrow().clone();
        let start = self.text.line_at_y(rect.y() - rect.height()).0.line() as usize;
        let end = self.text.line_at_y(rect.y() + 2 * rect.height()).0.line() as usize;
        let within = live.lines[start.min(live.lines.len() - 1)]
            ..live.lines.get(end + 1).copied().unwrap_or(live.text().len() + 1);
        let gap = (GAP * self.factor()).round() as i32;
        let keys = doc.keys();

        let mut dots = Vec::new();
        let mut tasks = Vec::new();
        let mut old = self.blocks.shown.take();
        let mut new = HashMap::new();
        let mut changed = false;
        let mut below: Option<(usize, i32)> = None;
        for o in live.overlays(&selection, &within) {
            match &o.what {
                OverlayKind::Bullet => dots.push(o.range.clone()),
                OverlayKind::Task(task) => tasks.push((o.range.start, *task)),
                _ => {
                    let Some(key) = keys[index_of(&live, o)] else { continue };
                    let block = old.remove(&key).unwrap_or_else(|| self.block(o, &live));
                    let (_, height) = block.holder.room();
                    changed |= self.blocks.heights.borrow_mut().insert(key.0, height) != Some(height);
                    let line = last_line(&live, o);
                    let (top, line_height) = self.text.line_yrange(&doc.iter_at(live.lines[line]));
                    let y = match below {
                        // Two at one line stand below each other.
                        Some((l, y)) if l == line => y,
                        // A picture of the line before has the upper part.
                        Some((l, y)) if l + 1 >= first_line(&live, o) && y > top => y + gap,
                        _ if replaces(o, &selection) => top + gap,
                        _ if line + 1 == live.lines.len() => top + self.plain() + self.text_height(&doc, line),
                        _ => top + line_height,
                    };
                    below = Some((line, y + height + gap));
                    block.holder.place(&self.text, self.text.left_margin(), y);
                    new.insert(key, block);
                }
            }
        }
        for (_, block) in old.drain() {
            self.blocks.retire(block);
        }
        self.blocks.shown.replace(new);
        self.place_tasks(&tasks);
        self.draw_marks(&live, &within, &dots);
        changed
    }

    /// How high the text of a line is, without any room.
    fn text_height(&self, doc: &super::Doc, line: usize) -> i32 {
        let live = doc.live();
        let (top, _) = self.text.line_yrange(&doc.iter_at(live.lines[line]));
        let end = self.text.cursor_locations(Some(&doc.iter_at(live.line_range(line).end))).0;
        end.y() + end.height() - top - self.plain()
    }

    fn holder(self: &Rc<Self>) -> Holder {
        if let Some(holder) = self.blocks.idle.borrow_mut().pop() {
            return holder;
        }
        let holder = Holder::new();
        holder.set_cursor_from_name(Some("text"));
        let click = gtk::GestureClick::builder().button(0).propagation_phase(gtk::PropagationPhase::Capture).build();
        let weak = Rc::downgrade(self);
        click.connect_pressed(move |click, _, x, y| {
            let (Some(me), Some(holder)) = (weak.upgrade(), click.widget()) else { return };
            me.block_pressed(click, &holder, x, y);
        });
        holder.add_controller(click);
        self.text.add_overlay(&holder, 0, 0);
        holder
    }

    /// A new widget. It is laid over the text, so it takes the presses.
    fn block(self: &Rc<Self>, o: &Overlay, live: &Live) -> Block {
        let holder = self.holder();
        let grid = match &o.what {
            OverlayKind::Image { source, alt, .. } => {
                holder.set_limit((HIGHEST * self.em.get()).round() as i32);
                holder.set_widget_name("editor-image");
                holder.set_child(Some(&self.overlays.picture(source, alt)));
                None
            }
            OverlayKind::Table(tokens) => {
                holder.set_limit(0);
                holder.set_widget_name("editor-table");
                let (widget, grid) = self.overlays.table(&live.table(tokens, &self.context.borrow()));
                holder.set_child(Some(&widget));
                Some(grid)
            }
            _ => None,
        };
        Block { holder, _grid: grid }
    }

    /// A press shows the text with the caret in it; with Ctrl, or with the
    /// middle button, it opens the link under the pointer.
    fn block_pressed(self: &Rc<Self>, click: &gtk::GestureClick, holder: &gtk::Widget, x: f64, y: f64) {
        let button = click.current_button();
        let ctrl = click.current_event_state().contains(gdk::ModifierType::CONTROL_MASK);
        if button == gdk::BUTTON_MIDDLE || (ctrl && button == gdk::BUTTON_PRIMARY) {
            click.set_state(gtk::EventSequenceState::Claimed);
            let label = holder.pick(x, y, gtk::PickFlags::DEFAULT).and_downcast::<gtk::Label>();
            let link = label.and_then(|label| {
                let at = holder.compute_point(&label, &graphene::Point::new(x as f32, y as f32))?;
                Some((href_at(&label.label(), index_at(&label, at)?)?.to_owned(), label))
            });
            if let Some((href, label)) = link {
                label.emit_by_name::<bool>("activate-link", &[&href]);
            }
            return;
        }
        if button != gdk::BUTTON_PRIMARY {
            return;
        }
        let doc = self.doc.borrow().clone();
        let live = doc.live();
        let key = self.blocks.shown.borrow().iter().find(|(_, b)| b.holder == *holder).map(|(k, _)| *k);
        let keys = doc.keys();
        let Some(index) = key.and_then(|key| keys.iter().position(|k| *k == Some(key))) else { return };
        let o = &live.overlays[index];
        let selection = self.revealed.borrow().clone();
        // The picture below its text opens large.
        if !replaces(o, &selection) {
            return;
        }
        click.set_state(gtk::EventSequenceState::Claimed);
        self.text.grab_focus();
        doc.select(o.range.start..o.range.start);
        self.refresh();
    }

    fn place_tasks(self: &Rc<Self>, wanted: &[(usize, Task)]) {
        let doc = self.doc.borrow().clone();
        let mut boxes = self.blocks.tasks.borrow_mut();
        while boxes.len() < wanted.len() {
            boxes.push(self.task_box());
        }
        for (n, item) in boxes.iter().enumerate() {
            let Some((at, task)) = wanted.get(n) else {
                item.holder.set_visible(false);
                item.task.set(None);
                continue;
            };
            item.task.set(Some(*task));
            item.check.set_active(task.done);
            let r = self.text.cursor_locations(Some(&doc.iter_at(*at))).0;
            let end = self.text.cursor_locations(Some(&doc.iter_at(at + 3))).0;
            let (width, height) = item.holder.room();
            let x = r.x() + ((end.x() - r.x() - width) / 2).max(0);
            item.holder.place(&self.text, x, r.y() + (r.height() - height) / 2);
        }
    }

    fn task_box(self: &Rc<Self>) -> Box {
        let check = gtk::CheckButton::builder().name("task-box").focusable(false).build();
        check.update_property(&[gtk::accessible::Property::Label("Done")]);
        check.set_cursor_from_name(Some("default"));
        let holder = Holder::new();
        self.text.add_overlay(&holder, 0, 0);
        holder.set_widget_name("editor-task");
        holder.set_child(Some(check.upcast_ref()));
        let task: Rc<Cell<Option<Task>>> = Rc::default();
        // Claimed at once, or the text under it moves the caret.
        let click = gtk::GestureClick::builder().button(1).propagation_phase(gtk::PropagationPhase::Capture).build();
        click.connect_pressed(|click, _, _, _| {
            click.set_state(gtk::EventSequenceState::Claimed);
        });
        let (weak, of) = (Rc::downgrade(self), task.clone());
        click.connect_released(move |_, _, _, _| {
            if let (Some(me), Some(task)) = (weak.upgrade(), of.get()) {
                me.tick(task);
            }
        });
        check.add_controller(click);
        Box { holder, check, task }
    }

    /// Change the one character of the box; the caret stays.
    fn tick(self: &Rc<Self>, task: Task) {
        let doc = self.doc.borrow().clone();
        let Some((range, new)) = task.flip(&doc.text()) else { return };
        let (insert, bound) = (doc.caret(), doc.byte_of(&doc.buffer.iter_at_mark(&doc.buffer.selection_bound())));
        self.quiet.set(true);
        let (mut from, mut to) = (doc.iter_at(range.start), doc.iter_at(range.end));
        doc.buffer.begin_user_action();
        doc.buffer.delete(&mut from, &mut to);
        doc.buffer.insert(&mut from, new);
        doc.buffer.end_user_action();
        doc.buffer.select_range(&doc.iter_at(insert), &doc.iter_at(bound));
        self.refresh();
    }
}

#[cfg(test)]
mod tests {
    use super::href_at;

    #[test]
    fn the_link_at_a_letter_of_markup() {
        let markup = "a &amp; <a href=\"0\" title=\"x\"><span>bé</span></a> c <a href=\"137\">d</a>";
        let of = |index| href_at(markup, index);
        assert_eq!([0, 2, 3].map(of), [None; 3]);
        assert_eq!([4, 5, 6].map(of), [Some("0"); 3]);
        assert_eq!([7, 8, 9].map(of), [None; 3]);
        assert_eq!([10, 11].map(of), [Some("137"), None]);
    }
}
