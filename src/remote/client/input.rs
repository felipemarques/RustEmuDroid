//! What the person does over the other computer's picture, as messages
//! for the host: the mouse as a finger, keys by their names, and the host's
//! control scheme applied here as the host applies it, so a key bound to a
//! touch control becomes that touch.
use super::super::{devices, inject::MAX_CONTACT};
use crate::{
    display::{key_name, mapping::Mapping},
    locale::Locale,
};
use eframe::egui::{self, Key, Pos2, Rect};
use remote_core::proto::{self, Body, Contact, KeyEvent, Scheme};
use std::path::Path;

/// The contact id of the mouse when no control takes it.
const POINTER: u32 = 0;

#[derive(Default)]
pub(super) struct RemoteInput {
    mapping: Mapping,
    /// The primary button holds this contact.
    pointer: Option<[f32; 2]>,
    /// Keys held down on the host.
    held: Vec<String>,
}

impl RemoteInput {
    /// Takes the host's control scheme, saved to `file` for the mapping.
    /// Empty controls mean the host has none in use (none made, or turned
    /// off): keys and the mouse then go to Android as they are, as they do
    /// on the host. What was held is let go first.
    pub(super) fn apply_scheme(&mut self, scheme: &Scheme, file: &Path) -> Vec<Body> {
        let released = self.release();
        if scheme.controls.is_empty() {
            self.mapping = Mapping::default();
        } else if devices::write_private(file, scheme.controls.as_bytes()).is_ok() {
            self.mapping.load(file.to_owned());
        }
        self.mapping.select(scheme.package.as_deref());
        released
    }

    /// Lets go of every finger and key held on the host.
    pub(super) fn release(&mut self) -> Vec<Body> {
        let mut out = vec![];
        let mut contacts: Vec<Contact> = self.mapping.release().into_iter().map(contact).collect();
        if let Some(pos) = self.pointer.take() {
            contacts.push(Contact {
                id: POINTER,
                x: pos[0],
                y: pos[1],
                down: false,
            });
        }
        if !contacts.is_empty() {
            out.push(Body::Touch(proto::Touch { contacts }));
        }
        for key in std::mem::take(&mut self.held) {
            out.push(key_message(&key, KeyEvent::Up));
        }
        out
    }

    /// This frame's input over the picture at `rect`.
    pub(super) fn frame(&mut self, ui: &mut egui::Ui, rect: Rect, locale: Locale) -> Vec<Body> {
        let (events, modifiers) = ui.input(|i| (i.events.clone(), i.modifiers));
        let mut out = vec![];
        let contacts: Vec<Contact> = self
            .mapping
            .frame(ui, rect, &events, modifiers, locale)
            .into_iter()
            .map(contact)
            .collect();
        let mut touches = contacts;
        for (key, pressed) in [
            ("Shift", modifiers.shift),
            ("Control", modifiers.ctrl),
            ("Alt", modifiers.alt),
        ] {
            let pressed = pressed && !self.mapping.captures_input(key);
            let held = self.held.iter().position(|k| k == key);
            if pressed && held.is_none() {
                out.push(key_message(key, KeyEvent::Down));
                self.held.push(key.into());
            } else if !pressed && let Some(i) = held {
                out.push(key_message(key, KeyEvent::Up));
                self.held.swap_remove(i);
            }
        }
        let normalized = |pos: Pos2| {
            [
                ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0),
                ((pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0),
            ]
        };
        for event in &events {
            match event {
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    ..
                } if !self.mapping.captures_pointer(egui::PointerButton::Primary) => {
                    if *pressed && rect.contains(*pos) {
                        let point = normalized(*pos);
                        self.pointer = Some(point);
                        touches.push(Contact {
                            id: POINTER,
                            x: point[0],
                            y: point[1],
                            down: true,
                        });
                    } else if !*pressed && let Some(point) = self.pointer.take() {
                        touches.push(Contact {
                            id: POINTER,
                            x: point[0],
                            y: point[1],
                            down: false,
                        });
                    }
                }
                egui::Event::PointerMoved(pos) if self.pointer.is_some() => {
                    let point = normalized(*pos);
                    if Some(point) != self.pointer {
                        self.pointer = Some(point);
                        touches.push(Contact {
                            id: POINTER,
                            x: point[0],
                            y: point[1],
                            down: true,
                        });
                    }
                }
                egui::Event::PointerGone => {
                    if let Some(point) = self.pointer.take() {
                        touches.push(Contact {
                            id: POINTER,
                            x: point[0],
                            y: point[1],
                            down: false,
                        });
                    }
                }
                egui::Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                } if !modifiers.any()
                    && self.pointer.is_none()
                    && !self.mapping.owns_wheel(*delta) =>
                {
                    let Some(pos) = ui
                        .input(|i| i.pointer.hover_pos())
                        .filter(|p| rect.contains(*p))
                    else {
                        continue;
                    };
                    // Fractions of the picture; a wheel turned away from the
                    // person shows what is above.
                    let fraction = |delta: f32, side: f32| match unit {
                        egui::MouseWheelUnit::Line => delta * 0.12,
                        egui::MouseWheelUnit::Point => delta / side.max(1.0),
                        egui::MouseWheelUnit::Page => delta,
                    };
                    let point = normalized(pos);
                    out.push(Body::Wheel(proto::Wheel {
                        dx: -fraction(delta.x, rect.width()),
                        dy: -fraction(delta.y, rect.height()),
                        x: point[0],
                        y: point[1],
                    }));
                }
                egui::Event::Key {
                    key,
                    pressed,
                    repeat: false,
                    ..
                } if !self.mapping.captures(*key) && *key != Key::F11 => {
                    if let Some(name) = key_name(*key) {
                        if *pressed {
                            if !self.held.contains(&name) {
                                out.push(key_message(&name, KeyEvent::Down));
                                self.held.push(name);
                            }
                        } else if let Some(i) = self.held.iter().position(|k| *k == name) {
                            self.held.swap_remove(i);
                            out.push(key_message(&name, KeyEvent::Up));
                        }
                    }
                }
                _ => {}
            }
        }
        // Distinct fingers of one moment travel together; a second phase of
        // the same finger starts a new message.
        let mut batch: Vec<Contact> = vec![];
        for contact in touches {
            if batch.iter().any(|c| c.id == contact.id) {
                out.push(Body::Touch(proto::Touch {
                    contacts: std::mem::take(&mut batch),
                }));
            }
            batch.push(contact);
        }
        if !batch.is_empty() {
            out.push(Body::Touch(proto::Touch { contacts: batch }));
        }
        out
    }
}

fn key_message(name: &str, event: KeyEvent) -> Body {
    Body::Key(proto::Key {
        key: name.to_owned(),
        event: event as i32,
    })
}

fn contact(contact: crate::display::mapping::Contact) -> Contact {
    Contact {
        id: (contact.id.max(0) as u32).min(MAX_CONTACT),
        x: contact.pos[0],
        y: contact.pos[1],
        down: contact.down,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Event, Modifiers, RawInput, vec2};

    /// A game's scheme as the host sends it: a stick on W/A/S/D and two
    /// buttons, on the space bar and on Shift.
    const SCHEME: &str = r#"{"com.example.game": {"active": "Default", "layouts": {"Default": {
        "buttons": {"Space": [0.9, 0.8], "Shift": [0.8, 0.9]},
        "stick": [0.2, 0.75], "radius": 0.1}}}}"#;
    const GAME: &str = "com.example.game";

    fn scheme(controls: &str) -> Scheme {
        Scheme {
            controls: controls.into(),
            package: Some(GAME.into()),
        }
    }

    fn key(key: Key, pressed: bool) -> Event {
        Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    /// The space bar as the window backends give it: the key, then its text.
    fn space(pressed: bool) -> Vec<Event> {
        let mut events = vec![key(Key::Space, pressed)];
        if pressed {
            events.push(Event::Text(" ".into()));
        }
        events
    }

    /// One frame of a 1000×600 window whose picture fills it. Shift comes
    /// as a modifier only: there is no key event for it.
    fn frame(
        ctx: &egui::Context,
        input: &mut RemoteInput,
        events: Vec<Event>,
        shift: bool,
    ) -> Vec<Body> {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1000., 600.));
        let raw = RawInput {
            screen_rect: Some(screen),
            events,
            modifiers: Modifiers {
                shift,
                ..Modifiers::NONE
            },
            focused: true,
            ..Default::default()
        };
        let mut out = vec![];
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                out = input.frame(ui, screen, Locale::EnUs);
            });
        });
        out
    }

    fn keys(messages: &[Body]) -> Vec<(String, i32)> {
        messages
            .iter()
            .filter_map(|message| match message {
                Body::Key(key) => Some((key.key.clone(), key.event)),
                _ => None,
            })
            .collect()
    }

    fn touches(messages: &[Body]) -> Vec<Contact> {
        messages
            .iter()
            .filter_map(|message| match message {
                Body::Touch(touch) => Some(touch.contacts.clone()),
                _ => None,
            })
            .flatten()
            .collect()
    }

    fn touched(messages: &[Body], at: [f32; 2], down: bool) -> bool {
        touches(messages)
            .iter()
            .any(|c| c.down == down && (c.x - at[0]).abs() < 1e-4 && (c.y - at[1]).abs() < 1e-4)
    }

    const DOWN: i32 = KeyEvent::Down as i32;
    const UP: i32 = KeyEvent::Up as i32;

    #[test]
    fn keys_bound_in_the_host_scheme_become_its_touches() {
        let temp = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut input = RemoteInput::default();
        assert!(
            input
                .apply_scheme(&scheme(SCHEME), &temp.path().join("host.json"))
                .is_empty()
        );
        let walk = frame(&ctx, &mut input, vec![key(Key::W, true)], false);
        assert!(keys(&walk).is_empty(), "{:?}", keys(&walk));
        assert!(touches(&walk).iter().any(|c| c.down), "the stick moves");
        let jump = frame(&ctx, &mut input, space(true), false);
        assert!(touched(&jump, [0.9, 0.8], true), "{:?}", touches(&jump));
        assert!(keys(&jump).is_empty(), "{:?}", keys(&jump));
        let run = frame(&ctx, &mut input, vec![], true);
        assert!(touched(&run, [0.8, 0.9], true), "{:?}", touches(&run));
        assert!(keys(&run).is_empty(), "{:?}", keys(&run));
        let land = frame(&ctx, &mut input, space(false), true);
        assert!(touched(&land, [0.9, 0.8], false));
        let stop = frame(&ctx, &mut input, vec![], false);
        assert!(touched(&stop, [0.8, 0.9], false));
    }

    #[test]
    fn without_a_scheme_keys_go_as_they_are() {
        let ctx = egui::Context::default();
        let mut input = RemoteInput::default();
        let out = frame(&ctx, &mut input, vec![key(Key::W, true)], false);
        assert_eq!(keys(&out), [("w".into(), DOWN)]);
        let out = frame(&ctx, &mut input, space(true), false);
        assert_eq!(keys(&out), [(" ".into(), DOWN)]);
        let out = frame(&ctx, &mut input, space(false), true);
        assert_eq!(keys(&out), [("Shift".into(), DOWN), (" ".into(), UP)]);
        let out = frame(&ctx, &mut input, vec![], false);
        assert_eq!(keys(&out), [("Shift".into(), UP)]);
        assert!(touches(&out).is_empty());
    }

    /// The host turned its controls off (or deleted them): it passes the
    /// space bar and Shift to Android as keys, and so must the client,
    /// instead of pressing the old scheme's buttons.
    #[test]
    fn controls_the_host_turned_off_are_not_applied_here() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("host.json");
        let ctx = egui::Context::default();
        let mut input = RemoteInput::default();
        input.apply_scheme(&scheme(SCHEME), &file);
        let held = frame(&ctx, &mut input, space(true), false);
        assert!(touched(&held, [0.9, 0.8], true));
        // The finger held by the old scheme is lifted.
        let released = input.apply_scheme(&scheme(""), &file);
        assert!(touched(&released, [0.9, 0.8], false));
        let out = frame(&ctx, &mut input, space(false), false);
        assert!(touches(&out).is_empty());
        let out = frame(&ctx, &mut input, space(true), true);
        assert_eq!(
            keys(&out),
            [("Shift".into(), DOWN), (" ".into(), DOWN)],
            "{:?}",
            touches(&out)
        );
        assert!(touches(&out).is_empty());
    }
}
