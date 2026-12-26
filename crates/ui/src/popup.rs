//! The history popup (docs/ui.md, "The popup"): a window at the pointer listing the history,
//! newest first, with a search field. The toolkit's popup window takes the keyboard and pointer
//! itself, since a popup gets no focus from the window manager.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::Duration;

use jackstay_proto::control::{self, Summary, Thumb, Thumbnail};
use paranoid_ui::{
    Button, Context, Dialog, Entry, Id, Image, ImageFile, Key, Label, List, ListRow, Measure,
    Modifiers, NoFonts, Painter, Program, Response, Row, Scroll, Size, Ui, UiError, View,
    ViewEvent, Window, WindowId,
};

use crate::app::Message;
use crate::model;
use crate::worker::{Done, Job};

/// The title, which also names the window to tests and `xdotool`.
pub const TITLE: &str = "Jackstay history";

/// The tray's confirmation dialog's title, which also names it to tests.
pub const CLEAR_HISTORY_TITLE: &str = "Clear history";

const CLEAR_HISTORY: &str = "Clear history";
const HINT: &str = "Enter: paste   Shift+Enter: view   Ctrl+P: pin   Ctrl+D: delete   Esc: close";

/// The list's size, the same however long the history, so the popup never changes size as it
/// fills; and the width the status line is wrapped to, so it cannot widen the popup.
const LIST: Size = Size::new(500, 420);
const STATUS_WIDTH: u16 = 500;

/// How long before a thumbnail still being made is asked for again, while the popup is open: this
/// times the tries so far, at most [`THUMBNAIL_MAX_WAIT`]; and the most tries per opening.
const THUMBNAIL_EVERY: Duration = Duration::from_millis(200);
const THUMBNAIL_MAX_WAIT: Duration = Duration::from_secs(1);
const THUMBNAIL_TRIES: u32 = 60;

/// Shown for an image until its thumbnail comes, and for one that has none.
const PLACEHOLDER: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48">
<rect x="4" y="8" width="40" height="32" rx="3" fill="#8a8f98"/>
<rect x="7" y="11" width="34" height="26" fill="#dfe6ee"/>
<circle cx="15" cy="19" r="4" fill="#e8b84a"/>
<path d="M7 37 L20 23 L28 31 L33 26 L41 34 L41 37 Z" fill="#6f9468"/>
</svg>"##;

/// What the user does in the popup, or asks of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Asked for: `jackstay popup`, or a click on the tray icon.
    Show,
    Closed,
    /// The popup did not get the keyboard and pointer: another program would not let go of them.
    NoHold,
    /// The button of a popup without them.
    Close,
    /// The search text changed.
    Typed,
    /// A character typed while the search field did not have the keyboard.
    Type(char),
    Step(isize),
    /// Enter, or a click on a row, with Shift or without.
    Choose {
        shift: bool,
    },
    Pin,
    Delete,
    Clear,
    /// The popup's own button, which asks for a second press.
    ClearHistory,
    /// The tray's item, which asks in a dialog; and its answers.
    ConfirmClearHistory,
    Confirmed,
    Unconfirmed,
    /// The wait before asking for a thumbnail again is over; [`tag`] says whose.
    AskAgain(u32),
}

/// What the popup has of an entry's thumbnail.
#[derive(Debug)]
struct Known {
    /// The entry's size when asked: a different size is different content, asked again.
    size: u64,
    state: State,
}

/// Where asking for a thumbnail has got to; the numbers are the tries so far.
#[derive(Debug)]
enum State {
    /// Asked, and not yet answered.
    Asked(u32),
    /// Still being made: to be asked again when the popup's timer is due.
    Waiting(u32),
    /// Not had: asked when next listed.
    Later,
    Absent,
    /// The picture, and the whole image's width and height.
    Ready(Arc<Image>, (u32, u32)),
}

/// The popup's window, while it is open.
#[derive(Debug, Clone, Copy)]
struct Open {
    id: WindowId,
    widgets: Widgets,
    /// Clear history pressed once, waiting for the second press.
    confirm_clear: bool,
    /// Without the keyboard: only the status line and Close are there.
    is_deaf: bool,
}

#[derive(Debug, Clone, Copy)]
struct Widgets {
    search: Id<Entry<Message>>,
    rows: Id<Rows>,
    status: Id<Label>,
    buttons: Id<Row>,
    clear_history: Id<Button<Message>>,
    hint: Id<Label>,
    /// Hidden while the popup has the keyboard: Esc and a click outside close it then.
    close: Id<Button<Message>>,
}

#[derive(Debug)]
pub struct Popup {
    jobs: Sender<Job>,
    /// Thumbnails go through a connection of their own, so a paste never waits behind them.
    thumbnail_jobs: Sender<Job>,
    entries: Vec<Summary>,
    total: u32,
    /// Indexes into `entries` that match the search, in order.
    shown: Vec<usize>,
    /// Asked to show; shown once the list arrives.
    pending: bool,
    open: Option<Open>,
    /// The tray's question, while it is open.
    dialog: Option<WindowId>,
    /// What the status line says.
    said: String,
    /// What did not happen, and why: said until the popup closes, or until another change is asked for.
    problem: Option<String>,
    /// Thumbnails of the listed entries with images, by id.
    thumbnails: HashMap<u64, Known>,
    placeholder: Option<Arc<Image>>,
}

impl Popup {
    #[must_use]
    pub fn new(jobs: Sender<Job>, thumbnail_jobs: Sender<Job>) -> Self {
        Popup {
            jobs,
            thumbnail_jobs,
            entries: Vec::new(),
            total: 0,
            shown: Vec::new(),
            pending: false,
            open: None,
            dialog: None,
            said: String::new(),
            problem: None,
            thumbnails: HashMap::new(),
            placeholder: svg(PLACEHOLDER, 48).map(Arc::new),
        }
    }

    /// What the user did in the window `from`, or asked of the popup from elsewhere.
    ///
    /// # Errors
    /// The toolkit's, which it says never come in practice.
    pub fn event(
        &mut self,
        program: &mut Program<Message>,
        from: Option<WindowId>,
        event: Event,
    ) -> Result<(), UiError> {
        match event {
            Event::Show => {
                if self.open.is_some_and(|o| o.is_deaf) {
                    // The one asked for now may get the keyboard.
                    self.close(program);
                }
                self.request();
            }
            Event::NoHold => return self.no_hold(program, from),
            Event::Close => self.close(program),
            Event::Clear => self.clear(program),
            Event::ConfirmClearHistory => return self.confirm_clear_history(program),
            Event::Confirmed => self.send(Job::ClearHistory),
            Event::Unconfirmed => {
                if let Some(dialog) = self.dialog.take_if(|id| from == Some(*id)) {
                    program.close(dialog);
                }
            }
            Event::Closed => {
                if self.open.is_some_and(|o| from == Some(o.id)) {
                    self.closed();
                }
            }
            Event::Typed => return self.refill(program, None),
            Event::Type(c) => return self.type_on(program, c),
            Event::Step(by) => return self.step(program, by),
            Event::Choose { shift } => self.choose(program, shift)?,
            Event::Pin => {
                if let Some(entry) = self.selected(program)? {
                    self.problem = None;
                    self.send(Job::Pin(entry.id, !entry.pinned));
                }
            }
            Event::Delete => {
                if let Some(entry) = self.selected(program)? {
                    self.problem = None;
                    self.send(Job::Delete(entry.id));
                }
            }
            Event::ClearHistory => return self.clear_history_pressed(program),
            Event::AskAgain(tag) => self.ask_again(tag),
        }
        Ok(())
    }

    /// No key would reach the popup, nor a click outside close it: it closes, unless it has a
    /// failure to tell of. Then only that stays, with a button to close it: no history is left on
    /// a screen that another program may have locked, and no click or key changes the clipboard.
    fn no_hold(
        &mut self,
        program: &mut Program<Message>,
        from: Option<WindowId>,
    ) -> Result<(), UiError> {
        let Some(open) = self.open.as_mut().filter(|o| from == Some(o.id)) else { return Ok(()) };
        open.is_deaf = true;
        // One that came since the popup opened is not said yet.
        let what = self.problem.clone().unwrap_or_else(|| self.said.clone());
        self.say(program, what)?;
        if let Some((ui, Open { widgets, .. })) = self.ui(program) {
            ui.set_visible(widgets.search, false)?;
            ui.set_visible(widgets.rows, false)?;
            ui.set_visible(widgets.buttons, false)?;
            ui.set_visible(widgets.hint, false)?;
            ui.set_visible(widgets.close, true)?;
            // The keys may come after all, once the other program lets go: they would act on what is
            // hidden.
            ui.on_key(|_, _| None);
        }
        Ok(())
    }

    /// Lists the history, and shows it at the pointer once listed.
    fn request(&mut self) {
        if self.open.is_none() && !std::mem::replace(&mut self.pending, true) {
            self.send(Job::List);
        }
    }

    /// A job's result.
    ///
    /// # Errors
    /// As [`Popup::event`].
    pub fn done(&mut self, program: &mut Program<Message>, done: Done) -> Result<(), UiError> {
        match done {
            Done::Listed { total, entries } => {
                let chosen = self.chosen(program)?;
                self.entries = entries;
                self.total = total;
                self.ask_thumbnails();
                self.say(program, self.problem.clone().unwrap_or_default())?;
                if std::mem::take(&mut self.pending) {
                    self.open(program)
                } else {
                    self.refill(program, Some(&chosen))
                }
            }
            // A change made from the popup while it stays open: list again.
            Done::Did(job @ (Job::Delete(_) | Job::Pin(..))) => {
                if let Job::Delete(id) = job {
                    self.thumbnails.remove(&id);
                }
                self.list_again();
                Ok(())
            }
            Done::Thumbnail(id, thumb) => self.thumbnail(program, id, &thumb),
            // What was cleared is not kept here either: its text and pixels are forgotten.
            Done::Did(Job::ClearHistory) => {
                self.forget();
                self.list_again();
                Ok(())
            }
            Done::Did(Job::Clear) => {
                if let Some(current) = self.entries.iter().find(|e| e.current) {
                    self.thumbnails.remove(&current.id);
                }
                self.list_again();
                Ok(())
            }
            Done::Did(_) => Ok(()),
            // Not had this time (the daemon restarting, say): asked again when next listed.
            Done::Failed(Job::Thumbnail(id), _) => {
                self.thumbnails.remove(&id);
                Ok(())
            }
            Done::Failed(Job::List, why) => {
                crate::log(&why);
                self.say(program, self.problem.clone().unwrap_or(why))?;
                if std::mem::take(&mut self.pending) {
                    // Shown anyway, empty, so the reason is seen.
                    self.entries.clear();
                    self.open(program)?;
                }
                Ok(())
            }
            Done::Failed(job, why) => {
                // Logged too: the popup may be closed before it is read.
                crate::log(&why);
                self.say(program, why.clone())?;
                self.problem = Some(why);
                if job == Job::ClearHistory {
                    // It may be done all the same, but for the file on disk.
                    self.forget();
                }
                // A paste or a clear asked as the popup closed did not happen: open it again to
                // say why, rather than leave the clipboard silently unchanged. Listed first, as
                // what is known here may be from before a clear.
                self.list_again();
                self.request();
                Ok(())
            }
        }
    }

    /// Forgets the entries and their thumbnails.
    fn forget(&mut self) {
        self.entries.clear();
        self.thumbnails.clear();
    }

    /// Lists the history again, if the popup is open.
    fn list_again(&self) {
        if self.open.is_some() {
            self.send(Job::List);
        }
    }

    /// The image viewer did not start: opens the popup again to say why, once listed again, since
    /// the image is now the current entry.
    pub fn viewer_failed(&mut self, why: &str) {
        let problem = format!("The image is on the clipboard, but did not open: {why}");
        crate::log(&problem);
        self.problem = Some(problem);
        self.list_again();
        self.request();
    }

    fn send(&self, job: Job) {
        // The worker lives as long as the process; a send can only fail as it exits.
        let _ = self.jobs.send(job);
    }

    /// Changes the status line, now or for when the popup opens. A popup that is open only for it
    /// closes when there is nothing left to say.
    fn say(&mut self, program: &mut Program<Message>, what: String) -> Result<(), UiError> {
        self.said = what;
        if self.said.is_empty() && self.open.is_some_and(|o| o.is_deaf) {
            self.close(program);
        }
        if let Some((ui, open)) = self.ui(program) {
            ui.set_text(open.widgets.status, &self.said)?;
        }
        Ok(())
    }

    /// The window's widgets, while it is open.
    fn ui<'a>(&self, program: &'a mut Program<Message>) -> Option<(&'a mut Ui<Message>, Open)> {
        let open = self.open?;
        program.window(open.id).map(|ui| (ui, open))
    }

    fn on_rows(
        &self,
        program: &mut Program<Message>,
        change: impl FnOnce(&mut Rows) -> Response<Message>,
    ) -> Result<(), UiError> {
        match self.ui(program) {
            Some((ui, open)) => ui.update_view(open.widgets.rows, change),
            None => Ok(()),
        }
    }

    fn open(&mut self, program: &mut Program<Message>) -> Result<(), UiError> {
        let window = Window::new(TITLE)
            .popup()
            .on_closed(Message::Popup(Event::Closed))
            .on_no_hold(Message::Popup(Event::NoHold));
        let opened = program.open(window, |ui| build(ui, &self.said))?;
        self.open =
            opened.map(|(id, widgets)| Open { id, widgets, confirm_clear: false, is_deaf: false });
        self.refill(program, None)
    }

    fn close(&mut self, program: &mut Program<Message>) {
        if let Some(open) = self.open {
            program.close(open.id);
            self.closed();
        }
    }

    /// The window is gone, and its timers with it.
    fn closed(&mut self) {
        self.open = None;
        self.problem = None;
        for known in self.thumbnails.values_mut() {
            if matches!(known.state, State::Waiting(_)) {
                known.state = State::Later;
            }
        }
    }

    /// Moves the selection, and gives the search field the keyboard back, so that Enter pastes what
    /// is selected rather than press a button.
    fn step(&self, program: &mut Program<Message>, by: isize) -> Result<(), UiError> {
        if let Some((ui, open)) = self.ui(program) {
            ui.focus(open.widgets.search)?;
        }
        self.on_rows(program, |rows| rows.list.step(by))
    }

    /// The ids of the entries shown, from the selected one down.
    fn chosen(&self, program: &mut Program<Message>) -> Result<Vec<u64>, UiError> {
        let Some((ui, open)) = self.ui(program) else { return Ok(Vec::new()) };
        let row = ui.view(open.widgets.rows)?.list.selected().unwrap_or(0);
        Ok(self.ids().skip(row).collect())
    }

    /// The ids of the entries shown, in order.
    fn ids(&self) -> impl Iterator<Item = u64> {
        self.shown.iter().filter_map(|&i| self.entries.get(i)).map(|e| e.id)
    }

    /// Lists the entries that match the search. The first is selected, or, of a list made again,
    /// what `chosen` says stood there ([`model::keep`]).
    fn refill(
        &mut self,
        program: &mut Program<Message>,
        chosen: Option<&[u64]>,
    ) -> Result<(), UiError> {
        let Some((ui, open)) = self.ui(program) else { return Ok(()) };
        let query = ui.get(open.widgets.search)?.text().to_owned();
        let matching = self.entries.iter().enumerate().filter(|(_, e)| model::matches(e, &query));
        self.shown = matching.map(|(i, _)| i).collect();
        let none = model::nothing(!self.said.is_empty(), !self.entries.is_empty());
        let shown: Vec<u64> = self.ids().collect();
        let row = chosen.map_or(0, |chosen| model::keep(chosen, &shown));
        let rows = self.rows();
        ui.update_view(open.widgets.rows, |view| {
            // Each asks for the drawing; the last one's request covers them all.
            drop(view.list.set_empty_text(none));
            let changed = view.list.set_rows(rows);
            drop(view.list.select(row));
            changed
        })
    }

    /// The entries shown, as rows.
    fn rows(&self) -> Vec<ListRow> {
        let entries = self.shown.iter().filter_map(|&i| self.entries.get(i));
        entries.map(|e| self.row(e)).collect()
    }

    fn row(&self, entry: &Summary) -> ListRow {
        let ready = match self.thumbnails.get(&entry.id) {
            Some(Known { state: State::Ready(picture, size), .. }) => Some((picture, *size)),
            _ => None,
        };
        let row = model::row(entry, ready.map(|(_, size)| size));
        let mut shown = ListRow::new(row.title).detail(row.detail).cut_at_end().key(row.id);
        if row.current {
            shown = shown.bold();
        }
        if model::has_image(entry) {
            // Its room is there from the start, so no row moves under the pointer when it comes.
            let (width, height) = (control::MAX_THUMBNAIL_WIDTH, control::MAX_THUMBNAIL_HEIGHT);
            shown = shown.picture_room(Size::new(width.into(), height.into()));
            if let Some(picture) = ready.map(|(p, _)| p).or(self.placeholder.as_ref()) {
                shown = shown.picture(Arc::clone(picture));
            }
        }
        shown
    }

    /// The entry of the selected row.
    fn selected(&self, program: &mut Program<Message>) -> Result<Option<Summary>, UiError> {
        let Some((ui, open)) = self.ui(program) else { return Ok(None) };
        let row = ui.view(open.widgets.rows)?.list.selected();
        let entry = row.and_then(|r| self.shown.get(r)).and_then(|&i| self.entries.get(i));
        Ok(entry.cloned())
    }

    /// Puts the selected entry on the clipboard, and closes; with `open`, an image is then opened
    /// in the viewer.
    fn choose(&mut self, program: &mut Program<Message>, open: bool) -> Result<(), UiError> {
        if let Some(entry) = self.selected(program)? {
            let view = open && model::has_image(&entry);
            self.send(if view { Job::View(entry.id) } else { Job::Select(entry.id) });
            self.close(program);
        }
        Ok(())
    }

    /// Adds a character to the search, and gives the field the keyboard back.
    fn type_on(&mut self, program: &mut Program<Message>, c: char) -> Result<(), UiError> {
        if let Some((ui, open)) = self.ui(program) {
            let mut text = ui.get(open.widgets.search)?.text().to_owned();
            text.push(c);
            ui.set_text(open.widgets.search, &text)?;
            ui.focus(open.widgets.search)?;
        }
        self.refill(program, None)
    }

    /// Clears the clipboard, and closes the popup if it is open.
    fn clear(&mut self, program: &mut Program<Message>) {
        self.send(Job::Clear);
        self.close(program);
    }

    fn clear_history_pressed(&mut self, program: &mut Program<Message>) -> Result<(), UiError> {
        let Some(open) = &mut self.open else { return Ok(()) };
        if std::mem::replace(&mut open.confirm_clear, true) {
            self.send(Job::ClearHistory);
            self.close(program);
            return Ok(());
        }
        let count = if self.total as usize > self.entries.len() {
            "every unpinned entry".to_owned()
        } else {
            format!("{} entries", self.entries.iter().filter(|e| !e.pinned).count())
        };
        if let Some((ui, open)) = self.ui(program) {
            ui.set_text(open.widgets.clear_history, &format!("Clear {count}? Press again"))?;
            // The button took the keyboard; typing still searches.
            ui.focus(open.widgets.search)?;
        }
        Ok(())
    }

    /// Asks, in a dialog, whether to clear the history (from the tray, where a second press
    /// cannot ask). Cancel is the default.
    fn confirm_clear_history(&mut self, program: &mut Program<Message>) -> Result<(), UiError> {
        if let Some(dialog) = self.dialog.filter(|id| program.is_open(*id)) {
            program.raise(dialog);
            return Ok(());
        }
        let no = Message::Popup(Event::Unconfirmed);
        self.dialog = Dialog::new(
            Window::new(CLEAR_HISTORY_TITLE),
            "Clear the clipboard and every unpinned entry?",
            "Pinned entries are kept.",
        )
        .default_button("Cancel", no.clone())
        .letter('c')
        .button(CLEAR_HISTORY, Message::Popup(Event::Confirmed))
        .letter('l')
        .open(program)?;
        if let Some(ui) = self.dialog.and_then(|id| program.window(id)) {
            ui.on_key(move |key, _| (key == Key::Escape).then(|| no.clone()));
        }
        Ok(())
    }

    /// Asks for the thumbnail of each listed image entry not known, or known as other content, top
    /// first; forgets those of entries no longer listed.
    fn ask_thumbnails(&mut self) {
        let images = self.entries.iter().filter(|e| model::has_image(e));
        let listed: Vec<(u64, u64)> = images.map(|e| (e.id, e.size)).collect();
        self.thumbnails.retain(|id, k| listed.contains(&(*id, k.size)));
        for &(id, size) in &listed {
            let known = self.thumbnails.entry(id).or_insert(Known { size, state: State::Later });
            if matches!(known.state, State::Later) {
                known.state = State::Asked(0);
                let _ = self.thumbnail_jobs.send(Job::Thumbnail(id));
            }
        }
    }

    /// Asks again for the thumbnail that waited for this.
    fn ask_again(&mut self, due: u32) {
        for (id, known) in &mut self.thumbnails {
            if let State::Waiting(tries) = known.state
                && tag(*id) == due
            {
                known.state = State::Asked(tries);
                let _ = self.thumbnail_jobs.send(Job::Thumbnail(*id));
            }
        }
    }

    /// A thumbnail asked for: shown if its row is, or asked again soon if still being made and the
    /// popup open. One given up on is asked again at the next listing.
    fn thumbnail(
        &mut self,
        program: &mut Program<Message>,
        id: u64,
        thumb: &Thumb,
    ) -> Result<(), UiError> {
        let open = self.open.is_some();
        let Some(known) = self.thumbnails.get_mut(&id) else { return Ok(()) };
        let tries = match known.state {
            State::Asked(tries) => tries.saturating_add(1),
            _ => 1,
        };
        known.state = match thumb {
            Thumb::Pending if open && tries < THUMBNAIL_TRIES => State::Waiting(tries),
            Thumb::Pending => State::Later,
            Thumb::Absent => State::Absent,
            Thumb::Ready(t) => picture(t).map_or(State::Absent, |p| {
                State::Ready(Arc::new(p), (t.image_width(), t.image_height()))
            }),
        };
        match known.state {
            State::Waiting(_) => {
                let wait = THUMBNAIL_EVERY.saturating_mul(tries).min(THUMBNAIL_MAX_WAIT);
                self.on_rows(program, |_| Response::none().timer(tag(id), wait))
            }
            // Its title says the image's size now, so the row is made again; the selection stays.
            State::Ready(..) => {
                let rows = self.rows();
                self.on_rows(program, |view| view.list.set_rows(rows))
            }
            _ => Ok(()),
        }
    }
}

fn build(ui: &mut Ui<Message>, said: &str) -> Result<Widgets, UiError> {
    let root = ui.root();
    let search = Entry::new().hint("Search").on_change(|_| Message::Popup(Event::Typed));
    let search = ui.add(root, search)?;
    let rows = ui.add_view(root, Rows::new(), LIST)?;
    let status = ui.add(root, Label::new(said).wrap(STATUS_WIDTH))?;
    let buttons = ui.add(root, Row::new())?;
    let clear = Button::new("Clear clipboard", Message::Popup(Event::Clear));
    ui.add(buttons, clear.letter('c'))?;
    let clear_history = Button::new(CLEAR_HISTORY, Message::Popup(Event::ClearHistory));
    let clear_history = ui.add(buttons, clear_history.letter('h'))?;
    let hint = ui.add(root, Label::new(HINT).dim())?;
    let close = ui.add(root, Button::new("Close", Message::Popup(Event::Close)))?;
    ui.set_visible(close, false)?;
    ui.on_key(|key, held| on_key(key, held).map(Message::Popup));
    ui.focus(search)?;
    Ok(Widgets { search, rows, status, buttons, clear_history, hint, close })
}

/// What a key does that the search field has no use for. Escape is the toolkit's: it closes.
fn on_key(key: Key, held: Modifiers) -> Option<Event> {
    match key {
        Key::Down => Some(Event::Step(1)),
        Key::Up => Some(Event::Step(-1)),
        Key::PageDown => Some(Event::Step(10)),
        Key::PageUp => Some(Event::Step(-10)),
        Key::Enter => Some(Event::Choose { shift: held.shift }),
        // Caps Lock and Shift make them capitals.
        Key::Char('p' | 'P') if held.ctrl => Some(Event::Pin),
        Key::Char('d' | 'D') if held.ctrl => Some(Event::Delete),
        Key::Char(c) if held.types() => Some(Event::Type(c)),
        _ => None,
    }
}

/// The list, which the search field steers: every key goes to [`on_key`]. It has the popup's
/// timers too.
struct Rows {
    list: List<Message>,
}

impl Rows {
    fn new() -> Self {
        // Shift counts as it was when the button went down.
        let choose = |_, held: Modifiers| Message::Popup(Event::Choose { shift: held.shift });
        Rows { list: List::new().driven().at_one_click().on_activate_with(choose) }
    }
}

impl View<Message> for Rows {
    fn layout(&mut self, cx: &Context<'_>, text: &mut Measure<'_>) -> Response<Message> {
        self.list.layout(cx, text)
    }

    fn scroll(&self) -> Scroll {
        self.list.scroll()
    }

    fn event(&mut self, cx: &Context<'_>, event: ViewEvent) -> Response<Message> {
        match event {
            ViewEvent::Timer(tag) => {
                return Response::none().message(Message::Popup(Event::AskAgain(tag)));
            }
            ViewEvent::Key(..) => return Response::unused(),
            _ => {}
        }
        self.list.event(cx, event)
    }

    fn paint(&self, cx: &Context<'_>, painter: &mut Painter<'_>) {
        self.list.paint(cx, painter);
    }
}

/// The timer of entry `id`'s thumbnail. Ids count up, so those listed together differ in this.
fn tag(id: u64) -> u32 {
    u32::try_from(id & u64::from(u32::MAX)).unwrap_or(u32::MAX)
}

/// The thumbnail's pixels as they are: nothing here decodes clipboard bytes (docs/ui.md,
/// "Thumbnails").
fn picture(t: &Thumbnail) -> Option<Image> {
    let size = Size::new(t.width().into(), t.height().into());
    Image::new(size, t.rgba().as_chunks::<4>().0.to_vec())
}

/// One of our own drawings, `side` pixels square.
pub(crate) fn svg(drawing: &[u8], side: i32) -> Option<Image> {
    let read = ImageFile::new(drawing).ok()?.read(Size::new(side, side), &NoFonts).ok()?;
    Some(read.image)
}
