# Phase 9 Plan — Installing Couch Bonbon Itself

**Approved by the owner on 18 December 2026, with Inno Setup and the listed defaults (D-040). Built, approved and merged on 19 December 2026 (D-041).**

Branch: `phase-9/installer`. Comes from the owner (December 2026). Phase 8 made games install like a finished product,
with a double-click. **Couch Bonbon itself is still a zip** that you unpack, keep together and start from inside its
folder. Nothing goes in the Start menu, Windows doesn't list it as an installed app, and the launcher, its window and
`.couch` files show a generic icon (a Phase 8 deviation).

This phase gives Couch Bonbon a **Windows installer** and an **icon of its own**. The zip stays as the portable
option (for example a USB stick).

What exists already, and is reused unchanged:
- **The program and your data are already separate (D-012, `couch_contract/src/paths.rs`).** Your data is in two
  folders, never in the program folder:
  - `%APPDATA%\couch_bonbon\`: `config\` (settings, `launcher.toml`), `saves\`, `packages\` (installed `.couch`
    games), `logs\`, the Phase 8 `inbox\` and `launcher.lock`;
  - `%LOCALAPPDATA%\couch_bonbon\`: `unpacked\` (the unpacked copies of installed games; in the portable layout this
    is `cache\unpacked\` under `COUCH_BONBON_HOME`).

  The program folder holds only the launcher and the three bundled games in `games\`. So an update can replace it
  outright, and uninstalling it never touches saves. **The portable zip uses the same two folders** unless
  `COUCH_BONBON_HOME` is set.
- **The launcher finds its games from its own location** (`current_exe`, `app/mod.rs:154`), not from the folder it was
  started in, so a Start menu shortcut works.
- **`cargo xtask release`** already builds and checks `dist\couch_bonbon\` (bundle, DLL import check) and zips it. The
  installer is built from the same folder.
- **The `.couch` file type** (`filetype.rs`, Phase 8) is registered per user and re-checked at every start, pointing
  at whichever launcher was started last.

## The choice: which installer tool
| Option | For | Against |
|---|---|---|
| **Inno Setup** (recommended) | Free (commercial use included), widely used for 25+ years. Installs for the current user without an admin password; Start menu shortcut, installed-apps entry, uninstaller, upgrades in place, closes a running program first, silent mode for CI, all built in. One small script (`installer/couch_bonbon.iss`). | Windows-only tool, so the installer is built only in Windows CI, not in this build environment. Its scripting language (Pascal) is new to the repo, but only a few small checks need it. |
| WiX (MSI) | The Microsoft format; IT departments like it. | Per-user MSI is awkward; much more XML; upgrades and downgrade rules are fiddly. Nothing here needs MSI. |
| MSIX / Store | Modern, clean uninstall. | Must be signed with a trusted certificate, and the app runs in a container that changes file paths. Not for an unsigned hobby release. |
| Our own `setup.exe` in Rust | Testable here, no new tool. | Shortcuts and removing itself while running need Windows calls the repo avoids (`unsafe_code = "deny"`). A lot of work for what Inno already does well. |

**Recommendation: Inno Setup 6**, installed in Windows CI at a fixed version.

## Status (A–D built)
| Item | Result | Evidence |
|---|---|---|
| A. Icon | Done | You picked B, the sofa with a sweet; below 32 px a simpler drawing keeps it readable (`docs/screenshots/phase-9/icon-sizes.png`: every size at real pixels, light and dark). Embedded in `couch_launcher.exe` by `build.rs` (checked in CI: the installed exe carries an icon); set on the window through `WINIT_WINDOWS` (test: the icon decodes to square RGBA; the headless launcher logs no icon warning). `.couch` files point at it (CI: `DefaultIcon`). |
| A. Launcher flags | Done | `--register-filetype` and `--unregister-filetype`, both before the single-launcher lock, no window. Test: the uninstaller recognises only its own command (the same path in other letter case counts; a portable copy elsewhere does not); the Windows registry test also removes only its own registration. On Linux both say "only registered on Windows". |
| B. Installer script | Done | `installer/couch_bonbon.iss`. Built and tested in Windows CI on the first run (below). |
| C. `cargo xtask installer` and CI | Done | Windows CI builds `couch-bonbon-setup-0.1.0-windows-x64.exe` (69 MB) and a 99.0.0 copy for the update test, and uploads the first as `couch-bonbon-setup-windows-x64`. On Linux the command says it is Windows-only. |
| C. CI install test | Done, 8 steps, every check passed (the repair, the uninstall command and the real running launcher in step 6 were added after the review of the result) | `installer/test.ps1`: (1) silent install: icons on the setup and the exe, installed-apps entry (name, version, icon, publisher, uninstall command), Start menu shortcut and its target, no desktop shortcut, `.couch` keys; (2) `check-bundle` on the installed folder: the three games found and really launched; (3) markers in every data folder, double-click off; (4) **the windowed launcher started on the runner, and the update to 99.0.0 closed it**; markers kept, the dropped game gone, double-click stays off; (5) downgrade refused, nothing changed; the same version installs again (a repair: a deleted bundled game is put back, data kept); (6) uninstall refused while the real launcher runs; (7) uninstall keeps every data folder and a portable copy's registration; (8) `/REMOVEDATA` removes both data folders and nothing next to them. |
| D. Docs | Done | README: the installer is Option A, the zip Option B ("portable"); `README.txt` in the zip and the install folder describes both; this status; digest. |

### Deviations
- **Test step 9 (spike):** the windowed launcher does start on the CI runner, so "an update closes a running
  launcher" is checked in CI (silent, `/CLOSEAPPLICATIONS`), and step 6 holds the real running launcher rather than
  a file handle. The test now fails if the launcher can't start there. The prompt itself, in a normal install, stays
  on the laptop list.
- **Inno Setup version in CI:** the runner image already has Inno Setup 6, so CI uses it; the pinned 6.4.3 from
  Chocolatey (checksum checked by Chocolatey) is only the fallback. The runner's version (6.7.1 on 18 December) isn't pinned, only printed
  (`ISCC.exe` itself reports 0.0.0.0, so CI reads Inno's own installed-apps entry).
- **`README.txt`** is the same file in the zip and in the install folder, so it describes both ways rather than
  calling itself "portable".
- A check "no data folder exists right after install" was dropped: the runner's earlier steps (the launcher checks)
  may already have made one, so it said nothing about the installer.
- Windows still isn't told to refresh file icons after registering (carried over from Phase 8); README says to sign
  out and in if `.couch` files keep the generic icon.
- The version is still 0.1.0 for every build, so installing a newer CI build over an older one of the same version
  is a "repair" (as planned; no release process this phase).
- Not verifiable here or in CI (the laptop list): the installer's pages and finish-page start, the "close it first"
  prompt, the uninstall question, the icon actually showing in the taskbar, Start menu, Installed apps and Explorer,
  and SmartScreen.

## Exit criteria
On a Windows laptop with no previous Couch Bonbon. Each item says how it is checked: **[CI]** automatically in Windows
CI, **[laptop]** only by you, because it needs a person, a real desktop or a visual check.

1. **Icon.** Couch Bonbon has its own icon: on `couch_launcher.exe`, the launcher window and taskbar, the Start menu
   shortcut, the installed-apps entry, the installer itself, and `.couch` files in Explorer. **[CI]** the exe and the
   installer carry an icon resource; the shortcut, installed-apps entry and `.couch` type point at it. **[laptop]** it
   actually shows in each place and is readable at small sizes.
2. **Install.** Double-clicking `couch-bonbon-setup-<version>.exe` installs for the current user **without an admin
   password**, into `%LOCALAPPDATA%\Programs\Couch Bonbon\`. Pages: welcome → (optional) desktop shortcut checkbox,
   off by default → install with progress → finish, with "Start Couch Bonbon now" ticked.
   - Start menu gets **Couch Bonbon**. `.couch` files open with it straight away, before its first start, unless you
     had turned off "Open .couch files with Couch Bonbon" in Settings (an update respects that).
   - **[CI]** silent install: files, shortcut, `.couch` type. **[laptop]** the pages, the finish-page start.
   - The SmartScreen warning ("Windows protected your PC") still appears, because the installer isn't signed (see
     Out of scope). README says what to click.
3. **Installed apps.** Couch Bonbon appears in Settings → Apps → Installed apps with its icon, version and size, and
   can be uninstalled from there. **[CI]** the entry's name, version, icon and uninstall command. **[laptop]** it shows
   in Settings.
4. **Update.** Running a newer installer replaces the program and the bundled games, and **keeps settings, saves and
   installed games**. A bundled game dropped from the new version doesn't linger. If Couch Bonbon or one of its games
   is running, the installer asks you to close it first (and offers to close it). **[CI]** the update and the kept
   data. **[laptop]** the "close it first" prompt, unless a spike shows the windowed launcher can run on the CI runner
   (then CI checks it too).
5. **No downgrade.** Running an older installer over a newer install says "A newer version (X) is already installed"
   and stops. The same version installs again (a repair). **[CI]**
6. **Uninstall.** Removes the program folder, shortcuts, the installed-apps entry and the `.couch` file type (only if
   it still points at this install). It asks one question, with **No** as the default: **"Also remove your saves,
   settings and installed games? This also removes them for a portable copy of Couch Bonbon on this PC."** Yes deletes
   both data folders listed above. A silent uninstall keeps them unless given `/REMOVEDATA`.
   - **If Couch Bonbon is running**, uninstall stops with "Close Couch Bonbon first" (the launcher holds a file lock,
     not a named mutex, so the uninstaller checks whether the launcher's exe can be opened for writing).
   - **[CI]** silent uninstall with and without `/REMOVEDATA`, every data folder checked; uninstall refused while
     the launcher's exe is held open. **[laptop]** the question itself.
7. **Zip and installer side by side.** The portable zip still works. Whichever launcher you start last owns
   double-click for `.couch` files (unchanged from Phase 8); uninstalling the installed copy doesn't break a portable
   one's registration. **[CI]** registration left alone when it points elsewhere.
8. **CI builds the installer** and uploads it as an artifact next to the zip.

## What gets built
### A. Icon
- **Design:** our own drawing, made in code like the rest of the art (D-010): a rounded square in the launcher's
  colours with a simple "bonbon" (a wrapped sweet) mark, readable at 16×16. **I'll show you three candidates rendered
  at real sizes on a mock taskbar and Explorer list; you pick one.** A small script (`docs/tools/draw_icon.py`) draws it, so it can
  be changed later.
- **Files:** `crates/couch_launcher/assets/icon/couch_bonbon.ico` (16 to 256 px; a simpler drawing below 32 px) and a 256 px PNG.
- **On the exe:** a `build.rs` in `couch_launcher` embeds the `.ico` when the **target** is Windows
  (`CARGO_CFG_TARGET_OS`, not `cfg!(windows)`, because `build.rs` runs on the build machine), using the `winresource`
  crate. If no resource compiler is found (for example the `x86_64-pc-windows-gnu` lint check in this build
  environment without `windres`), it prints a warning and builds without the icon instead of failing.
- **On the window (first spike of step 1):** on Windows the embedded exe icon may already give the window and
  taskbar their icon; check that first. Where it doesn't (Linux, or if Windows needs it), set it at start through
  Bevy 0.20's main-thread `WINIT_WINDOWS` (`bevy_winit/src/lib.rs:56`, `get_window`) and winit's `set_window_icon`,
  decoding the embedded PNG the way `app/art.rs` already decodes cover art. If the spike fails, the exe icon alone is
  enough for Windows and the window icon becomes a deviation.
- **`.couch` files:** `DefaultIcon` (`filetype.rs`) points at the launcher's own icon (`"<exe>",0`), so Explorer
  shows it.
- **Launcher flags for the installer:** `--register-filetype` (applies the saved "Open .couch files" setting, on by
  default, exactly as a normal start does) and `--unregister-filetype` (removes it only if it points at this exe).
  Both reuse `filetype.rs`, which Windows CI already tests, and exit without opening a window. So **the registry keys
  are written in one place**, not copied into the installer script. The three bundled games keep their own exes without an icon (they're started by the launcher, not by you).

### B. Installer script — `installer/couch_bonbon.iss`
- `AppId` is a fixed GUID (never changes, so updates find the old install); name **Couch Bonbon**; publisher
  **Couch Bonbon**; version from the launcher crate, passed in by xtask.
- `PrivilegesRequired=lowest` (current user, no admin), `DefaultDirName={localappdata}\Programs\Couch Bonbon`,
  64-bit only, Windows 10 or later.
- Files: everything in `dist\couch_bonbon\`. `[InstallDelete]` clears the old `games\` first, so dropped games don't
  linger.
- Shortcuts: Start menu always; desktop as an unticked option.
- File type: after installing, run `couch_launcher.exe --register-filetype`; before uninstalling, run
  `--unregister-filetype`. The script writes no `.couch` keys itself.
- Running program: `CloseApplications` (Windows Restart Manager) on the launcher and game exes during install, with a
  clear message. Uninstall checks separately (Restart Manager doesn't cover it) and stops with "Close Couch Bonbon
  first".
- Small `[Code]` checks: refuse an older version over a newer one; the launcher-running check before uninstall; the
  uninstall question (No by default); `/REMOVEDATA` for silent runs. Removing data deletes exactly
  `{userappdata}\couch_bonbon` and `{localappdata}\couch_bonbon`, never anything else.
- Finish page: "Start Couch Bonbon now".
- License page: none (MIT/Apache licences are installed next to the program instead).

### C. Build and CI
- `cargo xtask installer`: after `release`, runs the Inno compiler (`ISCC.exe`) on the script with the version and
  paths, producing `dist\couch-bonbon-setup-<version>-windows-x64.exe`. On Linux it says the installer is Windows-only
  and exits cleanly.
- Windows CI: use Inno Setup 6 at a fixed version. If the runner image already has `ISCC.exe`, check its version;
  otherwise download that version and verify its checksum. Build the installer and upload it as artifact
  `couch-bonbon-setup-windows-x64`.
- **CI install test** (a PowerShell script, `installer/test.ps1`), run in a fresh runner each time:
  1. Silent install. Check: files in place; the installed-apps entry (name, version, icon); the Start menu `.lnk`;
     the `.couch` keys point at the installed exe.
  2. `couch_launcher.exe --self-check` from the installed folder finds the three games; `--check-launch` starts them.
  3. Put a marker file in each data folder: `config\`, `saves\`, `packages\`, `logs\` and
     `%LOCALAPPDATA%\couch_bonbon\unpacked\`. Turn the "Open .couch files" setting off in `launcher.toml`.
  4. Put an extra folder in the installed `games\` (standing in for a game dropped from a new version), then install
     a higher test version (`cargo xtask installer --version 99.0.0`). Check: the program updated, every marker
     untouched, the extra game gone, and the `.couch` type **not** registered (the setting was off). Turn the
     setting back on.
  5. Run the lower-version installer. Check: it refuses (non-zero exit code) and changes nothing.
  6. Hold the launcher's exe open (a PowerShell file handle) and run the silent uninstall. Check: it refuses and
     nothing is removed. Release the handle.
  7. Point the `.couch` type at another path (as a portable copy would), then silent uninstall. Check: folder,
     shortcuts and installed-apps entry gone; every marker still there; the other path's registration left alone.
  8. Install, then uninstall with `/REMOVEDATA`. Check: both data folders are gone, and nothing outside them.
  9. Spike: can the windowed launcher start on the runner (no GPU)? If yes, install over it running and check the
     installer closes it; if no, that check stays on the laptop list.
- The zip build and its checks stay unchanged.

### D. Docs
- README "Getting it onto the laptop": the installer becomes Option A; the zip becomes "portable".
- `README.txt` in the zip mentions the installer. `docs/PACKAGING.md` unchanged (games don't change).
- The plan's status, deviations, and a digest.

## Defaults the owner can veto
- Install location `%LOCALAPPDATA%\Programs\Couch Bonbon\`, current user only, no admin password.
- Desktop shortcut **off** by default; "Start Couch Bonbon now" **on** by default.
- Uninstall keeps saves, settings and installed games unless you say otherwise; the question defaults to **No**.
- Publisher name shown in Windows: **Couch Bonbon**.
- Same-version reinstall allowed (repair); older-over-newer refused.

## Design notes
- **Version numbers:** the workspace is still 0.1.0, so every build has the same version. The installer would treat
  every CI build as a "repair". That's fine for testing on your laptop; real releases should bump the version. This
  phase doesn't add a release process (see Out of scope).
- **Running programs:** the launcher holds `launcher.lock` while running (Phase 8). Installing relies on Restart
  Manager to find the running exe; uninstalling has its own check. Whether CI can run the windowed launcher is a
  spike (step 9 of the test); otherwise your laptop checks it.
- **The data folders are never touched by install or update.** Only the uninstall "remove" answer deletes them:
  `%APPDATA%\couch_bonbon\` and `%LOCALAPPDATA%\couch_bonbon\`, never a portable `COUCH_BONBON_HOME`.

## Risks
- **I can't build or run the installer in this build environment** (it's Linux; Inno Setup is Windows-only). Every
  installer step is checked only in Windows CI and on your laptop. The CI test (C) is there to make up for that.
- **SmartScreen:** an unsigned installer from the internet gets a stronger warning than the zip did. Signing costs
  money and needs an identity check; out of scope.
- **Icon embedding** needs a resource compiler on Windows (present with the MSVC toolchain on CI and your laptop; a
  build from source on a machine without it would fail). If that happens, the build skips the icon with a warning
  rather than failing.
- **Icon refresh:** Explorer caches icons; an existing `.couch` file may keep the old generic icon until Explorer
  refreshes (sign out or wait). Noted in README.

## Build order
1. Spikes: the exe icon on the window; the window-icon code if needed. Icon candidates → your pick → `.ico` and
   PNG, embedded (re-run the Windows lint check here); `.couch` `DefaultIcon`.
2. `--register-filetype` / `--unregister-filetype` with tests; installer script and `cargo xtask installer`.
3. CI: Inno Setup, build, artifact.
4. CI install test (all nine steps).
5. Docs, screenshots of the icon, digest.

## Out of scope
- Signing the installer or programs (code-signing certificate).
- Automatic updates or "a new version is available" in the launcher.
- Publishing on GitHub Releases or a website (a later small step; the repo is public now).
- Installing for all users (admin), MSI or Store packages.
- Linux packages (AppImage, .deb, Flatpak); Linux keeps the zip.
- Icons for the bundled game exes; per-game icons from manifests.

## Advisor review (pre-execution) — folded in
- Uninstall while the launcher runs is refused with a clear message, checked in CI (exit criterion 6, test step 6).
- "Install over a running launcher" was claimed as CI-tested but wasn't in the test. It is now a spike (step 9), or a
  laptop check.
- The `.couch` keys are written only by `filetype.rs`, through two launcher flags, not copied into the installer
  script. An update respects the Settings switch.
- "Remove my data" is listed folder by folder, including the unpacked games in `%LOCALAPPDATA%`. The question says it
  also affects a portable copy on the same PC. CI checks each folder.
- The exit criteria say which checks CI does and which need your laptop.
- Facts checked before relying on them: Bevy 0.20 window access (`WINIT_WINDOWS`), PNG decoding (`art.rs`), the
  `build.rs` target check, and Inno Setup on the runner pinned with a checksum.

