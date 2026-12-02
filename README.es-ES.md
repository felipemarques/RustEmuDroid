# RustEmuDroid

[English](README.md) · [Português brasileiro](README.pt-BR.md) · [Descargas para Windows y Linux](https://github.com/felipemarques/RustEmuDroid/releases/latest) · [Evolución del rendimiento (en inglés)](docs/performance-history.md)

RustEmuDroid ejecuta juegos y aplicaciones Android en una ventana de escritorio en Windows y Linux x86-64. El cliente en Rust arranca la máquina virtual, presenta los fotogramas de Android y envía las entradas de teclado, ratón y mando. Dentro de Android, la pantalla de inicio abre la biblioteca de juegos. Tanto el cliente como la biblioteca están libres de anuncios.

El idioma inicial es el portugués de Brasil. Abre los ajustes con el engranaje, elige **Español (España)** en **Sistema → Idioma** y guarda el cambio para aplicarlo al cliente y a la biblioteca. El inglés de Estados Unidos también está disponible. Cada juego instalado gestiona su propio idioma.

![Biblioteca de juegos dentro de Android](docs/screenshots/es-es/games.png)

Desde la v1.2.0, la pantalla de inicio de Android tiene tres pestañas en la barra de la izquierda. **Juegos** se abre con **Seguir jugando**: el último juego abierto desde la pantalla de inicio y el botón **JUGAR**, encima de tus juegos en el orden de los que más abres desde ella, cada uno con cuándo se jugó por última vez. **Aplicaciones** muestra el resto como iconos. **Tema** elige el color de acento (naranja, magenta, cian, violeta, ámbar o verde) y esquinas angulares o redondeadas. La misma elección está en **Ajustes → Pantalla → Color y esquinas** en el ordenador, y cambiarla en un sitio la cambia en los dos. La búsqueda filtra la pestaña abierta. La pantalla de inicio solo cuenta los juegos abiertos desde ella y no lee nada de otras aplicaciones.

La ventana del ordenador estrena el mismo aspecto en la v1.2.0. La pantalla de la sesión, los ajustes, la ayuda, los demás diálogos y el gestor RustEmuDroid Multi se ven sobre una página casi negra iluminada suavemente en el color de acento, con paneles translúcidos y bordes finos de luz. Los botones, campos, tarjetas, menús, etiquetas y diálogos siguen la forma de las esquinas, cortadas en dos esquinas o redondeadas. **INICIAR ANDROID**, **Guardar** y los botones de iniciar del gestor brillan, y una marca fina y luminosa indica la página abierta en los ajustes y el Android elegido en el gestor. Cambiar el color o las esquinas cambia la ventana al instante: los ajustes muestran la elección mientras están abiertos y **Cancelar** vuelve a la guardada. No se ilumina nada detrás de la imagen de Android mientras se ejecuta, así que los juegos se dibujan como antes. [Notas de la v1.2.0, en inglés](docs/releases/v1.2.0.md)

Los juegos de la captura se instalaron en el perfil de prueba. Un perfil nuevo contiene las aplicaciones incluidas en su imagen de Android.

## Ejecutar una versión compilada

1. Abre la [última versión en GitHub](https://github.com/felipemarques/RustEmuDroid/releases/latest) y busca **Assets**.
2. En Windows, extrae `RustEmuDroid-vX.Y.Z-windows-x86_64.zip` en un directorio con permisos de escritura. En Linux, extrae `RustEmuDroid-vX.Y.Z-linux-x86_64.tar.gz` con `tar -xzf` para conservar el permiso de ejecución. El nombre del archivo incluye la versión en lugar de `X.Y.Z`. En la versión actual, la v1.4.0, los archivos son `RustEmuDroid-v1.4.0-windows-x86_64.zip` y `RustEmuDroid-v1.4.0-linux-x86_64.tar.gz`. La versión también incluye la aplicación del móvil para el [juego remoto](#juego-remoto), `RustEmuDroid-Remote-…apk`.
3. En Windows, abre `rustemudroid.exe`. En Linux, ejecuta `./rustemudroid` desde la carpeta extraída. En un equipo sin entorno Android, selecciona **Instalar entorno o imagen de Android**.

| Tarea | Windows PowerShell | Linux |
|---|---|---|
| Comprobar el entorno y la virtualización | `.\rustemudroid.exe --lang es-es doctor` | `./rustemudroid --lang es-es doctor` |
| Abrir el emulador en español | `.\rustemudroid.exe --lang es-es ui` | `./rustemudroid --lang es-es ui` |

Para descargar una compilación de desarrollo, inicia sesión en GitHub, abre una [ejecución correcta de Desktop builds](https://github.com/felipemarques/RustEmuDroid/actions/workflows/build.yml) y descarga el paquete en **Artifacts**.

El paquete contiene solo el ejecutable, `rustemudroid.exe` en Windows o `rustemudroid` en Linux. El ejecutable incluye el APK de la pantalla de inicio de RustEmuDroid. El ejecutable para Linux incluye además la pequeña biblioteca que protege la memoria de vídeo con algunas tarjetas gráficas (v0.24.1). El motor y la imagen Android se suministran por separado. Los motores experimentales para Windows, el de caché Vulkan y el de rendimiento, se compilan aparte y no forman parte de la descarga. Para compilar el proyecto también hacen falta Rust y Cargo.

## Preparar el entorno Android

| Requisito | Windows x86-64 | Linux x86-64 |
|---|---|---|
| Virtualización | Activa la virtualización del procesador en la BIOS/UEFI y la **Plataforma del hipervisor de Windows** en las características de Windows. | Activa la virtualización de CPU y comprueba los permisos de lectura y escritura con `test -r /dev/kvm && test -w /dev/kvm`. |
| Gráficos y escritorio | Instala el controlador de la GPU del equipo. | Utiliza una sesión X11 o Wayland con OpenGL. El sonido de Android necesita algunas bibliotecas del sistema que usa la ventana del motor; RustEmuDroid indica las que faltan. El selector de APK usa el portal de archivos del escritorio. Si los juegos se cierran o congelan Android, elige **GPU del equipo**: con las tarjetas gráficas que lo necesitan, RustEmuDroid prepara por sí mismo la memoria de vídeo del emulador. [Tarjetas gráficas en Linux, en inglés](docs/linux-runtime.md#amd-graphics-on-bare-metal-linux) |
| Entorno Android | Utiliza el asistente, un emulador compatible ya instalado o un SDK compatible. | Utiliza el asistente o un entorno x86-64 compatible. |

### Primera instalación desde RustEmuDroid

1. Elige **Original** para Android 15 AOSP o **Google Play** para Android 17 con Play Store. La opcional **Android 11 (aplicaciones de 32 bits)** es para aplicaciones que solo tienen código de 32 bits ([ver más abajo](#aplicaciones-solo-de-32-bits)). Pulsa **Revisar descarga** para ver la carpeta de destino, el tamaño máximo y las condiciones de Google.
2. Si aceptas las condiciones, marca la casilla y pulsa **Descargar e instalar**. RustEmuDroid descarga el emulador, ADB y la imagen directamente de Google y verifica el tamaño y la suma de comprobación de cada archivo. Reserva espacio adicional para la extracción.
3. Pulsa **Usar e iniciar este perfil**. Para añadir la otra imagen más adelante, abre el mismo asistente en **Ajustes → Sistema**. El instalador reutiliza los componentes que ya ha instalado. Cada perfil tiene sus propios datos de aplicaciones.

![Asistente en español con el tamaño y las condiciones de la descarga](docs/screenshots/es-es/setup.png)

El asistente funciona sin una instalación previa de Android SDK, Android Studio, Java ni `sdkmanager`. En Windows se instala en `%LOCALAPPDATA%\RustEmuDroid\runtime`. En Linux utiliza `$XDG_DATA_HOME/RustEmuDroid/runtime` o, de forma predeterminada, `~/.local/share/RustEmuDroid/runtime`.

Desde el terminal, ejecuta el programa con `runtime-setup --image original`, `runtime-setup --image google-play` o `runtime-setup --image android11` para consultar las condiciones y el tamaño. Tras leerlas, repite el comando con `--accept-license` para descargar. Si ya aceptaste exactamente las mismas condiciones, usa `--licenses-from <carpeta-de-licencias>`. Para instalar en otra carpeta, añade `--destination <carpeta>` al comando de instalación y abre el programa con `--sdk <carpeta> ui`. RustEmuDroid reconoce el emulador y el ADB instalados allí.

**Windows con un emulador compatible ya instalado.** RustEmuDroid solo usa ese emulador cuando lo eliges: indica su carpeta en `RUSTEMUDROID_KEMU_ROOT`, pásala con `--sdk` o crea el perfil a partir de su imagen con `init --system-dir`. Nunca se elige por sí solo, ni siquiera en la ubicación predeterminada; si no se encuentra ningún entorno, el error muestra la instalación detectada. Este modo utiliza el ADB, la imagen y el motor de ese emulador con la GPU del equipo o la selección automática, y la salida del panel indica ese motor en cada inicio.

**Entorno portátil en Windows o Linux.** Junto al ejecutable, crea una carpeta `runtime/`. Coloca en ella los paquetes completos `emulator/` y `platform-tools/` de tu sistema y el árbol `system-images/` con la imagen Android. Ejecuta `ui` desde la carpeta extraída. El cliente reconoce este entorno incluso sin Android Studio ni variables del SDK. Conserva las bibliotecas y todos los archivos de la imagen. Puedes seleccionar otra instalación mediante `--sdk`.

**Instalación mediante el SDK.**

Con `sdkmanager` en el PATH, instala el entorno y la imagen opcional de Google Play. Acepta las licencias del SDK cuando se soliciten.

```sh
sdkmanager --install "emulator" "platform-tools" "system-images;android-37.0;google_apis_playstore;x86_64"
```

Otra imagen compatible es `system-images;android-35;google_apis;x86_64`. Consulta los paquetes con `sdkmanager --list`. El cliente también localiza el SDK mediante `ANDROID_HOME`, `ANDROID_SDK_ROOT` y la carpeta predeterminada del sistema. [SDK Manager](https://developer.android.com/tools/sdkmanager) · [Aceleración del emulador](https://developer.android.com/studio/run/emulator-acceleration)

En Ubuntu 24.04 con WSL2, la versión v0.7.0 para Linux arrancó Android 17 con Google Play mediante KVM. En WSLg, un juego de acción en arena presentó 60 fotogramas/s en una partida con OpenGL ES nativo en la GPU integrada del equipo mediante Direct3D 12. Vulkan utilizó la CPU en ese equipo. [Configuración, selección del controlador y mediciones, en inglés](docs/linux-runtime.md)

## Elegir un perfil

En la barra de título, abre el engranaje. Cada perfil tiene su propio disco de datos, aplicaciones, cuentas y partidas guardadas. **Original** es el perfil predeterminado de ese directorio de trabajo. Su versión de Android depende de la imagen elegida.

| Perfil | Motor y primera ejecución |
|---|---|
| Original con un emulador compatible | En Windows, un emulador compatible ya instalado puede proporcionar su imagen Android 16 / API 36 y el motor correspondiente, con la GPU del equipo o la selección automática, una vez elegido con `RUSTEMUDROID_KEMU_ROOT`, `--sdk` o `init --system-dir`. La configuración probada utiliza ANGLE/Vulkan. |
| Original con el SDK o un entorno portátil | En el primer arranque se buscan, por orden, Google Play API 37.0, Google APIs 36, Google APIs 35 y la imagen AOSP `default` x86-64 más reciente disponible. Para elegir otra imagen, usa `init --image`. |
| Android 17 con Google Play | Instala la imagen Google Play API 37.0, selecciona **Android 17** en **Ajustes → Sistema → Perfil de Android** y guarda. Esta imagen del SDK incluye Play Store y los servicios de Google Play. La tarjeta indica cuándo falta la imagen. |
| Android 11 (aplicaciones de 32 bits), opcional | Instálala con el asistente de instalación (v0.36.0), selecciona **Android 11** en **Ajustes → Sistema → Perfil de Android** y guarda. La imagen Google Play API 30 también ejecuta aplicaciones que solo tienen código de 32 bits. Ver [más abajo](#aplicaciones-solo-de-32-bits). |

Los perfiles de juego solicitan cuatro vCPU, 8 GiB de RAM y 1600 × 900 a 60 Hz. El perfil genérico del SDK solicita cuatro vCPU, 3 GiB y 1080 × 1920. En Windows, el disco de datos del motor de un emulador compatible ya instalado está en `gaming/`.

### Aplicaciones solo de 32 bits

La imagen Android 17 solo ejecuta aplicaciones de 64 bits. Android rechaza una aplicación cuyo código nativo es solo de 32 bits (`armeabi-v7a`, `armeabi` o `x86`). Desde la v0.36.0 el cliente ofrece para esas aplicaciones un perfil opcional **Android 11 (aplicaciones de 32 bits)**. Usa la imagen oficial Google Play API 30, que ejecuta código x86 de 32 bits directamente y código ARM mediante la traducción de la propia imagen. Elígelo en el asistente de instalación o responde al diálogo que aparece cuando falla una instalación así. Con la imagen instalada, el diálogo reinicia Android en ese perfil e instala la aplicación en él. Sin ella, el diálogo cierra Android y abre el instalador en esa imagen. Nada cambia hasta que respondes, y los demás perfiles conservan sus datos.

A cambio: es un Android más antiguo, sin actualizaciones de seguridad desde 2024, y algunos juegos nuevos no se instalan en él. Las correcciones del emulador para juegos están hechas para Android 17, así que en este perfil quedan desactivados los controladores gráficos corregidos, el modelo del dispositivo, el controlador OpenGL ES por juego y las frecuencias de más de 60 Hz para juegos. Los detalles del arranque y los Ajustes lo indican. Las condiciones de la imagen, que se muestran antes de la descarga, limitan su traducción de aplicaciones ARM al desarrollo y la prueba de aplicaciones. En el PC de pruebas, la imagen (1,74 GiB con el emulador y ADB) se instaló por la vía del asistente. Android 11 arrancó en 40,8 s la primera vez y en 26,3 s después. Una aplicación de prueba solo ARMv7 y otra solo x86 se instalaron y funcionaron a 60 FPS en la tarjeta gráfica del equipo. [Notas de la versión, en inglés](docs/releases/v0.36.0.md)

![Asistente de instalación con la imagen Android 11 elegida y lo que cuesta](docs/screenshots/es-es/android11.png)

### Ajustes

Desde la v1.0.0, Ajustes (el engranaje de la barra de título, o **Ajustes** en la pantalla de sesión) es un diálogo con las categorías a la izquierda y una página por categoría:

| Página | Qué contiene |
|---|---|
| **Pantalla** | Frecuencia de actualización, contador de FPS, opciones de la ventana, en Windows la imagen en el panel, y el color de acento y las esquinas compartidos con la pantalla de inicio de Android. |
| **Rendimiento** | En Windows: el modo de energía de máximo rendimiento, el motor de rendimiento y la caché de memoria Vulkan. |
| **Gráficos** | Modo de renderizado, tarjeta gráfica Vulkan, memoria Vulkan compartida y los controladores gráficos de Android corregidos. |
| **Dispositivo** | Modelo del dispositivo y cámara. |
| **Juegos** | Perfiles de juegos, traducción ARM para juegos ARM y dónde se ejecutan las aplicaciones de 32 bits. |
| **Audio** | Dónde suena Android. |
| **Atajos** | Los atajos de teclado. |
| **Juego remoto** | Compartir cuando Android se inicie y, en la transmisión, la resolución máxima, los fotogramas por segundo, la tasa de bits máxima, el puerto y la compresión de vídeo. |
| **Sistema** | Idioma, perfil de Android, carpetas del entorno, de la imagen y del perfil, salida del iniciador, la comprobación del inicio y los ajustes del propio Android. |

**Guardar** y **Cancelar** están abajo; no se guarda nada antes de **Guardar**. Con Android en marcha, un cambio que solo se aplica al iniciar Android convierte el botón en **Guardar y reiniciar Android**. Un `launcher.json` de una versión anterior se carga sin cambios: cada opción conserva su clave guardada y su valor predeterminado. [Notas de la v1.0.0, en inglés](docs/releases/v1.0.0.md)

![La página Pantalla de Ajustes, con la lista de categorías a la izquierda](docs/screenshots/es-es/settings.png)

Para probar una pantalla de alta frecuencia, abre **Ajustes → Pantalla → Frecuencia de actualización**, elige un valor igual o inferior a la frecuencia actual de tu monitor y guarda los cambios. Android se reinicia. En la línea de comandos, usa `boot --refresh-rate 90`. **Usar la frecuencia del perfil** recupera la frecuencia original del perfil. En versiones compatibles de Android, elegir más de 60 Hz también solicita esa frecuencia para los juegos durante la sesión. Cada juego puede imponer un límite inferior. [Mediciones en un juego de carreras](docs/game-testing.md#managed-windows-runtime-and-android-refresh-rate)

Para jugar en una ventana pequeña, activa **Ajustes → Pantalla → Ventana → Ajustar el vídeo al tamaño de la ventana** y guarda los cambios. El reproductor nativo puede transferir menos píxeles por fotograma mientras el juego se renderiza a la resolución configurada en Android. La pantalla completa usa la resolución original. PNG y MP4 la conservan. El GIF y el JPEG XL animado toman los fotogramas originales y ajustan la salida a un máximo de 720 × 720. La opción viene desactivada y se puede cambiar durante la sesión. En Windows se aplica mientras el panel copia los fotogramas. [Resultados en una ventana más pequeña](benchmarks/stk-1.5/vulkan-end-scene.md#matching-the-screenshot-stream-to-the-windows-panel)

Desde la v0.26.0, en Windows el panel muestra la imagen del propio motor: el cliente coloca la superficie de imagen del motor dentro de su ventana y el motor presenta cada fotograma directamente en la pantalla ahí, sin copiar fotogramas. Los marcadores de los controles, los avisos, los menús, los diálogos y el editor de controles siguen por encima de la imagen en directo, y las capturas de pantalla, las grabaciones, los clips, los GIF y la repetición instantánea siguen funcionando. **Ajustes → Pantalla → Imagen en el panel** elige entre **Automática (el motor dibuja directamente en la ventana)**, la predeterminada, y **Copiar siempre los fotogramas**; el cambio reinicia Android. Cuando la superficie del motor no aparece en 30 segundos, deja de poder usarse, su imagen se queda quieta mientras la de Android cambia o la ventana del motor deja de responder durante 3 segundos, el panel vuelve por sí solo a copiar los fotogramas y explica el motivo en **Ajustes → Sistema → Salida del iniciador**. Con el motor de un emulador compatible ya instalado, y en Linux, el panel copia los fotogramas como antes. [Si la imagen se ve mal](#diagnóstico) · [Notas de la versión, en inglés](docs/releases/v0.26.0.md)

Cuando el panel copia los fotogramas, en Windows lee la pantalla de Android de una región de memoria compartida con el motor (desde la v0.25.0), en lugar de recibir los píxeles de cada fotograma dentro de los mensajes gRPC. No hay que activar nada y no se usa ningún archivo temporal. Se verificó en el PC de pruebas con Windows y el motor de rendimiento compilado aparte, y todavía no con los demás motores. Cuando el motor rechaza la región, no escribe en ella, no muestra imagen a través de ella o falla una lectura, el cliente vuelve por sí solo a los fotogramas dentro de los mensajes y explica el motivo en **Ajustes → Sistema → Salida del iniciador**. En Linux esta ruta nunca se ha ejecutado con un motor real, así que permanece desactivada salvo que la pidas. [La variable que elige la ruta](#línea-de-comandos-y-almacenamiento) · [Si la imagen se ve mal](#diagnóstico) · [Notas de la versión, en inglés](docs/releases/v0.25.0.md)

En Windows, abre **Ajustes → Rendimiento → Caché de memoria Vulkan** (experimental) para probar un motor SDK preparado. Usa **Elegir carpeta del motor…** para seleccionar su carpeta `sdk` o la carpeta que la contiene. Después, guarda y reinicia Android. El motor utiliza la imagen de Android y los datos de aplicaciones del perfil seleccionado. Para recuperar el motor habitual, pulsa **Volver al motor predeterminado** y guarda. [Preparar el motor con caché, instrucciones de compilación en inglés](experiments/whpx-clock/README.md#2-create-the-private-runtime).

<details>
<summary>Ver la página Rendimiento</summary>

![La página Rendimiento de Ajustes en Windows: modo de energía, motor de rendimiento y caché de memoria Vulkan](docs/screenshots/es-es/vulkan-cache-settings.png)

</details>

**Ajustes → Rendimiento → Motor de rendimiento** (experimental) selecciona para el perfil un motor de Windows compilado aparte. Usa **Elegir motor de rendimiento…** para seleccionar la carpeta que contiene `rustemudroid-engine.json` y `sdk`, activa las opciones que ofrece el motor, guarda y reinicia Android. En cada inicio, RustEmuDroid comprueba los SHA-256 del motor. Si falta un archivo o ha cambiado, o si el perfil no usa una imagen del SDK con **GPU del equipo** o **Automática**, indica el motivo e inicia Android con el motor predeterminado. **Quitar el motor de rendimiento** vuelve al motor habitual, y el siguiente inicio restaura el `config.ini` del perfil. Cada perfil usa este motor o la caché de memoria Vulkan, no ambos. Antes de volver a la v0.22.0 o a una anterior, quita el motor, guarda e inicia Android una vez. [Preparar el motor, instrucciones en inglés](experiments/whpx-clock/README.md#4-build-the-performance-engine)

Ajustes muestra una opción solo para los ajustes que el motor incluye. Tras el arranque, **Ajustes → Sistema → Salida del iniciador** indica qué ajustes ha confirmado el motor.

| Opción | Valor inicial | Qué hace |
|---|---|---|
| **Ajustes de virtualización del procesador** | Activada | Reloj sincronizado, acceso rápido al APIC y fin de interrupción paravirtualizado. En los motores que incluyen `whpx_apic_hv` (v0.24.0), el propio Windows emula el controlador de interrupciones, lo que sustituye a los dos últimos. Si el equipo no lo permite, el motor los mantiene y Android se inicia con normalidad. |
| **Memoria Vulkan con caché** | Activada | Los juegos escriben en la memoria gráfica por una ruta con caché. |
| **Comandos gráficos por memoria compartida** | Activada | Los comandos gráficos pasan por un anillo de memoria compartida, lo que ocupa aproximadamente un núcleo adicional del procesador mientras se ejecuta un juego. Escribe `hw.gltransport=asg` en el `config.ini` del perfil. |
| **Componer la pantalla con Vulkan** | Activada | El equipo compone la pantalla de Android con Vulkan y Android usa ANGLE para OpenGL ES. |
| **Núcleos dedicados para Android** | Activada | Cada procesador virtual recibe su propio núcleo físico, nunca el núcleo 0. Disponible cuando el PC tiene más núcleos físicos que los procesadores virtuales del perfil más dos. |
| **Reducir las protecciones del kernel de Android** | Desactivada | Desactiva las mitigaciones de vulnerabilidades del procesador y la limpieza de memoria dentro de Android. Úsala solo en un perfil dedicado a juegos. |

En la misma página, en **Energía**, **Modo de energía de máximo rendimiento de Windows mientras Android esté abierto** activa el modo de energía Máximo rendimiento de Windows mientras Android está abierto y restaura el anterior al cerrarlo. Funciona con cualquier motor, viene desactivada y no se usa con batería. [Medición más reciente con este motor](#benchmark-más-reciente) · [Series anteriores y límites, en inglés](docs/performance-history.md#performance-engine-in-uncapped-mailbox)

## Varias instancias

Desde la v1.1.0, cada perfil es una **instancia**: un Android con sus propias aplicaciones, cuentas y datos, que puede ejecutarse a la vez que otras, cada una en su ventana. La imagen de Android se queda en el entorno, compartida solo para lectura; cada instancia guarda solo lo que escribe. Los perfiles de versiones anteriores (Original, Android 17 y Android 11) aparecen como instancias donde ya estaban: no se mueve ni se borra nada, y solo se añade `instances.json` a la carpeta de datos.

Abre el gestor **RustEmuDroid Multi** con `rustemudroid manager` (en Windows, también con [Abrir RustEmuDroid Multi.cmd](Abrir%20RustEmuDroid%20Multi.cmd) en una copia del código). El botón de menú del gestor crea accesos directos en el escritorio y en el menú Inicio (en Linux, en el menú de aplicaciones), del gestor y de la [ventana remota](#jugar-en-el-android-de-otro-equipo), y `rustemudroid manager --shortcut` hace lo mismo.

Desde la v1.3.0 el gestor también vive en la bandeja del sistema (el área de notificación en Windows), con el icono de la aplicación. Abrir RustEmuDroid (la ventana de siempre, sus accesos directos o la ventana de una instancia) lo coloca ahí cuando todavía no está, con un icono por carpeta de datos, y cerrar la ventana del gestor lo deja ahí. Un clic en el icono abre el gestor o lo trae al frente. Su menú abre el gestor, abre la [ventana remota](#jugar-en-el-android-de-otro-equipo) (**Abrir RustEmuDroid Remote**), inicia cada instancia apagada o trae al frente la ventana de una abierta, detiene todas y sale. **Salir** cierra solo el gestor: las ventanas de las instancias siguen en marcha y, con Android en ejecución, pregunta antes si mantenerlos o detenerlos todos. **Ajustes del gestor → Mantener el gestor en la bandeja del sistema** lo desactiva. En Linux el icono usa el protocolo StatusNotifierItem por D-Bus, sin nada que instalar; en un escritorio sin bandeja no se inicia, y cerrar la ventana del gestor lo cierra como antes. [Notas de la v1.3.0](docs/releases/v1.3.0.md)

![Gestor RustEmuDroid Multi con tres instancias de Android 11](docs/screenshots/es-es/manager.png)

- **Nueva instancia** crea un Android limpio a partir de una imagen instalada o una **copia** de otra instancia detenida, con resolución (Tablet, Móvil, Ultrawide o Personalizada, cada una con su DPI), núcleos y memoria. La copia mantiene dispersos los archivos dispersos de Android y ocupa el espacio de los datos, no el tamaño total de la imagen.
- El engranaje de cada línea cambia el nombre, la resolución, los núcleos, la memoria y el sonido (**Silenciar Android**; **Silenciar cuando la ventana esté minimizada**, en Windows) y borra la instancia tras una confirmación. Núcleos, memoria y pantalla van al `config.ini` de la instancia, solo esas claves, y se aplican la próxima vez que se inicie su Android. Copiar y borrar quedan bloqueados mientras la instancia está abierta.
- **Iniciar seleccionadas** abre una ventana por instancia, con el intervalo elegido entre una y otra; **Detener seleccionadas** pide a cada ventana que apague su Android y se cierre, como su botón de cerrar; **Organizar ventanas** coloca las ventanas abiertas en cuadrícula o en cascada en el área libre de la pantalla del gestor. En Linux, organizar funciona en X11; en Wayland el sistema no deja que un programa mueva las ventanas de otro.
- En la ventana de cada instancia, el botón **Instancias** de la barra de título abre el gestor (o lo trae al frente), y los **Ajustes** muestran las opciones de esa instancia: **Pantalla → Resolución**, **Rendimiento → Núcleos** y **Memoria**, **Audio → Silenciar**. Ahí no se puede cambiar de perfil: cada instancia se abre en su propia ventana.
- El disco de cada instancia se mide (el espacio que ocupan de verdad sus archivos), y los núcleos, la memoria y la resolución salen de su `config.ini`. El estado es en directo: apagada, iniciándose o en ejecución, con el serial de ADB.

![Diálogo Nueva instancia con imagen, origen, resolución, núcleos y memoria](docs/screenshots/es-es/manager-new.png)

Para varias instancias a la vez, 2 núcleos y 3 GB en cada una suelen bastar. Cada sesión elige puertos de consola y ADB libres sin competir con otra que se inicia en el mismo momento, y el ADB de cada ventana se queda en el serial que verificó. Con **Núcleos dedicados para Android** del motor de rendimiento, las instancias fijan sus procesadores virtuales a los mismos núcleos; desactiva esa opción en las instancias que se ejecutan juntas. En el PC de pruebas con Windows, dos instancias de Android 11 con 2 núcleos y 3 GB se iniciaron juntas (36,2 s y 28,4 s hasta `sys.boot_completed=1`), se organizaron una al lado de la otra y se apagaron con normalidad en 4 s; copiar una de ellas tardó 2,2 s. Dos instancias de Android 17 creadas, copiadas, iniciadas, organizadas, detenidas y borradas con los botones del gestor también se iniciaron juntas. El motor da al menos 4 GB a cada instancia de Android 17, y la lista muestra la memoria que usó. [Notas de la versión, en inglés](docs/releases/v1.1.0.md)

```sh
rustemudroid instances list
rustemudroid instances create "Farm 1" --image android11 --cores 2 --ram 3072 --screen 1280x720@240
rustemudroid instances clone "Farm 1" "Farm 2"
rustemudroid instances start "Farm 1" "Farm 2" --interval 5 --wait
rustemudroid instances arrange --layout grid --per-row 2
rustemudroid instances stop "Farm 1" "Farm 2"
```

`instances` también tiene `rename`, `set` (núcleos, memoria, pantalla y sonido) y `delete --yes`. Una instancia se indica por su nombre, su ID o su número en `instances list`, y `rustemudroid ui --instance <nombre>` abre la ventana de una de ellas.

## Perfiles de juegos

Desde la v0.30.0 el cliente aplica por sí solo ajustes a algunos juegos, por el nombre de su paquete Android: una tabla integrada que viene con el cliente y tus propias entradas en `game-profiles.json`, junto a `launcher.json` (van primero). Una entrada puede limitarse a gráficos integrados o a una tarjeta dedicada; el cliente lee en el registro del motor qué tarjeta eligió para Android. **Ajustes → Juegos → Perfiles de juegos** muestra la tarjeta, el perfil en uso mientras su juego está en primer plano y un interruptor por juego para mantener los valores predeterminados.

| Ajuste | Cuándo se aplica |
|---|---|
| Controlador OpenGL ES (`gles_driver`: `angle` o `native`) | Se fija en Android mientras arranca, para todos los juegos de la tabla. Desde la v0.32.0, un juego sin este ajuste recibe ANGLE cuando su APK incluye `libUE4.so`, y una elección que añadió el cliente se deshace cuando su entrada desaparece. |
| Opciones de inicio (`launch_extras`) | Un juego abierto sin ellas se vuelve a abrir con ellas, una vez por proceso del juego. |
| Memoria Vulkan compartida, opciones de la capa de compatibilidad Vulkan (`vulkan_layer`), frecuencia de actualización (`refresh_rate`) | Se fijan al iniciar Android. La primera vez que el juego está en primer plano sin ellos, el cliente pregunta una vez si reinicia Android con los ajustes del juego y vuelve a abrir el juego; nunca reinicia por sí solo. La frecuencia mínima solo se aplica con el juego en primer plano, como mucho la del monitor. `refresh_rate: 60` (v0.32.0) marca un juego que mantiene 60 fotogramas por segundo: a 90 o 144 Hz el reinicio que se ofrece es a 60 Hz. Si has ajustado ese juego para dibujar más de 60 en sus propios ajustes, responde **Ahora no**: en la prueba de la v0.33.0 un juego de arena de batalla quedó en 58 FPS después del reinicio, en lugar de 80 a 90 Hz ([notas de la v0.33.0, en inglés](docs/releases/v0.33.0.md)). |
| Nombre de la tarjeta gráfica (`gpu_identity`) | Desactivado salvo que una entrada lo pida. En Windows, Vulkan comunica ese nombre, y opcionalmente los ID de fabricante y dispositivo, desde que arranca el proceso del juego, mientras está en primer plano; las demás aplicaciones abiertas entretanto ven la tarjeta real. |
| Modelo del dispositivo (`device`, v0.35.0) | Se fija al iniciar Android, como los ajustes de arriba. Un modelo elegido en **Ajustes → Dispositivo → Modelo del dispositivo** se aplica a todas las aplicaciones del perfil. Ver [modelos de dispositivo](docs/game-profiles.es-ES.md#modelos-de-dispositivo). |

La tabla integrada tiene tres casos medidos en el PC de pruebas: un juego que necesita ANGLE en cualquier tarjeta (desde la v0.2.1) y dos juegos en una tarjeta integrada, uno con memoria Vulkan compartida (antes se quedaba en la pantalla de carga, después 44,1 FPS) y otro iniciado en OpenGL ES 3.0 mediante ANGLE (antes se cerraba en el controlador Vulkan de Android, después 29,9 FPS; el juego limita a 30). `RUSTEMUDROID_GAME_PROFILES=0` desactiva los perfiles. Cuando una aplicación solo trae código de 32 bits, la instalación ahora lo explica: la imagen Android solo ejecuta aplicaciones de 64 bits. Desde la v0.36.0 también ofrece el [perfil Android 11](#aplicaciones-solo-de-32-bits). [Notas de la versión](docs/releases/v0.30.0.md)

Desde la v0.32.0, tras una ronda de pruebas con juegos de Play Store, la tabla también incluye cuatro juegos que necesitan ANGLE (tres se detenían al iniciar con «only supports ES 3.1+» o «only supports OpenGL ES 2» y uno dibujaba en negro el suelo de sus mapas) y dos juegos que mantienen 60 fotogramas por segundo con `refresh_rate: 60` (a 90 Hz se mostraban a 44 y 55 FPS en lugar de 47–51 y 59,9). Un juego del mismo motor sin perfil se detecta por `libUE4.so` en su APK, al arrancar Android o la primera vez que pasa a primer plano, y recibe ANGLE; una entrada del usuario con `gles_driver: native` mantiene el controlador propio de Android (desde la v0.33.0 estos juegos también se inician con él, con la misma tasa de fotogramas y más uso de procesador en la prueba, por eso la tabla y la regla mantienen ANGLE). El nombre de la tarjeta gráfica llega ahora a todos los procesos de un juego (`paquete:nombre`). Los paquetes cuya elección de ANGLE añadió el cliente se guardan junto al dispositivo virtual, y la elección se deshace cuando ya no tienen motivo para ella; una elección hecha a mano se mantiene. [Notas de la v0.32.0, en inglés](docs/releases/v0.32.0.md)

Desde la v0.35.0 un **modelo de dispositivo** hace que Android se presente a las aplicaciones como un móvil de gama alta conocido: modelo, marca, fabricante, placa y chip, y el nombre de la tarjeta gráfica de ese móvil. La huella digital del sistema sigue siendo la de la imagen. Algunos juegos solo ofrecen sus frecuencias de fotogramas más altas en móviles que conocen. En la prueba, el juego de arena (`com.mobile.legends`) ofreció una cuarta opción de "High Frame Rate" con un modelo. A 120 Hz fue a 89,7 FPS con esa opción, frente a 76,5 con la más alta que ofrecía antes. Elige un modelo para todas las aplicaciones de un perfil en la lista de **Ajustes → Dispositivo → Modelo del dispositivo**, o para un juego con `device` en su perfil; Android solo se reinicia cuando lo aceptas. Se aplica a la imagen de Android que conoce el cliente. La [guía de perfiles de juegos](docs/game-profiles.es-ES.md) explica cada campo, cómo probar y medir un perfil y cómo contribuir con uno. `rustemudroid profiles check` comprueba tu `game-profiles.json`, `profiles devices` enumera los modelos y `boot --device-model <id>` arranca Android con uno. [Notas de la v0.35.0, en inglés](docs/releases/v0.35.0.md)

![La página Dispositivo de Ajustes con un modelo de dispositivo elegido](docs/screenshots/es-es/device-model.png)

Desde la v0.38.0, tras una segunda ronda con juegos de Play Store, la tabla pone un gran juego de disparos en línea en el controlador OpenGL ES del propio Android con el modelo `phone-a` a 120 Hz (con ANGLE se cerraba al cambiar su nivel gráfico; 29 FPS antes, unos 75 FPS tras el reinicio), da 120 Hz a un juego de disparos con mapa de entrenamiento (59,9 FPS antes, 117,2 después) y pone un juego de rol en ANGLE (el controlador del propio Android lo cerraba durante su logotipo). Android mantiene un juego a 60 fotogramas por segundo durante toda la vida de su proceso si el proceso empezó antes de que los juegos pudieran pasar de 60; por eso, tras el reinicio que pide un perfil por encima de 60 Hz, el cliente ahora deja que los juegos pasen de 60 antes de abrir el juego, y vuelve a abrir, una vez, un juego que empezó demasiado pronto. Con los controladores gráficos corregidos o un modelo de dispositivo, el módem de Android vuelve a funcionar: el proceso del teléfono ya no deja de responder cada pocos segundos. El controlador OpenGL ES del propio Android ahora también dibuja las texturas ASTC guardadas en arrays 2D, que mostraba en negro, como el suelo de los mapas de ese juego de disparos. [Notas de la v0.38.0, en inglés](docs/releases/v0.38.0.md)

## Ayuda

Desde la v0.34.0 el botón **?** de la barra de título abre la Ayuda en **Juegos y perfiles**, una guía en lenguaje sencillo de cómo el cliente trata los juegos. Muestra los cuatro pasos entre abrir un juego y jugar (lo abres; el cliente busca un perfil en tu `game-profiles.json` y después en la tabla integrada; un juego sin perfil cuyo APK lleva `libUE4.so` recibe ANGLE y se vuelve a abrir una vez; un reinicio, como el de 60 Hz, solo se ofrece), dónde están los perfiles en los ajustes, los cuatro tipos de ajuste y cuándo rechazar la oferta de 60 Hz, los perfiles cargados ahora y cómo escribir tu propio perfil: la ruta real del archivo, junto a `launcher.json`, un ejemplo para copiar y un botón que abre la carpeta. Al final están los problemas de la tienda y de la cuenta que ningún ajuste del emulador resuelve y otros ajustes útiles. **Ajustes → Juegos → Perfiles de juegos → ¿Cómo funciona esto?** abre la misma página. Las otras pestañas son **Primeros pasos**, **Juego remoto** (v0.37.0), **Atajos** y **Acerca de**, todas en el idioma elegido en los ajustes. [Notas de la v0.34.0, en inglés](docs/releases/v0.34.0.md)

![Ayuda abierta en Juegos y perfiles, con los cuatro pasos entre abrir un juego y jugar](docs/screenshots/es-es/help.png)

## Juego remoto

Desde la v0.37.0, RustEmuDroid comparte el Android que se ejecuta en tu equipo con otros dispositivos de la red de casa, para que puedas jugarlo en el móvil. La aplicación del móvil es **RustEmuDroid Remote**, un APK publicado con cada versión. La imagen y el sonido van al móvil, los toques del móvil vuelven a Android, y quien está en el equipo puede seguir jugando a la vez. No hay cuenta ni servidor en medio: el móvil habla directamente con el equipo, cifrado. [Notas de la v0.37.0, en inglés](docs/releases/v0.37.0.md)

### Instalar la aplicación en el móvil

Necesitas un móvil de 64 bits con Android 8.0 o posterior, en la misma wifi que el equipo.

1. En el móvil, abre la [última versión](https://github.com/felipemarques/RustEmuDroid/releases/latest) en el navegador. En **Assets**, toca `RustEmuDroid-Remote-v1.4.0-debug-signed.apk` para descargarlo.
2. Abre el archivo descargado, desde la notificación del navegador o su lista de descargas. La primera vez, Android pide dejar que el navegador instale aplicaciones desconocidas: toca **Ajustes**, activa **Permitir de esta fuente**, vuelve y toca **Instalar**. Si Android avisa de una aplicación desconocida, toca **Más detalles** → **Instalar de todos modos**: la aplicación no viene de una tienda, y su código está en este repositorio.
3. Abre **RustEmuDroid Remote**. Después puedes volver a desactivar el permiso del navegador.

El APK está firmado con una clave de prueba mientras el proyecto no tiene una clave de publicación. Android puede negarse a instalar una versión posterior encima; en ese caso, desinstala antes la aplicación y vuelve a emparejar. El archivo `.sha256` junto al APK contiene su suma de verificación.

### Emparejar el móvil y jugar

1. En el equipo, inicia Android, haz clic en el icono **Juego remoto** (una pantalla con ondas) de la barra derecha y marca **Compartir este Android en la red de casa**. La primera vez, el sistema puede preguntar si RustEmuDroid puede comunicarse por la red: permite solo **Redes privadas**.
2. Haz clic en **Generar enlace de emparejamiento**. Aparece un código cuadrado. Funciona una vez, durante 5 minutos.
3. En el móvil, toca **Leer el código del equipo** y apunta la cámara al código (permite la cámara la primera vez). Sin cámara, haz clic en **Copiar enlace** en el equipo, envía el enlace al móvil y toca **Pegar enlace**.
4. Comprueba que el móvil y el equipo muestran el mismo número de seguridad de 6 dígitos.

La imagen ocupa la pantalla del móvil y gira con él. Tócala para jugar; el botón atrás del móvil es el **Atrás** de Android. El pequeño tirador de arriba (•••) abre **Atrás**, **Inicio**, **Recientes**, **Cifras** (fotogramas por segundo, retardo, tamaño) y **Desconectar**. La próxima vez, toca el equipo en **Equipos emparejados** en la aplicación, con Compartir activado. Salir de la aplicación termina la sesión.

![Juego remoto en la Ayuda: qué es, cómo emparejar un móvil, seguridad y el aviso de red](docs/screenshots/es-es/remote-help.png)

### Jugar en el Android de otro equipo

Desde la v1.4.0, el Android de otro equipo se abre en una ventana propia, **RustEmuDroid Remote**, aparte de la ventana del Android de este equipo, que sigue en marcha. Ábrela de cualquiera de estas formas; cuando la ventana remota de la carpeta de datos ya está abierta, cada una la trae al frente (en Windows) en lugar de abrir una segunda:

- **Abrir RustEmuDroid Remote** en el menú del icono de RustEmuDroid en la bandeja del sistema (el área de notificación en Windows), que cada apertura de RustEmuDroid coloca ahí (salvo que esté desactivado en los ajustes del gestor).
- **Conectar con otro equipo** en la ventana de RustEmuDroid, en la pantalla de la sesión o en la ventana **Juego remoto**.
- Su acceso directo. El botón **Crear acceso directo** de la ventana remota, debajo de la lista de equipos, crea accesos directos **RustEmuDroid Remote** en el escritorio y en el menú Inicio (Windows) o una entrada en el menú de aplicaciones (Linux, `~/.local/share/applications/rustemudroid-remote.desktop`) y dice dónde; cuando ya existen, el botón pasa a **Acceso directo creado**. `rustemudroid remote --shortcut` y el botón de accesos directos del gestor crean los mismos accesos. El acceso directo abre la ventana remota sin iniciar el Android de este equipo.
- `rustemudroid remote` desde una terminal.

En una copia del código en Windows, [Abrir RustEmuDroid Remoto.cmd](Abrir%20RustEmuDroid%20Remoto.cmd) compila el cliente y abre la ventana, o la enfoca.

1. En el otro equipo, comparte su Android y genera un enlace de emparejamiento, como para un móvil, y copia el enlace.
2. En la ventana remota, pega el enlace y haz clic en **Conectar**, o haz clic en **Conectar** junto a un equipo en **Equipos emparejados**.
3. El Android del otro equipo llena la ventana, con imagen y sonido. Ratón, teclado y mandos juegan con los controles de ese equipo para el juego abierto; cuando ese equipo apaga sus controles, las teclas van a Android tal cual, como allí. F11 cambia a pantalla completa; **Desconectar** vuelve a la lista.

`rustemudroid remote connect <link>` abre la ventana y conecta enseguida. En Linux, la ventana reproduce el sonido con el servidor de sonido del sistema y solo carga su biblioteca de reproducción cuando empieza el sonido: en un sistema sin ella, la ventana se abre igual, la sesión sigue sin sonido y la barra dice por qué.

### Seguridad y límites

- Compartir está desactivado hasta que lo marcas. Activado, RustEmuDroid espera conexiones solo en las direcciones de red privada del equipo (10/8, 172.16/12, 192.168/16 y direcciones IPv6 locales únicas), y solo los dispositivos emparejados obtienen una sesión.
- El emparejamiento usa el código de un solo uso. El móvil guarda el certificado del equipo y el equipo guarda el del móvil; ambos lo comprueban en cada conexión (TLS 1.3), y la imagen, el sonido y los toques viajan cifrados. El número de seguridad muestra que nadie está en medio.
- En la ventana **Juego remoto**, **Dispositivos emparejados** → **Quitar** termina las sesiones del dispositivo y tendrá que emparejarse de nuevo; desmarca **Puede controlar** para que un dispositivo solo mire.
- RustEmuDroid nunca crea ni cambia reglas del cortafuegos. Si la red de casa aparece como pública en el equipo, cámbiala a privada.
- Esta versión funciona solo en la red de casa; no ofrece conexiones por internet.
- El otro lado también puede ser otro equipo: consulta [Jugar en el Android de otro equipo](#jugar-en-el-android-de-otro-equipo). `remote host`, `remote devices list` y `remote devices revoke <id>` hacen el resto desde la línea de comandos.

**Medido** el 2026-11-30 en el PC de pruebas con Windows (tarjeta gráfica dedicada, Android 17 a 1600 × 900, la repetición de una carrera de karts como juego). Mientras un dispositivo recibía la transmisión, el juego dibujó 132,6 fotogramas por segundo frente a 142,4 sin ella, un 6,9 % menos (mediana de nueve repeticiones de cada en tres arranques; por arranque, la pérdida fue del 2,9 % al 8,5 %; un cliente en el mismo PC que recibe la transmisión sin decodificarla hace de móvil). Un cliente que además decodifica en el mismo PC le cuesta al juego un 14–17 %, así que valora el juego remoto desde otro dispositivo. La transmisión llegó al cliente a 57–59 fotogramas por segundo, 3 ms después de la imagen de la ventana. En un emulador de Android 16 en el mismo PC, la aplicación del móvil se emparejó con el enlace, mostró la imagen del panel durante la carrera a 57,8 fotogramas por segundo, 16 ms después de la imagen de la ventana (percentil 95 de 28 ms), con el decodificador del propio Android, reprodujo el sonido, un toque en el móvil abrió una página de los Ajustes en el Android del equipo, y quitar el móvil en el equipo terminó su sesión con un mensaje. Todavía no se ha medido un móvil real por wifi.

![La carrera en la aplicación del móvil, en un emulador de Android](docs/screenshots/remote-phone-game.webp)

## Utilizar los controles de escritorio

| Tarea | Cómo hacerlo |
|---|---|
| Buscar e instalar | Busca en las pestañas de juegos o aplicaciones. Mantén pulsada una tarjeta para cambiarla de categoría. El botón de instalación de la barra lateral acepta un APK y actualiza la biblioteca. |
| Desplazarse por la biblioteca de Android | Sitúa el puntero sobre las tarjetas de **Juegos** o **Aplicaciones** y usa la rueda del ratón o desliza dos dedos en vertical sobre el panel táctil. |
| Navegar | El icono de cuatro cuadrados muestra las aplicaciones. La barra de título incluye **Atrás**, **Inicio** y **Aplicaciones recientes**. Inicio vuelve a los juegos. Haz clic para tocar y arrastra para deslizar. |
| Asignar el teclado o el mando | Abre un juego y pulsa el icono del teclado. Elige **Botón**, haz clic en el punto táctil y pulsa la tecla o el botón físico. Para usar WASD o la palanca izquierda, elige **Control direccional**, haz clic en el centro de la palanca virtual y ajusta su radio. Haz clic derecho en una marca para eliminarla. **Guardar** almacena las coordenadas relativas para ese paquete Android. En Windows, los mandos usan XInput. |
| Ajustar el sonido | Usa los controles de volumen y silencio de la barra lateral. Mantén pulsado un botón de volumen para cambiar varios niveles. Desde la v1.3.0, cada clic muestra también la barra de volumen del propio Android. La rotación también se controla desde esta barra. |
| Usar una cámara web | Elige cámara frontal o trasera del equipo en **Ajustes → Dispositivo → Cámara**. El índice 0 corresponde a la primera cámara. Guarda y reinicia Android para aplicar el cambio. Concede permiso a la aplicación Android cuando lo pida. También hay una cámara frontal simulada. |
| Elegir dónde suena Android | **Ajustes → Audio → Salida de audio** (v0.27.0). **Predeterminada del sistema** viene seleccionada y sigue la salida predeterminada del equipo, también cuando la cambias con Android abierto; con ella el motor arranca exactamente como antes. Elige otro dispositivo para enviar Android allí; después guarda y reinicia Android. En Windows, RustEmuDroid reproduce ese sonido él mismo; en el PC de pruebas un sonido táctil llegó al dispositivo sin más retraso que por la salida del propio motor. Si el dispositivo guardado está desconectado al iniciar Android, Android usa la salida predeterminada del sistema y un aviso en la esquina inferior derecha de la ventana lo indica. En Windows ocurre lo mismo si el dispositivo desaparece con Android abierto, y el sonido vuelve a él cuando reaparece; **Ajustes → Audio** muestra dónde suena la sesión en curso. En la línea de comandos, `audio-outputs` enumera los dispositivos y, en Linux, `boot --audio-output <ID o nombre>` elige uno. [Cómo funciona y sus límites](docs/releases/v0.27.0.md) |
| Pantalla completa y versión | Pulsa **F11**. Acerca el puntero al borde superior o derecho para mostrar los controles. La barra de título y el diálogo **?** indican la versión. |

![Ventana de información con el logotipo y la versión](docs/screenshots/es-es/about.png)

**Apagar Android** cierra la VM y vuelve al panel de sesión. Al cerrar la ventana con **X**, RustEmuDroid muestra el progreso del apagado y cierra la ventana al terminar la VM. Esto también funciona durante el arranque. Si el panel está inactivo, se cierra de inmediato.

![Ventana durante el apagado de Android](docs/screenshots/es-es/shutdown.png)

Después de apagar Android, el panel de sesión permite iniciar de nuevo el mismo perfil con **INICIAR ANDROID**. Muestra la mascota, el nombre del perfil con una línea de estado y etiquetas que resumen el perfil: núcleos, RAM, resolución, frecuencia de actualización y modo de renderizado. Las etiquetas solo muestran lo que dicen los archivos del perfil. Debajo están **Ajustes**, **Conectar con otro equipo** y **Abrir carpeta de capturas**. Tras una sesión en la misma ejecución del cliente, un panel **Última sesión** muestra cuánto tardó Android en estar listo.

![Panel de sesión después de detener Android, con INICIAR ANDROID, las etiquetas del perfil y la última sesión](docs/screenshots/es-es/idle.png)

El cangrejo se mueve durante el arranque y el apagado, en la ventana de información y cuando la búsqueda de la pantalla de inicio queda vacía. La animación se detiene durante la partida.

![Vista previa del cangrejo animado del escritorio](docs/mascot-preview.png)

Pulsa **? → Atajos** en la barra de título para consultar las teclas disponibles, su función y cuándo usarlas.

![Pestaña Atajos de la ayuda](docs/screenshots/es-es/shortcuts.png)

## Capturar una partida

| Acción | Atajo | Archivo |
|---|---|---|
| Tomar una captura | **Ctrl+Mayús+S** | PNG a la resolución de la pantalla de Android |
| Iniciar o detener el vídeo | **Ctrl+Mayús+R** | MP4 H.264 sin sonido con un objetivo de 30 FPS |
| Grabar un momento | **Ctrl+Mayús+J** | Los tres segundos siguientes en JPEG XL animado a 10 FPS |
| Guardar una jugada reciente | **Ctrl+Mayús+H** | Los tres segundos anteriores en JPEG XL animado a 10 FPS, con la repetición instantánea activada |
| Grabar un GIF | Botón GIF de la barra lateral | Los tres segundos siguientes en un GIF en bucle a 10 FPS |

Para guardar un gol o un adelantamiento que acabas de ver, abre el reloj de la barra lateral y activa la repetición instantánea **antes** de jugar. Cuando esté lista, pulsa **Ctrl+Mayús+H** después de la jugada o guárdala desde el menú. La repetición empieza desactivada en cada sesión de Android. Al desactivarla se descarta el fragmento que quedaba en la memoria.

![Menú de repetición instantánea en la aplicación en español](docs/screenshots/es-es/replay.png)

El botón de carpeta abre `captures/` junto a `launcher.json`. Rust guarda los PNG directamente. Para MP4, instala FFmpeg con `libx264`. Para JPEG XL animado, utiliza una compilación con `libjxl_anim`. Si FFmpeg no está en el PATH, configura `RUSTEMUDROID_FFMPEG` con la ruta del ejecutable. Las animaciones caben en 720 × 720 y conservan sus proporciones. Al cerrar la ventana, el cliente espera a que terminen las exportaciones en curso.

## Crear un esquema de controles

Abre el juego y pulsa el icono del teclado de la barra lateral para abrir **Controles del juego**. Elige teclado y ratón o mando para mostrar las indicaciones de ese dispositivo. Ambos siguen funcionando. En este menú también puedes ajustar la opacidad de las indicaciones y cambiar de esquema. En **Sensibilidad del ratón**, X ajusta el movimiento horizontal e Y el vertical al apuntar o usar la vista libre con el ratón. El esquema activo del juego guarda los dos valores. Utiliza 1,00 para recuperar la velocidad original de un eje.

![Menú de controles del juego sobre un juego de carreras](docs/screenshots/es-es/controls.png)

**Usa varios perfiles de controles en un mismo juego.** Pulsa **Gestionar perfiles** en el menú del teclado. Elige **Nuevo perfil** para empezar de cero o **Duplicar** para copiar las posiciones y asignaciones actuales. Ponle un nombre, por ejemplo *Conducción*, y pulsa **Aplicar**. En **Editar controles**, arrastra los controles sobre los botones del juego y pulsa **Guardar**. Para cambiar de perfil durante la partida, selecciónalo en **Perfil del juego** en el menú del teclado. Cada juego recuerda el último perfil que usaste, incluso después de cerrar el emulador. También puedes renombrar, eliminar, importar o exportar un perfil en **Gestionar perfiles**.

![Gestor con dos perfiles de controles para un juego de carreras](docs/screenshots/es-es/profiles.png)

Durante la partida, pulsa **Ctrl+Mayús+P** para activar el siguiente perfil guardado del juego. Después del último vuelves al primero. El nombre aparece en pantalla para confirmar el cambio.

Elige **Editor de controles** en el menú o pulsa **Ctrl+Mayús+A**. Arrastra un control de la paleta a la pantalla del juego y selecciónalo para asignarle una entrada y ajustar sus propiedades. Para el movimiento, suelta una **Cruceta** sobre la palanca virtual del juego. En **Ajustes del control**, asigna **Arriba**, **Abajo**, **Izquierda** y **Derecha** por separado. Haz clic en el centro de la cruceta para seleccionarla y arrastra el tirador de la esquina inferior derecha para adaptar el radio al tamaño de la palanca. El tirador y el panel ajustan el mismo radio. En **Palanca**, elige **Izquierda** o **Derecha** para usarla junto con las teclas de dirección. Elige **Desactivada** para usar solo las direcciones asignadas. Pulsa **Guardar** para aplicar el esquema.

En mapas que se mueven al arrastrar, suelta **Desplazamiento en bordes** en una zona libre del mapa y guarda. Lleva el puntero a un borde de la pantalla del juego para mover la cámara en esa dirección. Ajusta el margen y la velocidad de cada eje en **Ajustes del control**. Aleja el puntero del borde para detener el movimiento.

En juegos que responden a los sensores de movimiento, añade **Inclinar**, asigna una tecla o un botón y elige el eje X, Y o Z y un ángulo de −45° a +45° en **Ajustes del control**. Mantén pulsada la tecla o el botón para inclinar el dispositivo virtual desde su orientación actual. Suelta el control para recuperar la orientación original. El control requiere compatibilidad con los sensores virtuales.

En juegos con movimiento por clic, suelta **Palanca MOBA** sobre la palanca virtual y usa **Situar al héroe** para marcar la posición del personaje en pantalla. Haz clic derecho en el destino para mover la palanca en esa dirección. Ajusta el radio y la velocidad del héroe según el juego. Asigna **Detener movimiento** si quieres interrumpir un desplazamiento. Usa **Habilidad MOBA** para apuntar una habilidad desde su botón en el juego.

Coloca **Vista libre** sobre el control de cámara del juego. Asigna cada dirección o activa **Mirar con el ratón** y mantén pulsada la tecla asignada mientras mueves el ratón. En una aplicación o un mapa que se desplaza al arrastrar, suelta **Desplazamiento** en esa zona y usa la rueda sobre la pantalla del juego. Ajusta la velocidad y la amplitud y elige si este control sustituye otras acciones asignadas a la rueda.

Para conducir con un volante en pantalla, coloca **Girar** en el centro del volante y activa **Volante de un toque**. Ajusta el ángulo inicial del toque, el radio y el ángulo de giro. Con un ángulo de giro positivo, la tecla principal gira en sentido horario y **Giro inverso** gira en sentido antihorario. Cada dirección mantiene un toque hasta que sueltas la tecla. Por defecto, **Girar** usa dos dedos.

La paleta tiene 15 opciones para 14 tipos de control. **Rueda del ratón** ofrece un control **Deslizar** ya configurado para una dirección de la rueda.

![Editor de controles con una cruceta W, A, S, D sobre el menú principal de un juego de carreras](docs/screenshots/es-es/editor.png)

*El idioma del juego se puede cambiar en sus propios ajustes.*

## Compilar desde el código fuente

Instala Rust estable y Cargo. En Windows, instala las herramientas de desarrollo de escritorio C++ de Visual Studio y el SDK de Windows. En Ubuntu 24.04, instala las dependencias nativas:

```sh
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libudev-dev libwayland-dev libxkbcommon-dev libx11-dev libxi-dev libxrandr-dev libxcursor-dev libgl1-mesa-dev
git clone https://github.com/felipemarques/RustEmuDroid.git
cd RustEmuDroid
cargo build --locked --release --features ui
cargo run --locked --release --features ui -- --lang es-es ui
```

En Windows, [Abrir RustEmuDroid.cmd](Abrir%20RustEmuDroid.cmd) compila el cliente y abre o enfoca su ventana. [Abrir RustEmuDroid Multi.cmd](Abrir%20RustEmuDroid%20Multi.cmd) hace lo mismo con el gestor de instancias, y [Abrir RustEmuDroid Remoto.cmd](Abrir%20RustEmuDroid%20Remoto.cmd) con la ventana remota. Para compilar solo la línea de comandos, omite `--features ui`. En Linux, la compilación también genera una pequeña biblioteca en C con `cc` (incluido en `build-essential`), que el cliente carga en el motor con las tarjetas gráficas que la necesitan.

## Línea de comandos y almacenamiento

```sh
cargo run --locked -- --lang es-es doctor
cargo run --locked -- init --image "system-images;android-35;google_apis;x86_64"
cargo run --locked -- boot --headless --check --gpu auto
cargo run --locked -- --lang es-es boot --help
```

Para usar la imagen Android de un emulador compatible instalado en Windows, con un directorio independiente:

```powershell
cargo run --locked -- --state-dir .rustemudroid/emulator init --system-dir "<carpeta del emulador>/system-img"
cargo run --locked --release --features ui -- --state-dir .rustemudroid/emulator ui
```

Usa el mismo `--state-dir` para inicializar, arrancar y abrir la interfaz. El directorio predeterminado es `.rustemudroid/windows/` o `.rustemudroid/linux/`, relativo al directorio de trabajo. `launcher.json` conserva las preferencias. En el perfil activo encontrarás el AVD y `boot-*.log`. El comando `RUSTEMUDROID_FIRST_CONSOLE_PORT` (un puerto par de 5554 a 5584) hace que la búsqueda de puertos empiece más arriba, para sesiones de prueba que deben dejar libres los primeros pares. `boot --check` espera a `sys.boot_completed=1` y detiene esa VM. `--timeout` establece el límite en segundos y `--engine sdk` selecciona el motor del SDK. El cliente elige puertos libres y comprueba la ruta del AVD antes de apagarlo.

En Windows, `boot --vulkan-cache-runtime <carpeta>` inicia el perfil con un motor de caché Vulkan preparado, y `boot --performance-engine <carpeta>` lo inicia con un motor de rendimiento y sus opciones predeterminadas, sin la opción del kernel. No se pueden combinar. El motor de rendimiento escribe `hw.gltransport` en el `config.ini` del perfil y guarda las líneas originales en `rustemudroid-performance.json`, junto a él. El siguiente inicio sin el motor las restaura.

```powershell
.\rustemudroid.exe --state-dir 'D:\Android\MyProfile' boot --gpu host --performance-engine 'D:\Android\PerformanceEngine'
```

En Linux, define `RUSTEMUDROID_AMD_LINUX` antes de abrir el cliente para diagnosticar la gestión de la memoria de vídeo en las tarjetas gráficas que la usan: `off` inicia el motor como antes de la v0.24.1, y `stock`, `full-size` o `all-types` fuerza ese modo de memoria.

Define `RUSTEMUDROID_VIDEO_TRANSPORT` antes de abrir el cliente para elegir cómo recibe la imagen el panel (v0.25.0). `inline` mantiene cada fotograma dentro de su mensaje gRPC, la ruta de la v0.24, en Windows y en Linux. `shared` pide la memoria compartida; es lo que la activa en Linux, donde usa un archivo en `/dev/shm` y nunca se ha ejecutado con un motor real. Sin la variable, Windows usa la memoria compartida y Linux no.

```powershell
$env:RUSTEMUDROID_VIDEO_TRANSPORT = 'inline'; .\rustemudroid.exe --lang es-es ui
```

`audio-outputs` enumera las salidas de audio del equipo, una por línea: el ID, el nombre y, para la predeterminada del sistema, una marca (v0.27.0). En Linux, `boot --audio-output <ID o nombre>` reproduce Android en esa salida del servidor de sonido. Un `--audio-output` que no se puede atender se detiene antes de iniciar nada, con un mensaje y el código de salida 2: ninguna salida tiene ese ID o nombre, no se pudieron enumerar las salidas, se combinó con `--headless`, o se usó en Windows, donde solo la ventana de RustEmuDroid reproduce en otro dispositivo (elígelo en **Ajustes → Audio**).

```sh
./rustemudroid audio-outputs
./rustemudroid boot --audio-output '<ID de la lista>'
```

En Windows, `RUSTEMUDROID_PANEL` sustituye a **Ajustes → Pantalla → Imagen en el panel** para pruebas (v0.26.0): `engine-child` muestra la superficie de imagen del motor y `frames` copia los fotogramas. `RUSTEMUDROID_VIDEO_TRANSPORT` elige entonces cómo viajan los fotogramas copiados.

## Rendimiento y diagnóstico

### Benchmark más reciente

**SuperTuxKart 1.5 con Vulkan sin límite en la RTX 4070 Ti SUPER · 1 de diciembre de 2026 · el cliente v0.38.0 publicado.** En una sesión que alternó los emuladores en la RTX 4070 Ti SUPER, RustEmuDroid marcó más que BlueStacks, Kemu y LDPlayer 14 en esta repetición y en este PC, tanto con un panel de 1600 × 900 como con las ventanas maximizadas, por mediana y por media. La sesión repitió paso a paso la serie del 29 de noviembre de abajo con el cliente nuevo.

| Emulador | Ventana sin maximizar | Ventana maximizada |
|---|---:|---:|
| **RustEmuDroid v0.38.0**, la superficie del motor en el panel | **522,5 FPS** de mediana, 512,2 de media (6 arranques, 12 vueltas) | **530,9 FPS** de mediana, 510,9 de media (6 arranques, 12 vueltas) |
| BlueStacks 5 Pie64 · Android 9 | 444,9 FPS de mediana, 425,5 de media (2 arranques) | 465,9 FPS de mediana, 465,2 de media (2 arranques) |
| Kemu 0.7.1 · Android 16 | 403,6 FPS de mediana, 398,8 de media (2 arranques) | 382,2 FPS de mediana, 378,6 de media (2 arranques) |
| LDPlayer 14 · Android 14 | 334,3 FPS de mediana, 333,8 de media (2 arranques) | 345,6 FPS de mediana, 344,0 de media (2 arranques) |
| RustEmuDroid v0.33.0, el mismo panel | no se ejecutó | 545,9 FPS (1 arranque) |

Todos ejecutaron la repetición integrada Black Forest del juego en calidad alta, con Vulkan y el VSync del juego desactivado (Mailbox, sin límite), a 1600 × 900 en Android (90 Hz; LDPlayer usa 240 Hz). El equipo fue el PC de pruebas con Windows (Ryzen 9 8945HS; GeForce RTX 4070 Ti SUPER, conectada directamente por PCIe y al monitor principal), con el modo de energía Máximo rendimiento de Windows y los dos monitores a 120 Hz (100 Hz el 29 de noviembre). Los FPS proceden del informe de fotogramas del propio juego; la mediana es el valor central de las vueltas y la media, la media de las vueltas. Los emuladores se alternaron en una sola sesión, entre las 9:13 y las 11:04, con dos vueltas medidas por arranque tras una vuelta de calentamiento y sin ninguna otra prueba en marcha; todas las etapas terminaron y ninguna se repitió. Un registro de presentación (PresentMon) se ejecutó en todas las etapas de todos los emuladores. Otros programas usaron 0,45–0,82 núcleos del equipo durante las vueltas muestreadas, salvo entre las 10:29 y las 10:51 aproximadamente, cuando Chrome, el compositor del escritorio y el programa de acceso remoto estaban más ocupados (0,95–1,64), durante las vueltas más lentas de BlueStacks, de RustEmuDroid en los dos tamaños y de Kemu y LDPlayer maximizados; esas vueltas se cuentan. Cada emulador se puso en la RTX 4070 Ti SUPER y se comprobó en ella como antes. En BlueStacks y LDPlayer, eso se hizo poniendo la preferencia de gráficos de Windows de cada aplicación en "Dejar que Windows decida" durante la sesión y restaurándola después; los valores restaurados coincidieron con un registro tomado antes.

A 1600 × 900, RustEmuDroid marcó, por mediana, un 17,4 % más que BlueStacks, un 29,5 % más que Kemu y un 56,3 % más que LDPlayer 14 (por media, un 20,4 %, un 28,4 % y un 53,5 %). Maximizado, marcó, por mediana, un 14,0 % más que BlueStacks, un 38,9 % más que Kemu y un 53,6 % más que LDPlayer 14 (por media, un 9,8 %, un 34,9 % y un 48,5 %). BlueStacks maximizado marcó más que el 29 de noviembre (465,2 frente a 405,7) y fue la condición más estable de la sesión; cuatro vueltas de RustEmuDroid, tres de ellas en el tramo más ocupado, quedaron por debajo de su vuelta más rápida (466,9). En todos los arranques de la v0.38.0, el 98,8–99,2 % de las presentaciones del motor llegaron a la pantalla por volteo independiente en un plano de la tarjeta; todas las presentaciones de los demás emuladores se compusieron. Frente a la repetición solo con el cliente del 30 de noviembre (565,3 y 530,1, medias), la v0.38.0 marcó un 9,4 % y un 3,6 % menos, y el único arranque de la v0.33.0 de esta sesión marcó 545,9 maximizado, lo que un solo arranque no basta para establecer como diferencia. **Los límites:** un juego y una repetición en un solo PC, con dos arranques por condición para los demás emuladores.

La ventana Rust era el ejecutable publicado de la v0.38.0 (SHA-256 `ce176e2c…c007`), iniciado por un guion de laboratorio en un perfil Android 17 Google Play desechable, con el entorno del motor definido y los controladores gráficos de Android corregidos activados, como hace el cliente por defecto. El motor de rendimiento se compila a partir del kit de fuentes publicado y no forma parte de la descarga; el motor predeterminado no se midió. BlueStacks ejecutó la variante depurable del paquete del juego, y los demás el mismo paquete base. [Registro completo, en inglés: valores por vuelta con su hora, modos de presentación, la tarjeta de cada emulador, tamaños de ventana, carga del equipo, identidades y la comprobación de los ajustes](benchmarks/stk-1.5/windows-rtx4070-v0380-peers.md)

### Benchmark anterior

**SuperTuxKart 1.5 con Vulkan sin límite en la RTX 4070 Ti SUPER · 29 de noviembre de 2026 · el cliente v0.29.0 publicado.** En una sesión que alternó los emuladores en la RTX 4070 Ti SUPER, RustEmuDroid marcó más que BlueStacks, Kemu y LDPlayer 14 en esta repetición y en este PC, tanto con un panel de 1600 × 900 como con las ventanas maximizadas. La imagen del panel llegó a la pantalla por un plano de la tarjeta gráfica en lugar de pasar por el compositor de Windows, que es el cambio de la v0.29.0.

| Emulador | Ventana sin maximizar | Ventana maximizada |
|---|---:|---:|
| **RustEmuDroid v0.29.0**, la superficie del motor en el panel | **514,7 FPS** (5 arranques, 10 vueltas) | **503,1 FPS** (6 arranques, 12 vueltas) |
| BlueStacks 5 Pie64 · Android 9 | 385,9 FPS (2 arranques) | 405,7 FPS (2 arranques) |
| Kemu 0.7.1 · Android 16 | 413,6 FPS (2 arranques) | 388,5 FPS (2 arranques) |
| LDPlayer 14 · Android 14 | 307,5 FPS (2 arranques) | 311,4 FPS (2 arranques) |
| RustEmuDroid v0.27.3, el mismo panel | no se ejecutó | 385,7 FPS (1 arranque) |

Todos ejecutaron la repetición integrada Black Forest del juego en calidad alta, con Vulkan y el VSync del juego desactivado (Mailbox, sin límite), a 1600 × 900 en Android (90 Hz; LDPlayer usa 240 Hz). El equipo fue el PC de pruebas con Windows (Ryzen 9 8945HS; GeForce RTX 4070 Ti SUPER, conectada directamente por PCIe y al monitor principal), con el modo de energía Máximo rendimiento de Windows. Los FPS proceden del informe de fotogramas del propio juego. Los emuladores se alternaron en una sola sesión, entre las 12:07 y las 14:09, con dos vueltas medidas por arranque tras una vuelta de calentamiento y sin ninguna otra prueba en marcha. Un registro de presentación (PresentMon) se ejecutó en todas las etapas de todos los emuladores. Otros programas usaron 0,60–1,36 núcleos del equipo durante las vueltas muestreadas, salvo en una vuelta de RustEmuDroid, con 2,47 mientras se ejecutaba el antivirus de Windows. Cada emulador se puso en la RTX 4070 Ti SUPER y se comprobó en ella como en la serie anterior. En BlueStacks y LDPlayer, eso se hizo poniendo la preferencia de gráficos de Windows de cada aplicación en "Dejar que Windows decida" durante la sesión y restaurándola después. Windows mantuvo los dos monitores como activos todo el tiempo; pueden haber estado desenchufados, algo que la sesión no podía ver.

A 1600 × 900, RustEmuDroid marcó un 24,5 % más que Kemu, un 33,4 % más que BlueStacks y un 67,4 % más que LDPlayer 14. Su vuelta más lenta (484,1) quedó por encima de la vuelta más rápida de cualquier otro emulador (436,8). Maximizado, marcó un 24,0 % más que BlueStacks, un 29,5 % más que Kemu y un 61,6 % más que LDPlayer 14, y un 30,5 % más que el único arranque de la v0.27.3 en la misma sesión. En todos los arranques de la v0.29.0, el 98,7–99,0 % de las presentaciones del motor llegaron a la pantalla por volteo independiente en un plano de la tarjeta; en el arranque de la v0.27.3, todas se compusieron. Frente a la noche anterior en esta tarjeta, el cliente pasó de 384,6 a 514,7 a 1600 × 900 y de 370,4 a 503,1 maximizado. Los demás emuladores marcaron casi lo mismo que entonces, o más. **Los límites:** un juego y una repetición en un solo PC, con dos arranques por condición para los demás emuladores.

La ventana Rust era el ejecutable publicado de la v0.29.0 (SHA-256 `75ccfa98…6a8c`), iniciado por un guion de laboratorio en un perfil Android 17 Google Play desechable, con el entorno del motor definido. El motor de rendimiento se compila a partir del kit de fuentes publicado y no forma parte de la descarga; el motor predeterminado no se midió. Dos arranques del cliente a 1600 × 900 no terminaron de iniciarse. La repetición del segundo se detuvo en la primera vuelta medida cuando el juego falló en su propio renderizador Vulkan, así que esa condición tiene cinco arranques en lugar de seis. BlueStacks ejecutó la variante depurable del paquete del juego, y los demás el mismo paquete base. Las cuatro etapas de BlueStacks completaron sus vueltas y después terminaron con código de salida 1 al cerrar el reproductor, como en las series anteriores. [Registro completo, en inglés: valores por vuelta, modos de presentación, la tarjeta de cada emulador, tamaños de ventana, carga del equipo, identidades y qué falló](benchmarks/stk-1.5/windows-rtx4070-v0290-peers.md)

**Repetición con el cliente v0.33.0 publicado · 30 de noviembre de 2026.** La misma repetición en la misma tarjeta, solo con RustEmuDroid (tres arranques por condición, 14:52–15:19): **565,3 FPS** con el panel de 1600 × 900 y **530,1 FPS** maximizado, un 9,8% y un 5,4% más que la v0.29.0 en la serie de arriba (514,7 y 503,1). El 98,7–98,9% de las presentaciones del motor siguió llegando a la pantalla por flip independiente. Ningún otro emulador se ejecutó en esta sesión, los monitores iban a 120 Hz en lugar de 100 Hz y los controladores gráficos de Android corregidos estaban activados (la serie de la v0.29.0 se ejecutó sin ellos), así que la mejora no se atribuye a un solo cambio y la comparación con los demás emuladores de arriba no cambia. [Registro, en inglés](benchmarks/stk-1.5/windows-rtx4070-v0330-client.md)

### Mediciones anteriores

Las cifras siguientes se midieron en versiones anteriores y se conservan aquí como historial. Cuando el informe indica la versión del cliente, aparece en el texto. [Evolución del rendimiento desde el primer prototipo, en inglés](docs/performance-history.md)

**28 de noviembre de 2026, por la noche · SuperTuxKart 1.5 con Vulkan sin límite en la RTX 4070 Ti SUPER · el cliente v0.27.3 publicado.** RustEmuDroid marcó 384,6 FPS con un panel de 1600 × 900 y 370,4 FPS maximizado, frente a 390,9 y 390,1 de BlueStacks, 377,5 y 370,3 de Kemu y 306,8 y 311,0 de LDPlayer 14: a la par de BlueStacks a 1600 × 900 y por detrás de él maximizado. [Registro completo, en inglés: valores por vuelta, la tarjeta de cada emulador, tamaños de ventana, carga del equipo, identidades y qué falló](benchmarks/stk-1.5/windows-rtx4070-child-window-panel-peers.md)

**28 de noviembre de 2026, por la mañana · SuperTuxKart 1.5 con Vulkan sin límite en la RTX 5070 Ti · la versión candidata de la v0.26.0.** RustEmuDroid marcó 443,7 FPS con un panel de 1600 × 900 y 432,1 FPS maximizado, frente a 364,9 y 330,0 de BlueStacks, 331,1 de Kemu y 302,1 de LDPlayer 14, con un arranque por condición para BlueStacks y Kemu. [Registro completo, en inglés: valores por vuelta, tamaños de ventana, carga del equipo, identidades y qué falló](benchmarks/stk-1.5/windows-rtx-child-window-panel-peers.md)

**27 de noviembre de 2026 · SuperTuxKart 1.5 con Vulkan sin límite en la RTX 5070 Ti · una compilación del cliente v0.25.0 hecha antes de la versión, no el ejecutable publicado.** Una sesión comparó la ruta del panel por memoria compartida con la ruta de la v0.24 y con BlueStacks. No estableció una ventaja sobre BlueStacks.

| Brazo | FPS del juego | Vueltas |
|---|---:|---:|
| BlueStacks 5 Pie64 | 361,0 | 6 |
| RustEmuDroid, panel por memoria compartida, panel de 800 × 450 | 397,6 | 4 |
| RustEmuDroid, panel por memoria compartida, panel predeterminado de 1040 × 585 | 401,0 | 4 |
| RustEmuDroid, fotogramas dentro de los mensajes (la ruta de la v0.24), panel de 800 × 450 | 372,4 | 4 |

La carga, el PC y el modo de energía eran los de arriba, con los brazos alternados entre las 10:23 y las 11:07, otros programas usando 0,74–1,09 núcleos del equipo durante las vueltas medidas y **Ajustar el vídeo al tamaño de la ventana** activado. BlueStacks marcó 361,0 allí frente a 419,3 el 26 de noviembre, alrededor de un 14 % menos, sin causa conocida, por eso aquella sesión no estableció una ventaja. La ventana Rust era una compilación del commit `a7efd99`, los dos primeros commits de la función en la v0.25.0 sobre el código de la v0.24.0, iniciada por un guion de laboratorio; no se midieron Kemu ni el motor predeterminado. [Registro completo, en inglés: valores por vuelta, carga del equipo, identidades y qué falló](benchmarks/stk-1.5/windows-rtx-mailbox-shared-memory-panel-bluestacks.md)

**26 de noviembre de 2026 · SuperTuxKart 1.5 con Vulkan sin límite en la RTX 5070 Ti · cliente RustEmuDroid v0.22.0.** En la serie alternada de ese día, BlueStacks quedó por delante en los dos modos de energía de Windows.

| Modo de energía de Windows | RustEmuDroid, motor de rendimiento | BlueStacks 5 Pie64 | Ventaja de BlueStacks |
|---|---:|---:|---:|
| Equilibrado | 392,9 FPS (2 vueltas) | **402,5 FPS** (4 vueltas) | 2,4 % |
| Máximo rendimiento | 393,6 FPS (8 vueltas) | **419,3 FPS** (4 vueltas) | 6,5 % |

Los dos ejecutaron la repetición integrada Black Forest del juego en calidad alta, con Vulkan y el VSync del juego desactivado (Mailbox, sin límite), a 1600 × 900 y 90 Hz en Android, en el PC de pruebas con Windows (Ryzen 9 8945HS, GeForce RTX 5070 Ti). Los FPS proceden del informe de fotogramas del propio juego. Los dos emuladores se alternaron en una sola sesión, entre las 16:06 y las 16:47, con otros programas usando 0,54–0,68 núcleos del equipo durante las vueltas de RustEmuDroid. RustEmuDroid ejecutó la imagen oficial Android 17 Google Play en el motor de rendimiento compilado aparte, con los ajustes de las seis opciones, incluida **Reducir las protecciones del kernel de Android**, y con el controlador de interrupciones emulado por Windows, en un panel de 800 × 450. BlueStacks ejecutó Android 9 en su propio reproductor.

La ventana Rust era el cliente **v0.22.0**, y un operador de pruebas aplicó los ajustes del motor alrededor de él. Es una comparación histórica con un cliente antiguo. Las versiones v0.23.0 y v0.24.0 añadieron la forma propia del cliente de aplicar esos ajustes, y la v0.24.1 solo cambió el comportamiento en Linux; ninguna de ellas se midió aquí. El motor de rendimiento se compila a partir del kit de fuentes publicado y no forma parte de la descarga. El motor predeterminado y Kemu no se midieron en esta serie. El valor de RustEmuDroid en Equilibrado procede de un solo arranque, porque una ejecución se rechazó al empezar y un segundo arranque se perdió cuando adb no respondió a tiempo. [Registro completo, en inglés: valores por vuelta, identidades y qué falló](benchmarks/stk-1.5/windows-rtx-mailbox-hypervisor-apic-bluestacks.md)

Las pruebas en Windows comparan las transiciones de menú y el campo de entrenamiento de PUBG, además de la repetición de SuperTuxKart, en las GPU dedicada e integrada. Cada resultado indica la escena, el contador de fotogramas y los ajustes gráficos. [Tabla comparativa de FPS](docs/game-testing.md#fps-comparisons-on-the-windows-test-pc)

Para comparar PUBG en tu PC, mide la misma escena en RustEmuDroid y BlueStacks. La herramienta indica cuántos fotogramas nuevos presentó Android por segundo y cuánto duró la pausa más larga entre ellos. [Comandos y método de medición, en inglés](docs/game-testing.md#record-a-game-scene-on-your-own-pc)

El [benchmark de la Radeon 780M, en inglés](benchmarks/stk-1.5/radeon-780m/README.md), compara la gráfica integrada en RustEmuDroid, Kemu y BlueStacks. Incluye las mediciones de cada carrera y la verificación de la GPU del equipo.

Para comparar las tarjetas gráficas en Windows, abre **FPS WW2 URP → Start Game → Level 1**. Elige una fuente en **Ajustes → Pantalla → Contador de FPS** para ver el contador del juego. Para probar otra escena con Vulkan, abre **andar → Continue → Begin → Skip** y mira hacia la verja bajo la lluvia. Medimos las dos escenas en la Radeon 780M y la RTX 5070 Ti. [Resultados de FPS WW2 URP](docs/game-testing.md#radeon-780m-vulkan-compatibility) · [Resultados y descarga de ANDAR](docs/game-testing.md#andar) · [Todas las pruebas, en inglés](docs/game-testing.md)

**PUBG y SuperTuxKart en Windows, v0.18.0 y v0.21.1.** A 1600 × 900 con la RTX 5070 Ti, el recorrido entre el vestíbulo y el inventario de PUBG en Balanced/High registró una media de 25,20 FPS en RustEmuDroid 0.18.0 y 29,58 en BlueStacks Pie64, medidos en Android. Al cerrar el inventario por primera vez, la pausa fue de 1,60–1,68 s en Android 17 y de 0,17 s en Pie64. A 90 Hz en la RTX, la misma versión x86-64 de SuperTuxKart registró 85,62 FPS en RustEmuDroid 0.21.1, 90,02 en Kemu 0.7.1 y 89,99 en BlueStacks. Se hicieron dos carreras por emulador en calidad alta con Vulkan FIFO. En la Radeon 780M integrada, en una serie anterior cuyo informe no indica la versión del cliente, SuperTuxKart en calidad alta, con un límite de 60 FPS, registró 59,71 FPS en el perfil Android 17 con Vulkan, 59,87 en Kemu y 59,99 en BlueStacks. Los dos últimos usaron OpenGL ES. [Tiempos por fotograma de PUBG](docs/game-testing.md#pubg-inventory-retest-with-rustemudroid-v0180) · [Ajustes y resultados de SuperTuxKart](benchmarks/stk-1.5/radeon-780m/README.md) · [Carreras a 90 Hz con la v0.21.1](benchmarks/stk-1.5/windows-current-three-players.md)

### Diagnóstico

- **FPS.** En **Ajustes → Pantalla → Contador de FPS**, elige **Panel Rust** para contar los fotogramas procesados por el panel o **Superficie del juego** para contar los fotogramas que Android presenta para el juego en primer plano; **Desactivado** oculta el contador. Pulsa **Guardar** para aplicar el cambio al instante. Un guion indica que la medición está comenzando o que Android no ha identificado la superficie del juego. Una escena estática puede marcar cero. En Windows, mientras el panel muestra la superficie del propio motor (v0.26.0), no procesa fotogramas; por eso **Panel Rust** también muestra el recuento de Android. El contador interno de cada juego mide su propia tasa de renderizado.
- **Pantalla en negro o gráficos lentos.** Ejecuta `doctor`, comprueba el adaptador Vulkan y prueba el modo de GPU del equipo o automático. En Linux, la opción **Automática** termina por ahora en el renderizador por software del emulador; elige **GPU del equipo** para usar la tarjeta gráfica. El modo por software (Software/SwiftShader) permite aislar fallos del controlador. En Linux, el motor del SDK usa una ruta de compatibilidad GLES con la imagen de un emulador compatible ya instalado.
- **Un juego dice «This device only supports OpenGL ES 2/3 … only supports ES 3.1+» o «only supports OpenGL ES 2».** Su motor no conseguía un contexto OpenGL ES del controlador propio de Android. Desde la v0.33.0 el controlador EGL corregido de Android se lo da (consulta las entradas siguientes). Desde la v0.32.0 el cliente asigna por sí solo ANGLE a ese juego cuando su APK incluye `libUE4.so` y lo vuelve a abrir; para un juego que no detecta, añade una entrada con `"gles_driver": "angle"` a `game-profiles.json`, junto a `launcher.json`, y reinicia Android. [Perfiles de juegos](#perfiles-de-juegos) · [Notas de la v0.32.0, en inglés](docs/releases/v0.32.0.md)
- **«Configuración ilegible» al abrir, o un Android distinto del habitual.** Desde la v0.31.1, un `launcher.json` que no se puede leer detiene el inicio: la ventana indica el archivo y la línea y la columna del error, y Android espera. Una causa habitual es una ruta de Windows escrita con barras invertidas simples: escribe cada barra invertida dos veces (`C:\\Users\\...`) o usa barras normales y elige **Ya lo he corregido, reintentar**. **Empezar con la configuración predeterminada** guarda el archivo antiguo como `launcher.json.bad-<fecha>` a su lado. La línea de comandos (`doctor`, `init`, `boot`) rechaza esa carpeta de datos con la misma explicación. Hasta la v0.31.0 un archivo así se sustituía por la configuración predeterminada sin aviso y, en un PC con un emulador compatible instalado en la ubicación predeterminada, el cliente podía crear un perfil nuevo con la imagen de ese emulador e iniciarlo, sin Google Play. Desde la v0.31.1 ese emulador solo se usa cuando lo eliges, y la salida del panel indica su motor en cada inicio. [Notas de la v0.31.1](docs/releases/v0.31.1.md)
- **La imagen del panel se ve mal: rasgada, o con dos fotogramas mezclados.** Cuando el panel en Windows copia los fotogramas (**Copiar siempre los fotogramas**, motor de un emulador compatible ya instalado o tras volver a la ruta anterior), desde la v0.25.0 copia cada fotograma de una memoria compartida con el motor, y el motor no sincroniza sus escrituras con quien lee; por eso un fotograma puede aparecer rasgado de vez en cuando hasta que el siguiente lo sustituye. **Ajustes → Sistema → Salida del iniciador**, y los **Detalles técnicos** de la pantalla de sesión, indican la ruta en uso: `Vídeo del panel: memoria compartida con el motor.`, o `Vídeo del panel: fotogramas dentro del canal de control; no se usó la memoria compartida porque …` con el motivo. El cliente vuelve por sí solo a los fotogramas dentro de los mensajes cuando el motor rechaza la región de memoria, no escribe en ella, no muestra imagen a través de ella o falla una lectura. La ruta nueva solo se ha verificado con el motor de rendimiento compilado aparte. Para descartarla, cierra el cliente, define `RUSTEMUDROID_VIDEO_TRANSPORT=inline` y ábrelo de nuevo; la línea indicará entonces que la variable desactivó la memoria compartida. En Linux la memoria compartida está desactivada salvo que se defina `RUSTEMUDROID_VIDEO_TRANSPORT=shared`, y allí nunca se ha ejecutado con un motor real. [La variable](#línea-de-comandos-y-almacenamiento) · [Cómo funciona y cuáles son sus límites, en inglés](docs/releases/v0.25.0.md)
- **El panel copia los fotogramas aunque esté elegida la opción Automática, o la imagen del motor se ve mal.** Desde la v0.26.0, **Ajustes → Sistema → Salida del iniciador** y los **Detalles técnicos** indican la ruta del panel: `Panel: la superficie de imagen del motor, dentro de la ventana del cliente; …`, o `Panel: fotogramas copiados del motor; no se usó la superficie del motor porque …` con el motivo: la superficie no apareció en 30 segundos, dejó de poder usarse, Windows rechazó una llamada, su imagen se quedó quieta mientras la de Android cambiaba o, desde la v0.27.1, su área se quedó de un solo color mientras Android mostraba una imagen (en ambos casos, nuevo intento 60 segundos después, tres veces como máximo), o la ventana del motor dejó de responder durante 3 segundos. La comprobación solo juzga la imagen mientras el panel está en un monitor y nada lo cubre. Hasta la v0.27.1 la superficie se quedaba negra en el panel en un equipo cuya tarjeta gráfica que dibuja la imagen del motor no tiene monitor propio; desde la v0.27.2 el panel solo cambia el tamaño de la superficie dentro de la ventana del motor, lo que mantiene la imagen, y el panel queda negro durante un segundo aproximadamente en cada cambio de tamaño ([notas de la v0.27.2, en inglés](docs/releases/v0.27.2.md)). En un equipo con dos tarjetas gráficas, hasta la v0.28.0 la imagen del motor podía copiarse de una tarjeta a la otra y Windows la componía en cada fotograma, lo que costaba fotogramas por segundo; desde la v0.29.0 la ventana del motor espera junto al monitor que muestra el cliente, así que Windows puede mostrar la imagen en la pantalla sin componerla, y el panel se redimensiona una vez más cuando el cliente pasa a otro monitor ([notas de la v0.29.0, en inglés](docs/releases/v0.29.0.md)). Si el panel aún se queda negro unos segundos cada minuto antes de volver a copiar los fotogramas, la superficie del motor no muestra nada en ese equipo: elige **Copiar siempre los fotogramas** ([notas de la v0.27.1, en inglés](docs/releases/v0.27.1.md)). Una ventana pequeña del motor aparece durante unos 0,2 segundos al arrancar; es un fallo conocido que necesita un cambio en el motor. Con la pantalla escalada al 150 % esta ruta solo se comprobó en parte. Con un mando conectado, el cliente se redibuja 60 veces por segundo, lo que cuesta FPS al juego mientras se muestran los marcadores de los controles. Para descartar esta ruta, elige **Ajustes → Pantalla → Imagen en el panel → Copiar siempre los fotogramas** y guarda; Android se reinicia con la ruta de la v0.25.0. [Cómo funciona y cuáles son sus límites, en inglés](docs/releases/v0.26.0.md)
- **Probar la gráfica integrada en un PC Windows con dos GPU.** Elige la integrada en **Ajustes → Gráficos → Tarjeta gráfica Vulkan**. El compositor de pantalla de Android puede seguir usando la otra GPU para OpenGL. Para usar la integrada en ambos casos, localiza el `qemu-system-x86_64.exe` en ejecución en el Administrador de tareas, añade ese ejecutable en **Configuración → Sistema → Pantalla → Gráficos** de Windows y selecciona la opción con el nombre de la GPU integrada. Reinicia Android. La preferencia de Windows también se aplica a otras instancias que usen el mismo ejecutable. [Cómo verificamos ambos renderizadores](docs/game-testing.md#inventory-on-the-radeon-780m)
- **Fallos de asignación de memoria Vulkan en algunas GPU integradas.** En Windows, selecciona el perfil **Android 17 Google Play**, elige **GPU del equipo** o **Automática** y selecciona explícitamente la GPU integrada en **Ajustes → Gráficos → Tarjeta gráfica Vulkan**. Activa **Memoria Vulkan compartida (gráficos integrados)** en **Ajustes → Gráficos → Memoria Vulkan** (la opción indica el nombre de la GPU para la que se hizo), guarda y reinicia Android. Esta opción experimental está desactivada de forma predeterminada, se aplica por perfil y se verificó con Android Emulator SDK 37.3.10.
- **Los juegos se cierran o congelan Android en Linux con algunas tarjetas gráficas.** Elige **GPU del equipo**: en Linux, la opción **Automática** puede terminar en el renderizador por software del emulador: hasta la v1.2.0 siempre terminaba así, porque el cliente iniciaba el motor con `-no-window`, y en la v1.2.1 todavía terminó así en WSL. Desde la v0.24.1 el cliente prepara una protección de la memoria de vídeo para el motor y, con la GPU del equipo, muestra a Android toda la memoria de vídeo de la tarjeta, en lugar de la ventana pequeña que alcanza el procesador. Los **Detalles técnicos** muestran una línea sobre la tarjeta gráfica en Linux. Si aun así el controlador pierde el dispositivo, el fallo aparece ahora como `El controlador gráfico ha perdido el dispositivo y el motor se ha cerrado (…)`, con la ruta del registro. Si Android se detiene con un mensaje sobre la virtualización del procesador y la memoria gráfica, activar **Above 4G Decoding** y **Resizable BAR** en el firmware o usar Linux 6.13 o posterior debería evitarlo; ninguna de las dos opciones se ha medido. `doctor` muestra el mismo consejo cuando corresponde. Todo esto se midió en un solo PC, con una tarjeta gráfica dedicada y Linux 6.8. [Mediciones y límites, en inglés](docs/linux-runtime.md#amd-graphics-on-bare-metal-linux)
- **`El motor se cerró (exit code: 0xc0000094)` al abrir un juego.** El motor se ha detenido en una división por cero dentro del controlador de la tarjeta gráfica. Ocurre con algunos juegos que usan un formato de textura comprimida que la tarjeta gráfica no admite, en las dos rutas del panel, así que **Copiar siempre los fotogramas** y los demás ajustes no lo evitan. Desde la v0.26.1 el fallo lo explica en los tres idiomas e indica la app que estaba abierta. Desde la v0.27.3 el cliente evita el caso conocido con el motor predeterminado (siguiente entrada); en los demás, vuelve a iniciar Android y deja ese juego cerrado. [Notas de la versión](docs/releases/v0.26.1.md)
- **Un juego Vulkan cierra el motor unos 20 segundos después de iniciarse.** Hasta la v0.27.2, en Windows, algunos juegos Vulkan cerraban el motor entre 20 y 26 segundos después de abrirse, con una división por cero dentro del controlador de la tarjeta gráfica (el fallo anterior), o se detenían por sí solos y volvían a la pantalla de inicio. Desde la v0.27.3 el cliente coloca una pequeña capa de compatibilidad entre el motor y el cargador de Vulkan, con el motor predeterminado y los motores compilados a partir de él, que atiende las dos peticiones que lo causaban; el registro del motor muestra una línea que empieza por `vulkan guard:` cuando actúa, y los **Detalles técnicos** indican el motivo si no se pudo instalar la capa. Para iniciar el motor sin ella, define `RUSTEMUDROID_VULKAN_GUARD=0` en el entorno del cliente. [Notas de la v0.27.3, en inglés](docs/releases/v0.27.3.md)
- **Un juego Vulkan cierra el motor al empezar la partida, un juego OpenGL ES solo muestra sus menús sobre una escena negra, o un juego se detiene al iniciar porque no recibe un contexto OpenGL ES, o el suelo de un juego con el controlador OpenGL ES del propio Android se ve negro.** Lo causan cuatro fallos de los propios controladores gráficos de la imagen de Android 17: su controlador Vulkan pasa al motor un valor indefinido de algunas actualizaciones de descriptores, y el motor se cierra; su codificador OpenGL ES rechaza los destinos de color de media precisión en OpenGL ES 2 y descarta todo lo que se dibuja en ellos; corregido desde la v0.33.0, su controlador EGL rechaza `EGL_CONTEXT_FLAGS_KHR` igual a 0, que pasan los juegos de un motor muy usado ([notas de la v0.33.0, en inglés](docs/releases/v0.33.0.md)); y, corregido desde la v0.38.0, su biblioteca de entrada de OpenGL ES envía al host sin decodificar las texturas ASTC guardadas en arrays 2D, y una tarjeta gráfica sin ASTC las dibuja en negro ([notas de la v0.38.0, en inglés](docs/releases/v0.38.0.md)). Desde la v0.31.0 el cliente inicia Android con una copia corregida de ambos controladores cuando el perfil usa la imagen Android 17 x86_64 de la build CE2A.260420.051.A2: escribe, en la carpeta del dispositivo virtual del perfil una copia del disco vendor de la imagen con las bibliotecas sustituidas (cuatro desde la v0.38.0) (`vendor-qemu.img`, unos 74 MB) y, en la carpeta `guest-drivers` del perfil, una copia sin comprimir de su ramdisk de primera etapa que monta `/vendor` desde ese disco (unos 3,4 MB). La partición del sistema, sus datos de verificación y las propiedades de la build no cambian; las demás imágenes y los motores de otros emuladores instalados tampoco. Los **Detalles técnicos** muestran `Controladores gráficos de Android: versión corregida de Vulkan y OpenGL ES` con la imagen, o por qué se usan los de la imagen. Para volver a ellos, desmarca **Ajustes → Gráficos → Controladores de Android → Controladores gráficos de Android corregidos** en el perfil, o define `RUSTEMUDROID_GUEST_DRIVERS=0` en el entorno del cliente. Las bibliotecas se compilan a partir de las fuentes de los controladores con `native/android/guest-drivers/build-guest-drivers.sh`, que también registra sus licencias. [Mediciones, en inglés](docs/game-testing.md#corrected-android-graphics-drivers) · [Compilación, en inglés](native/android/guest-drivers/README.md)
- **Sin sonido, o el sonido suena en otro dispositivo.** Con **Predeterminada del sistema** el propio motor reproduce en la salida predeterminada del equipo. Con otro dispositivo elegido, en Windows reproduce el sonido la ventana de RustEmuDroid: **Ajustes → Audio** muestra dónde suena la sesión en curso y por qué, y **Ajustes → Sistema → Salida del iniciador** enumera cada cambio (`El sonido de Android ha pasado a la salida predeterminada del sistema.`, `El sonido de Android ha vuelto a …`, `El sonido de Android no se está reproduciendo. …` con el motivo). Un dispositivo que se desconecta o se desactiva con Android abierto se sustituye por la salida predeterminada, y el sonido vuelve a él pocos segundos después de que reaparezca. Para descartar el reproductor de la ventana, elige **Predeterminada del sistema**, guarda y reinicia Android: el motor vuelve a reproducir su propio sonido como antes de la v0.27.0. [Cómo funciona y sus límites](docs/releases/v0.27.0.md) Desde la v1.2.1, en Linux el panel inicia el motor con una ventana oculta, que reproduce sonido; hasta la v1.2.0 usaba el motor sin ventana, que no tiene sonido. La ventana oculta necesita un servidor X (`DISPLAY`, que la mayoría de las sesiones Wayland también ofrece) y las bibliotecas del sistema que usa la ventana del motor, como `libxkbfile.so.1`, `libSM.so.6`, `libICE.so.6` y la `libpulse.so.0` del servidor de sonido. Si falta alguna, Android se abre igualmente, sin sonido, y un aviso en la esquina inferior derecha de la ventana enumera las bibliotecas que hay que instalar (en Ubuntu: `sudo apt install libxkbfile1 libsm6 libice6 libpulse0`); después, reinicia Android. [Notas de la v1.2.1, en inglés](docs/releases/v1.2.1.md)
- **Varios dispositivos ADB.** Usa `adb devices -l` y dirige cada comando al dispositivo correcto con `adb -s <serial>`. La salida del iniciador indica el identificador de la sesión.
- **Un gran juego de disparos en línea se cierra al iniciar en Android 17 Google Play.** Desde la v0.2.1, el lanzador selecciona el controlador ANGLE integrado para ese juego en esta imagen x86-64 con Vulkan y renderizado automático o mediante la GPU del equipo. Se respeta una preferencia previa para el juego. En Linux, desde la v0.13.3 el lanzador omite la selección automática de ANGLE cuando el registro confirma que Vulkan seleccionó un dispositivo de CPU. En la GPU dedicada del PC de pruebas, esto solucionó el fallo del controlador EGL al presentar un fotograma. [Selección de controlador por aplicación en Android](https://developer.android.com/games/develop/vulkan/overview)
- **El mismo juego de disparos se queda en los logotipos iniciales en la imagen Android 16 de un emulador compatible.** Abre **Ajustes → Juegos → Juegos ARM**, activa **Traducción ARM ligera para juegos ARM** y guarda el cambio. La opción solo aparece con la imagen Android 16 de ese emulador en el perfil Original. Si Android está en marcha, selecciona **Guardar y reiniciar Android**. En el perfil Original de RustEmuDroid, la compilación 21718 mostró el aviso de actualización a los 56 segundos y después la pantalla de bienvenida. En un perfil nuevo del propio reproductor de ese emulador, la misma compilación se cerró antes de llegar al vestíbulo con ambos modos de traducción. El ajuste se aplica a todas las aplicaciones ARM durante ese arranque. [Prueba en el perfil Original](docs/game-testing.md#pubg-startup-on-kemu-android-16) · [Prueba en el reproductor del emulador](benchmarks/pubg-mobile/windows-kemu-qt-21718.md)
- **Faltan juegos después de cambiar de perfil.** Vuelve al perfil donde se instalaron. Una copia recién clonada del repositorio no contiene juegos instalados ni cuentas.

## Arquitectura y verificación

| Componente | Función |
|---|---|
| [Cliente de escritorio](src/ui.rs) | Rust con eframe/egui y Glow. Gestiona la ventana nativa, los controles, los ajustes y la pantalla de apagado. |
| [Prototipo con GPUI](experiments/README.md) | Una ventana independiente de Rust muestra Android en directo. Al reproducir la misma grabación del kart con ambos visores publicados en la GPU integrada del PC de pruebas, Windows registró 71,18 presentaciones/s con GPUI y 82,50 con Glow, el renderizador actual. [Mediciones](experiments/results/windows-viewers-stk-presentmon.md#published-gpui-lab-v011) · [Ver la interfaz](experiments/screenshots/gpui-es-ES.png) |
| [Ciclo de vida de la VM](src/android.rs) | Descubre el SDK y las imágenes, crea los AVD, inicia el motor elegido y espera a que termine. En Windows también comprueba e inicia el motor de caché o de rendimiento elegido para el perfil. En Linux prepara la protección de la memoria de vídeo para las tarjetas gráficas que la necesitan y lee el registro del motor para detectar la pérdida del dispositivo gráfico o una VM congelada. |
| [Protección de la memoria de vídeo](native/linux/userptr_guard.c) | Pequeña biblioteca en C para Linux, compilada con el cliente y cargada en el motor cuando la tarjeta gráfica del equipo la necesita. |
| [Vídeo y entrada](src/display.rs) | Se suscribe a `EmulatorController.streamScreenshot` mediante gRPC local autenticado, conserva el fotograma RGBA pendiente más reciente y reenvía los eventos táctiles y de teclado. En Windows, el panel mantiene de forma predeterminada la superficie de imagen del motor como ventana hija, así que el motor presenta directamente en la ventana del cliente; el cliente dibuja sus superposiciones encima en una ventana en capas, vigila que el motor responda y que la imagen siga viva, y vuelve por sí solo a los fotogramas copiados (v0.26.0). Cuando se copian los fotogramas, en Windows el motor escribe cada fotograma en una región de memoria con nombre que crea el cliente, y los mensajes solo lo anuncian (v0.25.0, verificado con el motor de rendimiento). En Linux, y siempre que el motor rechaza la región, no escribe en ella, no muestra imagen a través de ella o falla una lectura, los píxeles viajan dentro de los mensajes. [Superficie del motor](src/display/engine_window.rs) · [Región compartida](src/display/shared_frames.rs) · [Cuándo se usa y cuándo el cliente vuelve a la ruta anterior](src/display/adaptive_video/shared.rs) |
| [Salida de audio](src/audio_output.rs) | Enumera las salidas de audio del equipo y planifica el arranque del motor para la elegida: nada cambia con la predeterminada del sistema, `QEMU_PA_SINK` en Linux, `-no-audio` en Windows. Allí la ventana reproduce el flujo de audio del motor en el dispositivo elegido, pasa a la salida predeterminada y vuelve, y detiene el flujo del dispositivo tras 5 segundos de silencio (v0.27.0). [Reproductor](src/audio_output/windows.rs) · [Elección del dispositivo](src/audio_output/windows/route.rs) · [Flujo del motor](src/display/audio.rs) |
| [Instancias](src/instances.rs) | La lista `instances.json`, los perfiles de versiones anteriores donde están, crear, copiar (los archivos dispersos siguen dispersos), renombrar y borrar, las claves del `config.ini` de cada instancia, el espacio medido en disco y las peticiones a las ventanas para cerrarse o moverse. [Gestor](src/ui/manager.rs) · [Lado de la ventana](src/ui/instance_window.rs) · [Línea de comandos](src/instances/cli.rs) |
| [Pantalla de inicio](android/home) | Actividad nativa de Android con las pestañas Juegos, Aplicaciones y Tema. Consulta el PackageManager, muestra las imágenes de portada o los iconos de las aplicaciones y registra sus propios inicios para **Seguir jugando** y el orden de Juegos. Intercambia el color de acento y las esquinas con el cliente mediante un broadcast de ADB y lleva Inter y Space Grotesk bajo la SIL Open Font License. El cliente instala mediante ADB el APK de desarrollo incluido. |

Ejecuta `cargo test --locked --features ui` para las pruebas sin conexión. En Linux también compilan y ejecutan la prueba propia de la biblioteca de protección de la memoria de vídeo, lo que requiere un compilador de C. [GitHub Actions](.github/workflows/build.yml) prueba y compila los ejecutables de versión para Windows y Ubuntu x86-64 en cada push, pull request y ejecución manual. Las pruebas con Android real necesitan un AVD local. Para repetir la prueba de cierre de la ventana nativa en Windows, configura `RUSTEMUDROID_TEST_STATE` con la ruta absoluta de un perfil inactivo y ejecuta `cargo test --locked --features ui real_window_paints_until_android_exits -- --ignored --nocapture`.

Para reconstruir la pantalla de inicio necesitas un JDK, el `android.jar` de una plataforma y las herramientas de compilación de Android. Ejecuta `python android/home/build.py <android.jar> <build-tools-dir>`. El script usa `~/.android/debug.keystore` de forma predeterminada y admite `--keystore` y `--alias`. Para actualizar instalaciones existentes, conserva la identidad de firma y actualiza el código de versión en el manifiesto y en la [comprobación de instalación](src/controls.rs).

## Licencia

RustEmuDroid es software libre bajo la GNU Affero General Public License, solo la versión 3 (`AGPL-3.0-only`). El texto completo está en [LICENSE](LICENSE). Si modificas RustEmuDroid y permites que otras personas usen tu versión a través de la red, debes ofrecerles su código fuente. Las dependencias de Rust conservan sus propias licencias; [deny.toml](deny.toml) enumera las licencias permitidas y el flujo de compilación las comprueba.
