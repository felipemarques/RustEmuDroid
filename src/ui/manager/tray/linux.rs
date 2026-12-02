//! Linux: the icon in the tray through the StatusNotifierItem protocol on
//! the session's D-Bus, which most desktops show (some only with a tray
//! extension). Nothing has to be installed: without a tray the process ends
//! at once.

use std::{
    path::Path,
    sync::mpsc::{self, RecvTimeoutError, Sender},
};

use ksni::{
    Icon, MenuItem, ToolTip,
    blocking::TrayMethods,
    menu::{StandardItem, SubMenu},
};

use super::{Action, Flow, Item, Model, REFRESH};
use crate::Result;

/// A session bus to talk to, and a desktop to show the icon on.
pub(super) fn host_likely() -> bool {
    let bus = std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some()
        || std::env::var_os("XDG_RUNTIME_DIR")
            .is_some_and(|dir| Path::new(&dir).join("bus").exists());
    let desktop =
        std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some();
    bus && desktop
}

/// `_` marks a menu's keyboard letter: names show it as it is.
fn menu_text(label: &str) -> String {
    label.replace('_', "__")
}

struct Tray {
    model: Model,
    icons: Vec<Icon>,
    done: Sender<()>,
}

impl Tray {
    fn perform(&mut self, action: &Action) {
        if self.model.perform(action) == Flow::Exit {
            let _ = self.done.send(());
        }
    }
}

fn convert(items: Vec<Item>) -> Vec<MenuItem<Tray>> {
    items
        .into_iter()
        .map(|item| match item {
            Item::Separator => MenuItem::Separator,
            Item::Action { label, action, .. } => StandardItem {
                label: menu_text(&label),
                enabled: action.is_some(),
                activate: Box::new(move |tray: &mut Tray| {
                    if let Some(action) = &action {
                        tray.perform(action);
                    }
                }),
                ..Default::default()
            }
            .into(),
            Item::Sub { label, items } => SubMenu {
                label: menu_text(&label),
                submenu: convert(items),
                ..Default::default()
            }
            .into(),
        })
        .collect()
}

impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "rustemudroid-multi".into()
    }

    fn title(&self) -> String {
        super::super::TITLE.into()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        self.icons.clone()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: self.model.tooltip(),
            ..Default::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.perform(&Action::Open);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        convert(self.model.menu())
    }

    fn watcher_offline(&self, _reason: ksni::OfflineReason) -> bool {
        // The tray went away: nothing would show the icon any more.
        let _ = self.done.send(());
        false
    }
}

/// The app's icon as the protocol wants it: ARGB, most significant first.
fn icons() -> Vec<Icon> {
    [22, 32, 48, 64]
        .into_iter()
        .filter_map(|size| {
            let rgba = super::icon_rgba(size)?;
            let data = rgba
                .chunks_exact(4)
                .flat_map(|pixel| [pixel[3], pixel[0], pixel[1], pixel[2]])
                .collect();
            Some(Icon {
                width: size as i32,
                height: size as i32,
                data,
            })
        })
        .collect()
}

pub(super) fn run(model: Model) -> Result<()> {
    let (done, finished) = mpsc::channel();
    let tray = Tray {
        model,
        icons: icons(),
        done,
    };
    // No tray (no watcher or no host): end quietly, nothing was shown.
    let Ok(handle) = tray.assume_sni_available(false).spawn() else {
        return Ok(());
    };
    loop {
        match finished.recv_timeout(REFRESH) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {
                let enabled = handle.update(|tray| {
                    tray.model.refresh();
                    tray.model.enabled
                });
                if enabled != Some(true) {
                    break;
                }
            }
        }
    }
    handle.shutdown().wait();
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_keep_their_underscores_in_the_menu() {
        assert_eq!(super::menu_text("my_phone"), "my__phone");
        let icons = super::icons();
        assert_eq!(icons.len(), 4);
        assert!(
            icons
                .iter()
                .all(|icon| icon.data.len() as i32 == icon.width * icon.height * 4)
        );
    }
}
