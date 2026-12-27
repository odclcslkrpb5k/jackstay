//! The tray icon (docs/ui.md, "The tray"): a click on it opens the history popup at the pointer,
//! as clipman's does; its menu has the rest. The toolkit docks it in the panel's tray (XEMBED),
//! and waits for one while there is none.

use paranoid_ui::{Image, Menu, MenuItem, Tray};

use crate::app::Message;
use crate::{popup, settings};

const ICON: &[u8] = include_bytes!("../../../data/icons/jackstay.svg");
/// The same in one colour, which the panel chooses: only its opacity counts.
const SHAPE: &[u8] = include_bytes!("../../../data/icons/jackstay-symbolic.svg");
/// The sizes both are drawn at, in pixels: what panels' icons usually are, up to 48. The toolkit
/// uses the smallest that fills the panel's room.
const SIDES: [i32; 4] = [48, 32, 22, 16];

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
    let mut tray = Tray::new("Jackstay", icon(SIDES[0])?)
        .tip("Clipboard history: click to show")
        .on_click(Message::Popup(popup::Event::Show))
        .menu(menu);
    for side in &SIDES[1..] {
        tray = tray.icon(icon(*side)?);
    }
    for side in SIDES {
        tray = tray.symbolic(popup::svg(SHAPE, side)?);
    }
    Some(tray)
}
