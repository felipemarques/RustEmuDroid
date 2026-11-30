## What changes

<!-- What RustEmuDroid does differently, and why. -->

## How it was checked

- [ ] `cargo fmt --all --check`
- [ ] `cargo test --locked --release --features ui`
- [ ] Live check (describe the computer, the Android image and what was observed), or why none was needed

## Game profile changes

<!-- Only when src/game_profiles/table.json or devices.json changes; otherwise delete this section. -->

| Package | Card class | Setting | Before | After | Client version |
|---|---|---|---|---|---|
|  |  |  |  |  |  |

- [ ] Each new or changed entry has a `why` with the symptom before, the result after (with FPS where it applies) and the client version, as in [docs/game-profiles.md](https://github.com/felipemarques/RustEmuDroid/blob/main/docs/game-profiles.md#contributing-a-profile-to-the-built-in-table).
- [ ] The measurements alternated with and without the entry in the same session, in the same scene.
- [ ] `gpu_identity` and `device` are used only where a measurement shows that the game unlocks an option with them.
- [ ] Docs, code and UI text describe what RustEmuDroid does; technical values games read stay in the data files.
