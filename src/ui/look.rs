//! The accent colour and corner style chosen by the person, one setting for
//! Android Home and the desktop window.
//!
//! The choice is saved in `launcher.json` under `look`. Home keeps a copy in
//! its own preferences and can change it from its Theme tab: the client sends
//! its choice with [`sync_args`] when Home is prepared, when Settings saves a
//! new one, and every few seconds while Home is in front. Home answers with
//! the look it shows (see [`parse_reply`]); a choice made in Home since the
//! last exchange wins over the client's unless the client forces its own.

use eframe::egui::{self, Color32, Sense, Stroke, vec2};
use serde::{Deserialize, Serialize};

use super::{Launcher, Locale, settings::write_json, theme};

/// The component and action of Home's receiver for the look.
pub(crate) const RECEIVER: &str = "org.rustemudroid.home/.HomeLocaleReceiver";
pub(crate) const SYNC_ACTION: &str = "org.rustemudroid.home.SYNC_LOOK";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Accent {
    #[default]
    Orange,
    Magenta,
    Cyan,
    Violet,
    Amber,
    Green,
}

impl Accent {
    pub(crate) const ALL: [Self; 6] = [
        Self::Orange,
        Self::Magenta,
        Self::Cyan,
        Self::Violet,
        Self::Amber,
        Self::Green,
    ];

    /// The name saved in `launcher.json` and sent to Home.
    pub(crate) const fn tag(self) -> &'static str {
        match self {
            Self::Orange => "orange",
            Self::Magenta => "magenta",
            Self::Cyan => "cyan",
            Self::Violet => "violet",
            Self::Amber => "amber",
            Self::Green => "green",
        }
    }

    pub(crate) fn from_tag(tag: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|accent| accent.tag() == tag)
    }

    pub(crate) const fn rgb(self) -> [u8; 3] {
        match self {
            Self::Orange => [0xff, 0x7a, 0x3d],
            Self::Magenta => [0xff, 0x3d, 0x6e],
            Self::Cyan => [0x00, 0xe5, 0xc8],
            Self::Violet => [0x8a, 0x5c, 0xff],
            Self::Amber => [0xff, 0xcc, 0x33],
            Self::Green => [0x3d, 0xdc, 0x97],
        }
    }

    pub(crate) fn color(self) -> Color32 {
        let [r, g, b] = self.rgb();
        Color32::from_rgb(r, g, b)
    }

    pub(crate) fn label(self, l: Locale) -> &'static str {
        match self {
            Self::Orange => l.pick("Laranja", "Orange", "Naranja"),
            Self::Magenta => l.pick("Magenta", "Magenta", "Magenta"),
            Self::Cyan => l.pick("Ciano", "Cyan", "Cian"),
            Self::Violet => l.pick("Violeta", "Violet", "Violeta"),
            Self::Amber => l.pick("Âmbar", "Amber", "Ámbar"),
            Self::Green => l.pick("Verde", "Green", "Verde"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Corners {
    /// Cut diagonally at the top left and bottom right.
    #[default]
    Angular,
    Rounded,
}

impl Corners {
    pub(crate) const fn tag(self) -> &'static str {
        match self {
            Self::Angular => "angular",
            Self::Rounded => "rounded",
        }
    }

    pub(crate) fn from_tag(tag: &str) -> Option<Self> {
        [Self::Angular, Self::Rounded]
            .into_iter()
            .find(|corners| corners.tag() == tag)
    }

    pub(crate) fn label(self, l: Locale) -> &'static str {
        match self {
            Self::Angular => l.pick("Cantos angulares", "Angular corners", "Esquinas angulares"),
            Self::Rounded => l.pick(
                "Cantos arredondados",
                "Rounded corners",
                "Esquinas redondeadas",
            ),
        }
    }
}

/// Saved as `"look": {"accent": "orange", "corners": "angular"}`. Older
/// files have no `look` and a value this client does not know is read as
/// its default, so neither resets the rest of the file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct Look {
    #[serde(default, deserialize_with = "lenient")]
    pub accent: Accent,
    #[serde(default, deserialize_with = "lenient")]
    pub corners: Corners,
}

impl Look {
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

fn lenient<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// The `adb` arguments that hand `look` to Home. With `force` Home takes it
/// even when the person changed the look in Home since the last exchange.
pub(crate) fn sync_args(look: Look, force: bool) -> Vec<String> {
    [
        "shell",
        "am",
        "broadcast",
        "--user",
        "current",
        "-n",
        RECEIVER,
        "-a",
        SYNC_ACTION,
        "--es",
        "accent",
        look.accent.tag(),
        "--es",
        "corners",
        look.corners.tag(),
        "--ez",
        "force",
        if force { "true" } else { "false" },
    ]
    .map(str::to_owned)
    .into()
}

/// The look Home confirmed, from `am broadcast`'s
/// `Broadcast completed: result=-1, data="accent=cyan corners=rounded"`.
pub(crate) fn parse_reply(reply: &str) -> Option<Look> {
    let rest = reply
        .lines()
        .find_map(|line| line.trim().strip_prefix("Broadcast completed: result="))?;
    let (code, rest) = rest.split_once(',')?;
    if code.trim() != "-1" {
        return None;
    }
    let data = rest.trim().strip_prefix("data=\"")?.strip_suffix('"')?;
    let (mut accent, mut corners) = (None, None);
    for pair in data.split_whitespace() {
        match pair.split_once('=') {
            Some(("accent", value)) => accent = Accent::from_tag(value),
            Some(("corners", value)) => corners = Corners::from_tag(value),
            _ => {}
        }
    }
    Some(Look {
        accent: accent?,
        corners: corners?,
    })
}

/// Whether the client takes the look Home answered with: Home kept a choice
/// of its own (`home` differs from what was `sent`) and the client's look
/// has not changed since it sent its own.
pub(crate) fn adopt(current: Look, sent: Look, home: Look) -> bool {
    home != sent && current == sent
}

impl Launcher {
    /// The look the window shows: the one an open Settings dialog would
    /// save, else the saved one.
    pub(super) fn shown_look(&self) -> Look {
        self.settings
            .as_ref()
            .map_or(self.config.look, |draft| draft.look)
    }

    /// Takes a look chosen in Home's Theme tab and saves it.
    pub(super) fn adopt_home_look(&mut self, sent: Look, home: Look) {
        if !adopt(self.config.look, sent, home) {
            return;
        }
        self.config.look = home;
        // An open Settings dialog that did not touch the look follows it.
        if let Some(draft) = &mut self.settings
            && draft.look == sent
        {
            draft.look = home;
        }
        if let Some(controls) = &mut self.controls {
            controls.set_look(home);
        }
        if let Err(error) = write_json(&self.prefs_file, &self.config) {
            self.status = error.to_string();
        }
    }
}

/// The Settings row for the look: the six accents and the corner style.
pub(super) fn setting(ui: &mut egui::Ui, look: &mut Look, l: Locale) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(10., 10.);
        for accent in Accent::ALL {
            let (rect, response) = ui.allocate_exact_size(vec2(36., 36.), Sense::click());
            let selected = look.accent == accent;
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::RadioButton,
                    true,
                    selected,
                    accent.label(l),
                )
            });
            let response = response.on_hover_text(accent.label(l));
            if response.clicked() {
                look.accent = accent;
            }
            let shape = rect.shrink(4.);
            paint_shape(ui.painter(), shape, look.corners, accent.color(), None);
            if selected || response.has_focus() {
                paint_shape(
                    ui.painter(),
                    rect.shrink(0.5),
                    look.corners,
                    Color32::TRANSPARENT,
                    Some(Stroke::new(2_f32, theme::TEXT)),
                );
            }
        }
    });
    ui.add_space(10.);
    theme::segmented(
        ui,
        &mut look.corners,
        &[
            (Corners::Angular, Corners::Angular.label(l)),
            (Corners::Rounded, Corners::Rounded.label(l)),
        ],
    );
    theme::label(
        ui,
        l.pick(
            "Vale para a tela inicial do Android e para esta janela. Também pode ser trocado na aba Tema do Android.",
            "Applies to Android's home screen and to this window. It can also be changed in Android's Theme tab.",
            "Se aplica a la pantalla de inicio de Android y a esta ventana. También se puede cambiar en la pestaña Tema de Android.",
        ),
    );
}

/// A swatch with the chosen corner style: cut at the top left and bottom
/// right, or rounded.
fn paint_shape(
    painter: &egui::Painter,
    rect: egui::Rect,
    corners: Corners,
    fill: Color32,
    stroke: Option<Stroke>,
) {
    match corners {
        Corners::Rounded => {
            painter.rect_filled(rect, 7., fill);
            if let Some(stroke) = stroke {
                painter.rect_stroke(rect, 7., stroke, egui::StrokeKind::Inside);
            }
        }
        Corners::Angular => {
            let cut = rect.width().min(rect.height()) * 0.22;
            let points = vec![
                rect.left_top() + vec2(cut, 0.),
                rect.right_top(),
                rect.right_bottom() - vec2(0., cut),
                rect.right_bottom() - vec2(cut, 0.),
                rect.left_bottom(),
                rect.left_top() + vec2(0., cut),
            ];
            let stroke = stroke.unwrap_or(Stroke::NONE);
            if fill == Color32::TRANSPARENT {
                painter.add(egui::Shape::closed_line(points, stroke));
            } else {
                painter.add(egui::Shape::convex_polygon(points, fill, stroke));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_look_is_orange_with_angular_corners() {
        let look = Look::default();
        assert_eq!(look.accent, Accent::Orange);
        assert_eq!(look.corners, Corners::Angular);
        assert_eq!(look.accent.rgb(), [0xff, 0x7a, 0x3d]);
        assert_eq!(
            serde_json::to_value(look).unwrap(),
            serde_json::json!({"accent": "orange", "corners": "angular"})
        );
    }

    #[test]
    fn every_look_round_trips_and_unknown_values_fall_back() {
        for accent in Accent::ALL {
            for corners in [Corners::Angular, Corners::Rounded] {
                let look = Look { accent, corners };
                let json = serde_json::to_string(&look).unwrap();
                assert_eq!(serde_json::from_str::<Look>(&json).unwrap(), look);
                assert_eq!(Accent::from_tag(accent.tag()), Some(accent));
                assert_eq!(Corners::from_tag(corners.tag()), Some(corners));
            }
        }
        let odd: Look =
            serde_json::from_str(r#"{"accent": "teal", "corners": 3, "extra": true}"#).unwrap();
        assert_eq!(odd, Look::default());
        let partial: Look = serde_json::from_str(r#"{"corners": "rounded"}"#).unwrap();
        assert_eq!(partial.accent, Accent::Orange);
        assert_eq!(partial.corners, Corners::Rounded);
    }

    #[test]
    fn accent_text_on_the_accent_meets_contrast() {
        fn luminance([r, g, b]: [u8; 3]) -> f64 {
            let channel = |c: u8| {
                let c = f64::from(c) / 255.;
                if c <= 0.03928 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
        }
        // Home writes on accent fills with this ink.
        let ink = luminance([0x0b, 0x0d, 0x11]);
        for accent in Accent::ALL {
            let ratio = (luminance(accent.rgb()) + 0.05) / (ink + 0.05);
            assert!(ratio >= 4.5, "{accent:?}: {ratio:.2}");
        }
    }

    #[test]
    fn the_message_to_home_names_the_look_and_whether_it_is_forced() {
        let look = Look {
            accent: Accent::Violet,
            corners: Corners::Rounded,
        };
        let args = sync_args(look, false);
        assert_eq!(
            args,
            [
                "shell",
                "am",
                "broadcast",
                "--user",
                "current",
                "-n",
                "org.rustemudroid.home/.HomeLocaleReceiver",
                "-a",
                "org.rustemudroid.home.SYNC_LOOK",
                "--es",
                "accent",
                "violet",
                "--es",
                "corners",
                "rounded",
                "--ez",
                "force",
                "false",
            ]
        );
        assert_eq!(sync_args(look, true).last().unwrap(), "true");
        // The receiver of the locale, so a Home without it refuses neither.
        assert!(
            include_str!("../../android/home/HomeLocaleReceiver.java")
                .contains("\"org.rustemudroid.home.SYNC_LOOK\"")
        );
    }

    #[test]
    fn home_replies_are_read_only_when_confirmed() {
        let reply = "Broadcasting: Intent { act=org.rustemudroid.home.SYNC_LOOK flg=0x400000 cmp=org.rustemudroid.home/.HomeLocaleReceiver (has extras) }\n\
                     Broadcast completed: result=-1, data=\"accent=cyan corners=rounded\"";
        assert_eq!(
            parse_reply(reply),
            Some(Look {
                accent: Accent::Cyan,
                corners: Corners::Rounded
            })
        );
        // An older Home has no receiver for it: nothing confirmed.
        assert_eq!(parse_reply("Broadcast completed: result=0"), None);
        assert_eq!(
            parse_reply("Broadcast completed: result=-1, data=\"accent=teal corners=angular\""),
            None
        );
        assert_eq!(
            parse_reply("Broadcast completed: result=0, data=\"accent=cyan corners=rounded\""),
            None
        );
    }

    #[test]
    fn a_look_from_home_is_taken_only_when_home_changed_it_and_the_client_did_not() {
        let orange = Look::default();
        let cyan = Look {
            accent: Accent::Cyan,
            ..orange
        };
        let rounded = Look {
            corners: Corners::Rounded,
            ..orange
        };
        // Home confirmed what the client sent.
        assert!(!adopt(orange, orange, orange));
        // The person picked cyan in Home.
        assert!(adopt(orange, orange, cyan));
        // The person saved rounded in Settings while the question was out.
        assert!(!adopt(rounded, orange, cyan));
    }
}
