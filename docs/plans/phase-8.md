# Phase 8 Plan — Installing Games from the Launcher

**Approved by the owner on 18 December 2026, with double-click (E), and with the player choosing where to look
(a folder browser) instead of an automatic search (D-038).**

Branch: `phase-8/install-from-launcher`. Comes from the owner (December 2026): today a `.couch` file is "installed" by
copying it into the packages folder by hand. The owner wants **installing from the launcher itself**, so it feels like
a finished product.

What exists already, and is reused unchanged:
- `couch_archive::inspect` checks a `.couch` file (names, sizes, manifest, declared programs) **without unpacking it**
  (`crates/couch_archive/src/lib.rs:208`).
- The launcher unpacks any new `.couch` file in the packages folder on a background thread and shows it as "Getting
  ready…" meanwhile (`crates/couch_launcher/src/unpack.rs`, `app/mod.rs:121`). It also deletes unpacked copies of
  archives that are gone.
- When two packages share an id, the library keeps one: ready, then the higher version, then a folder over a `.couch`,
  then the user copy (`registry.rs:239`).

So installing comes down to **putting a checked file into the packages folder safely**. Unpacking stays where it is.
Most of the new work is screens.

## Status (A–E built)
| Item | Result | Evidence |
|---|---|---|
| A. Install step | Done | 13 tests in `install.rs`: every status in the table; copy, re-check of the copy and rename; the source untouched; a source that changes after checking and a cancelled copy leave nothing behind (running out of space takes the same clean-up path, not tested separately); Reinstall really unpacks again; Update keeps the old version until the new one is Ready and for good if unpacking fails; the file just installed is never deleted; leftovers cleaned at start. Each safety rule was broken on purpose once and a test failed. |
| B. Add games (folder browser) | Done | `browse.rs` tests (Places order, recent folders, hidden entries, 500-entry limit, unreadable folder, stale replies dropped); end to end on the virtual screen: tile → Places → Downloads (covers and every status) → confirm → copy → Done, the new card focused; an update unpacks 1.2, then 1.0 is deleted. Copying with progress (a 600 MB file), cancel part way (nothing left behind) and a file cut short after confirming (Failed, nothing left behind) run end to end. Headless state test: a file from outside reaches its confirmation, nothing is copied before Confirm, then it installs, the original is kept, the new card is focused and its folder remembered; opening is refused while Settings is open. Screenshots at 100% and 175%. |
| C. Game options and Remove | Done | `<Alt>` on a card → Game options → confirm → removed: files, unpacked copy and index entry gone, "Recently played" updated, saves kept (end to end and tests); bundled and folder games say why they can't be removed; Remove waits while copying or unpacking. Headless state test on a played game (files gone, Recently played and `launcher.toml` updated, saves kept, the notice). A damaged file can be removed; removing nothing is reported as a failure (test). |
| D. Drag and drop | Done | test of what a dropped file or folder opens; the drop sends the same request as E, checked end to end there (a drop itself can't be made on the virtual screen). |
| E. Double-click | Done | lock and inbox tests; a real second launcher process with `--install` hands its file over and exits (Linux and Windows CI); end to end: the running launcher opened that file's confirmation, also over the open quit dialog (Confirm then installed, it didn't quit); polling waits while Settings is open (test); old requests are dropped at start; registry entries tested on Windows CI under a test key (register, moved launcher, unregister, another app's `.couch` left alone). |
| Found end to end and fixed | Done | an installed update was never unpacked while the older working copy hid it in the library (`scan_with_pending`, with a test). From the advisor's review of the result: Remove reported success for a damaged file it couldn't match; a request left from an earlier run would open on the next start; a drop over Settings opened Add games under it; closing a dialog could take the focus scope from Add games. All fixed. |

### Deviations
- The folder list draws every row (at most 500) and scrolls the focused row into view (`ScrollIntoView` in
  `couch_core`), instead of a windowed list.
- Cancelling a copy is the Cancel button or `<Back>` at once, without a "Cancel install?" question (the copy is
  short and leaves nothing behind).
- "Update (1.0.0 → 1.1.0)" reads "Update from 1.0.0 to 1.1.0": the UI font has no arrow.
- The Settings row is a small generic "app On/Off row" in the core settings menu, shown only on Windows. At 175% its
  label wraps to two lines.
- Windows isn't told to refresh file icons after registering (that needs an API call outside `winreg`); Explorer
  shows the icon after its next refresh. Opening works at once.
- The file type's icon is the launcher program's first icon, but the launcher has no icon of its own yet, so Explorer
  shows a generic one.
- A file that changes after checking is refused only if the copy is no longer the same valid game (another id or
  version, or damaged). Extra bytes after a zip's end leave it the same game, so it installs.
- Not verifiable here: Explorer double-click itself, bringing the window forward, the taskbar flash, and real USB
  sticks (tested with folders).

## Exit criteria
- **A. Install step (no Bevy, `couch_launcher/src/install.rs`).** Shared by every way in (B, C, D).
  - **Check:** `inspect` the file with the existing limits, then compare it with the library. Each file gets one
    status:

    | Status | When | Can install? |
    |---|---|---|
    | New | no game with this id | Yes: "Install" |
    | Update | installed version is lower | Yes: "Update from 1.0.0 to 1.1.0" |
    | Reinstall | same version installed from a `.couch` | Yes: "Reinstall" (repairs a damaged copy, see below) |
    | Older | installed version is higher | No: "A newer version is installed (1.1.0)" |
    | Comes with Couch Bonbon | same or higher version is bundled in `games/` | No |
    | A developer folder is in use | a package folder with this id, same or higher version | No: "A developer copy is in use (<path>)" |
    | Needs a newer Couch Bonbon / Made for an older one | contract mismatch (existing wording) | No |
    | Not for this computer | no entrypoint for this OS | No |
    | Damaged / unsafe / too large | `inspect` failed (existing `unpack::friendly` wording) | No |

  - **Copy:** into the packages folder as `.installing-<id>.tmp`. Then `inspect` the **copy** again, which catches a
    USB stick pulled out or a download still being written. Then rename it to `<id>-<version>.couch` (the naming
    `cargo couch` uses, without the platform: the file was already checked for this computer). If a file of that
    name is already there (Reinstall), the old one is replaced by the rename. A failed or cancelled copy deletes the
    temporary file and leaves the library as it was. Leftover `.installing-*` files are deleted at launcher start.
  - **Update keeps the old version until the new one works.** Both archives sit side by side; the existing duplicate
    rule shows the working (Ready) one, so the old version stays playable while the new one shows "Getting ready…".
    **Only when the new entry is Ready** does the launcher delete the other `.couch` files with the same id (found
    through the unpack index; never the file just installed) and their unpacked folders. If unpacking the new one
    fails (disk full, antivirus), the old version stays and the new file's card says why.
  - **Reinstall really repairs:** the same file has the same hash, so it maps to the same unpacked folder, which the
    unpacker would treat as done. Reinstall therefore first removes that id's index entry and unpacked folder, so the
    unpacker starts fresh.
  - **The original file is never changed, moved or deleted.** Nothing from the file runs during install.
  - **Progress:** copied bytes and total, read on the UI thread. Copying is cancellable between 1 MiB chunks.
  - **Out of disk space** (or any write error) shows a plain message ("Not enough space on this computer to install
    Deep Space TV (needs 1.2 GB)") and cleans up. Size needed = archive size + unpacked size, from `inspect`.
  - **Folder packages** (a developer's unpacked folder with the same id) are never touched. When one is at the same
    or a higher version, install is not offered (the library would keep showing the folder).
  - The background unpacker then does the rest. The installed game shows "Getting ready…", then becomes playable, and
    the focus moves to its card.

- **B. "Add games" screen (the main way in, controller only).**
  - **Reached from** an **"Add games" tile** at the end of the Library row (always there; the only tile when the
    library is empty, replacing today's "No games found" text with "<Confirm> Add games"), and a hint-bar entry.
  - **Every button named on screen comes from the glyph system** (`glyph_face`, Phase 7 fixes), so it reads A on a
    Switch Pro, Cross on a DualSense and so on. This plan writes `<Confirm>`, `<Back>`, `<Alt>` (left face button)
    and `<Extra>` (top face button) instead of letters.
  - **The player chooses where to look** (owner's choice at approval), with a controller-driven folder browser:
    - **Places** (first page): **Recent folders** (the last 5 folders a game was installed from, remembered in
      `launcher.toml`), **Downloads**, **Desktop** (`directories::UserDirs`), and **each drive** (Windows: drive
      letters that exist, shown as "Drive E:"; Linux: `/`, home, `/media/<user>/*`, `/run/media/<user>/*`).
    - **Inside a folder:** its subfolders first, then the `.couch` files in it (any letter case), alphabetical.
      `<Confirm>` opens a folder or picks a file; `<Back>` goes up one level, and from Places back to the library.
      The current path is shown at the top. Hidden and system folders are left out; at most 500 entries per folder
      are listed ("and 120 more", with a note to use a smaller folder).
    - **Nothing is searched automatically.** A folder is read only when the player opens it, on a background thread
      ("Opening Drive Z:…", `<Back>` leaves without waiting), so a slow network drive never blocks the screen.
    - **Places are built off the UI thread too:** checking which drive letters exist is itself disk and network I/O
      (a disconnected network drive can block for seconds). Recent folders, Downloads and Desktop show at once;
      drives fill in as they answer. A: and B: are skipped.
    - **One short-lived thread per folder opened**, tagged with a request number; a result whose number is stale is
      dropped. So a stuck drive never holds up the next folder. Each file's details (`inspect`) are read on that same
      thread under the same rule, so leaving a folder of large files on a slow stick is instant too.
    - **Hidden and system folders** are left out by their file attributes on Windows (`MetadataExt::file_attributes`,
      std) and by a leading dot on Linux.
    - **Long lists:** the UI kit has no vertical scrolling list yet (the library rows scroll sideways only). Step 3
      adds one to `couch_core`: it draws only the rows that fit and moves its window with the focus, so 500 entries
      cost no more than 12.
    - The packages folder, `games/` and the unpack cache can be browsed but their files are marked "Already in your
      library" (not offered).
    - A folder with no `.couch` files and no subfolders says "No game files here".
  - **Each file shows** cover art (read from inside the archive, `metadata/` hero or icon, decoded on the background
    thread; placeholder initials when missing), name, version, size, where it is, and its status from A.
  - **`<Confirm>` on a file:** a confirmation with the status line and size, then a progress bar, then "Installed
    Deep Space TV" and back to the library with the new card focused. **`<Back>`** cancels at any point (during the
    copy: "Cancel install?").
  - **`<Extra>`** reads the open folder again (for a USB stick plugged in after opening it).
  - Works with keyboard backup like every other screen (Phase 6).

- **C. Remove a game.**
  - **Game options:** `<Alt>` on a library card opens a small menu: "Remove from library" and "Cancel". Shown in the
    hint bar.
  - **Remove** asks to confirm ("Remove Deep Space TV? Your saves are kept."), then deletes **every** `.couch` file
    with that id in the packages folder (so a hand-copied older one doesn't reappear), **removes their index entries
    and unpacked folders itself** (the unpack worker only runs when something is pending, so it would not clean up),
    and drops the game from "Recently played".
  - **Saves are always kept**, so reinstalling continues where the player left off.
  - **Bundled games** say "Comes with Couch Bonbon and can't be removed". **Folder packages** say "This game is a
    folder at <path>; remove it there". Neither is deleted by the launcher.
  - After removing, if another copy with the same id remains (e.g. a bundled older version), it appears in its place.

- **D. Drag and drop (mouse bonus).** Dropping a `.couch` file on the launcher window goes straight to that file's
  install confirmation. Dropping a folder opens the browser at that folder. Uses Bevy's `FileDragAndDrop`.
  **Recent folders** remember the folder a game was actually installed from, whichever way it was chosen (browser,
  drop or double-click).

- **E. Double-click a `.couch` file (Windows; a separate yes/no for the owner, built last).**
  - **Never installs by itself:** a double-clicked file, `--install <path>` and anything in the inbox only ever open
    the Add games confirmation for that file. The player still presses `<Confirm>`.
  - **File type:** the launcher registers `.couch` for the current user only (`HKCU\Software\Classes`, no admin
    rights), with the launcher's icon and the open command `"<launcher.exe>" --install "%1"`. It re-registers when
    the launcher has moved (the release is a zip that can be unpacked anywhere). A Settings row **"Open .couch files
    with Couch Bonbon"** (On by default) turns it off and removes the registration. New dependency: `winreg`
    (Windows only, safe API; no new `unsafe`).
  - **One launcher at a time:** the running launcher holds a lock on `<data>/launcher.lock` (`File::try_lock`, std).
    A second launcher started with `--install <path>` finds the lock taken, writes the path into `<data>/inbox/`, and
    exits. The running launcher checks the inbox about twice a second and goes straight to that file's install
    confirmation.
    The lock is released by the OS if the launcher crashes, so it can't go stale. A second plain start just exits
    (logged).
  - **While a game is running** the request waits in the inbox and opens when the player returns to the library.
  - **Bringing the launcher to the front** is best effort: Windows may only flash its taskbar button.
  - Linux gets `--install <path>` too, but no file-type registration this phase.

- **Tests:**
  - Install: every status in A's table; copy, re-check and rename; on Update the old version stays playable while the
    new one unpacks and is removed only once the new one is Ready; **unpacking the new one fails → the old one is
    kept** and the new card says why; Reinstall really unpacks again (a deleted file inside the unpacked copy comes
    back); the file just installed is never deleted; the source file is untouched (size, time and hash compared); a
    truncated source and a cancelled copy leave no files behind; a folder package with the same id is untouched;
    leftover temporary files are cleaned at start.
  - Folder browser (no Bevy): Places list (recent folders first, missing ones dropped, at most 5); a folder lists
    subfolders then `.couch` files in any letter case; hidden folders left out; the 500-entry limit; up one level
    stops at Places; an unreadable folder shows a message instead of failing; files in the packages folder are
    marked "Already in your library"; a listing that never returns doesn't block the next open or `<Back>`; a stale
    result is dropped; Recent folders load from an old `launcher.toml` without the field (serde default) and missing
    folders are dropped.
  - Remove: deletes every same-id archive in the packages folder, **and its index entries and unpacked folders**
    (checked without the unpack worker running); refuses bundled and folder packages; "Recently played" updated;
    saves untouched.
  - Prompts: the Add games tile, empty-screen line and game options hint show the right button for each controller
    family (Switch Pro, DualSense, Xbox-style, keyboard).
  - Headless launcher flows: open Add games from the tile, install with `<Confirm>`, the card appears and is focused;
    Remove from game options; a dropped file opens the screen with it selected. **The launcher has no headless test
    of its library screen yet** (`tests/handover.rs` covers launching only), so building that harness is part of
    step 3. If the full UI can't run headless, the screens' state logic is tested without drawing and the flows are
    checked with screenshots instead.
  - Hand-off (E): a second process with `--install` writes to the inbox and exits; the first picks it up; the lock
    test runs on Windows CI too.
  - Clippy and fmt clean (Linux and the Windows target). Windows CI green.
- **Screenshots** (100% and 175% text size): the Add games tile, the screen with several statuses, the progress bar,
  "Installed", the game options menu and the remove confirmation.
- **Docs:** D-038 (installing and removing from the launcher; extends D-025, where `.couch` files are only picked up
  from the packages folder). README and release `README.txt` ("Adding games"). `docs/PACKAGING.md` (how players install).
  Phase 8 digest with a short laptop test.

Not verifiable here: Windows Explorer double-click, the taskbar flash, and real USB sticks (tested with folders).

## Defaults the owner can veto
1. **Where it looks: the player chooses** (owner's change at approval). A folder browser starting from Recent
   folders, Downloads, Desktop and the drives. Nothing is searched automatically.
2. **No downgrades:** an older version than the installed one is shown but not offered. Remove first to go back.
3. **Saves are always kept** on Remove. Deleting saves is not offered this phase.
4. **The original file is left where it was** (not moved or deleted after installing).
5. **Double-click (E): approved.** On by default for the current Windows user, with a Settings row to turn it off.

## Design notes
- **Screens:** the Add games screen is a full-screen layer like the library, using the existing focus ring,
  `FitToScreen` and hint bar. The game options menu and confirmations reuse the existing `Dialog` (`library.rs:134`),
  with new variants.
- **Calm mode (Phase 7):** progress updates and folder listings count as visible changes, so the launcher redraws at
  full rate only while something moves.
- **Background work:** one worker thread for reading a folder (the open folder's listing and each file's details) and one for copying (shared
  progress counters, cancel flag), the same pattern as the unpack worker. The unpack worker is started after an
  install as it is today.
- **Why copy, not move:** a file on a USB stick or in Downloads stays the player's. Copying also means a pulled-out
  stick never leaves half a game in the library.
- **Cover art from the archive:** read the one image entry into memory (size-limited to 8 MiB) and decode it with
  Bevy's image loader on the background thread.

## Risks
- **Opening a slow or disconnected network drive** can take a long time. It is read on the background thread, the
  screen says "Opening Drive Z:…", and `<Back>` leaves at once (the late result is ignored).
- **Reading details of many files:** each `.couch` in an open folder is inspected for its name, version and status.
  Files are listed by name at once and their details fill in as they are read, so a folder of large files stays
  usable.
- **Large games on slow USB sticks:** a 2 GB copy can take minutes. Progress, cancel, and the re-check after copying
  keep it safe.
- **Antivirus scanning the new file** may slow the copy or the first unpack. Nothing to do but show progress.
- **File-type registration (E) may be overridden by the player's own choice** in Windows' "Open with" settings. That
  choice wins; `--install` still works.
- **Single-instance lock (E)** changes today's behaviour: starting the launcher twice now keeps one. A crash releases
  the lock.

## Build order
1. Install step (A) with tests.
2. Folder browser model (Places, listing, up/down) with tests.
3. Vertical list in `couch_core`, then the Add games screen and tile (B), with headless flow tests and screenshots.
4. Game options and Remove (C), with tests and screenshots.
5. Drag and drop (D).
6. Double-click and the one-launcher lock (E), with the Windows CI test.
7. Docs, digest, CI.

## Out of scope
- Signed packages and an "unverified publisher" warning.
- Downloading games from the internet or a catalog.
- Moving games to another drive, or choosing where games are installed.
- Deleting saves; cloud saves.
- Linux file-type registration.

## Advisor review (pre-execution) — folded in
- Remove would have left the unpacked copy behind: the unpack worker only runs when something is pending. Remove now
  deletes index entries and unpacked folders itself (tested without the worker).
- Reinstall would not have repaired anything: the same file maps to the same unpacked folder, which counts as done.
  Reinstall now clears that id's index entry and folder first (tested by deleting a file from the unpacked copy).
- Update deleted the working version before the new one was unpacked. The old version now stays until the new one is
  Ready, and stays for good if unpacking fails (tested).
- Button letters were wrong for the Switch Pro (the left face button is Y there, the top one X). Every prompt now comes
  from the glyph system, with a per-controller test.
- Smaller: a "developer folder in use" status; Remove deletes every same-id archive; double-click and the inbox only
  open the confirmation; double-click is a separate yes from the owner; the launcher library has no headless harness
  yet, so building one is part of the work.
- Second review, of the folder browser (owner's change at approval): Places are built off the UI thread (probing drive
  letters can block); one short-lived thread per folder opened with stale results dropped; D and E go straight to the
  file's confirmation, a dropped folder opens the browser there; Windows hidden/system folders by attribute; the UI kit
  needs a vertical list (step 3); Recent folders load from an old `launcher.toml`.
