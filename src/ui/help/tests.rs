use super::games::{self, Actor, Section};
use super::{HelpTab, Span, spans, start};
use crate::game_profiles::{CardClass, Catalog, GlesDriver, OVERRIDES_FILE, Origin};
use crate::ui::{LaunchConfig, Launcher, Locale, theme};
use eframe::egui::{self, Pos2, Rect, Vec2, vec2};

/// Names that stay out of the client outside benchmark material: games,
/// stores, engines, companies and hardware vendors. Kept as the byte length
/// and SHA-256 of each case-sensitive name, so this file names none of them;
/// the Android package IDs of the built-in table (lower case) stay allowed.
const DENIED: &[(usize, &str)] = &[
    (
        10,
        "36da3a1951b62a9074c42b6be53fcf145b54054c9d60149b38a49ca7f1923a91",
    ),
    (
        6,
        "ce770667e5f9b0d8f55367bb79419689d90c48451bb33f079f3a9a72ae132de8",
    ),
    (
        6,
        "ad9ac242897f706ac3d2df81ec3371d9dcc997af46dba2daf3ed66a583c7261a",
    ),
    (
        5,
        "1e8e6d7512420b9623816a2e3552ff5d07dc0d416cd85eb1e17917a2dd3de713",
    ),
    (
        10,
        "8710257e833cb13e316d39d16ed86e7f5383d09002c65f9da70f488889a6e2d8",
    ),
    (
        7,
        "6a6f37e50f2952bc807d1e6c7a27591bf6467f82cd96758e623cdd069c6913da",
    ),
    (
        4,
        "6bcf428ba90b6c2ac0d0306c5e58a5814acd42ccfcd72d244ca449fdabf04b02",
    ),
    (
        9,
        "d88454ec255c0e93c8542ad9382774dae224bc6bd051c0ea0d333f63de18a089",
    ),
    (
        6,
        "ce4986f05bced29287e449a0f7d435009bd1f8f98909155cf207d23b9e282178",
    ),
    (
        14,
        "a78d511565f8ca4f3ac5a02cd20f599a03f68d74a9ed7ece139ab5157e93493e",
    ),
    (
        7,
        "457fd19efcbf45e6886ffbe0ff9230d539b65f85a020d27b8a7af254f92c4c75",
    ),
    (
        7,
        "4accc108d604f4aec542d222e158562dadbe77b5893d0aada0faab6ef6a77c2f",
    ),
    (
        6,
        "c0fdee58e77e417fff99a00a870c39523d4a6f742dd0f82bbfa01135a1ca79e2",
    ),
    (
        9,
        "42f3434428de946268bd87034123f9b26048a1c6727f54ff87c38a5c8bc037e4",
    ),
    (
        6,
        "0acab0cf26196f485bf3a5b77c69e1f444f5fa903139da965350ae6244fb67dc",
    ),
    (
        8,
        "d6e9b032ef19220519986e5bd048e28ffc26316daa28a4c0dfaadc27c6f90caf",
    ),
    (
        14,
        "3e8f29d2d766a334f9e01832fc8bce38c92183fe052072a83dcbb64f75c2f6b5",
    ),
    (
        11,
        "d29741291bee68421d1b426e66a7497a496cc2fd5007a4a4f90802e8deba7911",
    ),
    (
        11,
        "13cf90baf2ceb6e2833d5a90ef795fd38d395cd4c40d9de477666cb452fae80f",
    ),
    (
        12,
        "c4f4703e775e97f12a80420fd2758c589533df26936b30fa56fb8008ba3af9d6",
    ),
    (
        7,
        "1d8a0cef7d8e0a3e64617284fbf380e212e99739edcb2273b216f2b4e5b59ce0",
    ),
    (
        12,
        "4c4ec5de97c0993b3a462e45f6c34ca09c5326d7e8dc7181024acbbaad191d1b",
    ),
    (
        11,
        "aa32a9cd9df852a23bfe5931f1dd8131e926d38082ff06bad1a47a87118f5d61",
    ),
    (
        12,
        "d44cf9e4669638d26e15f35dfe30fe4f1dab96e27574fd35e0c35336141f71ab",
    ),
    (
        7,
        "6fab0a9f38cc04ea30413070af644081a289bf8602759064883fa91139b5e71e",
    ),
    (
        8,
        "2651dbf04f9974a3f7e43764622a070c897715b19c6f1f94fb96ebab6203e225",
    ),
    (
        12,
        "be052f8a5ff70eae35a7fc2fb1b23f49827b73a4bca2aec2b2b6c9037f807e6a",
    ),
    (
        14,
        "8198adea3546ad689ab92fdc0932db1df2ca1e1d89de4b155cb5f89831fbf6a9",
    ),
    (
        11,
        "262efe668a5eb9e95982cc011c50546785830060b5287a5689817a26970cf0f8",
    ),
    (
        11,
        "9503bc832b01a2a5dcc1d04507f18a021828fd3cdfa514960944e6364839af98",
    ),
    (
        6,
        "0890f456684a70f1a9f1dbcee40c1fe847b76f338581a9a1d9202c76b1c175f4",
    ),
    (
        6,
        "f96dcd14273d3eb067b188a7536c7ce8cde51374525d0d2822aa8d7a534248b4",
    ),
    (
        7,
        "c18b76de8fbc1602297cb32b4bc8d099fb60387e8cbccbcfed4370b08eab839c",
    ),
    (
        3,
        "75f04b84337d0c5b577fa0db60c1db8c6e02503b4260e888fd57f4ab5a0a0491",
    ),
    (
        6,
        "80cb96a893d92d17e51c564f58cac3b9b3916218f9861f3bd5222b02eaad19fc",
    ),
    (
        3,
        "0fd3e4e71b62f7775696d50033366d824247be4337d7f35f9026c00d920e423f",
    ),
    (
        5,
        "9dbe1a97a6b445eaf33dad0eaefd2f5fcf997b64feda47d28f6b7352fd028171",
    ),
    (
        8,
        "36b77757d7b99f879dd70c256da6d3664dbaadf31b38f331a623738ecc1ba07a",
    ),
    (
        6,
        "a76484cc82165c1d58f689035a9ae5f035da4489d83b32edaa3a14ebfed2ab97",
    ),
    (
        10,
        "e46d49c9e67733343ddd8f4f2d22cb9611e8b26eff56180b6787bdbd5592367e",
    ),
    (
        9,
        "c7bac46904be785cd0c965bf5659610044f0cdb4cbb02d2ec398dc56648988fd",
    ),
    (
        7,
        "285075a02b2679248a6b4636c3328bd3097626607c3e43c0c5498258fbfa9f29",
    ),
    (
        8,
        "debedc08b5994e70960ab04385fc5f819376f4f47ad9e80991c2a984ed8808a7",
    ),
    (
        10,
        "f25c77494f54f4d7c2e8b9007292e37c5e17ac73ea48e158c7add16cb19b575f",
    ),
    (
        3,
        "30d436c2782cb5492c516d6625f0af2f769edcd5b90a8387e8c08ea4af8d6077",
    ),
];

pub(in crate::ui) fn denied_in(text: &str) -> Vec<String> {
    use sha2::{Digest, Sha256};
    let mut found = Vec::new();
    for (start, _) in text.char_indices() {
        for &(len, digest) in DENIED {
            let Some(window) = text.get(start..start + len) else {
                continue;
            };
            let hex: String = Sha256::digest(window.as_bytes())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            if hex == digest && !found.iter().any(|seen| seen == window) {
                found.push(window.to_owned());
            }
        }
    }
    found
}

pub(in crate::ui) fn app(ctx: &egui::Context, dir: &std::path::Path) -> Launcher {
    theme::install(ctx);
    let prefs = dir.join("launcher.json");
    let config = LaunchConfig::load(None, dir.into(), None, &prefs);
    let brand = ctx.load_texture(
        "test",
        egui::ColorImage::filled([1, 1], egui::Color32::WHITE),
        Default::default(),
    );
    Launcher::new(brand, config, prefs, false)
}

pub(in crate::ui) fn collect(shape: &egui::Shape, out: &mut Vec<String>) {
    match shape {
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect(shape, out)),
        egui::Shape::Text(text) => out.push(text.galley.text().to_owned()),
        _ => {}
    }
}

/// The text of the tab labels and of the current topic's page, drawn
/// `size.x` points wide and tall enough that nothing is cut. The page is
/// drawn without the window around it: the window's scroll area only shows
/// a part of it.
fn render(app: &mut Launcher, ctx: &egui::Context, size: Vec2) -> Vec<String> {
    let mut texts = Vec::new();
    let file = app.user_profiles_file();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            ..Default::default()
        };
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for tab in HelpTab::ALL {
                    ui.label(tab.label(app.config.locale));
                }
                app.help_page(ui, file.as_deref());
            });
        });
        texts.clear();
        for clipped in &output.shapes {
            collect(&clipped.shape, &mut texts);
        }
    }
    texts
}

#[test]
fn every_topic_draws_in_the_three_languages_without_third_party_names() {
    let dir = tempfile::tempdir().unwrap();
    for tab in HelpTab::ALL {
        // A narrow window (steps in a column) and a wide one (in a row); tall
        // enough that nothing is scrolled away.
        for size in [vec2(380., 30000.), vec2(800., 30000.)] {
            let mut pages = Vec::new();
            for locale in Locale::ALL {
                let ctx = egui::Context::default();
                let mut app = app(&ctx, dir.path());
                app.config.locale = locale;
                app.open_help(tab);
                let texts = render(&mut app, &ctx, size);
                assert!(app.help_open);
                assert!(texts.len() > 2, "{tab:?} {locale:?}: {texts:?}");
                let all = texts.join("\n");
                // Android package IDs of the live table are exempt.
                let prose = crate::game_profiles::built_in()
                    .iter()
                    .fold(all.clone(), |text, entry| text.replace(&entry.package, ""));
                assert!(
                    denied_in(&prose).is_empty(),
                    "{tab:?} {locale:?}: {:?}",
                    denied_in(&prose)
                );
                // Each language's own letters stay in its own page.
                let foreign: &[char] = match locale {
                    Locale::PtBr => &['ñ', '¿', '¡'],
                    Locale::EnUs => &['ç', 'ã', 'õ', 'ñ', '¿', '¡', 'á', 'é', 'í', 'ó', 'ú'],
                    Locale::EsEs => &['ç', 'ã', 'õ', 'ê', 'ô'],
                };
                assert!(
                    !all.contains(foreign),
                    "{tab:?} {locale:?}: {:?}",
                    texts.iter().find(|text| text.contains(foreign))
                );
                pages.push(texts);
            }
            // The same pieces in every language, and translated.
            assert_eq!(pages[0].len(), pages[1].len(), "{tab:?} {size:?}");
            assert_eq!(pages[1].len(), pages[2].len(), "{tab:?} {size:?}");
            // Identifiers, keys, marks, paths and package names may repeat;
            // a sentence may not.
            let sentence =
                |text: &str| text.len() > 15 && text.contains(' ') && !text.contains(['/', '\\']);
            for (a, b) in [(0, 1), (1, 2), (0, 2)] {
                let same: Vec<_> = pages[a]
                    .iter()
                    .zip(&pages[b])
                    .filter(|(x, y)| x == y && sentence(x))
                    .collect();
                assert!(same.is_empty(), "{tab:?} {size:?} {a}/{b}: {same:?}");
            }
        }
    }
}

#[test]
fn the_game_page_lists_the_profiles_loaded_now() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join(OVERRIDES_FILE),
        games::example_json(Locale::EnUs),
    )
    .unwrap();
    let ctx = egui::Context::default();
    let mut app = app(&ctx, dir.path());
    app.config.locale = Locale::EnUs;
    app.open_help(HelpTab::Games);
    let all = render(&mut app, &ctx, vec2(1000., 30000.)).join("\n");
    for entry in crate::game_profiles::built_in() {
        assert!(all.contains(&entry.package), "{}", entry.package);
    }
    assert!(all.contains("com.example.game"));
    assert!(all.contains("your file"));
    assert!(all.contains("built in"));
    assert!(all.contains("OpenGL ES through ANGLE over Vulkan"));
    // The real place of the file, next to launcher.json.
    let file = app.user_profiles_file().unwrap();
    assert_eq!(file.file_name().unwrap(), OVERRIDES_FILE);
    assert!(all.contains(&file.display().to_string()));
    assert!(all.contains("The file already exists"));
}

#[test]
fn the_example_file_is_read_by_the_profile_parser() {
    for locale in Locale::ALL {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(OVERRIDES_FILE), games::example_json(locale)).unwrap();
        let catalog = Catalog::load(Some(dir.path()), [], locale);
        assert!(catalog.problems.is_empty(), "{:?}", catalog.problems);
        let user: Vec<_> = catalog
            .entries()
            .iter()
            .filter(|entry| entry.origin == Origin::User)
            .collect();
        assert_eq!(user.len(), 2);
        let game = catalog
            .resolve("com.example.game", CardClass::Unknown)
            .unwrap();
        assert_eq!(game.settings.gles_driver, Some(GlesDriver::Angle));
        let racing = catalog
            .resolve("com.example.racing", CardClass::Dedicated)
            .unwrap();
        assert_eq!(racing.settings.refresh_rate, Some(60));
    }
}

#[test]
fn topics_open_and_the_contents_scroll_to_a_section() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let mut app = app(&ctx, dir.path());
    assert!(!app.help_open);
    // The title bar and the link in Settings → Game profiles.
    app.open_help(HelpTab::Games);
    assert!(app.help_open && app.help_tab == HelpTab::Games);
    assert!(app.game_catalog.enabled());
    assert!(!app.game_catalog.entries().is_empty());
    // The table of contents asks for a section; the page scrolls once.
    for section in Section::ALL {
        app.help_jump = Some(section);
        render(&mut app, &ctx, vec2(900., 600.));
        assert_eq!(app.help_jump, None, "{section:?}");
    }
    // Opening another topic forgets a pending jump.
    app.help_jump = Some(Section::Own);
    app.open_help(HelpTab::Start);
    assert_eq!((app.help_tab, app.help_jump), (HelpTab::Start, None));
    // Every topic and section has its own name in every language.
    for locale in Locale::ALL {
        let mut names: Vec<_> = HelpTab::ALL.iter().map(|tab| tab.label(locale)).collect();
        names.extend(Section::ALL.iter().map(|section| section.title(locale)));
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count, "{locale:?}");
    }
    assert_eq!(start::steps(Locale::EnUs).len(), 6);
}

#[test]
fn the_route_shows_who_acts_and_fits_the_window() {
    let actors: Vec<_> = games::route_steps(Locale::PtBr)
        .iter()
        .map(|step| step.0)
        .collect();
    assert_eq!(
        actors,
        [
            Actor::You,
            Actor::Automatic,
            Actor::Automatic,
            Actor::Decide
        ]
    );
    assert_eq!(games::steps_per_row(300.), 1);
    assert_eq!(games::steps_per_row(520.), 2);
    assert_eq!(games::steps_per_row(720.), 4);
    // Every row is full: 4 steps divide by 1, 2 and 4.
    for width in [300., 520., 720.] {
        assert_eq!(4 % games::steps_per_row(width), 0);
    }
}

#[test]
fn paragraphs_mark_code_and_strong_text() {
    assert_eq!(
        spans("Open **Game profiles** and `game-profiles.json` now"),
        [
            ("Open ", Span::Plain),
            ("Game profiles", Span::Strong),
            (" and ", Span::Plain),
            ("game-profiles.json", Span::Code),
            (" now", Span::Plain),
        ]
    );
    assert_eq!(
        spans("**When:** `60`"),
        [
            ("When:", Span::Strong),
            (" ", Span::Plain),
            ("60", Span::Code)
        ]
    );
    assert_eq!(spans("plain"), [("plain", Span::Plain)]);
    assert_eq!(spans("`open"), [("open", Span::Code)]);
}

#[test]
fn the_help_sources_name_no_third_party_software() {
    for (name, source) in [
        ("help.rs", include_str!("../help.rs")),
        ("help/games.rs", include_str!("games.rs")),
        ("help/remote.rs", include_str!("remote.rs")),
        ("help/start.rs", include_str!("start.rs")),
        ("help/tests.rs", include_str!("tests.rs")),
    ] {
        assert!(
            denied_in(source).is_empty(),
            "{name}: {:?}",
            denied_in(source)
        );
    }
}
