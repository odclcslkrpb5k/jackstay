//! The settings window (docs/ui.md, "Settings"): the history's and capture's limits, which the
//! daemon reads from `config.toml` as it starts, the popup's hotkey, and starting at login.
//! Nothing changes until Save; reading and saving run on a thread of their own (`desktop`).

use std::sync::mpsc::{self, Sender};

use paranoid_ui::{
    Button, Column, Entry, Grid, Hotkey, Id, Key, Label, Moment, Panel, Program, Row, Toggle, Ui,
    UiError, Window, WindowId,
};

use crate::app::Message;
use crate::desktop::{self, Changes, Loaded, Places};
use crate::form::{self, Fields, RANGES};

/// The title, which also names the window to tests and `xdotool`.
pub const TITLE: &str = "Jackstay settings";

const LIMITS_NOTE: &str = "Saving restarts jackstayd to apply these. Lowering a limit drops the \
                           oldest entries beyond it; lowering the largest item kept drops saved \
                           entries bigger than it.";
const NO_XFCONF: &str = "xfconf-query could not be run";
const NO_ENTRY: &str =
    "No autostart entry (tools/install writes ~/.config/autostart/jackstay.desktop)";

/// The width, in pixels, that the texts are wrapped to.
const TEXT_WIDTH: u16 = 420;

/// What the user does in the window, or asks of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Asked for: `jackstay settings`, or the tray's item.
    Show,
    /// Cancel, Escape, or the window manager's button.
    Close,
    /// Asks for the hotkey's keys, and these are they.
    Change,
    Pressed(Hotkey),
    Unbind,
    Save,
}

/// The warning shown while `config.toml` cannot be used, for the reason `why`.
#[must_use]
pub fn warning(why: &str) -> String {
    format!(
        "config.toml cannot be used: {why}. Until it is corrected, Jackstay starts with the \
         defaults, shown here, and keeps all saved history. Correct the file and restart \
         jackstayd, or Save to replace it: every setting in it is lost, and the limits below \
         apply to the saved history."
    )
}

/// What the window asks of its thread.
#[derive(Debug)]
pub enum Task {
    /// Reads the settings; `show` opens the window once read.
    Load {
        show: bool,
    },
    Save(Box<Loaded>, Box<Changes>),
}

/// What came of a task.
#[derive(Debug, Clone)]
pub enum Finished {
    Loaded {
        loaded: Box<Loaded>,
        show: bool,
    },
    /// What went wrong, one line each, or nothing.
    Saved(Vec<String>),
}

/// Starts the thread; each task's result is handed to `deliver`, on that thread.
///
/// # Errors
/// The thread could not be started.
pub fn spawn(
    places: Places,
    deliver: impl Fn(Finished) + Send + 'static,
) -> std::io::Result<Sender<Task>> {
    let (tasks, queue) = mpsc::channel::<Task>();
    std::thread::Builder::new().name("settings".to_owned()).spawn(move || {
        for task in queue {
            deliver(match task {
                Task::Load { show } => {
                    Finished::Loaded { loaded: Box::new(desktop::load(&places)), show }
                }
                Task::Save(loaded, changes) => {
                    Finished::Saved(desktop::save(&places, &loaded, &changes))
                }
            });
        }
    })?;
    Ok(tasks)
}

/// The hotkey the window was asked for.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
enum Asked {
    #[default]
    Unchanged,
    /// These keys, or none to remove it.
    Keys(Option<String>),
}

/// The window's widgets, while it is open.
#[derive(Debug, Clone, Copy)]
struct Open {
    id: WindowId,
    widgets: Widgets,
}

#[derive(Debug, Clone, Copy)]
struct Widgets {
    /// Shown while `config.toml` cannot be used, saying `why_refused`.
    refused: Id<Panel>,
    why_refused: Id<Label>,
    entries: Number,
    size: Number,
    pinned: Number,
    target: Number,
    per_copy: Number,
    hotkey: Id<Button<Message>>,
    change: Id<Button<Message>>,
    unbind: Id<Button<Message>>,
    login: Id<Toggle<Message>>,
    status: Id<Label>,
    save: Id<Button<Message>>,
}

type Number = Id<Entry<Message>>;

#[derive(Debug)]
pub struct Settings {
    places: Places,
    tasks: Sender<Task>,
    open: Option<Open>,
    loaded: Option<Loaded>,
    /// What the fields hold, as of when the window was filled or closed: it opens with these.
    fields: Fields,
    login: bool,
    /// The hotkey as shown: the first of those bound, or what was asked for since.
    hotkey: Option<String>,
    /// The keys asked for (none to remove it), once changed: only then is the hotkey saved, so a
    /// save of something else never touches the bindings (there may be several, from
    /// `tools/install`).
    asked: Asked,
    /// What the status line says.
    said: String,
    /// Asked to show; shown once read, as the answer to what the user did at this moment.
    pending: bool,
    moment: Option<Moment>,
    saving: bool,
}

/// Whether two of Xfce's key names mean the same keys (`<Primary>` and `<Control>` do).
fn same_keys(a: &str, b: &str) -> bool {
    matches!((a.parse::<Hotkey>(), b.parse::<Hotkey>()), (Ok(a), Ok(b)) if a == b)
}

/// Whether a hotkey may be these keys: it needs Ctrl, Alt or Super, unless it is a function key,
/// or it would take a key people type.
#[must_use]
pub fn is_allowed(keys: Hotkey) -> bool {
    let held = keys.held();
    held.ctrl || held.alt || held.logo || keys.is_function_key()
}

impl Settings {
    #[must_use]
    pub fn new(places: Places, tasks: Sender<Task>) -> Self {
        Settings {
            places,
            tasks,
            open: None,
            loaded: None,
            fields: form::fields(&jackstayd::config::Config::default()),
            login: false,
            hotkey: None,
            asked: Asked::Unchanged,
            said: String::new(),
            pending: false,
            moment: None,
            saving: false,
        }
    }

    /// What the user did in the window `from`, or asked of it from elsewhere.
    ///
    /// # Errors
    /// The toolkit's, which it says never come in practice.
    pub fn event(
        &mut self,
        program: &mut Program<Message>,
        from: Option<WindowId>,
        event: Event,
    ) -> Result<(), UiError> {
        if event == Event::Show {
            self.request(program);
            return Ok(());
        }
        // From a window closed since, it is nothing.
        let Some(open) = self.open.filter(|o| from == Some(o.id)) else { return Ok(()) };
        match event {
            Event::Show => Ok(()),
            Event::Close => self.close(program),
            Event::Change => {
                self.say(program, String::new())?;
                match program.window(open.id) {
                    Some(ui) => ui.record_hotkey(open.widgets.hotkey),
                    None => Ok(()),
                }
            }
            Event::Pressed(keys) => self.pressed(program, open, keys),
            Event::Unbind => self.set_hotkey(program, None),
            Event::Save => self.save(program),
        }
    }

    /// Reads the settings, and shows them once read.
    fn request(&mut self, program: &mut Program<Message>) {
        if let Some(open) = self.open {
            program.raise(open.id);
            return;
        }
        self.moment = program.moment();
        if !std::mem::replace(&mut self.pending, true) {
            self.send(Task::Load { show: true });
        }
    }

    /// A task's result.
    ///
    /// # Errors
    /// As [`Settings::event`].
    pub fn finished(
        &mut self,
        program: &mut Program<Message>,
        finished: Finished,
    ) -> Result<(), UiError> {
        match finished {
            Finished::Loaded { loaded, show } => {
                let asked = show && std::mem::take(&mut self.pending);
                if !show {
                    // The reread after a failed save: saving again now starts from it.
                    self.saving = false;
                }
                if asked && self.open.is_none() {
                    self.fill(*loaded);
                    return self.open(program);
                }
                // Already showing (after a save that partly failed, or asked for during one): what
                // is now so is kept for the next save, and the fields and the status keep what was
                // asked and said.
                self.loaded = Some(*loaded);
                if let Some((ui, widgets)) = self.ui(program) {
                    self.warn(ui, widgets)?;
                    ui.set_enabled(widgets.save, !self.saving)?;
                }
                if let Some(open) = self.open.filter(|_| asked) {
                    program.raise(open.id);
                }
                Ok(())
            }
            Finished::Saved(problems) if problems.is_empty() => {
                self.saving = false;
                self.close(program)
            }
            Finished::Saved(problems) => {
                // Shown again if closed meanwhile, so what did not happen is seen; Save waits for
                // the settings to be read again.
                self.say(program, problems.join("\n"))?;
                if self.open.is_none() {
                    self.moment = None;
                    self.open(program)?;
                }
                self.send(Task::Load { show: false });
                Ok(())
            }
        }
    }

    fn send(&self, task: Task) {
        // The thread lives as long as the process; a send can only fail as it exits.
        let _ = self.tasks.send(task);
    }

    /// The window's widgets, while it is open.
    fn ui<'a>(&self, program: &'a mut Program<Message>) -> Option<(&'a mut Ui<Message>, Widgets)> {
        let open = self.open?;
        program.window(open.id).map(|ui| (ui, open.widgets))
    }

    /// Changes the status line, now or for when the window opens.
    fn say(&mut self, program: &mut Program<Message>, what: String) -> Result<(), UiError> {
        self.said = what;
        match self.ui(program) {
            Some((ui, widgets)) => ui.set_text(widgets.status, &self.said),
            None => Ok(()),
        }
    }

    /// Shows that `config.toml` cannot be used, and why, or nothing.
    fn warn(&self, ui: &mut Ui<Message>, widgets: Widgets) -> Result<(), UiError> {
        let why = self.loaded.as_ref().and_then(|l| l.config_problem.as_deref());
        ui.set_text(widgets.why_refused, &why.map_or_else(String::new, warning))?;
        ui.set_visible(widgets.refused, why.is_some())
    }

    /// What was read is what the window shows as it opens.
    fn fill(&mut self, loaded: Loaded) {
        self.fields = form::fields(&loaded.config);
        self.login = loaded.login == Some(true);
        self.hotkey = loaded.hotkeys(&self.places).and_then(|h| h.into_iter().next());
        self.asked = Asked::Unchanged;
        self.said.clear();
        self.loaded = Some(loaded);
    }

    fn open(&mut self, program: &mut Program<Message>) -> Result<(), UiError> {
        let window = Window::new(TITLE)
            .fixed()
            .on_close(Message::Settings(Event::Close))
            .answers(self.moment.take());
        let opened = program.open(window, |ui| {
            let widgets = build(ui, &self.fields)?;
            self.warn(ui, widgets)?;
            ui.set_text(widgets.status, &self.said)?;
            ui.set_enabled(widgets.save, !self.saving)?;
            ui.set_on(widgets.login, self.login)?;
            if self.loaded.as_ref().is_none_or(|l| l.login.is_none()) {
                ui.set_enabled(widgets.login, false)?;
                ui.set_tip(widgets.login, NO_ENTRY)?;
            }
            self.show_hotkey(ui, widgets)?;
            if self.loaded.as_ref().is_none_or(|l| l.shortcuts.is_none()) {
                ui.set_text(widgets.hotkey, "Unknown")?;
                ui.set_tip(widgets.hotkey, NO_XFCONF)?;
                for button in [widgets.hotkey, widgets.change, widgets.unbind] {
                    ui.set_enabled(button, false)?;
                }
            }
            Ok(widgets)
        })?;
        self.open = opened.map(|(id, widgets)| Open { id, widgets });
        Ok(())
    }

    fn show_hotkey(&self, ui: &mut Ui<Message>, widgets: Widgets) -> Result<(), UiError> {
        let keys = self.hotkey.as_deref().map(|name| (name, name.parse::<Hotkey>()));
        ui.set_hotkey(widgets.hotkey, keys.as_ref().and_then(|(_, k)| k.as_ref().ok().copied()))?;
        match keys {
            // Bound, but to a key without a name here: said as Xfce has it.
            Some((name, Err(_))) => ui.set_text(widgets.hotkey, name),
            _ => Ok(()),
        }
    }

    fn set_hotkey(
        &mut self,
        program: &mut Program<Message>,
        keys: Option<String>,
    ) -> Result<(), UiError> {
        self.hotkey.clone_from(&keys);
        self.asked = Asked::Keys(keys);
        match self.ui(program) {
            Some((ui, widgets)) => self.show_hotkey(ui, widgets),
            None => Ok(()),
        }
    }

    /// The keys pressed when asked for: the hotkey, unless they cannot be one. Then the next are
    /// waited for.
    fn pressed(
        &mut self,
        program: &mut Program<Message>,
        open: Open,
        keys: Hotkey,
    ) -> Result<(), UiError> {
        let name = keys.to_string();
        let shortcuts = self.loaded.as_ref().and_then(|l| l.shortcuts.as_deref());
        let taken =
            shortcuts.and_then(|s| desktop::taken(s, &name, &self.places.popup_command, same_keys));
        let refused = if is_allowed(keys) {
            taken.map(|what| format!("{} already {what}.", keys.label()))
        } else {
            Some("A hotkey needs Ctrl, Alt or Super (or is a function key).".to_owned())
        };
        let Some(why) = refused else {
            self.say(program, String::new())?;
            return self.set_hotkey(program, Some(name));
        };
        self.say(program, why)?;
        if let Some(ui) = program.window(open.id) {
            self.show_hotkey(ui, open.widgets)?;
            ui.record_hotkey(open.widgets.hotkey)?;
        }
        Ok(())
    }

    /// Keeps what the fields hold.
    fn keep(&mut self, program: &mut Program<Message>) -> Result<(), UiError> {
        let Some((ui, w)) = self.ui(program) else { return Ok(()) };
        // Always in the field's range, so never negative.
        let whole = |id| ui.number(id).map(|n| u64::try_from(n).unwrap_or(0));
        self.fields = Fields {
            entries: whole(w.entries)?,
            size_mib: whole(w.size)?,
            pinned: whole(w.pinned)?,
            target_mib: whole(w.target)?,
            entry_mib: whole(w.per_copy)?,
        };
        self.login = ui.get(w.login)?.is_on();
        Ok(())
    }

    /// What Save would change, or why it cannot.
    fn changes(&self) -> Result<(Loaded, Changes), String> {
        let loaded = self.loaded.as_ref().ok_or("The settings have not been read.")?;
        let config = form::config(&self.fields, &loaded.config)?;
        let mut changes = Changes::default();
        if config != loaded.config || loaded.config_problem.is_some() {
            changes.config = Some(config);
        }
        let bound = loaded.hotkeys(&self.places);
        if let (Asked::Keys(asked), Some(bound)) = (&self.asked, bound)
            && bound != asked.iter().cloned().collect::<Vec<_>>()
        {
            changes.hotkey = Some(asked.clone());
        }
        if loaded.login.is_some_and(|on| on != self.login) {
            changes.login = Some(self.login);
        }
        Ok((loaded.clone(), changes))
    }

    fn save(&mut self, program: &mut Program<Message>) -> Result<(), UiError> {
        if self.saving {
            return Ok(());
        }
        self.keep(program)?;
        let (loaded, changes) = match self.changes() {
            Ok(c) => c,
            Err(why) => return self.say(program, why),
        };
        if changes == Changes::default() {
            return self.close(program);
        }
        self.saving = true;
        if let Some((ui, widgets)) = self.ui(program) {
            ui.set_enabled(widgets.save, false)?;
        }
        self.say(program, "Saving…".to_owned())?;
        self.send(Task::Save(Box::new(loaded), Box::new(changes)));
        Ok(())
    }

    /// Closes the window. A save under way that fails opens it again with what it held.
    fn close(&mut self, program: &mut Program<Message>) -> Result<(), UiError> {
        self.keep(program)?;
        if let Some(open) = self.open.take() {
            program.close(open.id);
        }
        Ok(())
    }
}

fn build(ui: &mut Ui<Message>, fields: &Fields) -> Result<Widgets, UiError> {
    let root = ui.root();
    let refused = ui.add(root, Panel::notice())?;
    let why_refused = ui.add(refused, Label::new("").wrap(TEXT_WIDTH))?;

    let grid = section(ui, "History")?;
    let entries = number(ui, grid, ("Entries kept", 'e'), RANGES.entries, fields.entries)?;
    ui.add(grid, Label::new("unpinned"))?;
    let size = number(ui, grid, ("Size kept", 'z'), RANGES.size_mib, fields.size_mib)?;
    ui.add(grid, Label::new("MiB, unpinned"))?;
    let pinned = number(ui, grid, ("Pinned entries", 'p'), RANGES.pinned, fields.pinned)?;
    ui.add(grid, Label::new("at most"))?;

    let grid = section(ui, "Copying")?;
    let largest = ("Largest item kept", 'i');
    let target = number(ui, grid, largest, RANGES.target_mib, fields.target_mib)?;
    ui.add(grid, Label::new("MiB"))?;
    let most = ("Most kept from one copy", 'm');
    let per_copy = number(ui, grid, most, RANGES.entry_mib, fields.entry_mib)?;
    ui.add(grid, Label::new("MiB"))?;
    ui.add(root, Label::new(LIMITS_NOTE).dim().wrap(TEXT_WIDTH))?;

    let panel = ui.add(root, Panel::titled("Desktop"))?;
    let column = ui.add(panel, Column::new())?;
    let row = ui.add(column, Row::new())?;
    let label = ui.add(row, Label::new("History hotkey").letter('k'))?;
    let keys = Button::hotkey(None, |keys| Message::Settings(Event::Pressed(keys)));
    let hotkey = ui.add_expanding(row, keys)?;
    ui.set_label_for(label, hotkey)?;
    let change = Button::new("Change…", Message::Settings(Event::Change)).letter('g');
    let change = ui.add(row, change)?;
    let unbind = Button::new("Remove", Message::Settings(Event::Unbind)).letter('r');
    let unbind = ui.add(row, unbind)?;
    let login = ui.add(column, Toggle::check("Start at login").letter('l'))?;

    let status = ui.add(root, Label::new("").wrap(TEXT_WIDTH))?;
    let buttons = ui.add(root, Row::new())?;
    ui.add_expanding(buttons, Label::new(""))?;
    let cancel = Button::new("Cancel", Message::Settings(Event::Close)).letter('c');
    ui.add(buttons, cancel)?;
    let save = Button::new("Save", Message::Settings(Event::Save)).letter('s');
    let save = ui.add(buttons, save)?;
    ui.set_default(save)?;
    ui.on_key(|key, _| (key == Key::Escape).then_some(Message::Settings(Event::Close)));
    ui.focus(entries)?;
    Ok(Widgets {
        refused,
        why_refused,
        entries,
        size,
        pinned,
        target,
        per_copy,
        hotkey,
        change,
        unbind,
        login,
        status,
        save,
    })
}

/// A titled part of the window, for rows of a label, a field and its unit.
fn section(ui: &mut Ui<Message>, title: &str) -> Result<Id<Grid>, UiError> {
    let root = ui.root();
    let panel = ui.add(root, Panel::titled(title))?;
    ui.add(panel, Grid::new(3))
}

/// A labelled field for a whole number in `range`.
fn number(
    ui: &mut Ui<Message>,
    grid: Id<Grid>,
    (label, letter): (&str, char),
    range: (u64, u64),
    now: u64,
) -> Result<Number, UiError> {
    let signed = |n| i64::try_from(n).unwrap_or(i64::MAX);
    let label = ui.add(grid, Label::new(label).letter(letter))?;
    let field = ui.add(grid, Entry::new().number(&(signed(range.0)..=signed(range.1))))?;
    ui.set_number(field, signed(now))?;
    ui.set_label_for(label, field)?;
    Ok(field)
}
