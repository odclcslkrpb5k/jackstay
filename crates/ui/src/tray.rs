//! The tray icon (docs/ui.md, "The tray"): a click on it opens the history popup at the pointer,
//! as clipman's does; its menu has the rest. The toolkit docks it in the panel's tray (XEMBED),
//! and waits for one while there is none.

use paranoid_ui::{Image, Menu, MenuItem, Tray};

use crate::app::Message;
use crate::{popup, settings};

const ICON: &[u8] = include_bytes!("../../../data/icons/jackstay.svg");

/// Jackstay's icon, `side` pixels square.
#[must_use]
pub fn icon(side: i32) -> Option<Image> {
    popup::svg(ICON, side)
}

/// The icon with its menu; `None` if the icon could not be drawn.
#[must_use]
pub fn tray() -> Option<Tray<Message>> {
    let menu = Menu::new()
        .item(MenuItem::new("Show history", Message::Popup(popup::Event::Show)))
        .separator()
        .item(MenuItem::new("Clear clipboard", Message::Popup(popup::Event::Clear)))
        .item(MenuItem::new("Clear history…", Message::Popup(popup::Event::ConfirmClearHistory)))
        .separator()
        .item(MenuItem::new("Settings…", Message::Settings(settings::Event::Show)));
    Some(
        Tray::new("Jackstay", icon(48)?)
            .icon(icon(32)?)
            .icon(icon(22)?)
            .icon(icon(16)?)
            .tip("Clipboard history: click to show")
            .on_click(Message::Popup(popup::Event::Show))
            .menu(menu),
    )
}
