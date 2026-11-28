//! A remote device's input on its way to Android: touches in the engine's
//! coordinates and keys by name, through the host's own channel to the
//! engine. The remote device's fingers get engine ids from 16 up, so they
//! never collide with the fingers of the person at the computer: both can
//! play at once.
use super::engine::EngineLink;
use crate::display::engine_rpc::{
    Empty, Keyboard, KeyboardText, Touch, TouchEvent, authorized, normalized_to_engine,
};
use remote_core::proto::{self, KeyEvent};
use std::collections::BTreeMap;
use tokio::sync::mpsc;
use tonic::{client::Grpc, codec::ProstCodec, codegen::http::uri::PathAndQuery};

/// Added to a remote contact's id.
pub(super) const ID_OFFSET: i32 = 16;
/// Remote contact ids are 0 to this.
pub(super) const MAX_CONTACT: u32 = 15;
const PRESSED: i32 = 1024;

/// What goes to the engine.
#[derive(Debug, PartialEq)]
pub(super) enum EngineInput {
    Touch(TouchEvent),
    Key(Keyboard),
    Text(String),
}

/// Turns a remote device's messages into engine input and remembers what is
/// held, so that it can all be let go when the session ends.
#[derive(Default)]
pub(super) struct Contacts {
    /// Fingers down: remote id to the last engine position.
    down: BTreeMap<u32, (i32, i32)>,
    keys: Vec<String>,
}

impl Contacts {
    /// `native` is the Android screen as shown, in pixels, and `rotation`
    /// the engine's quarter turns.
    pub(super) fn touch(
        &mut self,
        message: &proto::Touch,
        native: [usize; 2],
        rotation: i32,
    ) -> Option<EngineInput> {
        let mut touches = vec![];
        for contact in &message.contacts {
            if contact.id > MAX_CONTACT || !contact.x.is_finite() || !contact.y.is_finite() {
                continue;
            }
            let (x, y) = normalized_to_engine([contact.x, contact.y], native, rotation);
            if touches
                .iter()
                .any(|t: &Touch| t.identifier == contact.id as i32 + ID_OFFSET)
            {
                continue;
            }
            if contact.down {
                self.down.insert(contact.id, (x, y));
            } else if self.down.remove(&contact.id).is_none() {
                // Lifting a finger that is not down changes nothing.
                continue;
            }
            touches.push(Touch {
                x,
                y,
                identifier: contact.id as i32 + ID_OFFSET,
                pressure: if contact.down { PRESSED } else { 0 },
            });
        }
        (!touches.is_empty()).then_some(EngineInput::Touch(TouchEvent { touches }))
    }

    pub(super) fn key(&mut self, message: &proto::Key) -> Option<EngineInput> {
        let name = message.key.trim();
        if name.is_empty() || name.len() > 32 {
            return None;
        }
        let event = KeyEvent::try_from(message.event).ok()?;
        match event {
            KeyEvent::Down => {
                if !self.keys.iter().any(|k| k == name) {
                    self.keys.push(name.to_owned());
                }
            }
            KeyEvent::Up => self.keys.retain(|k| k != name),
            KeyEvent::Press => {}
        }
        Some(EngineInput::Key(Keyboard {
            event: event as i32,
            key: name.to_owned(),
        }))
    }

    /// Lets go of every finger and key the remote device holds.
    pub(super) fn release(&mut self) -> Vec<EngineInput> {
        let mut out = vec![];
        let touches: Vec<Touch> = std::mem::take(&mut self.down)
            .into_iter()
            .map(|(id, (x, y))| Touch {
                x,
                y,
                identifier: id as i32 + ID_OFFSET,
                pressure: 0,
            })
            .collect();
        if !touches.is_empty() {
            out.push(EngineInput::Touch(TouchEvent { touches }));
        }
        for key in std::mem::take(&mut self.keys) {
            out.push(EngineInput::Key(Keyboard {
                event: KeyEvent::Up as i32,
                key,
            }));
        }
        out
    }
}

pub(super) fn text(message: &proto::Text) -> Option<EngineInput> {
    let text: String = message.text.chars().take(256).collect();
    (!text.is_empty()).then_some(EngineInput::Text(text))
}

/// Delivers input to the engine until `input` closes.
pub(super) async fn run(
    engine: EngineLink,
    mut input: mpsc::UnboundedReceiver<EngineInput>,
) -> Result<(), String> {
    let (channel, token) = engine.connect().await?;
    let mut client = Grpc::new(channel);
    while let Some(event) = input.recv().await {
        client.ready().await.map_err(|e| e.to_string())?;
        let result: Result<tonic::Response<Empty>, _> = match event {
            EngineInput::Touch(touch) => {
                client
                    .unary(
                        authorized(touch, &token),
                        PathAndQuery::from_static(
                            "/android.emulation.control.EmulatorController/sendTouch",
                        ),
                        ProstCodec::default(),
                    )
                    .await
            }
            EngineInput::Key(key) => {
                client
                    .unary(
                        authorized(key, &token),
                        PathAndQuery::from_static(
                            "/android.emulation.control.EmulatorController/sendKey",
                        ),
                        ProstCodec::default(),
                    )
                    .await
            }
            EngineInput::Text(text) => {
                client
                    .unary(
                        authorized(KeyboardText { text }, &token),
                        PathAndQuery::from_static(
                            "/android.emulation.control.EmulatorController/sendKey",
                        ),
                        ProstCodec::default(),
                    )
                    .await
            }
        };
        result.map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use remote_core::proto::Contact;

    fn contact(id: u32, x: f32, y: f32, down: bool) -> Contact {
        Contact { id, x, y, down }
    }

    fn touches(input: Option<EngineInput>) -> Vec<Touch> {
        match input {
            Some(EngineInput::Touch(event)) => event.touches,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn remote_fingers_get_their_own_ids_and_engine_coordinates() {
        let mut contacts = Contacts::default();
        let message = proto::Touch {
            contacts: vec![contact(0, 0.5, 0.5, true), contact(3, 1.0, 0.0, true)],
        };
        let sent = touches(contacts.touch(&message, [1600, 900], 0));
        assert_eq!(
            sent,
            vec![
                Touch {
                    x: 800,
                    y: 450,
                    identifier: 16,
                    pressure: 1024
                },
                Touch {
                    x: 1599,
                    y: 0,
                    identifier: 19,
                    pressure: 1024
                },
            ]
        );
        // The screen turned: the same point lands elsewhere in the engine.
        let moved = proto::Touch {
            contacts: vec![contact(0, 0.0, 0.0, true)],
        };
        assert_eq!(
            touches(contacts.touch(&moved, [1600, 900], 1))[0],
            Touch {
                x: 899,
                y: 0,
                identifier: 16,
                pressure: 1024
            }
        );
    }

    #[test]
    fn bad_contacts_are_ignored_and_a_lift_needs_a_finger() {
        let mut contacts = Contacts::default();
        let message = proto::Touch {
            contacts: vec![
                contact(16, 0.5, 0.5, true),
                contact(1, f32::NAN, 0.5, true),
                contact(2, 0.5, 0.5, false),
            ],
        };
        assert_eq!(contacts.touch(&message, [100, 100], 0), None);
    }

    #[test]
    fn everything_held_is_let_go() {
        let mut contacts = Contacts::default();
        contacts.touch(
            &proto::Touch {
                contacts: vec![contact(2, 0.1, 0.2, true), contact(5, 0.3, 0.4, true)],
            },
            [1000, 1000],
            0,
        );
        contacts.touch(
            &proto::Touch {
                contacts: vec![contact(5, 0.3, 0.4, false)],
            },
            [1000, 1000],
            0,
        );
        for (name, event) in [("KeyW", KeyEvent::Down), ("KeyA", KeyEvent::Down)] {
            contacts.key(&proto::Key {
                key: name.into(),
                event: event as i32,
            });
        }
        contacts.key(&proto::Key {
            key: "KeyA".into(),
            event: KeyEvent::Up as i32,
        });
        let released = contacts.release();
        assert_eq!(
            released,
            vec![
                EngineInput::Touch(TouchEvent {
                    touches: vec![Touch {
                        x: 100,
                        y: 200,
                        identifier: 18,
                        pressure: 0
                    }]
                }),
                EngineInput::Key(Keyboard {
                    event: KeyEvent::Up as i32,
                    key: "KeyW".into()
                }),
            ]
        );
        assert!(contacts.release().is_empty());
    }

    #[test]
    fn keys_and_text_are_checked() {
        let mut contacts = Contacts::default();
        assert_eq!(
            contacts.key(&proto::Key {
                key: "".into(),
                event: 0
            }),
            None
        );
        assert_eq!(
            contacts.key(&proto::Key {
                key: "Enter".into(),
                event: 9
            }),
            None
        );
        assert_eq!(
            text(&proto::Text {
                text: "olá".into()
            }),
            Some(EngineInput::Text("olá".into()))
        );
        assert_eq!(text(&proto::Text { text: "".into() }), None);
    }
}
