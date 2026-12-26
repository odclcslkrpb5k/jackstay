//! The program the toolkit runs: every message, from its windows, the tray, the UI's socket and
//! the worker threads, comes here and goes to the popup or the settings window (docs/ui.md,
//! "Threads").

use std::sync::mpsc::Sender;

use jackstayd::ui_socket::Ask;
use paranoid_ui::{App, KeepAlive, Program, Proxy, UiError, WindowId};

use crate::desktop::Places;
use crate::popup::{self, Popup};
use crate::settings::{self, Settings};
use crate::worker::{Done, Job};
use crate::{tray, viewer};

#[derive(Debug, Clone)]
pub enum Message {
    Popup(popup::Event),
    Settings(settings::Event),
    /// A request on the UI's socket.
    Ask(Ask),
    /// What came of a job for the daemon.
    Done(Done),
    /// What came of reading or saving the settings.
    Finished(settings::Finished),
    /// The image viewer did not start, and why.
    ViewerFailed(String),
}

#[derive(Debug)]
pub struct Jackstay {
    popup: Popup,
    settings: Settings,
    places: Places,
    proxy: Proxy<Message>,
    /// The program runs on without a window.
    _running: KeepAlive,
}

impl Jackstay {
    /// The program, with its tray icon; the senders lead to the threads that ask the daemon (a
    /// second one for thumbnails) and that read and save the settings.
    ///
    /// # Errors
    /// The toolkit's, which it says never come in practice.
    pub fn new(
        program: &mut Program<Message>,
        places: Places,
        jobs: Sender<Job>,
        thumbnail_jobs: Sender<Job>,
        tasks: Sender<settings::Task>,
    ) -> Result<Self, UiError> {
        program.set_tray(tray::tray())?;
        Ok(Jackstay {
            popup: Popup::new(jobs, thumbnail_jobs),
            settings: Settings::new(places.clone(), tasks),
            places,
            proxy: program.proxy(),
            _running: program.keep_alive(),
        })
    }

    /// Starts the image viewer, on a thread of its own that lasts as long as the viewer does; the
    /// popup says why if it did not start.
    fn view(&mut self) {
        let (config, proxy) = (self.places.config.clone(), self.proxy.clone());
        let started = std::thread::Builder::new().name("viewer".to_owned()).spawn(move || {
            // Read each time, so a change needs no restart.
            let (config, _) = jackstayd::config::read(&config);
            if let Err(why) = viewer::run(&config.image_viewer) {
                // Fails only once the program has ended.
                let _ = proxy.send(Message::ViewerFailed(why));
            }
        });
        if let Err(e) = started {
            self.popup.viewer_failed(&e.to_string());
        }
    }
}

impl App for Jackstay {
    type Message = Message;

    fn update(
        &mut self,
        program: &mut Program<Message>,
        from: Option<WindowId>,
        message: Message,
    ) -> Result<(), UiError> {
        match message {
            Message::Popup(event) => self.popup.event(program, from, event),
            Message::Ask(Ask::Popup) => self.popup.event(program, from, popup::Event::Show),
            Message::Settings(event) => self.settings.event(program, from, event),
            Message::Ask(Ask::Settings) => {
                self.settings.event(program, from, settings::Event::Show)
            }
            Message::Done(done) => {
                // Only now is the entry on the clipboard, where the viewer looks for it.
                if matches!(done, Done::Did(Job::View(_))) {
                    self.view();
                }
                self.popup.done(program, done)
            }
            Message::Finished(finished) => self.settings.finished(program, finished),
            Message::ViewerFailed(why) => {
                self.popup.viewer_failed(&why);
                Ok(())
            }
        }
    }
}
