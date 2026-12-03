//! Opt-in capture of the manager for the manuals, in the three languages.
//! `RUSTEMUDROID_TEST_STATE` is a data folder with instances (their state and
//! disk space are the real ones), `RUSTEMUDROID_TEST_CAPTURES` the folder for
//! `<locale>/manager.png` and `<locale>/manager-new.png`.

use super::*;
use eframe::App;
use winit::platform::windows::EventLoopBuilderExtWindows;

fn save_png(path: &Path, image: &egui::ColorImage) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut encoder = png::Encoder::new(file, image.width() as u32, image.height() as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    let rgb: Vec<u8> = image
        .pixels
        .iter()
        .flat_map(|pixel| [pixel.r(), pixel.g(), pixel.b()])
        .collect();
    writer.write_image_data(&rgb).unwrap();
}

struct Shots {
    manager: Manager,
    dir: PathBuf,
    language: usize,
    pending: bool,
    next: Instant,
}

impl App for Shots {
    fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
        for event in &raw.events {
            if let egui::Event::Screenshot { image, .. } = event {
                let dir = self.dir.join(self.manager.locale.tag());
                std::fs::create_dir_all(&dir).unwrap();
                if self.manager.dialog.is_some() {
                    save_png(&dir.join("manager-new.png"), image);
                    self.manager.dialog = None;
                    self.language += 1;
                    if let Some(locale) = Locale::ALL.get(self.language) {
                        self.manager.locale = *locale;
                    }
                } else {
                    save_png(&dir.join("manager.png"), image);
                    self.manager.dialog =
                        Some(Dialog::New(dialogs::NewInstance::new(&self.manager)));
                }
                self.pending = false;
                self.next = Instant::now() + Duration::from_millis(900);
            }
        }
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.language == Locale::ALL.len() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.manager.update(ctx, frame);
        // Waits for the measured disk space of every line.
        let measured = self.manager.disk.len() == self.manager.rows.len();
        if measured && !self.pending && Instant::now() >= self.next {
            self.pending = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        ctx.request_repaint_after(Duration::from_millis(30));
    }
}

#[test]
#[ignore = "opens the manager on a chosen data folder and captures it in three languages"]
fn capture_localized_manager() {
    let base = PathBuf::from(
        std::env::var_os("RUSTEMUDROID_TEST_STATE").expect("choose a data folder with instances"),
    );
    let dir = PathBuf::from(
        std::env::var_os("RUSTEMUDROID_TEST_CAPTURES").expect("choose a capture directory"),
    );
    let icon =
        eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/rustemudroid.png"))
            .unwrap();
    let brand = egui::ColorImage::from_rgba_unmultiplied(
        [icon.width as usize, icon.height as usize],
        &icon.rgba,
    );
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_decorations(false)
            .with_inner_size([1280.0, 800.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    options.event_loop_builder = Some(Box::new(|builder| {
        builder.with_any_thread(true);
    }));
    let locale = Locale::ALL[0];
    eframe::run_native(
        TITLE,
        options,
        Box::new(move |creation| {
            let texture = super::super::install_window(creation, brand);
            style::install(&creation.egui_ctx);
            let launch = Launch {
                base: base.clone(),
                sdk: None,
                locale: Some(locale),
            };
            let mut manager = Manager::new(texture, base, None, launch, locale);
            // The question about new versions is not part of the pictures.
            manager.updates.set_checking(false);
            // Shows the selection as it looks in use.
            if let Some(first) = manager.rows.first() {
                manager.selected.insert(first.instance.id.clone());
            }
            Ok(Box::new(Shots {
                manager,
                dir,
                language: 0,
                pending: false,
                next: Instant::now() + Duration::from_millis(1500),
            }))
        }),
    )
    .unwrap();
}
