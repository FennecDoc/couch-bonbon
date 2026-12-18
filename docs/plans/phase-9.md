# Phase 9 Plan — Installing Couch Bonbon Itself

**Draft for the owner's approval.**

Branch: `phase-9/installer`. Comes from the owner (December 2026). Phase 8 made games install like a finished product,
with a double-click. **Couch Bonbon itself is still a zip** that you unpack, keep together and start from inside its
folder. Nothing goes in the Start menu, Windows doesn't list it as an installed app, and the launcher, its window and
`.couch` files show a generic icon (a Phase 8 deviation).

This phase gives Couch Bonbon a **Windows installer** and an **icon of its own**. The zip stays as the portable
option (for example a USB stick).

What exists already, and is reused unchanged:
- **The program and your data are already separate (D-012).** Settings, saves and installed games live in
  `%APPDATA%\couch_bonbon\`. The program folder holds only the launcher and the three bundled games in `games\`. So an
  update can replace the program folder outright, and uninstalling it never touches saves.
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

## Exit criteria
On a Windows laptop with no previous Couch Bonbon:

1. **Icon.** Couch Bonbon has its own icon: on `couch_launcher.exe`, the launcher window and taskbar, the Start menu
   shortcut, the installed-apps entry, the installer itself, and `.couch` files in Explorer.
2. **Install.** Double-clicking `couch-bonbon-setup-<version>.exe` installs for the current user **without an admin
   password**, into `%LOCALAPPDATA%\Programs\Couch Bonbon\`. Pages: welcome → (optional) desktop shortcut checkbox,
   off by default → install with progress → finish, with "Start Couch Bonbon now" ticked.
   - Start menu gets **Couch Bonbon**. `.couch` files open with it straight away, before its first start.
   - The SmartScreen warning ("Windows protected your PC") still appears, because the installer isn't signed (see
     Out of scope). README says what to click.
3. **Installed apps.** Couch Bonbon appears in Settings → Apps → Installed apps with its icon, version and size, and
   can be uninstalled from there.
4. **Update.** Running a newer installer replaces the program and the bundled games, and **keeps settings, saves and
   installed games**. A bundled game dropped from the new version doesn't linger. If Couch Bonbon or one of its games
   is running, the installer asks you to close it first (and offers to close it).
5. **No downgrade.** Running an older installer over a newer install says "A newer version (X) is already installed"
   and stops. The same version installs again (a repair).
6. **Uninstall.** Removes the program folder, shortcuts, the installed-apps entry and the `.couch` file type (only if
   it still points at this install). It asks one question, **"Also remove your saves, settings and installed games?"**,
   with **No** as the default. A silent uninstall always keeps them.
7. **Zip and installer side by side.** The portable zip still works. Whichever launcher you start last owns
   double-click for `.couch` files (unchanged from Phase 8); uninstalling the installed copy doesn't break a portable
   one's registration.
8. **CI checks every one of 2–6 automatically** on Windows (silent install, start, update, refusal, uninstall), and
   uploads the installer as an artifact next to the zip.

## What gets built
### A. Icon
- **Design:** our own drawing, made in code like the rest of the art (D-010): a rounded square in the launcher's
  colours with a simple "bonbon" (a wrapped sweet) mark, readable at 16×16. **I'll show you three candidates rendered
  at real sizes on a mock taskbar and Explorer list; you pick one.** A small script (`tools/icon/`) draws it, so it can
  be changed later.
- **Files:** `assets/icon/couch_bonbon.ico` (16, 24, 32, 48, 64, 128, 256 px) and a 256 px PNG.
- **On the exe:** a `build.rs` in `couch_launcher` embeds the `.ico` on Windows (`winresource` crate, Windows target
  only; no effect on Linux).
- **On the window:** the launcher sets its window icon at start through Bevy's winit window (`set_window_icon`), so
  the taskbar shows it on Windows and Linux.
- **`.couch` files:** `DefaultIcon` (`filetype.rs`) points at the launcher's own icon (`"<exe>",0`), so Explorer
  shows it. The three bundled games keep their own exes without an icon (they're started by the launcher, not by you).

### B. Installer script — `installer/couch_bonbon.iss`
- `AppId` is a fixed GUID (never changes, so updates find the old install); name **Couch Bonbon**; publisher
  **Couch Bonbon**; version from the launcher crate, passed in by xtask.
- `PrivilegesRequired=lowest` (current user, no admin), `DefaultDirName={localappdata}\Programs\Couch Bonbon`,
  64-bit only, Windows 10 or later.
- Files: everything in `dist\couch_bonbon\`. `[InstallDelete]` clears the old `games\` first, so dropped games don't
  linger.
- Shortcuts: Start menu always; desktop as an unticked option.
- Registry: the same `.couch` keys as `filetype.rs` (shared names, so they can't drift). Uninstall removes them only if
  the command still points at this install.
- Running program: `CloseApplications` (Windows Restart Manager) on the launcher and game exes, with a clear message.
- Small `[Code]` checks: refuse an older version over a newer one; the uninstall question (No by default, skipped in
  silent mode).
- Finish page: "Start Couch Bonbon now".
- License page: none (MIT/Apache licences are installed next to the program instead).

### C. Build and CI
- `cargo xtask installer`: after `release`, runs the Inno compiler (`ISCC.exe`) on the script with the version and
  paths, producing `dist\couch-bonbon-setup-<version>-windows-x64.exe`. On Linux it says the installer is Windows-only
  and exits cleanly.
- Windows CI: install Inno Setup at a fixed version, build the installer, upload it as artifact
  `couch-bonbon-setup-windows-x64`.
- **CI install test** (a PowerShell script, `installer/test.ps1`), run in a fresh runner each time:
  1. Silent install. Check: files in place; the installed-apps entry (name, version, icon); the Start menu `.lnk`;
     the `.couch` keys point at the installed exe.
  2. `couch_launcher.exe --self-check` from the installed folder finds the three games; `--check-launch` starts them.
  3. Put a fake save, setting and user package in `%APPDATA%\couch_bonbon\`.
  4. Install again with a higher test version (built with `/DTestVersion`). Check: the program updated, the fake data
     untouched, a removed bundled game gone.
  5. Run the lower-version installer. Check: it refuses (non-zero exit code) and changes nothing.
  6. Silent uninstall. Check: folder, shortcuts, installed-apps entry and `.couch` keys gone; the fake data still
     there.
  7. Install and uninstall with the "remove my data" switch (`/REMOVEDATA`). Check: the data is gone too.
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
- **Running programs:** the launcher holds `launcher.lock` while running (Phase 8). The installer relies on Restart
  Manager to find the running exe; the CI test covers installing while the launcher runs.
- **The data folder is never touched by install or update.** Only the uninstall "remove" answer deletes it, and only
  `%APPDATA%\couch_bonbon\`, never a portable `COUCH_BONBON_HOME`.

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
1. Icon candidates → your pick → `.ico` and PNG, embedded in the exe and set on the window; `.couch` `DefaultIcon`.
2. Installer script and `cargo xtask installer`.
3. CI: Inno Setup, build, artifact.
4. CI install test (all seven steps).
5. Docs, screenshots of the icon, digest.

## Out of scope
- Signing the installer or programs (code-signing certificate).
- Automatic updates or "a new version is available" in the launcher.
- Publishing on GitHub Releases or a website (a later small step; the repo is public now).
- Installing for all users (admin), MSI or Store packages.
- Linux packages (AppImage, .deb, Flatpak); Linux keeps the zip.
- Icons for the bundled game exes; per-game icons from manifests.
