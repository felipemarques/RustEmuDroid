//! Linux: the icon in the tray through the StatusNotifierItem protocol on
//! the session's D-Bus, which most desktops show (some only with a tray
//! extension). Nothing has to be installed: without a tray the process ends
//! at once. A new version puts a sign on the icon, and a desktop notification
//! says so once when `notify-send` is there.

use std::{
    path::Path,
    sync::mpsc::{self, RecvTimeoutError, Sender},
};

use ksni::{
    Icon, MenuItem, ToolTip,
    blocking::TrayMethods,
    menu::{StandardItem, SubMenu},
};

use super::{Action, Flow, Item, Model, REFRESH, badged};
use crate::{Result, ui::look::Accent};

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
    /// The colour the icons wear.
    accent: Accent,
    icons: Vec<Icon>,
    badges: Vec<Icon>,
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
        if self.model.update.is_some() {
            self.badges.clone()
        } else {
            self.icons.clone()
        }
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

/// The app's icon as the protocol wants it: ARGB, most significant first;
/// with the sign of a new version when `badge`.
fn icons(badge: bool, accent: Accent) -> Vec<Icon> {
    [22, 32, 48, 64]
        .into_iter()
        .map(|size| {
            let rgba = super::icon_rgba(size, accent);
            let rgba = if badge { badged(rgba, size) } else { rgba };
            let data = rgba
                .chunks_exact(4)
                .flat_map(|pixel| [pixel[3], pixel[0], pixel[1], pixel[2]])
                .collect();
            Icon {
                width: size as i32,
                height: size as i32,
                data,
            }
        })
        .collect()
}

pub(super) fn run(model: Model) -> Result<()> {
    let (done, finished) = mpsc::channel();
    let accent = model.accent;
    let tray = Tray {
        model,
        accent,
        icons: icons(false, accent),
        badges: icons(true, accent),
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
                let state = handle.update(|tray| {
                    tray.model.refresh();
                    // A new colour chosen in Settings: the icon wears it.
                    if tray.accent != tray.model.accent {
                        tray.accent = tray.model.accent;
                        tray.icons = icons(false, tray.accent);
                        tray.badges = icons(true, tray.accent);
                    }
                    (
                        tray.model.enabled && !tray.model.replaced,
                        tray.model.take_announcement(),
                    )
                });
                let Some((stays, announcement)) = state else {
                    break;
                };
                if let Some((title, text)) = announcement {
                    announce(&title, &text);
                }
                if !stays {
                    break;
                }
            }
        }
    }
    handle.shutdown().wait();
    Ok(())
}

/// A desktop notification, when the desktop has the usual command for it.
fn announce(title: &str, text: &str) {
    let started = std::process::Command::new("notify-send")
        .args([
            "--app-name=RustEmuDroid",
            "--icon=software-update-available",
        ])
        .arg(title)
        .arg(text)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    if let Ok(mut child) = started {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::ui::look::Accent;

    #[test]
    fn names_keep_their_underscores_in_the_menu() {
        assert_eq!(super::menu_text("my_phone"), "my__phone");
        let icons = super::icons(false, Accent::default());
        assert_eq!(super::icons(true, Accent::default()).len(), 4);
        assert_eq!(icons.len(), 4);
        assert!(
            icons
                .iter()
                .all(|icon| icon.data.len() as i32 == icon.width * icon.height * 4)
        );
    }

    #[test]
    fn the_icons_wear_the_accent() {
        for accent in Accent::ALL {
            for badge in [false, true] {
                let icons = super::icons(badge, accent);
                for icon in &icons {
                    let size = icon.width as u32;
                    let rgba = super::super::icon_rgba(size, accent);
                    let rgba = if badge {
                        super::badged(rgba, size)
                    } else {
                        rgba
                    };
                    // ARGB, most significant first.
                    let argb: Vec<u8> = rgba
                        .chunks_exact(4)
                        .flat_map(|pixel| [pixel[3], pixel[0], pixel[1], pixel[2]])
                        .collect();
                    assert_eq!(icon.data, argb);
                }
            }
        }
        assert_ne!(
            super::icons(false, Accent::Cyan)[0].data,
            super::icons(false, Accent::default())[0].data
        );
    }
}
