Fonts built into the RustEmuDroid desktop client
================================================

Inter-Regular.ttf, Inter-SemiBold.ttf
  Inter 4.1, static instances from the release archive of the Inter project.
  Copyright (c) 2016 The Inter Project Authors (https://github.com/rsms/inter)
  SIL Open Font License, Version 1.1: Inter-OFL.txt

SpaceGrotesk-Bold.ttf
  Space Grotesk, static Bold instance from the Space Grotesk project.
  Copyright 2020 The Space Grotesk Project Authors (https://github.com/floriankarsten/space-grotesk)
  SIL Open Font License, Version 1.1: SpaceGrotesk-OFL.txt

The files are unmodified. The client embeds them in its executable
(src/ui/theme.rs) for body text and headings, and Help -> About names
them with their licence. The Android Home APK (android/home/build.py)
carries the same files and licences under assets/fonts/.
