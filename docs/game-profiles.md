# Game profiles

[Português brasileiro](game-profiles.pt-BR.md) · [Español](game-profiles.es-ES.md) · [README](../README.md#game-profiles)

A game profile is a small set of settings that RustEmuDroid applies by itself to one game, found by the game's Android package name. Profiles fix games that do not start, draw wrongly or run slower than they could with the client's defaults. This page explains every field, how the client chooses an entry, how to try a profile on your own computer, how to measure it and how to add it to the table that ships with the client.

## Where profiles come from

| Source | File | Who edits it |
|---|---|---|
| Built-in table | [`src/game_profiles/table.json`](../src/game_profiles/table.json), compiled into the client | Contributors, through a pull request |
| Your own entries | `game-profiles.json` next to `launcher.json` in the data directory (`--state-dir`; by default `.rustemudroid/windows/` or `.rustemudroid/linux/`) | You |
| Device models | [`src/game_profiles/devices.json`](../src/game_profiles/devices.json), compiled into the client | Contributors |
| Your own device models | `devices.json` next to `launcher.json` in the data directory, read by the client before each start of Android ([details](#your-own-device-models)) | You |

Both profile files have the same format, described by the JSON Schema [`src/game_profiles/schema.json`](../src/game_profiles/schema.json). **Settings → Games → Game profiles** lists every entry with its origin, marks the one in use while its game is in front, and has a switch per game: a game switched off gets nothing from any profile. `RUSTEMUDROID_GAME_PROFILES=0` in the client's environment turns all profiles off.

## The file

```json
{
  "version": 1,
  "profiles": [
    {
      "package": "org.example.racing",
      "card": "integrated",
      "why": "Stayed on its loading screen with Vulkan out of memory on an integrated card; with shared Vulkan memory its first track ran at 45 FPS (v0.35.0).",
      "shared_vulkan_memory": true
    },
    {
      "package": "org.example.arena",
      "card": "any",
      "why": "Holds 60 FPS; at 90 Hz it was shown at 45 FPS, at 60 Hz 58 FPS (v0.35.0).",
      "refresh_rate": 60
    }
  ]
}
```

`version` is the format version (1). A file with a newer version is still read, for the keys this client knows. Each entry needs `package` and at least one setting.

## Fields

| Field | Values | What it does | When it takes effect |
|---|---|---|---|
| `package` | Android package name, such as `org.example.game` | Which game the entry is for. Every process of the package counts, including `package:name` processes. | — |
| `card` | `any` (default), `integrated`, `dedicated` (`discrete` is read as `dedicated`) | Limits the entry to a class of graphics card. The client reads the card the engine chose for Android from the engine's log. | — |
| `why` | Text | The evidence for the entry, for people. The client does not read it. Required in the built-in table (see [Contributing](#contributing-a-profile-to-the-built-in-table)). | — |
| `gles_driver` | `angle` or `native` | Android's per-app OpenGL ES driver: ANGLE, which draws OpenGL ES with Android's Vulkan driver, or the image's own driver. | Set in Android while it starts, before the game opens. |
| `launch_extras` | Object of names and string values, such as `{"unity": "-force-gles30"}` | String extras of the game's launch intent, for engines that read their command line from one. Values cannot contain quotes, backslashes, `` ` `` or `$`. | When the game was opened without them, the client opens it again with them, once per game process. |
| `shared_vulkan_memory` | `true` or `false` | Starts the engine with Android's Vulkan memory shared with the computer, for games that run out of Vulkan memory on integrated graphics. | Fixed when Android starts: restart offer (below). |
| `vulkan_layer` | List of option names | Options of the Vulkan compatibility layer between the engine and the computer's Vulkan driver (Windows). | Fixed when Android starts: restart offer. |
| `refresh_rate` | 60 to 240 | Above 60: Android's display rate for a game that draws more than 60 frames per second. While the game is in front the client also sets Android's refresh floor at the highest of 90, 120 or 144 Hz that the monitor shows. Android holds a game at 60 frames per second for the life of its process when the process starts before that, so after the restart the client sets the floor before it opens the game, and a game started otherwise is opened again once. `60` marks a game that holds 60 frames per second: at a rate 60 does not divide (90, 144 Hz) such a game is shown at fewer frames, so the restart offered is at 60 Hz. | Fixed when Android starts: restart offer. |
| `gpu_identity` | `{"name": "...", "vendor_id": ..., "device_id": ...}`; the IDs are optional numbers or hexadecimal strings such as `"0x1234"` | The graphics card name, and optionally the vendor and device IDs, that Vulkan reports while the game's processes run (Windows). Through ANGLE the OpenGL ES renderer string carries the same name. Other apps see the real card. | From the start of the game's process while it is in front. |
| `device` | A device model id, such as `phone-a` (`rustemudroid profiles devices` lists them) | The phone model Android reports to apps: model, brand, manufacturer, device, product, board and chip, and that model's graphics card name. See [Device models](#device-models). | Fixed when Android starts: restart offer. |

### The restart offer

Settings fixed when Android starts cannot change while it runs. The first time a game comes to the front while the running Android lacks its settings, the client asks once per run whether to restart Android with them, and opens the game again afterwards. It never restarts by itself. **Not now** keeps the running Android. The restart keeps the settings of the running Android and adds the game's; Android then keeps them until the next start.

## Which entry applies

1. Your entries come before the built-in ones: an entry of yours for a package replaces every built-in entry of that package, whatever its card.
2. Within each file, an entry for the class of card the engine chose (`integrated` or `dedicated`) comes before an entry for `any` card.
3. A game switched off in **Settings → Games → Game profiles** gets no setting from any entry, and the OpenGL ES driver choice the client added for it is taken back.

To keep a game on the defaults while the built-in table has an entry for it, switch it off in Settings, or add your own entry with a harmless setting, such as `"gles_driver": "native"` when the built-in entry chooses ANGLE.

### The engine library rule

Some games refuse Android's own OpenGL ES driver because of how their engine asks for a context. A game whose profile does not choose `gles_driver` gets ANGLE when its APK carries `libUE4.so`. A game of that engine's newer version, found by its library in the APK, also gets ANGLE when the instance has a device model: with a model it does not know, that engine picks generic settings that turn Vulkan off and then asks for OpenGL ES 3.2, which Android's own driver does not offer (it offers 3.1). Without a device model nothing changes for these games. The option **Settings → Graphics → OpenGL ES 3.2 (through ANGLE)** gives ANGLE to every app you installed in that instance. In every case an entry with `"gles_driver": "native"` keeps Android's own driver. The client looks for the libraries while Android starts and the first time an app comes to the front, and opens that app again after choosing ANGLE. A choice the client added is kept next to the virtual device and taken back when the game no longer has a reason for it (switched off, or a profile with `"gles_driver": "native"`). A choice you set by hand in Android stays.

## Device models

Some games offer their highest frame rates or quality options only on phones they know. A device model is a preset in [`devices.json`](../src/game_profiles/devices.json) that makes Android report a known high-end phone to apps:

- `android.os.Build.MODEL`, `BRAND`, `MANUFACTURER`, `DEVICE` and `PRODUCT` (`ro.product.model`, `.brand`, `.manufacturer`, `.device`, `.name`);
- `Build.BOARD`, `Build.SOC_MANUFACTURER` and `Build.SOC_MODEL` (`ro.product.board`, `ro.soc.manufacturer`, `ro.soc.model`);
- the phone's graphics card name, through the same Vulkan layer as `gpu_identity`, to every app that opens a window (an app's own `gpu_identity` comes first).

The build fingerprint stays the image's own, so the store and a signed-in account see the same system build. `ro.hardware` and `ro.board.platform` stay as they are, because Android loads its hardware drivers by those names. The engine is not changed: the values are written into two files of the profile that the client already prepares for the corrected graphics drivers, a property file in the profile's first-stage ramdisk (`system/etc/ramdisk/build.prop`, which Android reads before the partitions' own files) and the profile's copy of the vendor partition's `build.prop`. A device model therefore works only with the Android images the client knows (currently the Android 17 x86-64 image of build CE2A.260420.051.A2) and the stock engine; elsewhere the boot details say why it was not applied and no restart is offered for it.

Choose a model for every app of a profile in **Settings → Device → Device model**, or for one game with `device` in its profile. A game's model asks for a restart when Android runs with another model; the restart keeps it until the next start. On the command line, `boot --device-model <id>` starts Android with a model.

| Id | Label | Good for |
|---|---|---|
| `phone-a` | High-end phone A · latest mobile GPU | Games that offer high frame rates or top graphics only to phones they know |
| `gaming-phone-b` | Gaming phone B · latest mobile GPU | Games that keep their highest frame-rate options for gaming phones with a fast screen |
| `phone-c` | High-end phone C · previous-generation mobile GPU | Games whose list of known phones is older and does not have the latest chip yet |
| `tablet-d` | High-end tablet D · previous-generation mobile GPU | Tablet: games that give tablets they know their own quality, resolution or layout options |
| `phone-e` | High-end phone E · another chip and GPU family | Games that unlock their top options only for chips of this other family, or to compare how a game treats another GPU |

Settings and `rustemudroid profiles devices` show the "good for" line under each model.

Things to know:

- A game may keep the options it found on its first start with another model, or reset them to its defaults for the new one. Check its settings after a restart.
- Android sets its device name, shown in some apps and on the local network, from the model at first start. It does not change back by itself.
- The model is not a certification: the store may still list a game as not compatible with the device.
- Games that read the graphics card name through Android's own OpenGL ES driver see the computer's card; with `"gles_driver": "angle"` they see the model's.
- `tablet-d` presents a tablet by its model and chip; the screen size and density Android reports stay the instance's, so a game that picks its layout by screen size alone does not change it.
- `phone-e` reports a graphics card of another family than the other models. Only the card's name changes: the vendor and device IDs stay the computer's for every model, so Android's drivers and ANGLE keep their own paths. A game that picks settings by the card's family may choose others with it, better or worse: compare before keeping it for a game.
- The rule that gives ANGLE to games of the newer engine version when Android has a device model applies to every model, built in or your own.

### Your own device models

Advanced users can add models in a `devices.json` next to `launcher.json` in the data directory, the same folder as `game-profiles.json`. It has the format of the built-in [`devices.json`](../src/game_profiles/devices.json), described by the JSON Schema [`devices.schema.json`](../src/game_profiles/devices.schema.json). Its models come after the built-in ones in **Settings → Device → Device model**, marked *custom*, and work with `boot --device-model <id>` and with `device` in a profile. The client reads the file again when Settings opens and before each start of Android, so a change applies at the next start.

```json
{
  "version": 1,
  "devices": [
    {
      "id": "my-phone",
      "label": "My test phone",
      "good_for": "A game I am trying",
      "comment": "Values for illustration only; use those of a real phone.",
      "properties": {
        "ro.product.brand": "examplebrand",
        "ro.product.manufacturer": "ExampleBrand",
        "ro.product.model": "EX-1000 Pro",
        "ro.product.device": "ex1000",
        "ro.product.name": "ex1000_global",
        "ro.product.board": "exboard",
        "ro.soc.manufacturer": "ExampleChips",
        "ro.soc.model": "EC-9000"
      },
      "gpu_identity": { "name": "Example GPU 900" }
    }
  ]
}
```

- `id`: lowercase letters, digits and dashes, up to 32 characters. The id of a built-in model is refused (a built-in model is never replaced), and of two models with one id the first is used.
- `label`, and the optional `good_for`: one line of text for every language, or an object with `pt-BR`, `en-US` and `es-ES`.
- `properties`: the five `ro.product` names are required; `ro.product.board`, `ro.soc.manufacturer` and `ro.soc.model` are optional (without them the image's own stay). No other property can be set.
- The values are written into Android's property files, one `key=value` per line, so each one is checked: only unaccented letters, digits, spaces and `_ - . ( ) +`, no space at the start or end, up to 91 characters (what Android keeps), and no spaces at all in `ro.product.device`, `.name` and `.board`. A line break, `=`, `#` or `\` is refused.
- `gpu_identity` takes only `name` (visible ASCII, up to 255 characters). Without it, games see the computer's card name.
- Up to 32 models and 64 KiB are read.

A model with a mistake is skipped and never stops Android. The reason shows in the boot details, under the list in Settings, in `rustemudroid profiles devices` and in `rustemudroid profiles check`. Without a file argument, `profiles check` checks the data directory's `devices.json` together with `game-profiles.json`; given a `devices.json`, it checks that file. It ends with exit code 2 when a model is skipped. Some findings are only warnings, and the model is used: a key the client does not know, a missing `gpu_identity`, or a chip maker (`ro.soc.manufacturer`) that does not come with that family of graphics card. Take every value from one real phone: games compare them.

## Find a game's package name

- In the app store, the address of the game's page ends with `?id=` followed by the package name.
- With the game in front: `adb shell dumpsys window | grep mCurrentFocus` prints `package/activity`.
- Installed packages: `adb shell pm list packages | grep <part of the name>`.

Use the package name of the game itself, not of a launcher or updater app.

## Try a profile on your computer

1. Close the client, or keep it open: the file is read every time Android starts.
2. Create or edit `game-profiles.json` next to `launcher.json` in the data directory.
3. Check it:

   ```sh
   rustemudroid profiles check
   rustemudroid --state-dir <data directory> profiles check
   rustemudroid profiles check path/to/game-profiles.json
   ```

   The check reads the file as the client would and prints, per entry, what it would do and whether it replaces a built-in entry. It lists skipped entries and keys the client does not know (a misspelt key is ignored by the client) and ends with exit code 2 when there is a problem. Editors that read JSON Schema can use `"$schema"`-less validation with [`schema.json`](../src/game_profiles/schema.json).

4. Start Android, open the game and look at **Settings → Games → Game profiles** and the boot details: they name the profile in use and every setting applied.
5. For settings fixed at boot, accept the restart offer. For tests, `RUSTEMUDROID_GAME_PROFILES=accept` accepts it without asking.

```json
{
  "version": 1,
  "profiles": [
    {
      "package": "org.example.shooter",
      "card": "any",
      "why": "Offers its 90 FPS option only on phones it knows; with the device model it offers it and runs at 88 FPS at 120 Hz (v0.35.0).",
      "device": "phone-a",
      "refresh_rate": 120
    }
  ]
}
```

## Measure before and after

A profile entry needs numbers from the same computer, the same Android image and the same scene with and without it.

- **Frame rate.** Use the game's own frame counter when it has one. Otherwise count the new presentations of the game's surface by Android: **Settings → Display → FPS counter → Game surface** shows it in the window, or from a terminal:

  ```sh
  adb shell dumpsys SurfaceFlinger --list | grep <package>
  adb shell dumpsys SurfaceFlinger --latency '<layer name from the list>'
  ```

  Each line of the second command is a frame with its presentation time in nanoseconds; FPS is the number of new frames divided by the time between the first and the last. Measure windows of 10 to 15 s, at least three per arm, in the same scene.
- **Order.** Alternate the arms (with, without, without, with) in the same session. One boot proves nothing; a busy computer lowers every number.
- **Record** the client version, the Android image, the graphics card and its class (integrated or dedicated), the display rate of Android, the game's version and its graphics settings.
- For a game that does not start or draws wrongly, record the message or a screenshot before and the result after.

## Contributing a profile to the built-in table

1. Open a **Game profile request** issue with the evidence, or a pull request that changes [`table.json`](../src/game_profiles/table.json).
2. Each entry must:
   - name the package and the `card` class it was measured on (`any` only when it was checked on both classes, or the problem does not depend on the card);
   - carry a `why` with the symptom before, the result after with FPS where it applies, and the client version it was measured with, such as `(v0.35.0)`;
   - use the smallest setting that fixes the problem;
   - leave `gpu_identity` and `device` out unless a measurement shows that the game unlocks an option with them.
3. Run `cargo test --locked --release --features ui`. The tests check `table.json` and the examples on this page against `schema.json` and the client's parser, and that every built-in entry has a `why` with a client version.
4. In the pull request, fill in the **Game profile changes** section of the template.

Device models follow the same rule: few presets, each with a measured reason, and only technical values in `devices.json`. Their labels describe the class of phone, never a brand.
