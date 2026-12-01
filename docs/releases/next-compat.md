# Game profile changes from the second store compatibility round

This section goes into the release notes of the version that ships it. Every change comes from the second Play Store compatibility round (2026-11-30, v0.35.0) and was checked again on 2026-11-30 and 2026-12-01 with a client built from this branch (on top of v0.36.0), on the same Windows test PC with the dedicated graphics card, a test profile, a monitor at 120 Hz and a guest account in each game. FPS figures are Android's presentations of the game's surface over 10 s windows.

## Built-in game profiles

| Game | Before | Now | Evidence |
|---|---|---|---|
| A large online shooter (`com.tencent.ig`) | ANGLE (since v0.2.1) | Android's own OpenGL ES driver, device model `phone-a`, Android at 120 Hz | Through ANGLE the game ended when its graphics level was changed: Android's Vulkan driver reported `dequeueBuffer returned unrecognized buffer`, the engine reported a bad colour buffer handle, and the game stopped in `vkBeginCommandBuffer` (2 of 2 tries; once more right after its data download). With Android's own driver, which no longer ends it on its first frames since the corrected drivers of v0.31.0 and v0.33.0, the change applies and its training map is drawn. On the image's own model its frame-rate list stops at 30 FPS. With `phone-a` it offers four higher options: 29.0 to 29.2 FPS stock at 60 Hz, 72.9 FPS with the model and its highest option at 120 Hz in the same place of the training map (v0.35.0). With this branch, after the restart the entry asks for: 75.6 FPS there (six windows, 73.1 to 77.9), then the graphics level changed twice (to the next level and back, each applied) without ending the game, and 73.7 FPS afterwards. |
| A shooter with a training map (`com.netease.newspike`) | ANGLE | ANGLE and Android at 120 Hz | With its highest frame-rate option, in the same place of its shooting range: 59.9 FPS with Android at 60 Hz, 117.2 FPS at 120 Hz. A device model makes no difference here: with `phone-a` at 120 Hz, 115.1 and 116.6 FPS at that option, 59.9 and 60.0 FPS at the next one down. The image's own model offers the same frame-rate options. |
| A role-playing game (`com.HoYoverse.hkrpgoversea`) | Android's own driver (no entry) | ANGLE | With Android's own driver the game ends about 40 s after it starts, during its logo, on a null pointer in its engine's graphics thread, right after Android's OpenGL ES encoder refuses a vertex attribute outside its buffer (v0.31.0 and this branch). Through ANGLE it ran for three minutes, drew its 3D background and reached its account login screen (v0.35.0 and this branch). |

Both shooters' entries ask for a restart the first time the game comes to the front on an Android that runs below 120 Hz (and, for the first one, without `phone-a`), as any profile with settings fixed at boot does. On a monitor below 120 Hz the restart goes to the highest rate the monitor shows. A built-in entry that chooses the OpenGL ES driver also keeps the engine library rule from choosing ANGLE for that game.

## A game above 60 Hz is opened after Android lets it pass 60

Android 15 and later hold games at 60 frames per second unless that default is switched off, and they decide it when the game's process starts: a process that starts while games are held at 60 stays at 60 for its whole life (Android's `GameFrameRateOverrides` shows `gameDefaultOverride` 60 for it). The client switches that default off, with Android's refresh floor, only while a game whose profile asks for more than 60 Hz is in front. Since the game's process always starts before it comes to the front, such a game stayed at 60:

- after the restart the profile asked for, the client opened the game, which came to the front, and only then the floor and the switch were set: the first shooter ran at 59.5 to 59.9 FPS (ten windows) at 120 Hz with its highest option;
- the same process, sent to Home and back, stayed at 60;
- started again by hand while the switch was on, it ran at 73.2 to 77.1 FPS.

The client now sets the floor before it opens the game after the restart, and a game whose process started while games were held at 60 is opened again once when the floor is set. A process opened while games could pass 60 is not opened again when it comes back to the front. After the change, the first shooter ran at 75.6 FPS after its restart, and the second at 117.2 FPS (Android showed no 60 override for either). This also applies to entries of your own with `refresh_rate` above 60.

## Android's modem with the corrected drivers or a device model

With the corrected graphics drivers (on by default) or a device model, the engine starts Android from the profile's own ramdisk. The engine copies the modem's SIM profiles into the virtual device folder from `data/misc/modem_simulator` in the folder of the ramdisk it was given, not from the image's folder. That folder did not exist next to the profile's ramdisk, so the engine started without a modem: its log said "Could not setup modem simulator config files, modem simulator disabled", Android's radio service ended every 5 s ("'vendor.qemu.vport.modem' is empty") and the phone process stopped responding every 15 s or so. Every one of the 32 earlier boots of the test profile had the modem disabled.

The client now copies the image's `data/misc/modem_simulator` next to the profile's ramdisk before each boot that uses it. On the test profile, with the corrected drivers switched off (`RUSTEMUDROID_GUEST_DRIVERS=0`, no ramdisk), with them on, and with them on and `phone-a`, the modem port exists, the SIM is `LOADED` with a network operator, the radio service keeps running and the phone process does not stop responding. A profile that once booted without the ramdisk already had the copy in its device folder and was not affected.

## Looked at, no change

| Game | Result | Why no entry |
|---|---|---|
| An action RPG (`com.kurogame.wutheringwaves.global`, its APK carries `libUE4.so`) | Through ANGLE (the engine library rule) it ends 2 s after it starts, in Android's ARM translation, while its native activity starts (2 of 2, v0.35.0). With Android's own driver (a profile of your own) it passes its terms and its logo, then ends about 35 s after it starts on a black screen: the engine stops itself in its OpenGL ES blend-state check, after 90 framebuffers that Android's OpenGL ES encoder reports as incomplete (2 of 2, this branch). | Neither driver reaches a menu. |
| A battle arena game (`com.mobile.legends`) | With any of the three device models it offers a fourth "High Frame Rate" option (v0.35.0). | No scene could be measured without playing against other people: this guest has no match against the computer, and the lobby is drawn at the display rate whatever the option. |

Games that leave because of their own checks are outside what a profile can change: three games stop at start because of app protection on emulators (the device model does not help), one after its Play Integrity request, and one after recommending to play on a computer.

## Known issue

The first shooter ended once after about 3.5 minutes on its training map with Android's own driver and `phone-a`, right after Android's ARM translation reported an undefined instruction (SIGSEGV, no graphics error before it). It did not happen in the other runs on that map in this round (3 to 6 minutes each).
