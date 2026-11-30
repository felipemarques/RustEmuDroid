//! Help → Remote play: what it is, how to pair a phone, what keeps it
//! private and what the system's network prompt asks.
use super::{Locale, bullet, item, note, prose, section_title};
use eframe::egui;

/// The pairing steps, in order.
pub(super) fn pairing_steps(l: Locale) -> [&'static str; 4] {
    [
        l.pick(
            "No celular, instale o app **RustEmuDroid Remote**: o arquivo `RustEmuDroid-Remote` da página de versões do RustEmuDroid, baixado no próprio celular.",
            "On the phone, install the **RustEmuDroid Remote** app: the `RustEmuDroid-Remote` file from the RustEmuDroid releases page, downloaded on the phone itself.",
            "En el móvil, instala la aplicación **RustEmuDroid Remote**: el archivo `RustEmuDroid-Remote` de la página de versiones de RustEmuDroid, descargado en el propio móvil.",
        ),
        l.pick(
            "No PC, com o compartilhamento ligado, clique em **Gerar link de pareamento**. Aparece um código quadrado que vale por 5 minutos e funciona uma vez.",
            "On the computer, with sharing on, click **Make a pairing link**. A square code shows up; it works once, for 5 minutes.",
            "En el equipo, con Compartir activado, haz clic en **Generar enlace de emparejamiento**. Aparece un código cuadrado que vale 5 minutos y funciona una vez.",
        ),
        l.pick(
            "No celular, abra o app e toque em **Ler o código do PC**. Sem câmera, use **Copiar link** no PC, mande o link para o celular e toque em **Colar link**.",
            "On the phone, open the app and tap **Scan the computer's code**. Without a camera, use **Copy link** on the computer, send the link to the phone and tap **Paste link**.",
            "En el móvil, abre la aplicación y toca **Leer el código del equipo**. Sin cámara, usa **Copiar enlace** en el equipo, envía el enlace al móvil y toca **Pegar enlace**.",
        ),
        l.pick(
            "Confira o **número de segurança**: os 6 dígitos no celular e no PC devem ser iguais. Se forem diferentes, remova o aparelho no PC.",
            "Check the **safety number**: the 6 digits on the phone and on the computer must match. If they differ, remove the device on the computer.",
            "Comprueba el **número de seguridad**: los 6 dígitos del móvil y del equipo deben coincidir. Si no coinciden, quita el dispositivo en el equipo.",
        ),
    ]
}

pub(super) fn show(ui: &mut egui::Ui, l: Locale) {
    prose(
        ui,
        l.pick(
            "Jogue o Android deste PC em outro aparelho da sua casa: um celular Android com o app **RustEmuDroid Remote**, ou outro PC com o RustEmuDroid. A imagem e o som vão para o aparelho, e os toques dele voltam para o Android. Você no PC e a pessoa no aparelho podem jogar ao mesmo tempo.",
            "Play this computer's Android on another device at home: an Android phone with the **RustEmuDroid Remote** app, or another computer with RustEmuDroid. The picture and the sound go to the device, and its touches come back to Android. You at the computer and the person on the device can play at the same time.",
            "Juega al Android de este equipo en otro dispositivo de tu casa: un móvil Android con la aplicación **RustEmuDroid Remote**, u otro equipo con RustEmuDroid. La imagen y el sonido van al dispositivo, y sus toques vuelven a Android. Tú en el equipo y la persona del dispositivo podéis jugar a la vez.",
        ),
    );

    section_title(ui, l.pick("Ligar", "Turning it on", "Activarlo"));
    prose(
        ui,
        l.pick(
            "Com o Android pronto, clique no ícone **Jogar remoto** (uma tela com ondas) na barra da direita e marque **Compartilhar este Android na rede de casa**. Vem desligado. Desmarque para parar: com ele desligado, nada fica esperando conexões.",
            "With Android ready, click the **Remote play** icon (a screen with waves) on the right-hand bar and tick **Share this Android on the home network**. It starts switched off. Untick it to stop: while it is off, nothing waits for connections.",
            "Con Android listo, haz clic en el icono **Juego remoto** (una pantalla con ondas) de la barra derecha y marca **Compartir este Android en la red de casa**. Viene desactivado. Desmárcalo para parar: mientras está desactivado, nada espera conexiones.",
        ),
    );

    section_title(
        ui,
        l.pick("Parear um celular", "Pairing a phone", "Emparejar un móvil"),
    );
    for (number, step) in pairing_steps(l).into_iter().enumerate() {
        item(ui, &format!("{}.", number + 1), step);
    }
    note(
        ui,
        l.pick(
            "Depois disso, o celular mostra este PC em **PCs pareados**: basta tocar nele com o compartilhamento ligado.",
            "After that, the phone lists this computer under **Paired computers**: tap it while sharing is on.",
            "Después, el móvil muestra este equipo en **Equipos emparejados**: tócalo mientras Compartir está activado.",
        ),
    );

    section_title(ui, l.pick("Segurança", "Security", "Seguridad"));
    bullet(
        ui,
        l.pick(
            "Só na rede de casa: o RustEmuDroid espera conexões apenas nos endereços de rede privada deste PC, e só enquanto o compartilhamento está ligado.",
            "Home network only: RustEmuDroid waits for connections only on this computer's private network addresses, and only while sharing is on.",
            "Solo en la red de casa: RustEmuDroid espera conexiones solo en las direcciones de red privada de este equipo, y solo mientras Compartir está activado.",
        ),
    );
    bullet(
        ui,
        l.pick(
            "Só aparelhos pareados entram. A imagem, o som e os toques vão criptografados, direto entre os dois aparelhos, sem conta e sem servidor no meio.",
            "Only paired devices get in. The picture, the sound and the touches travel encrypted, straight between the two devices, with no account and no server in between.",
            "Solo entran dispositivos emparejados. La imagen, el sonido y los toques viajan cifrados, directamente entre los dos dispositivos, sin cuenta y sin servidor en medio.",
        ),
    );
    bullet(
        ui,
        l.pick(
            "Em **Aparelhos pareados**: **Remover** encerra as sessões do aparelho e ele precisa parear de novo; desmarque **Pode controlar** para ele só assistir.",
            "Under **Paired devices**: **Remove** ends the device's sessions and it must pair again; untick **Can control** to let it only watch.",
            "En **Dispositivos emparejados**: **Quitar** termina las sesiones del dispositivo y tendrá que emparejarse de nuevo; desmarca **Puede controlar** para que solo mire.",
        ),
    );

    section_title(
        ui,
        l.pick(
            "O aviso de rede do sistema",
            "The system's network prompt",
            "El aviso de red del sistema",
        ),
    );
    prose(
        ui,
        l.pick(
            "Na primeira vez que você liga o compartilhamento, o sistema pode perguntar se o RustEmuDroid pode se comunicar pela rede. Marque só **Redes privadas** e confirme. Não marque redes públicas.",
            "The first time you turn sharing on, the system may ask whether RustEmuDroid may communicate on networks. Tick **Private networks** only and confirm. Do not tick public networks.",
            "La primera vez que activas Compartir, el sistema puede preguntar si RustEmuDroid puede comunicarse por la red. Marca solo **Redes privadas** y confirma. No marques las redes públicas.",
        ),
    );
    note(
        ui,
        l.pick(
            "Se a rede de casa aparece como pública nas configurações de rede do PC, mude-a para privada. O RustEmuDroid nunca cria nem muda regras do firewall sozinho.",
            "If the home network shows as public in the computer's network settings, change it to private. RustEmuDroid never creates or changes firewall rules by itself.",
            "Si la red de casa aparece como pública en los ajustes de red del equipo, cámbiala a privada. RustEmuDroid nunca crea ni cambia reglas del cortafuegos por sí solo.",
        ),
    );

    section_title(
        ui,
        l.pick("Se não conectar", "If it does not connect", "Si no conecta"),
    );
    bullet(
        ui,
        l.pick(
            "O celular e o PC precisam estar na mesma rede. Redes de visitantes costumam separar os aparelhos.",
            "The phone and the computer must be on the same network. Guest networks often keep devices apart.",
            "El móvil y el equipo tienen que estar en la misma red. Las redes de invitados suelen separar los dispositivos.",
        ),
    );
    bullet(
        ui,
        l.pick(
            "Confira se o compartilhamento está ligado e se o PC tem um endereço em **Endereços**.",
            "Check that sharing is on and that the computer has an address under **Addresses**.",
            "Comprueba que Compartir está activado y que el equipo tiene una dirección en **Direcciones**.",
        ),
    );
    bullet(
        ui,
        l.pick(
            "Se você recusou o aviso de rede, permita o RustEmuDroid em redes privadas nas configurações do firewall do sistema.",
            "If you refused the network prompt, allow RustEmuDroid on private networks in the system's firewall settings.",
            "Si rechazaste el aviso de red, permite RustEmuDroid en redes privadas en los ajustes del cortafuegos del sistema.",
        ),
    );
    ui.add_space(8.);
}
