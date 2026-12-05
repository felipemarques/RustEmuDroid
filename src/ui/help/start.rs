//! Help → Getting started: from the first start to playing a game.
use super::{Locale, MUTED, item, prose, section_title};
use eframe::egui::{self, RichText};

/// The steps, each a title and its text.
pub(super) fn steps(l: Locale) -> [(&'static str, &'static str); 6] {
    [
        (
            l.pick("Prepare o Android", "Prepare Android", "Prepara Android"),
            l.pick(
                "Na primeira vez, use **Instalar runtime ou imagem Android**. O emulador mostra o tamanho do download e os termos antes de baixar. Escolha **Original** ou a imagem **Android 17**, que traz a loja de aplicativos.",
                "The first time, use **Install Android runtime or image**. The emulator shows the download size and the terms before downloading. Choose **Original** or the **Android 17** image, which comes with the app store.",
                "La primera vez, usa **Instalar entorno o imagen de Android**. El emulador muestra el tamaño de la descarga y las condiciones antes de descargar. Elige **Original** o la imagen **Android 17**, que trae la tienda de aplicaciones.",
            ),
        ),
        (
            l.pick("Inicie o Android", "Start Android", "Inicia Android"),
            l.pick(
                "Clique em **Iniciar Android**. A primeira vez demora mais. Quando a biblioteca de jogos aparecer, o Android está pronto.",
                "Click **Start Android**. The first time takes longer. When the game library shows up, Android is ready.",
                "Haz clic en **Iniciar Android**. La primera vez tarda más. Cuando aparece la biblioteca de juegos, Android está listo.",
            ),
        ),
        (
            l.pick("Instale jogos", "Install games", "Instala juegos"),
            l.pick(
                "Pela loja de aplicativos, dentro do Android, entrando com a sua conta. Ou pelo botão de instalar da biblioteca, que aceita um arquivo APK, ou arrastando arquivos `.apk` para a janela. Sem conta e sem APK, **Experimentar sem conta** (na tela inicial do emulador ou o presente na barra da direita) instala com um clique um jogo livre, de código aberto.",
                "From the app store inside Android, signed in with your account. Or with the library's install button, which takes an APK file, or by dragging `.apk` files onto the window. With no account and no APK, **Try it without an account** (on the emulator's start screen, or the gift on the right-hand bar) installs a free, open-source game with one click.",
                "Desde la tienda de aplicaciones dentro de Android, con tu cuenta. O con el botón de instalar de la biblioteca, que acepta un archivo APK, o arrastrando archivos `.apk` a la ventana. Sin cuenta y sin APK, **Probar sin cuenta** (en la pantalla inicial del emulador o el regalo de la barra derecha) instala con un clic un juego libre, de código abierto.",
            ),
        ),
        (
            l.pick("Jogue", "Play", "Juega"),
            l.pick(
                "Clique para tocar e arraste para deslizar. Para usar teclado, mouse ou controle, abra o jogo e clique no ícone de teclado na barra da direita.",
                "Click to tap and drag to swipe. To use a keyboard, mouse or controller, open the game and click the keyboard icon on the right-hand bar.",
                "Haz clic para tocar y arrastra para deslizar. Para usar teclado, ratón o mando, abre el juego y haz clic en el icono del teclado de la barra derecha.",
            ),
        ),
        (
            l.pick("Ajuste", "Adjust", "Ajusta"),
            l.pick(
                "A engrenagem da barra de título abre as configurações: perfil, idioma, gráficos, som e câmera. Quando uma mudança só vale com o Android reiniciado, o botão vira **Salvar e reiniciar Android**.",
                "The gear in the title bar opens Settings: profile, language, graphics, sound and camera. When a change only works after Android restarts, the button becomes **Save and restart Android**.",
                "El engranaje de la barra de título abre los ajustes: perfil, idioma, gráficos, sonido y cámara. Cuando un cambio solo sirve tras reiniciar Android, el botón pasa a ser **Guardar y reiniciar Android**.",
            ),
        ),
        (
            l.pick("Encerre", "Stop", "Apaga"),
            l.pick(
                "**Encerrar Android** na barra de título desliga o Android e volta para a tela inicial do emulador. Fechar a janela também espera o Android desligar.",
                "**Stop Android** in the title bar shuts Android down and returns to the emulator's start screen. Closing the window also waits for Android to shut down.",
                "**Apagar Android** en la barra de título apaga Android y vuelve a la pantalla inicial del emulador. Cerrar la ventana también espera a que Android se apague.",
            ),
        ),
    ]
}

/// Draws the page. True when the link to the game page was clicked.
pub(super) fn show(ui: &mut egui::Ui, l: Locale) -> bool {
    prose(
        ui,
        l.pick(
            "O caminho curto do primeiro uso até o jogo.",
            "The short way from the first start to playing.",
            "El camino corto desde el primer uso hasta jugar.",
        ),
    );
    for (number, (title, text)) in steps(l).into_iter().enumerate() {
        section_title(ui, &format!("{}. {title}", number + 1));
        prose(ui, text);
    }
    ui.add_space(12.);
    let mut games = false;
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(l.pick(
                "Um jogo não abre ou aparece com defeito?",
                "A game won't open or looks wrong?",
                "¿Un juego no se abre o se ve mal?",
            ))
            .color(MUTED),
        );
        games = ui
            .link(l.pick(
                "Veja Jogos e perfis",
                "See Games and profiles",
                "Consulta Juegos y perfiles",
            ))
            .clicked();
    });
    item(
        ui,
        "?",
        l.pick(
            "Os atalhos de teclado estão na aba **Atalhos**.",
            "Keyboard shortcuts are on the **Shortcuts** tab.",
            "Los atajos de teclado están en la pestaña **Atajos**.",
        ),
    );
    ui.add_space(8.);
    games
}
