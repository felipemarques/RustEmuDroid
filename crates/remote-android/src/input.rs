//! The phone's fingers and keys in the form the computer expects: each
//! finger keeps one contact id from 0 to 15 while it is down, and keys go by
//! the names the engine knows.
use remote_core::proto::{Contact, Touch};

/// Contact ids 0 to this.
pub const MAX_CONTACT: u32 = 15;

/// Which contact id each of the phone's fingers holds.
#[derive(Default)]
pub struct Fingers {
    /// The phone's pointer id in each contact slot.
    slots: [Option<i32>; MAX_CONTACT as usize + 1],
}

impl Fingers {
    fn slot(&mut self, pointer: i32, down: bool) -> Option<u32> {
        if let Some(i) = self.slots.iter().position(|s| *s == Some(pointer)) {
            if !down {
                self.slots[i] = None;
            }
            return Some(i as u32);
        }
        // A finger lifted without being seen down changes nothing.
        if !down {
            return None;
        }
        let free = self.slots.iter().position(Option::is_none)?;
        self.slots[free] = Some(pointer);
        Some(free as u32)
    }

    /// One touch event of the phone: its fingers' pointer ids, their
    /// positions as fractions of the picture (`x`, `y` pairs) and whether
    /// each is down. Returns the messages to send: all fingers of one event
    /// travel together.
    pub fn event(&mut self, pointers: &[i32], positions: &[f32], down: &[bool]) -> Vec<Touch> {
        let mut contacts: Vec<Contact> = vec![];
        for (i, pointer) in pointers.iter().enumerate() {
            let (Some(x), Some(y), Some(down)) =
                (positions.get(i * 2), positions.get(i * 2 + 1), down.get(i))
            else {
                break;
            };
            if !x.is_finite() || !y.is_finite() {
                continue;
            }
            let Some(id) = self.slot(*pointer, *down) else {
                continue;
            };
            if contacts.iter().any(|c| c.id == id) {
                continue;
            }
            contacts.push(Contact {
                id,
                x: x.clamp(0.0, 1.0),
                y: y.clamp(0.0, 1.0),
                down: *down,
            });
        }
        if contacts.is_empty() {
            vec![]
        } else {
            vec![Touch { contacts }]
        }
    }

    /// Lifts every finger still down, for when the picture goes away.
    pub fn release(&mut self) -> Vec<Touch> {
        let contacts: Vec<Contact> = self
            .slots
            .iter_mut()
            .enumerate()
            .filter_map(|(i, slot)| {
                slot.take().map(|_| Contact {
                    id: i as u32,
                    x: 0.5,
                    y: 0.5,
                    down: false,
                })
            })
            .collect();
        if contacts.is_empty() {
            vec![]
        } else {
            vec![Touch { contacts }]
        }
    }
}

/// The engine's name for an Android key code, for keyboards and the
/// buttons of game controllers that act as keys.
pub fn key_name(code: i32) -> Option<String> {
    let name = match code {
        // KEYCODE_A to KEYCODE_Z.
        29..=54 => return Some(((b'a' + (code - 29) as u8) as char).to_string()),
        // KEYCODE_0 to KEYCODE_9.
        7..=16 => return Some(((b'0' + (code - 7) as u8) as char).to_string()),
        // KEYCODE_ESCAPE and KEYCODE_BACK.
        111 | 4 => "GoBack",
        3 => "GoHome",
        187 => "AppSwitch",
        19 => "ArrowUp",
        20 => "ArrowDown",
        21 => "ArrowLeft",
        22 => "ArrowRight",
        62 => " ",
        67 => "Backspace",
        112 => "Delete",
        61 => "Tab",
        66 | 160 => "Enter",
        59 | 60 => "Shift",
        113 | 114 => "Control",
        57 | 58 => "Alt",
        // Punctuation the engine takes as text.
        55 => ",",
        56 => ".",
        69 => "-",
        70 => "=",
        71 => "[",
        72 => "]",
        73 => "\\",
        74 => ";",
        75 => "'",
        76 => "/",
        68 => "`",
        _ => return None,
    };
    Some(name.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingers_keep_their_contact_while_down() {
        let mut fingers = Fingers::default();
        // First finger down, second finger down, both move, first lifts.
        let first = fingers.event(&[0], &[0.1, 0.2], &[true]);
        assert_eq!(first[0].contacts[0].id, 0);
        let second = fingers.event(&[5], &[0.5, 0.5], &[true]);
        assert_eq!(second[0].contacts[0].id, 1);
        let moved = fingers.event(&[0, 5], &[0.2, 0.2, 0.6, 0.6], &[true, true]);
        assert_eq!(moved.len(), 1);
        assert_eq!(
            moved[0]
                .contacts
                .iter()
                .map(|c| (c.id, c.down))
                .collect::<Vec<_>>(),
            [(0, true), (1, true)]
        );
        let lifted = fingers.event(&[0], &[0.2, 0.2], &[false]);
        assert_eq!(lifted[0].contacts[0].id, 0);
        assert!(!lifted[0].contacts[0].down);
        // A new finger takes the free id.
        let third = fingers.event(&[9], &[0.3, 0.3], &[true]);
        assert_eq!(third[0].contacts[0].id, 0);
        // Everything still down is lifted.
        let released = fingers.release();
        assert_eq!(released[0].contacts.len(), 2);
        assert!(released[0].contacts.iter().all(|c| !c.down));
        assert!(fingers.release().is_empty());
    }

    #[test]
    fn odd_input_is_dropped_and_positions_stay_on_the_picture() {
        let mut fingers = Fingers::default();
        // Lifting a finger never seen down sends nothing.
        assert!(fingers.event(&[3], &[0.5, 0.5], &[false]).is_empty());
        assert!(fingers.event(&[1], &[f32::NAN, 0.5], &[true]).is_empty());
        // Arrays of different lengths stop at the shortest.
        let touch = fingers.event(&[1, 2], &[1.5, -0.5], &[true, true]);
        assert_eq!(touch[0].contacts.len(), 1);
        assert_eq!((touch[0].contacts[0].x, touch[0].contacts[0].y), (1.0, 0.0));
        // Sixteen fingers at most.
        let mut many = Fingers::default();
        for pointer in 0..20 {
            let sent = many.event(&[pointer], &[0.5, 0.5], &[true]);
            assert_eq!(sent.is_empty(), pointer > 15);
        }
    }

    #[test]
    fn android_key_codes_get_the_engines_names() {
        assert_eq!(key_name(29).as_deref(), Some("a"));
        assert_eq!(key_name(54).as_deref(), Some("z"));
        assert_eq!(key_name(7).as_deref(), Some("0"));
        assert_eq!(key_name(16).as_deref(), Some("9"));
        assert_eq!(key_name(4).as_deref(), Some("GoBack"));
        assert_eq!(key_name(66).as_deref(), Some("Enter"));
        assert_eq!(key_name(62).as_deref(), Some(" "));
        assert_eq!(key_name(0), None);
    }
}
