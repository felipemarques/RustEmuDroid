# Perfiles de juegos

[English](game-profiles.md) · [Português brasileiro](game-profiles.pt-BR.md) · [README](../README.es-ES.md#perfiles-de-juegos)

Un perfil de juego es un pequeño conjunto de ajustes que RustEmuDroid aplica por sí solo a un juego, identificado por el nombre de su paquete Android. Los perfiles arreglan juegos que no se abren, dibujan mal o van más lentos de lo que podrían con los valores predeterminados del cliente. Esta página explica cada campo, cómo elige el cliente una entrada, cómo probar un perfil en tu ordenador, cómo medir el resultado y cómo añadirlo a la tabla que incluye el cliente.

## De dónde vienen los perfiles

| Origen | Archivo | Quién lo edita |
|---|---|---|
| Tabla integrada | [`src/game_profiles/table.json`](../src/game_profiles/table.json), compilada en el cliente | Colaboradores, mediante un pull request |
| Tus entradas | `game-profiles.json` junto a `launcher.json` en la carpeta de datos (`--state-dir`; por defecto `.rustemudroid/windows/` o `.rustemudroid/linux/`) | Tú |
| Modelos de dispositivo | [`src/game_profiles/devices.json`](../src/game_profiles/devices.json), compilado en el cliente | Colaboradores |

Los dos archivos de perfiles tienen el mismo formato, descrito por el JSON Schema [`src/game_profiles/schema.json`](../src/game_profiles/schema.json). **Ajustes → Juegos → Perfiles de juegos** muestra cada entrada con su origen, marca la que está en uso mientras su juego está en primer plano y tiene un interruptor por juego: un juego desactivado no recibe nada de ningún perfil. `RUSTEMUDROID_GAME_PROFILES=0` en el entorno del cliente desactiva todos los perfiles.

## El archivo

```json
{
  "version": 1,
  "profiles": [
    {
      "package": "org.example.racing",
      "card": "integrated",
      "why": "Se quedaba en la pantalla de carga sin memoria Vulkan con gráficos integrados; con memoria Vulkan compartida su primera pista fue a 45 FPS (v0.35.0).",
      "shared_vulkan_memory": true
    },
    {
      "package": "org.example.arena",
      "card": "any",
      "why": "Se mantiene en 60 FPS; a 90 Hz se mostraba a 45 FPS, a 60 Hz a 58 FPS (v0.35.0).",
      "refresh_rate": 60
    }
  ]
}
```

`version` es la versión del formato (1). Un archivo con una versión más nueva se sigue leyendo, en las claves que conoce este cliente. Cada entrada necesita `package` y al menos un ajuste.

## Campos

| Campo | Valores | Qué hace | Cuándo se aplica |
|---|---|---|---|
| `package` | Nombre del paquete Android, como `org.example.game` | Para qué juego es la entrada. Cuentan todos los procesos del paquete, incluidos los `paquete:nombre`. | — |
| `card` | `any` (predeterminado), `integrated`, `dedicated` (`discrete` se lee como `dedicated`) | Limita la entrada a una clase de tarjeta gráfica. El cliente lee en el registro del motor qué tarjeta eligió para Android. | — |
| `why` | Texto | La prueba de la entrada, para personas. El cliente no la lee. Obligatorio en la tabla integrada (ver [Contribuir](#contribuir-con-un-perfil-a-la-tabla-integrada)). | — |
| `gles_driver` | `angle` o `native` | El controlador OpenGL ES de Android por aplicación: ANGLE, que dibuja OpenGL ES con el controlador Vulkan de Android, o el controlador propio de la imagen. | Se fija en Android mientras arranca, antes de que se abra el juego. |
| `launch_extras` | Objeto de nombres y valores de texto, como `{"unity": "-force-gles30"}` | Extras de texto del intent que abre el juego, para motores que leen su línea de comandos de uno. Los valores no pueden llevar comillas, barras invertidas, `` ` `` ni `$`. | Si el juego se abrió sin ellos, el cliente lo vuelve a abrir con ellos, una vez por proceso del juego. |
| `shared_vulkan_memory` | `true` o `false` | Arranca el motor con la memoria Vulkan de Android compartida con el ordenador, para juegos que se quedan sin memoria Vulkan con gráficos integrados. | Fijo al arrancar Android: oferta de reinicio (abajo). |
| `vulkan_layer` | Lista de nombres de opciones | Opciones de la capa de compatibilidad Vulkan entre el motor y el controlador Vulkan del ordenador (Windows). | Fijo al arrancar Android: oferta de reinicio. |
| `refresh_rate` | 60 a 240 | Por encima de 60: la frecuencia de la pantalla de Android para un juego que dibuja más de 60 fotogramas por segundo. Con el juego en primer plano el cliente también fija la frecuencia mínima de Android en la mayor de 90, 120 o 144 Hz que muestre el monitor. Android mantiene un juego en 60 fotogramas por segundo durante toda la vida de su proceso si el proceso arranca antes de eso; por eso, tras el reinicio el cliente fija la frecuencia mínima antes de abrir el juego, y un juego abierto de otra forma se vuelve a abrir una vez. `60` marca un juego que se mantiene en 60 fotogramas por segundo: a una frecuencia que 60 no divide (90, 144 Hz) ese juego se muestra con menos fotogramas, así que el reinicio que se ofrece es a 60 Hz. | Fijo al arrancar Android: oferta de reinicio. |
| `gpu_identity` | `{"name": "...", "vendor_id": ..., "device_id": ...}`; los ID son opcionales, números o textos hexadecimales como `"0x1234"` | El nombre de la tarjeta gráfica, y opcionalmente los ID de fabricante y de dispositivo, que Vulkan comunica mientras se ejecutan los procesos del juego (Windows). Mediante ANGLE el texto del renderizador OpenGL ES lleva el mismo nombre. Las demás aplicaciones ven la tarjeta real. | Desde el inicio del proceso del juego, mientras está en primer plano. |
| `device` | El id de un modelo de dispositivo, como `phone-a` (`rustemudroid profiles devices` los enumera) | El modelo de móvil que Android comunica a las aplicaciones: modelo, marca, fabricante, dispositivo, producto, placa y chip, y el nombre de la tarjeta gráfica de ese modelo. Ver [Modelos de dispositivo](#modelos-de-dispositivo). | Fijo al arrancar Android: oferta de reinicio. |

### La oferta de reinicio

Los ajustes que se fijan al arrancar Android no cambian mientras se ejecuta. La primera vez que un juego pasa a primer plano y el Android en ejecución no tiene sus ajustes, el cliente pregunta una vez por ejecución si reinicia Android con ellos, y vuelve a abrir el juego después. Nunca reinicia por sí solo. **Ahora no** mantiene el Android en ejecución. El reinicio conserva los ajustes del Android en ejecución y añade los del juego; Android los mantiene hasta el siguiente arranque.

## Qué entrada se aplica

1. Tus entradas van antes que las integradas: una entrada tuya para un paquete sustituye todas las entradas integradas de ese paquete, sea cual sea la tarjeta.
2. Dentro de cada archivo, una entrada para la clase de tarjeta que eligió el motor (`integrated` o `dedicated`) va antes que una entrada para cualquier tarjeta (`any`).
3. Un juego desactivado en **Ajustes → Juegos → Perfiles de juegos** no recibe ajustes de ninguna entrada, y se deshace la elección de controlador OpenGL ES que el cliente hizo para él.

Para dejar un juego con los valores predeterminados cuando la tabla integrada tiene una entrada para él, desactívalo en la Configuración o crea una entrada tuya con un ajuste inofensivo, como `"gles_driver": "native"` cuando la entrada integrada elige ANGLE.

### La regla de la biblioteca del motor

Algunos juegos rechazan el controlador OpenGL ES propio de Android por cómo su motor pide un contexto. Un juego cuyo perfil no elige `gles_driver` recibe ANGLE cuando su APK lleva `libUE4.so`. Un juego de la versión nueva de ese motor, encontrado por su biblioteca en el APK, también recibe ANGLE cuando la instancia tiene un modelo de dispositivo: con un modelo que no conoce, ese motor elige ajustes genéricos que desactivan Vulkan y entonces pide OpenGL ES 3.2, que el controlador propio de Android no ofrece (ofrece la 3.1). Sin modelo de dispositivo nada cambia para estos juegos. La opción **Configuración → Gráficos → OpenGL ES 3.2 (mediante ANGLE)** da ANGLE a todas las apps que instalaste en esa instancia. En todos los casos, una entrada con `"gles_driver": "native"` mantiene el controlador propio de Android. El cliente busca las bibliotecas mientras Android arranca y la primera vez que una aplicación pasa a primer plano, y vuelve a abrir esa aplicación después de elegir ANGLE. Una elección que hizo el cliente se guarda junto al dispositivo virtual y se deshace cuando el juego ya no tiene motivo para ella (desactivado, o un perfil con `"gles_driver": "native"`). Una elección que hiciste a mano en Android se mantiene.

## Modelos de dispositivo

Algunos juegos solo ofrecen sus frecuencias de fotogramas u opciones de calidad más altas en móviles que conocen. Un modelo de dispositivo es un ajuste predefinido de [`devices.json`](../src/game_profiles/devices.json) que hace que Android comunique a las aplicaciones un móvil de gama alta conocido:

- `android.os.Build.MODEL`, `BRAND`, `MANUFACTURER`, `DEVICE` y `PRODUCT` (`ro.product.model`, `.brand`, `.manufacturer`, `.device`, `.name`);
- `Build.BOARD`, `Build.SOC_MANUFACTURER` y `Build.SOC_MODEL` (`ro.product.board`, `ro.soc.manufacturer`, `ro.soc.model`);
- el nombre de la tarjeta gráfica del móvil, mediante la misma capa Vulkan que `gpu_identity`, a toda aplicación que abre una ventana (el `gpu_identity` propio de la aplicación va primero).

La huella digital del sistema (build fingerprint) sigue siendo la de la imagen, así que la tienda y la cuenta conectada ven el mismo sistema. `ro.hardware` y `ro.board.platform` no cambian, porque Android carga sus controladores de hardware por esos nombres. El motor no cambia: los valores se escriben en dos archivos del perfil que el cliente ya prepara para los controladores gráficos corregidos, un archivo de propiedades en el ramdisk de primera etapa del perfil (`system/etc/ramdisk/build.prop`, que Android lee antes que los archivos de las particiones) y el `build.prop` de la copia de la partición vendor del perfil. Por eso un modelo de dispositivo solo funciona con las imágenes de Android que conoce el cliente (ahora la imagen Android 17 x86-64 de la compilación CE2A.260420.051.A2) y con el motor estándar; en los demás casos los detalles del arranque dicen por qué no se aplicó y no se ofrece reinicio por él.

Elige un modelo para todas las aplicaciones de un perfil en **Ajustes → Dispositivo → Modelo del dispositivo**, o para un juego con `device` en su perfil. El modelo de un juego pide un reinicio cuando Android tiene otro modelo; el reinicio lo mantiene hasta el siguiente arranque. En la línea de comandos, `boot --device-model <id>` arranca Android con un modelo.

| Id | Nombre |
|---|---|
| `phone-a` | Móvil de gama alta A · GPU móvil más reciente |
| `gaming-phone-b` | Móvil gaming B · GPU móvil más reciente |
| `phone-c` | Móvil de gama alta C · GPU móvil de la generación anterior |

Conviene saber:

- Un juego puede conservar las opciones que encontró en su primer arranque con otro modelo, o volver a sus valores predeterminados para el nuevo. Revisa su configuración tras un reinicio.
- Android fija el nombre del dispositivo, que aparece en algunas aplicaciones y en la red local, a partir del modelo en el primer arranque. No vuelve atrás por sí solo.
- El modelo no es una certificación: la tienda puede seguir indicando que un juego no es compatible con el dispositivo.
- Los juegos que leen el nombre de la tarjeta gráfica con el controlador OpenGL ES propio de Android ven la tarjeta del ordenador; con `"gles_driver": "angle"` ven la del modelo.

## Averiguar el nombre del paquete de un juego

- En la tienda de aplicaciones, la dirección de la página del juego termina con `?id=` seguido del nombre del paquete.
- Con el juego en primer plano: `adb shell dumpsys window | grep mCurrentFocus` muestra `paquete/actividad`.
- Paquetes instalados: `adb shell pm list packages | grep <parte del nombre>`.

Usa el paquete del propio juego, no el de una aplicación que lo abre o lo actualiza.

## Probar un perfil en tu ordenador

1. Cierra el cliente o déjalo abierto: el archivo se lee cada vez que Android arranca.
2. Crea o edita `game-profiles.json` junto a `launcher.json` en la carpeta de datos.
3. Compruébalo:

   ```sh
   rustemudroid profiles check
   rustemudroid --state-dir <carpeta de datos> profiles check
   rustemudroid profiles check ruta/a/game-profiles.json
   ```

   La comprobación lee el archivo como lo haría el cliente y muestra, por entrada, lo que haría y si sustituye una entrada integrada. Enumera las entradas descartadas y las claves que el cliente no conoce (una clave mal escrita la ignora el cliente) y termina con el código de salida 2 cuando hay algún problema. Los editores que leen JSON Schema pueden validar el archivo con [`schema.json`](../src/game_profiles/schema.json).

4. Arranca Android, abre el juego y mira **Ajustes → Juegos → Perfiles de juegos** y los detalles del arranque: muestran el perfil en uso y cada ajuste aplicado.
5. Para los ajustes que se fijan al arrancar, acepta la oferta de reinicio. En pruebas, `RUSTEMUDROID_GAME_PROFILES=accept` la acepta sin preguntar.

```json
{
  "version": 1,
  "profiles": [
    {
      "package": "org.example.shooter",
      "card": "any",
      "why": "Solo ofrece su opción de 90 FPS en móviles que conoce; con el modelo de dispositivo la ofrece y va a 88 FPS a 120 Hz (v0.35.0).",
      "device": "phone-a",
      "refresh_rate": 120
    }
  ]
}
```

## Medir antes y después

Una entrada de perfil necesita cifras del mismo ordenador, la misma imagen de Android y la misma escena, con ella y sin ella.

- **Frecuencia de fotogramas.** Usa el contador de fotogramas del propio juego si lo tiene. Si no, cuenta las nuevas presentaciones de la superficie del juego en Android: **Ajustes → Pantalla → Contador de FPS → Superficie del juego** lo muestra en la ventana, o desde un terminal:

  ```sh
  adb shell dumpsys SurfaceFlinger --list | grep <paquete>
  adb shell dumpsys SurfaceFlinger --latency '<nombre de la capa de la lista>'
  ```

  Cada línea del segundo comando es un fotograma con su momento de presentación en nanosegundos; los FPS son el número de fotogramas nuevos dividido por el tiempo entre el primero y el último. Mide ventanas de 10 a 15 s, al menos tres por brazo, en la misma escena.
- **Orden.** Alterna los brazos (con, sin, sin, con) en la misma sesión. Un único arranque no demuestra nada; un ordenador ocupado baja todas las cifras.
- **Anota** la versión del cliente, la imagen de Android, la tarjeta gráfica y su clase (integrada o dedicada), la frecuencia de la pantalla de Android, la versión del juego y sus opciones gráficas.
- Para un juego que no se abre o dibuja mal, anota el mensaje o una captura antes y el resultado después.

## Contribuir con un perfil a la tabla integrada

1. Abre una issue **Game profile request** con la prueba, o un pull request que cambie [`table.json`](../src/game_profiles/table.json).
2. Cada entrada debe:
   - indicar el paquete y la clase de tarjeta (`card`) en la que se midió (`any` solo si se comprobó en las dos clases, o si el problema no depende de la tarjeta);
   - llevar un `why` con el síntoma antes, el resultado después con FPS cuando proceda y la versión del cliente de la medición, como `(v0.35.0)`;
   - usar el ajuste más pequeño que resuelva el problema;
   - dejar fuera `gpu_identity` y `device`, salvo que una medición muestre que el juego desbloquea una opción con ellos.
3. Ejecuta `cargo test --locked --release --features ui`. Las pruebas comprueban `table.json` y los ejemplos de esta página con `schema.json` y con el lector del cliente, y que toda entrada integrada tiene un `why` con una versión del cliente.
4. En el pull request, rellena la sección **Game profile changes** de la plantilla.

Los modelos de dispositivo siguen la misma regla: pocos ajustes predefinidos, cada uno con un motivo medido, y solo valores técnicos en `devices.json`. Sus nombres describen la clase de móvil, nunca una marca.
