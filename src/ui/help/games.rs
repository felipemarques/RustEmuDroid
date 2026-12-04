//! Help → Games and profiles: what the client does when a game opens, where
//! its game profiles are, the profiles loaded now and how to add your own.
use super::{Locale, MINT, MUTED, bullet, item, note, prose, section_title, subtitle};
use crate::game_profiles::{Catalog, Origin};
use crate::ui::{ERROR, theme};
use eframe::egui::{self, Color32, RichText, Stroke, vec2};
use std::path::Path;

/// The sections of the page, in order, for its table of contents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui) enum Section {
    Route,
    Where,
    Kinds,
    Loaded,
    Own,
    Store,
    Other,
}

impl Section {
    pub(in crate::ui) const ALL: [Self; 7] = [
        Self::Route,
        Self::Where,
        Self::Kinds,
        Self::Loaded,
        Self::Own,
        Self::Store,
        Self::Other,
    ];

    pub(in crate::ui) fn title(self, l: Locale) -> &'static str {
        match self {
            Self::Route => l.pick(
                "O que acontece quando você abre um jogo",
                "What happens when you open a game",
                "Qué pasa cuando abres un juego",
            ),
            Self::Where => l.pick(
                "Onde ficam os perfis",
                "Where the profiles are",
                "Dónde están los perfiles",
            ),
            Self::Kinds => l.pick(
                "Os quatro tipos de ajuste",
                "The four kinds of adjustment",
                "Los cuatro tipos de ajuste",
            ),
            Self::Loaded => l.pick(
                "Perfis carregados agora",
                "Profiles loaded right now",
                "Perfiles cargados ahora",
            ),
            Self::Own => l.pick(
                "Quando e como criar seu próprio perfil",
                "When and how to create your own profile",
                "Cuándo y cómo crear tu propio perfil",
            ),
            Self::Store => l.pick(
                "Problemas da loja e da conta",
                "Store and account problems",
                "Problemas de la tienda y de la cuenta",
            ),
            Self::Other => l.pick(
                "Outros ajustes úteis",
                "Other useful settings",
                "Otros ajustes útiles",
            ),
        }
    }
}

/// Who acts in a step of the route.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Actor {
    /// You, as on a phone.
    You,
    /// The emulator, by itself.
    Automatic,
    /// The emulator asks and you decide.
    Decide,
}

impl Actor {
    fn color(self) -> Color32 {
        match self {
            Self::You => MUTED,
            Self::Automatic => MINT,
            // Orange whatever the accent: the page's text names the colour.
            Self::Decide => crate::ui::look::Accent::Orange.color(),
        }
    }
}

/// The four steps between opening a game and playing it.
pub(super) fn route_steps(l: Locale) -> [(Actor, &'static str, &'static str); 4] {
    [
        (
            Actor::You,
            l.pick("Você abre o jogo", "You open the game", "Abres el juego"),
            l.pick(
                "Pela tela inicial do Android, como num celular.",
                "From Android's home screen, as on a phone.",
                "Desde la pantalla de inicio de Android, como en un móvil.",
            ),
        ),
        (
            Actor::Automatic,
            l.pick(
                "O emulador procura um perfil",
                "The emulator looks for a profile",
                "El emulador busca un perfil",
            ),
            l.pick(
                "Primeiro no seu arquivo `game-profiles.json`, depois na tabela que vem embutida no emulador.",
                "First in your own `game-profiles.json` file, then in the table built into the emulator.",
                "Primero en tu archivo `game-profiles.json` y después en la tabla que viene integrada en el emulador.",
            ),
        ),
        (
            Actor::Automatic,
            l.pick(
                "Sem perfil, ele examina o jogo",
                "No profile: it checks the game",
                "Sin perfil, examina el juego",
            ),
            l.pick(
                "Jogos feitos com um motor 3D popular, cujo APK traz `libUE4.so`, recebem o driver ANGLE e são reabertos sozinhos, uma vez. Os da versão nova desse motor recebem o ANGLE quando a instância tem um modelo de aparelho.",
                "Games made with a popular 3D engine, whose APK carries `libUE4.so`, get the ANGLE driver and are reopened by themselves, once. Those of that engine's newer version get ANGLE when the instance has a device model.",
                "Los juegos hechos con un motor 3D popular, cuyo APK lleva `libUE4.so`, reciben el controlador ANGLE y se vuelven a abrir solos, una vez. Los de la versión nueva de ese motor reciben ANGLE cuando la instancia tiene un modelo de dispositivo.",
            ),
        ),
        (
            Actor::Decide,
            l.pick(
                "Às vezes ele pergunta",
                "Sometimes it asks",
                "A veces pregunta",
            ),
            l.pick(
                "Se o ajuste só vale depois de reiniciar o Android (por exemplo, 60 Hz), aparece uma pergunta. Ele nunca reinicia sem você aceitar.",
                "If the adjustment only works after Android restarts (for example, 60 Hz), a question appears. It never restarts unless you accept.",
                "Si el ajuste solo sirve tras reiniciar Android (por ejemplo, 60 Hz), aparece una pregunta. Nunca reinicia sin que aceptes.",
            ),
        ),
    ]
}

/// How many steps of the route fit side by side in `width` points.
pub(super) fn steps_per_row(width: f32) -> usize {
    if width >= 640. {
        4
    } else if width >= 400. {
        2
    } else {
        1
    }
}

/// The example `game-profiles.json`, with notes in the user's language.
pub(in crate::ui) fn example_json(l: Locale) -> String {
    let first = l.pick(
        "Partes da tela ficavam pretas",
        "Parts of the screen were black",
        "Partes de la pantalla salían negras",
    );
    let second = l.pick(
        "Fica em 60 quadros por segundo",
        "Holds 60 frames per second",
        "Se queda en 60 fotogramas por segundo",
    );
    format!(
        r#"{{
  "version": 1,
  "profiles": [
    {{
      "package": "com.example.game",
      "card": "any",
      "why": "{first}",
      "gles_driver": "angle"
    }},
    {{
      "package": "com.example.racing",
      "card": "any",
      "why": "{second}",
      "refresh_rate": 60
    }}
  ]
}}
"#
    )
}

pub(super) fn show(
    ui: &mut egui::Ui,
    l: Locale,
    catalog: &Catalog,
    file: Option<&Path>,
    jump: &mut Option<Section>,
) {
    prose(
        ui,
        l.pick(
            "Na maioria dos jogos você não precisa configurar nada: instale o jogo pela loja de aplicativos e jogue. O emulador reconhece o jogo pelo nome do pacote Android e aplica sozinho o ajuste certo. Você só age nos pontos em laranja.",
            "For most games you don't need to set anything up: install the game from the app store and play. The emulator recognizes the game by its Android package name and applies the right adjustment by itself. You only act on the orange points.",
            "En la mayoría de los juegos no hace falta configurar nada: instala el juego desde la tienda de aplicaciones y juega. El emulador reconoce el juego por el nombre del paquete Android y aplica solo el ajuste adecuado. Tú solo actúas en los puntos naranjas.",
        ),
    );
    ui.add_space(4.);
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(l.pick("Nesta página:", "On this page:", "En esta página:")).color(MUTED),
        );
        for section in Section::ALL {
            if ui.link(section.title(l)).clicked() {
                *jump = Some(section);
            }
        }
    });
    for section in Section::ALL {
        let title = section_title(ui, section.title(l));
        if *jump == Some(section) {
            title.scroll_to_me(Some(egui::Align::TOP));
            *jump = None;
        }
        match section {
            Section::Route => route(ui, l),
            Section::Where => where_they_are(ui, l),
            Section::Kinds => kinds(ui, l),
            Section::Loaded => loaded(ui, l, catalog),
            Section::Own => own(ui, l, file),
            Section::Store => store(ui, l),
            Section::Other => other(ui, l),
        }
    }
    ui.add_space(8.);
}

fn route(ui: &mut egui::Ui, l: Locale) {
    let steps = route_steps(l);
    let per_row = steps_per_row(ui.available_width());
    for (row, chunk) in steps.chunks(per_row).enumerate() {
        ui.columns(per_row, |columns| {
            for (index, (column, &(actor, title, text))) in
                columns.iter_mut().zip(chunk).enumerate()
            {
                step_card(column, row * per_row + index + 1, actor, title, text);
            }
        });
        ui.add_space(4.);
    }
    ui.horizontal_wrapped(|ui| {
        for (actor, text) in [
            (
                Actor::Automatic,
                l.pick("automático", "automatic", "automático"),
            ),
            (
                Actor::Decide,
                l.pick("você decide", "you decide", "tú decides"),
            ),
        ] {
            let (dot, _) = ui.allocate_exact_size(vec2(12., 12.), egui::Sense::hover());
            ui.painter().circle_filled(dot.center(), 5., actor.color());
            ui.label(RichText::new(text).color(MUTED));
            ui.add_space(10.);
        }
    });
}

fn step_card(ui: &mut egui::Ui, number: usize, actor: Actor, title: &str, text: &str) {
    let color = actor.color();
    egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(Stroke::new(1.5_f32, color))
        .corner_radius(theme::corner(9))
        .inner_margin(10)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                let (badge, _) = ui.allocate_exact_size(vec2(22., 22.), egui::Sense::hover());
                ui.painter().circle_filled(badge.center(), 11., color);
                ui.painter().text(
                    badge.center(),
                    egui::Align2::CENTER_CENTER,
                    number.to_string(),
                    egui::FontId::proportional(13.),
                    super::super::BACKGROUND,
                );
                ui.add(egui::Label::new(RichText::new(title).strong().color(color)).wrap());
            });
            ui.add_space(3.);
            // Columns justify their text; a step reads better left-aligned.
            ui.vertical(|ui| {
                prose(ui, text);
            });
        });
}

fn where_they_are(ui: &mut egui::Ui, l: Locale) {
    item(
        ui,
        "1.",
        l.pick(
            "Clique na engrenagem da barra de título (**Configurações**).",
            "Click the gear in the title bar (**Settings**).",
            "Haz clic en el engranaje de la barra de título (**Ajustes**).",
        ),
    );
    item(
        ui,
        "2.",
        l.pick(
            "Abra **Jogos** → **Perfis de jogos**. Lá você vê:",
            "Open **Games** → **Game profiles**. There you see:",
            "Abre **Juegos** → **Perfiles de juegos**. Ahí verás:",
        ),
    );
    ui.indent("help-where", |ui| {
        bullet(ui, l.pick(
            "**Placa de vídeo do Android**: qual placa de vídeo o emulador está usando para o Android, e se ela é dedicada ou integrada. Alguns perfis só valem para um tipo de placa. Aparece enquanto o Android está ligado.",
            "**Android's graphics card**: which graphics card the emulator is using for Android, and whether it is dedicated or integrated. Some profiles only apply to one kind of card. It shows while Android is running.",
            "**Tarjeta gráfica de Android**: qué tarjeta gráfica usa el emulador para Android y si es dedicada o integrada. Algunos perfiles solo sirven para un tipo de tarjeta. Aparece mientras Android está encendido.",
        ));
        bullet(ui, l.pick(
            "**Perfil ativo agora**: qual jogo com perfil está na tela neste momento.",
            "**Active profile now**: which game with a profile is on screen right now.",
            "**Perfil activo ahora**: qué juego con perfil está en pantalla en este momento.",
        ));
        bullet(ui, l.pick(
            "**A lista de jogos**, cada um com uma chave. “embutido” veio com o emulador; “seu arquivo” veio do seu `game-profiles.json`. Desligar a chave faz o jogo rodar com os padrões, sem ajuste nenhum.",
            "**The list of games**, each with a switch. “built in” came with the emulator; “your file” came from your `game-profiles.json`. Turning the switch off makes the game run with the defaults, with no adjustment at all.",
            "**La lista de juegos**, cada uno con un interruptor. «integrado» vino con el emulador; «tu archivo» vino de tu `game-profiles.json`. Si desactivas el interruptor, el juego funciona con los valores predeterminados, sin ningún ajuste.",
        ));
    });
    item(ui, "3.", l.pick(
        "Mudou uma chave? Clique em **Salvar**. A troca de driver só vale na próxima vez que o Android iniciar: use **Encerrar Android** na barra de título e depois **Iniciar Android**.",
        "Changed a switch? Click **Save**. A driver change only takes effect the next time Android starts: use **Stop Android** in the title bar, then **Start Android**.",
        "¿Has cambiado un interruptor? Haz clic en **Guardar**. El cambio de controlador solo se aplica la próxima vez que se inicie Android: usa **Apagar Android** en la barra de título y después **Iniciar Android**.",
    ));
}

fn kinds(ui: &mut egui::Ui, l: Locale) {
    subtitle(
        ui,
        l.pick(
            "Driver gráfico (`gles_driver`)",
            "Graphics driver (`gles_driver`)",
            "Controlador gráfico (`gles_driver`)",
        ),
    );
    prose(ui, l.pick(
        "`native` é o driver do próprio Android, o padrão. `angle` é um driver alternativo que desenha pelo Vulkan. Alguns jogos só abrem, ou só desenham certo, com ele.",
        "`native` is Android's own driver, the default. `angle` is an alternative driver that draws through Vulkan. Some games only open, or only draw correctly, with it.",
        "`native` es el controlador propio de Android, el predeterminado. `angle` es un controlador alternativo que dibuja mediante Vulkan. Algunos juegos solo se abren, o solo se ven bien, con él.",
    ));
    subtitle(
        ui,
        l.pick(
            "Taxa de atualização (`refresh_rate`)",
            "Refresh rate (`refresh_rate`)",
            "Frecuencia de actualización (`refresh_rate`)",
        ),
    );
    prose(ui, l.pick(
        "Jogos que ficam presos em 60 quadros por segundo ficam piores numa tela do Android a 90 Hz: caem para 45. Para esses, o emulador oferece reiniciar o Android a 60 Hz. A 60 ou 120 Hz ele não pergunta nada.",
        "Games that stay locked at 60 frames per second look worse on an Android display at 90 Hz: they drop to 45. For those, the emulator offers to restart Android at 60 Hz. At 60 or 120 Hz it asks nothing.",
        "Los juegos que se quedan fijos en 60 fotogramas por segundo van peor con la pantalla de Android a 90 Hz: bajan a 45. Para ellos, el emulador ofrece reiniciar Android a 60 Hz. A 60 o 120 Hz no pregunta nada.",
    ));
    prose(ui, l.pick(
        "**Quando recusar a oferta de 60 Hz:** se nas opções do próprio jogo você escolheu uma taxa de quadros acima de 60 e, a 90 Hz, o jogo de fato passa de 60, responda **Agora não**. A 60 Hz ele ficaria limitado a 60.",
        "**When to decline the 60 Hz offer:** if in the game's own options you chose a frame rate above 60 and, at 90 Hz, the game really goes above 60, answer **Not now**. At 60 Hz it would be limited to 60.",
        "**Cuándo rechazar la oferta de 60 Hz:** si en las opciones del propio juego elegiste una tasa de fotogramas superior a 60 y, a 90 Hz, el juego de verdad supera los 60, responde **Ahora no**. A 60 Hz quedaría limitado a 60.",
    ));
    note(ui, l.pick(
        "Um perfil também pode pedir mais de 60 Hz para um jogo que desenha mais de 60 quadros. Isso vale só enquanto o jogo está na frente, até a taxa do seu monitor. O Android só deixa o jogo passar de 60 se isso já valia quando ele abriu; se não, o emulador abre o jogo de novo, uma vez.",
        "A profile can also ask for more than 60 Hz for a game that draws more than 60 frames. That applies only while the game is in front, up to your monitor's rate. Android lets the game go above 60 only if this was already in place when it opened; if not, the emulator opens the game again, once.",
        "Un perfil también puede pedir más de 60 Hz para un juego que dibuja más de 60 fotogramas. Solo se aplica mientras el juego está en primer plano, hasta la frecuencia de tu monitor. Android solo deja que el juego pase de 60 si esto ya estaba activo cuando se abrió; si no, el emulador vuelve a abrir el juego, una vez.",
    ));
    subtitle(
        ui,
        l.pick(
            "Nome da placa de vídeo e modelo do aparelho (`gpu_identity`, `device`)",
            "Graphics card name and device model (`gpu_identity`, `device`)",
            "Nombre de la tarjeta gráfica y modelo del dispositivo (`gpu_identity`, `device`)",
        ),
    );
    prose(ui, l.pick(
        "Alguns jogos liberam gráficos melhores só para certas placas de celular. Este ajuste mostra ao jogo o nome de outra placa, só enquanto ele está na frente. Vem desligado: nenhum perfil embutido usa.",
        "Some games unlock better graphics only for certain phone graphics chips. This adjustment shows the game the name of another card, only while it is in front. It is off by default: no built-in profile uses it.",
        "Algunos juegos solo activan mejores gráficos para ciertas tarjetas de móvil. Este ajuste muestra al juego el nombre de otra tarjeta, solo mientras está en primer plano. Viene desactivado: ningún perfil integrado lo usa.",
    ));
    prose(ui, l.pick(
        "Outros jogos olham o celular inteiro: modelo, marca e chip. Um **modelo do aparelho** faz o Android se apresentar a todos os apps como um celular topo de linha conhecido, com o nome da placa de vídeo dele. Escolha em engrenagem → **Aparelho** → **Modelo do aparelho** (para todos os jogos) ou com `device` no perfil de um jogo. Como o Android só lê o modelo ao iniciar, o emulador pergunta antes de reiniciar. Vale nas imagens do Android que o emulador conhece.",
        "Other games look at the whole phone: model, brand and chip. A **device model** makes Android present itself to every app as a known high-end phone, with that phone's graphics card name. Choose it in gear → **Device** → **Device model** (for every game) or with `device` in a game's profile. Android only reads the model when it starts, so the emulator asks before restarting. It works with the Android images the emulator knows.",
        "Otros juegos miran el móvil entero: modelo, marca y chip. Un **modelo de dispositivo** hace que Android se presente a todas las aplicaciones como un móvil de gama alta conocido, con el nombre de su tarjeta gráfica. Elígelo en engranaje → **Dispositivo** → **Modelo del dispositivo** (para todos los juegos) o con `device` en el perfil de un juego. Android solo lee el modelo al arrancar, así que el emulador pregunta antes de reiniciar. Funciona con las imágenes de Android que conoce el emulador.",
    ));
    for device in crate::game_profiles::devices::all() {
        let line = match device.good_for(l) {
            Some(good_for) => format!("`{}`: {} — {good_for}", device.id, device.title(l)),
            None => format!("`{}`: {}", device.id, device.title(l)),
        };
        bullet(ui, &line);
    }
    prose(ui, l.pick(
        "Para usuários avançados: um `devices.json` na pasta de dados, ao lado do `game-profiles.json`, acrescenta modelos próprios no mesmo formato. Cada valor é conferido antes de ir para o Android; um modelo com erro é ignorado, com o motivo nos detalhes do início.",
        "For advanced users: a `devices.json` in the data folder, next to `game-profiles.json`, adds models of your own in the same format. Every value is checked before it reaches Android; a model with a mistake is skipped, with the reason in the boot details.",
        "Para usuarios avanzados: un `devices.json` en la carpeta de datos, junto a `game-profiles.json`, añade modelos propios con el mismo formato. Cada valor se comprueba antes de llegar a Android; un modelo con un error se descarta, con el motivo en los detalles del arranque.",
    ));
    subtitle(ui, l.pick(
        "Memória Vulkan compartilhada e opções de início (`shared_vulkan_memory`, `launch_extras`)",
        "Shared Vulkan memory and launch options (`shared_vulkan_memory`, `launch_extras`)",
        "Memoria Vulkan compartida y opciones de inicio (`shared_vulkan_memory`, `launch_extras`)",
    ));
    prose(ui, l.pick(
        "Correções para placas integradas e para jogos que precisam abrir com uma opção especial. Só valem para os jogos que pedem. A memória compartilhada, como a taxa de atualização, só muda quando o Android inicia: o emulador pergunta antes de reiniciar.",
        "Fixes for integrated graphics and for games that must open with a special option. They only apply to the games that ask for them. Shared memory, like the refresh rate, only changes when Android starts: the emulator asks before restarting.",
        "Correcciones para gráficos integrados y para juegos que deben abrirse con una opción especial. Solo se aplican a los juegos que las piden. La memoria compartida, igual que la frecuencia, solo cambia cuando Android se inicia: el emulador pregunta antes de reiniciar.",
    ));
}

fn origin_label(origin: Origin, l: Locale) -> &'static str {
    match origin {
        Origin::BuiltIn => l.pick("embutido", "built in", "integrado"),
        Origin::User => l.pick("seu arquivo", "your file", "tu archivo"),
    }
}

fn loaded(ui: &mut egui::Ui, l: Locale, catalog: &Catalog) {
    prose(ui, l.pick(
        "Esta lista é a que o emulador está usando agora: a tabela embutida e, se existir, o seu arquivo. Cada perfil mostra o nome do pacote Android do jogo, para que placa de vídeo ele vale, o que ele faz e de onde veio.",
        "This is the list the emulator is using right now: the built-in table and, if there is one, your file. Each profile shows the game's Android package name, which graphics card it applies to, what it does and where it came from.",
        "Esta es la lista que el emulador usa ahora mismo: la tabla integrada y, si existe, tu archivo. Cada perfil muestra el nombre del paquete Android del juego, para qué tarjeta gráfica sirve, qué hace y de dónde viene.",
    ));
    if !catalog.enabled() {
        note(ui, l.pick(
            "Os perfis de jogos estão desligados (`RUSTEMUDROID_GAME_PROFILES=0`): nenhum perfil é aplicado.",
            "Game profiles are off (`RUSTEMUDROID_GAME_PROFILES=0`): no profile is applied.",
            "Los perfiles de juegos están desactivados (`RUSTEMUDROID_GAME_PROFILES=0`): no se aplica ningún perfil.",
        ));
        return;
    }
    for entry in catalog.entries() {
        ui.add_space(4.);
        egui::Frame::new()
            .fill(ui.visuals().faint_bg_color)
            .corner_radius(theme::corner(7))
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&entry.package).monospace().strong());
                    ui.label(
                        RichText::new(format!(
                            "{} · {}",
                            entry.card.label(l),
                            origin_label(entry.origin, l)
                        ))
                        .color(MUTED),
                    );
                    if catalog.is_off(&entry.package) {
                        ui.label(
                            RichText::new(l.pick(
                                "desligado em Perfis de jogos",
                                "switched off in Game profiles",
                                "desactivado en Perfiles de juegos",
                            ))
                            .color(theme::accent_text()),
                        );
                    }
                });
                for line in entry.settings.describe(l) {
                    bullet(ui, &line);
                }
            });
    }
    for problem in &catalog.problems {
        ui.colored_label(ERROR, problem);
    }
}

/// A short confirmation next to the buttons of the file box.
const NOTICE: &str = "help-games-notice";

fn own(ui: &mut egui::Ui, l: Locale, file: Option<&Path>) {
    prose(
        ui,
        l.pick(
            "Só quando um jogo novo der problema. Os sinais mais comuns:",
            "Only when a new game has a problem. The most common signs:",
            "Solo cuando un juego nuevo dé problemas. Las señales más habituales:",
        ),
    );
    bullet(
        ui,
        l.pick(
            "Ao abrir, a mensagem “only supports ES 3.1+” ou “only supports OpenGL ES 2”.",
            "When it opens, the message “only supports ES 3.1+” or “only supports OpenGL ES 2”.",
            "Al abrirlo, el mensaje «only supports ES 3.1+» o «only supports OpenGL ES 2».",
        ),
    );
    bullet(
        ui,
        l.pick(
            "Partes da tela pretas (chão, céu, personagens).",
            "Black parts of the screen (ground, sky, characters).",
            "Partes de la pantalla en negro (suelo, cielo, personajes).",
        ),
    );
    bullet(
        ui,
        l.pick(
            "O jogo fecha logo na primeira imagem.",
            "The game closes right on its first picture.",
            "El juego se cierra nada más mostrar la primera imagen.",
        ),
    );
    prose(
        ui,
        l.pick(
            "Nesses casos, tente o driver ANGLE para o jogo:",
            "In those cases, try the ANGLE driver for the game:",
            "En esos casos, prueba el controlador ANGLE para el juego:",
        ),
    );
    item(ui, "1.", l.pick(
        "Descubra o nome do pacote: é o que aparece depois de `id=` no link do jogo na loja de aplicativos, por exemplo `com.example.game`.",
        "Find the package name: it is what comes after `id=` in the game's link in the app store, for example `com.example.game`.",
        "Averigua el nombre del paquete: es lo que aparece después de `id=` en el enlace del juego en la tienda de aplicaciones, por ejemplo `com.example.game`.",
    ));
    item(ui, "2.", l.pick(
        "Na pasta onde está o seu `launcher.json`, crie um arquivo `game-profiles.json` como o exemplo abaixo, trocando o nome do pacote. Se o arquivo já existe, acrescente a sua entrada na lista `profiles`.",
        "In the folder that holds your `launcher.json`, create a `game-profiles.json` file like the example below, with your game's package name. If the file already exists, add your entry to its `profiles` list.",
        "En la carpeta donde está tu `launcher.json`, crea un archivo `game-profiles.json` como el ejemplo de abajo, con el nombre del paquete de tu juego. Si el archivo ya existe, añade tu entrada a su lista `profiles`.",
    ));
    file_box(ui, l, file);
    item(ui, "3.", l.pick(
        "Encerre o Android (**Encerrar Android** na barra de título) e inicie de novo. O arquivo é lido sempre que o Android inicia.",
        "Stop Android (**Stop Android** in the title bar) and start it again. The file is read every time Android starts.",
        "Apaga Android (**Apagar Android** en la barra de título) y vuelve a iniciarlo. El archivo se lee cada vez que Android se inicia.",
    ));
    item(ui, "4.", l.pick(
        "Abra **Jogos** → **Perfis de jogos** nas configurações e confira se o jogo aparece como “seu arquivo”.",
        "Open **Games** → **Game profiles** in Settings and check that the game shows as “your file”.",
        "Abre **Juegos** → **Perfiles de juegos** en Ajustes y comprueba que el juego aparece como «tu archivo».",
    ));
    subtitle(ui, l.pick("Os campos", "The fields", "Los campos"));
    bullet(
        ui,
        l.pick(
            "`package`: o nome do pacote Android do jogo.",
            "`package`: the game's Android package name.",
            "`package`: el nombre del paquete Android del juego.",
        ),
    );
    bullet(ui, l.pick(
        "`card`: `any` (qualquer placa de vídeo), `dedicated` (só placa dedicada) ou `integrated` (só gráficos integrados).",
        "`card`: `any` (any graphics card), `dedicated` (dedicated cards only) or `integrated` (integrated graphics only).",
        "`card`: `any` (cualquier tarjeta gráfica), `dedicated` (solo tarjeta dedicada) o `integrated` (solo gráficos integrados).",
    ));
    bullet(ui, l.pick(
        "`why`: um lembrete seu, de por que criou o perfil. O emulador não usa.",
        "`why`: a note for yourself about why you made the profile. The emulator does not use it.",
        "`why`: una nota para ti sobre por qué creaste el perfil. El emulador no la usa.",
    ));
    bullet(ui, l.pick(
        "`gles_driver`: `angle` ou `native`. Use `native` para impedir que o emulador troque sozinho o driver de um jogo.",
        "`gles_driver`: `angle` or `native`. Use `native` to stop the emulator from changing a game's driver by itself.",
        "`gles_driver`: `angle` o `native`. Usa `native` para que el emulador no cambie por sí solo el controlador de un juego.",
    ));
    bullet(ui, l.pick(
        "`refresh_rate`: `60` para um jogo que fica em 60 quadros por segundo; `90`, `120` ou `144` para um jogo que desenha mais de 60.",
        "`refresh_rate`: `60` for a game that stays at 60 frames per second; `90`, `120` or `144` for a game that draws more than 60.",
        "`refresh_rate`: `60` para un juego que se queda en 60 fotogramas por segundo; `90`, `120` o `144` para un juego que dibuja más de 60.",
    ));
    bullet(ui, l.pick(
        "`device`: o id de um modelo do aparelho, como `phone-a`, para o jogo pedir um reinício com ele.",
        "`device`: the id of a device model, such as `phone-a`, for the game to ask for a restart with it.",
        "`device`: el id de un modelo de dispositivo, como `phone-a`, para que el juego pida un reinicio con él.",
    ));
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(l.pick("Guia completo:", "Full guide:", "Guía completa:")).color(MUTED));
        ui.hyperlink_to(
            l.pick(
                "todos os campos, como medir e como contribuir",
                "every field, how to measure and how to contribute",
                "todos los campos, cómo medir y cómo contribuir",
            ),
            l.pick(
                "https://github.com/felipemarques/RustEmuDroid/blob/main/docs/game-profiles.pt-BR.md",
                "https://github.com/felipemarques/RustEmuDroid/blob/main/docs/game-profiles.md",
                "https://github.com/felipemarques/RustEmuDroid/blob/main/docs/game-profiles.es-ES.md",
            ),
        );
    });
    ui.add_space(4.);
    prose(ui, l.pick(
        "**O seu arquivo vale antes da tabela embutida:** uma entrada sua para o mesmo jogo substitui a embutida.",
        "**Your file comes before the built-in table:** your own entry for the same game replaces the built-in one.",
        "**Tu archivo va antes que la tabla integrada:** una entrada tuya para el mismo juego sustituye a la integrada.",
    ));
    prose(ui, l.pick(
        "**Para desfazer**, apague a entrada (ou o arquivo) e reinicie o Android: o emulador volta o driver ao normal sozinho. Para só pausar um perfil, desligue a chave do jogo em **Perfis de jogos**.",
        "**To undo it**, delete the entry (or the file) and restart Android: the emulator puts the driver back by itself. To just pause a profile, turn off the game's switch in **Game profiles**.",
        "**Para deshacerlo**, borra la entrada (o el archivo) y reinicia Android: el emulador devuelve solo el controlador a su estado normal. Para pausar un perfil, desactiva el interruptor del juego en **Perfiles de juegos**.",
    ));
    note(ui, l.pick(
        "Se o arquivo tiver um erro de digitação, **Perfis de jogos** mostra o problema em vermelho, com o número da entrada e o campo. O resto da tabela continua valendo.",
        "If the file has a typo, **Game profiles** shows the problem in red, with the entry number and the field. The rest of the table keeps working.",
        "Si el archivo tiene una errata, **Perfiles de juegos** muestra el problema en rojo, con el número de la entrada y el campo. El resto de la tabla sigue funcionando.",
    ));
}

/// Where the user's file goes, the example and the buttons to use them.
fn file_box(ui: &mut egui::Ui, l: Locale, file: Option<&Path>) {
    let example = example_json(l);
    ui.indent("help-file", |ui| {
        egui::Frame::new()
            .fill(theme::FIELD)
            .stroke(Stroke::new(1_f32, super::super::BORDER))
            .corner_radius(theme::corner(9))
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if let Some(path) = file {
                    ui.label(
                        RichText::new(l.pick(
                            "O seu arquivo fica aqui:",
                            "Your file goes here:",
                            "Tu archivo va aquí:",
                        ))
                        .color(MUTED),
                    );
                    ui.add(
                        egui::Label::new(RichText::new(path.display().to_string()).monospace())
                            .wrap(),
                    );
                    ui.label(
                        RichText::new(if path.is_file() {
                            l.pick(
                                "O arquivo já existe: acrescente a sua entrada.",
                                "The file already exists: add your entry to it.",
                                "El archivo ya existe: añade tu entrada.",
                            )
                        } else {
                            l.pick(
                                "O arquivo ainda não existe.",
                                "The file does not exist yet.",
                                "El archivo todavía no existe.",
                            )
                        })
                        .color(MUTED),
                    );
                    ui.add_space(6.);
                }
                ui.label(RichText::new(l.pick("Exemplo", "Example", "Ejemplo")).color(MUTED));
                egui::Frame::new()
                    .fill(ui.visuals().faint_bg_color)
                    .corner_radius(theme::corner(6))
                    .inner_margin(8)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::Label::new(RichText::new(example.trim_end()).monospace()).wrap(),
                        );
                    });
                ui.add_space(6.);
                let notice = egui::Id::new(NOTICE);
                let now = ui.input(|i| i.time);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add(theme::button(l.pick(
                            "Copiar exemplo",
                            "Copy example",
                            "Copiar ejemplo",
                        )))
                        .clicked()
                    {
                        ui.ctx().copy_text(example.clone());
                        let text =
                            l.pick("Exemplo copiado.", "Example copied.", "Ejemplo copiado.");
                        ui.data_mut(|d| d.insert_temp(notice, (text.to_owned(), now, false)));
                    }
                    if let Some(path) = file {
                        if ui
                            .add(theme::button(l.pick(
                                "Copiar caminho",
                                "Copy path",
                                "Copiar ruta",
                            )))
                            .clicked()
                        {
                            ui.ctx().copy_text(path.display().to_string());
                            let text = l.pick("Caminho copiado.", "Path copied.", "Ruta copiada.");
                            ui.data_mut(|d| d.insert_temp(notice, (text.to_owned(), now, false)));
                        }
                        if let Some(dir) = path.parent()
                            && ui
                                .add(theme::button(l.pick(
                                    "Abrir pasta",
                                    "Open folder",
                                    "Abrir carpeta",
                                )))
                                .clicked()
                            && let Err(error) = crate::ui::capture_panel::open_dir(dir)
                        {
                            ui.data_mut(|d| d.insert_temp(notice, (error.to_string(), now, true)));
                        }
                    }
                    if let Some((text, since, failed)) =
                        ui.data(|d| d.get_temp::<(String, f64, bool)>(notice))
                    {
                        if now - since < 3. {
                            ui.label(RichText::new(text).color(if failed { ERROR } else { MINT }));
                            ui.ctx()
                                .request_repaint_after(std::time::Duration::from_millis(250));
                        } else {
                            ui.data_mut(|d| d.remove::<(String, f64, bool)>(notice));
                        }
                    }
                });
            });
    });
}

fn store(ui: &mut egui::Ui, l: Locale) {
    prose(ui, l.pick(
        "Estes problemas vêm da loja de aplicativos, da sua conta ou do próprio jogo. Nenhum ajuste do emulador muda isso:",
        "These problems come from the app store, your account or the game itself. No emulator setting changes them:",
        "Estos problemas vienen de la tienda de aplicaciones, de tu cuenta o del propio juego. Ningún ajuste del emulador los cambia:",
    ));
    bullet(ui, l.pick(
        "**Verificação de idade da conta da loja.** Alguns jogos só aparecem ou só instalam depois que a conta da loja confirma a sua idade. Faça a verificação nas configurações da sua conta.",
        "**The store account's age verification.** Some games only show up or only install after the store account confirms your age. Do the verification in your account settings.",
        "**La verificación de edad de la cuenta de la tienda.** Algunos juegos solo aparecen o solo se instalan cuando la cuenta de la tienda confirma tu edad. Haz la verificación en los ajustes de tu cuenta.",
    ));
    bullet(ui, l.pick(
        "**“Não disponível no seu país”.** A loja decide pela região da conta; o emulador não muda isso.",
        "**“Not available in your country”.** The store decides by the account's region; the emulator doesn't change that.",
        "**«No disponible en tu país».** La tienda decide según la región de la cuenta; el emulador no lo cambia.",
    ));
    bullet(ui, l.pick(
        "**“Seu dispositivo não é compatível”.** É uma lista que a própria loja mantém para cada jogo.",
        "**“Your device isn't compatible”.** It is a list the store itself keeps for each game.",
        "**«Tu dispositivo no es compatible».** Es una lista que la propia tienda mantiene para cada juego.",
    ));
    bullet(ui, l.pick(
        "**Jogos que pedem conta própria ou documento.** Alguns jogos pedem que você crie ou entre numa conta do próprio jogo, ou pedem um documento de identidade nacional ou cartão para confirmar a maioridade. Só você decide se quer fazer isso.",
        "**Games that need their own account or an ID.** Some games ask you to create or sign in to an account of the game itself, or ask for a national ID number or a card to confirm you are an adult. Only you decide whether to do that.",
        "**Juegos que piden una cuenta propia o un documento.** Algunos juegos piden que crees o inicies sesión en una cuenta del propio juego, o piden un documento nacional de identidad o una tarjeta para confirmar la mayoría de edad. Solo tú decides si hacerlo.",
    ));
    bullet(ui, l.pick(
        "**Apps só de 32 bits.** A imagem Android 17 roda apenas apps de 64 bits, e a instalação avisa. Ela oferece um perfil **Android 11 (apps de 32 bits)**, opcional: um Android mais antigo, sem atualizações de segurança desde 2024, em que alguns jogos novos não instalam e várias correções do emulador ficam desligadas. Nada muda até você escolher.",
        "**32-bit-only apps.** The Android 17 image runs 64-bit apps only, and installing says so. It offers an optional **Android 11 (32-bit apps)** profile: an older Android with no security updates since 2024, where some new games will not install and several of the emulator's corrections stay off. Nothing changes until you choose.",
        "**Aplicaciones solo de 32 bits.** La imagen Android 17 solo ejecuta aplicaciones de 64 bits, y la instalación lo avisa. Ofrece un perfil **Android 11 (aplicaciones de 32 bits)**, opcional: un Android más antiguo, sin actualizaciones de seguridad desde 2024, en el que algunos juegos nuevos no se instalan y varias correcciones del emulador quedan desactivadas. Nada cambia hasta que eliges.",
    ));
}

fn other(ui: &mut egui::Ui, l: Locale) {
    bullet(ui, l.pick(
        "**Taxa da tela do Android:** engrenagem → **Exibição** → **Taxa de atualização**. Use 60 Hz para a maioria dos jogos, ou 120 Hz se o seu monitor for de 120 Hz e você quiser deixar o jogo escolher. Evite 90 Hz em jogos que ficam em 60.",
        "**Android's display rate:** gear → **Display** → **Refresh rate**. Use 60 Hz for most games, or 120 Hz if your monitor runs at 120 Hz and you want to let the game choose. Avoid 90 Hz for games that stay at 60.",
        "**Frecuencia de la pantalla de Android:** engranaje → **Pantalla** → **Frecuencia de actualización**. Usa 60 Hz para la mayoría de los juegos, o 120 Hz si tu monitor es de 120 Hz y quieres que el juego elija. Evita 90 Hz en juegos que se quedan en 60.",
    ));
    bullet(ui, l.pick(
        "**Drivers corrigidos do Android:** engrenagem → **Gráficos** → **Drivers gráficos do Android corrigidos**. Deixe ligado: corrige jogos que fecham o motor ou mostram a cena preta com o driver padrão.",
        "**Corrected Android drivers:** gear → **Graphics** → **Corrected Android graphics drivers**. Leave it on: it fixes games that end the engine or show a black scene with the default driver.",
        "**Controladores corregidos de Android:** engranaje → **Gráficos** → **Controladores gráficos de Android corregidos**. Déjalo activado: corrige juegos que cierran el motor o muestran la escena en negro con el controlador predeterminado.",
    ));
    bullet(ui, l.pick(
        "**Modelo do aparelho:** engrenagem → **Aparelho** → **Modelo do aparelho**. Alguns jogos só mostram as opções de quadros mais altas em celulares que conhecem. Depois de trocar, confira as opções do jogo: ele pode voltar aos padrões dele.",
        "**Device model:** gear → **Device** → **Device model**. Some games only show their highest frame rate options on phones they know. After a change, check the game's options: it may go back to its defaults.",
        "**Modelo del dispositivo:** engranaje → **Dispositivo** → **Modelo del dispositivo**. Algunos juegos solo muestran sus opciones de fotogramas más altas en móviles que conocen. Tras cambiarlo, revisa las opciones del juego: puede volver a sus valores predeterminados.",
    ));
    bullet(ui, l.pick(
        "**Desligar todos os perfis:** abra o emulador com a variável de ambiente `RUSTEMUDROID_GAME_PROFILES=0`. Serve para testar se um problema vem de um perfil.",
        "**Turn all profiles off:** start the emulator with the environment variable `RUSTEMUDROID_GAME_PROFILES=0`. Useful to test whether a problem comes from a profile.",
        "**Desactivar todos los perfiles:** abre el emulador con la variable de entorno `RUSTEMUDROID_GAME_PROFILES=0`. Sirve para comprobar si un problema viene de un perfil.",
    ));
    if cfg!(windows) {
        bullet(ui, l.pick(
            "**Tela do PC muito lenta ou travada durante um jogo:** aperte `Win` + `Ctrl` + `Shift` + `B`. O Windows reinicia só o driver de vídeo, sem fechar nada.",
            "**The PC's screen gets very slow or freezes while playing:** press `Win` + `Ctrl` + `Shift` + `B`. Windows restarts only the display driver, without closing anything.",
            "**La pantalla del ordenador va muy lenta o se congela mientras juegas:** pulsa `Win` + `Ctrl` + `Shift` + `B`. Windows reinicia solo el controlador de pantalla, sin cerrar nada.",
        ));
    }
}
