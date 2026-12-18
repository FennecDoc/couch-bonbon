//! The "Add games" screen (Phase 8, D-038): the player browses to a `.couch` file, confirms,
//! and it is copied into the packages folder with a progress bar. The browsing and installing
//! logic lives in [`crate::browse`] and [`crate::install`]; this is the Bevy front end.
//!
//! Every disk read runs on a background thread; this module only polls for replies, so a
//! slow drive never stalls the screen. Opened from the library's "Add games" tile, by
//! dropping a file or folder on the window, or by a double-clicked `.couch` file. A file
//! opened those ways only ever reaches the confirmation: the player still confirms.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, atomic::Ordering, mpsc},
};

use bevy::{input_focus::InputFocus, prelude::*};
use couch_archive::Limits;
use couch_core::{
    prelude::*,
    ui::{FitToScreen, ModalScope, ScrollIntoView, bold_text, hint_bar, item_node, text},
};

use super::{
    LauncherData, Library, UnpackWorker,
    art::ArtSlot,
    handover::Running,
    library::{LibraryNotice, Selected},
};
use crate::{
    browse::{self, Browser, Job, Location, PlaceKind, Reply},
    install::{self, Candidate, InstallError, Installed, Progress},
    registry,
};

const OK: Color = Color::srgb(0.55, 0.9, 0.6);
const WARN: Color = Color::srgb(1.0, 0.55, 0.45);
const ART: f32 = 88.0;

pub struct AddGamesPlugin;

impl Plugin for AddGamesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AddGames>()
            .add_message::<OpenAddGames>()
            .add_systems(
                Update,
                (
                    dropped_files,
                    open_requests,
                    pump_replies,
                    handle_input,
                    run_copy,
                    settle_installs,
                    draw,
                    update_rows,
                    update_progress,
                )
                    .chain(),
            )
            .add_observer(on_activate);
    }
}

/// Open the screen: at Places, at a folder, or straight at one file's confirmation.
#[derive(Message, Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenAddGames {
    pub file: Option<PathBuf>,
    pub folder: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
    Closed,
    Browse,
    Confirm,
    Copying,
    Done { title: String },
    Failed { title: String, reason: String },
}

struct CopyTask {
    progress: Arc<Progress>,
    /// `None` while waiting for the unpack worker to finish (it owns the index meanwhile).
    result: Option<Mutex<mpsc::Receiver<Result<Installed, InstallError>>>>,
}

#[derive(Resource)]
pub struct AddGames {
    pub screen: Screen,
    pub browser: Browser,
    /// The file on the confirmation and copying screens.
    pub candidate: Option<Candidate>,
    /// Go to the confirmation when this file's details arrive (drop, double-click).
    confirm_file: Option<PathBuf>,
    tx: mpsc::Sender<Reply>,
    rx: Mutex<mpsc::Receiver<Reply>>,
    copy: Option<CopyTask>,
    /// Installed games still being unpacked (their older versions are removed once ready).
    pub pending: Vec<Installed>,
    redraw: bool,
    /// Row to focus after the next redraw (the folder just left, the file just viewed).
    focus_key: Option<RowKey>,
    /// Details changed since the rows were last updated.
    rows_stale: bool,
}

impl Default for AddGames {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            screen: Screen::Closed,
            browser: Browser::default(),
            candidate: None,
            confirm_file: None,
            tx,
            rx: Mutex::new(rx),
            copy: None,
            pending: Vec::new(),
            redraw: false,
            focus_key: None,
            rows_stale: false,
        }
    }
}

impl AddGames {
    pub fn is_open(&self) -> bool {
        self.screen != Screen::Closed
    }

    /// A copy is under way (the unpack worker must not start meanwhile).
    pub fn copying(&self) -> bool {
        self.copy.as_ref().is_some_and(|c| c.result.is_some())
    }

    /// A new request can open the screen now (not while copying).
    pub(crate) fn can_open(&self) -> bool {
        !self.copying() && self.screen != Screen::Copying
    }

    /// A removed game no longer waits to settle.
    pub(crate) fn forget_pending(&mut self, id: &str) {
        self.pending.retain(|p| p.id != id);
    }

    fn show(&mut self, screen: Screen) {
        self.screen = screen;
        self.redraw = true;
    }

    fn dispatch(&self, job: Job, roots: &registry::ScanRoots, recent: &[PathBuf]) {
        match job {
            Job::Places { request } => browse::spawn_places(request, recent.to_vec(), self.tx.clone()),
            Job::Folder { request, path } => browse::spawn_listing(request, path, roots.clone(), self.tx.clone()),
        }
    }

    /// Read one file's details on its own thread (it may not be listed: hidden, filtered).
    fn assess_one(&self, file: PathBuf, roots: &registry::ScanRoots) {
        let (tx, roots, request) = (self.tx.clone(), roots.clone(), self.browser.request());
        let _ = std::thread::Builder::new().name("assess".into()).spawn(move || {
            let mut c = install::assess(&file, &roots, &Limits::default());
            c.preview = browse::extract_preview(&c, &roots);
            let _ = tx.send(Reply::Details { request, candidate: Box::new(c) });
        });
    }
}

#[derive(Component, Clone, Debug, PartialEq, Eq)]
enum RowKey {
    Place(PathBuf),
    Folder(PathBuf),
    File(PathBuf),
    Button(Button),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Button {
    Install,
    Back,
    Ok,
    CancelCopy,
}

#[derive(Component)]
struct AddGamesRoot;

/// Parts of a file row filled in when its details arrive.
#[derive(Component)]
struct FileTitle(PathBuf);
#[derive(Component)]
struct FileStatus(PathBuf);
#[derive(Component)]
struct FileArt(PathBuf);

#[derive(Component)]
struct ProgressFill;
#[derive(Component)]
struct ProgressLabel;

/// What a file or folder dropped on the window opens: a game file's confirmation, or the
/// folder (a dropped folder, or the folder of any other dropped file).
pub(crate) fn drop_request(path: &std::path::Path) -> OpenAddGames {
    let is_game = path.is_file() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case(couch_archive::EXTENSION));
    if is_game {
        OpenAddGames { file: Some(path.to_path_buf()), folder: None }
    } else if path.is_dir() {
        OpenAddGames { file: None, folder: Some(path.to_path_buf()) }
    } else {
        OpenAddGames { file: None, folder: path.parent().map(std::path::Path::to_path_buf) }
    }
}

/// Drag and drop onto the launcher window. Several files at once: the last one wins.
fn dropped_files(mut drops: MessageReader<FileDragAndDrop>, mut open: MessageWriter<OpenAddGames>) {
    let last = drops
        .read()
        .filter_map(|d| match d {
            FileDragAndDrop::DroppedFile { path_buf, .. } => Some(path_buf.clone()),
            _ => None,
        })
        .last();
    if let Some(path) = last {
        info!("dropped {}", path.display());
        open.write(drop_request(&path));
    }
}

fn open_requests(
    mut requests: MessageReader<OpenAddGames>,
    mut add: ResMut<AddGames>,
    running: Res<Running>,
    paused: Res<CouchPaused>,
    library: Res<Library>,
    data: Res<LauncherData>,
) {
    let Some(req) = requests.read().last().cloned() else { return };
    // Not over Settings (a drop there is ignored; the inbox waits for it to close).
    if running.0.is_some() || paused.0 || !add.can_open() {
        return;
    }
    let roots = library.roots.clone();
    add.candidate = None;
    add.focus_key = None;
    add.confirm_file = None;
    let job = if let Some(file) = req.file {
        let job = match file.parent() {
            Some(dir) => add.browser.open(dir.to_path_buf()),
            None => add.browser.open_places(),
        };
        add.focus_key = Some(RowKey::File(file.clone()));
        add.confirm_file = Some(file.clone());
        add.dispatch(job.clone(), &roots, &data.state.recent_folders);
        add.assess_one(file, &roots);
        add.show(Screen::Browse);
        return;
    } else if let Some(folder) = req.folder {
        add.browser.open(folder)
    } else {
        add.browser.open_places()
    };
    add.dispatch(job, &roots, &data.state.recent_folders);
    add.show(Screen::Browse);
}

fn pump_replies(mut add: ResMut<AddGames>) {
    if !add.is_open() {
        // Drain so nothing piles up; late replies are stale anyway.
        while add.rx.lock().map(|rx| rx.try_recv().is_ok()).unwrap_or(false) {}
        return;
    }
    let replies: Vec<Reply> = match add.rx.lock() {
        Ok(rx) => rx.try_iter().collect(),
        Err(_) => return,
    };
    for reply in replies {
        let structural = matches!(reply, Reply::Place { .. } | Reply::Listing { .. } | Reply::PlacesDone { .. });
        let details_for = match &reply {
            Reply::Details { candidate, .. } => Some(candidate.path.clone()),
            _ => None,
        };
        if !add.browser.accept(reply) {
            continue;
        }
        // New rows need a redraw (focus is kept); details only update the rows' text.
        if structural && add.screen == Screen::Browse {
            add.redraw = true;
        }
        add.rows_stale = true;
        if let Some(path) = details_for
            && add.confirm_file.as_deref() == Some(path.as_path())
            && add.screen == Screen::Browse
        {
            add.confirm_file = None;
            add.candidate = add.browser.details.get(&path).cloned();
            add.show(Screen::Confirm);
        }
    }
}

fn handle_input(
    mut input: ResMut<CouchInput>,
    mut add: ResMut<AddGames>,
    library: Res<Library>,
    data: Res<LauncherData>,
    running: Res<Running>,
) {
    if !add.is_open() || running.0.is_some() || input.menu_open_this_frame() {
        return;
    }
    if input.just_pressed(CouchAction::Back) {
        input.consume(CouchAction::Back);
        back(&mut add, &library, &data);
    } else if input.just_pressed(CouchAction::Extra) && add.screen == Screen::Browse {
        input.consume(CouchAction::Extra);
        let job = add.browser.refresh();
        add.dispatch(job, &library.roots, &data.state.recent_folders);
        add.redraw = true;
    }
}

/// Back: up one folder, out of a confirmation, cancel a copy, or close.
fn back(add: &mut AddGames, library: &Library, data: &LauncherData) {
    match add.screen.clone() {
        Screen::Closed => {}
        Screen::Browse => {
            let left = match &add.browser.location {
                Location::Folder(p) => Some(p.clone()),
                Location::Places => None,
            };
            match add.browser.up() {
                Some(job) => {
                    add.focus_key = left.map(|p| match add.browser.location {
                        Location::Places => RowKey::Place(p),
                        Location::Folder(_) => RowKey::Folder(p),
                    });
                    add.dispatch(job, &library.roots, &data.state.recent_folders);
                    add.redraw = true;
                }
                None => add.show(Screen::Closed),
            }
        }
        Screen::Confirm => {
            add.focus_key = add.candidate.as_ref().map(|c| RowKey::File(c.path.clone()));
            add.show(Screen::Browse);
        }
        Screen::Copying => cancel_copy(add),
        Screen::Done { .. } => add.show(Screen::Closed),
        Screen::Failed { .. } => add.show(Screen::Browse),
    }
}

fn cancel_copy(add: &mut AddGames) {
    match &add.copy {
        // Copying: stop between chunks; the result arrives as Cancelled.
        Some(CopyTask { progress, result: Some(_) }) => progress.cancel.store(true, Ordering::Relaxed),
        // Still waiting to start: just drop it.
        Some(CopyTask { result: None, .. }) => {
            add.copy = None;
            add.show(Screen::Confirm);
        }
        None => {}
    }
}

fn on_activate(
    ev: On<Activate>,
    keys: Query<&RowKey>,
    mut add: ResMut<AddGames>,
    library: Res<Library>,
    data: Res<LauncherData>,
) {
    let Ok(key) = keys.get(ev.entity).cloned() else { return };
    match key {
        RowKey::Place(p) | RowKey::Folder(p) => {
            let job = add.browser.open(p);
            add.focus_key = None;
            add.dispatch(job, &library.roots, &data.state.recent_folders);
            add.redraw = true;
        }
        RowKey::File(p) => {
            if let Some(c) = add.browser.details.get(&p).cloned() {
                add.candidate = Some(c);
                add.show(Screen::Confirm);
            }
        }
        RowKey::Button(Button::Install) => {
            if add.candidate.as_ref().is_some_and(Candidate::can_install) {
                add.copy = Some(CopyTask { progress: Arc::new(Progress::default()), result: None });
                add.show(Screen::Copying);
            }
        }
        RowKey::Button(Button::Back) | RowKey::Button(Button::Ok) => back(&mut add, &library, &data),
        RowKey::Button(Button::CancelCopy) => cancel_copy(&mut add),
    }
}

fn run_copy(
    mut add: ResMut<AddGames>,
    worker: Res<UnpackWorker>,
    mut library: ResMut<Library>,
    mut data: ResMut<LauncherData>,
    mut selected: ResMut<Selected>,
) {
    let Some(task) = &add.copy else { return };
    match &task.result {
        None => {
            // The unpack worker owns the index while it runs; start once it's idle.
            if worker.busy() {
                return;
            }
            let Some(c) = add.candidate.clone() else {
                add.copy = None;
                return;
            };
            let (tx, rx) = mpsc::channel();
            let progress = task.progress.clone();
            let packages = data.paths.packages_dir();
            let unpacked = data.paths.unpacked_dir();
            let spawned = std::thread::Builder::new().name("install".into()).spawn(move || {
                let _ = tx.send(install::install(&c, &packages, &unpacked, &progress, &Limits::default()));
            });
            match spawned {
                Ok(_) => {
                    info!(
                        "installing {}",
                        add.candidate.as_ref().map(|c| c.path.display().to_string()).unwrap_or_default()
                    );
                    add.copy.as_mut().expect("checked above").result = Some(Mutex::new(rx));
                    add.redraw = true;
                }
                Err(e) => {
                    add.copy = None;
                    let title = add.candidate.as_ref().map(|c| c.title.clone()).unwrap_or_default();
                    add.show(Screen::Failed { title, reason: format!("it couldn't be started ({e})") });
                }
            }
        }
        Some(rx) => {
            let result = match rx.lock().map(|rx| rx.try_recv()) {
                Ok(Ok(r)) => r,
                Ok(Err(mpsc::TryRecvError::Empty)) => return,
                _ => Err(InstallError::Io("the install stopped unexpectedly".into())),
            };
            add.copy = None;
            let title = add.candidate.as_ref().map(|c| c.title.clone()).unwrap_or_default();
            match result {
                Ok(installed) => {
                    info!("installed {} as {}", installed.id, installed.archive.display());
                    if let Some(folder) = &installed.from_folder {
                        browse::remember_folder(&mut data.state.recent_folders, folder);
                        data.save();
                    }
                    selected.0 = Some(installed.id.clone());
                    add.pending.retain(|p| p.archive != installed.archive);
                    add.pending.push(installed);
                    let roots = library.roots.clone();
                    *library = Library::scan(roots);
                    add.show(Screen::Done { title });
                }
                Err(InstallError::Cancelled) => {
                    info!("install cancelled");
                    add.show(Screen::Confirm);
                }
                Err(e) => {
                    warn!("install failed: {e}");
                    add.show(Screen::Failed { title, reason: e.to_string() });
                }
            }
        }
    }
}

/// Once an installed game is unpacked, remove its older versions; report a failed unpack.
fn settle_installs(
    mut add: ResMut<AddGames>,
    worker: Res<UnpackWorker>,
    mut library: ResMut<Library>,
    data: Res<LauncherData>,
    mut notices: MessageWriter<LibraryNotice>,
) {
    if add.pending.is_empty() || worker.busy() || add.copying() || !library.is_changed() {
        return;
    }
    let all = registry::scan_all(&library.roots);
    let mut pending = std::mem::take(&mut add.pending);
    let done = install::settle(&mut pending, &all, &data.paths.packages_dir(), &data.paths.unpacked_dir());
    add.pending = pending;
    let mut rescan = false;
    for d in done {
        match d {
            install::Settled::Ready(i) => {
                info!("{} is ready; older copies removed", i.id);
                rescan = true;
            }
            install::Settled::Failed(i, reason) => {
                warn!("{} could not be unpacked: {reason}", i.id);
                notices.write(LibraryNotice {
                    title: format!("{} couldn't be installed", i.title),
                    body: format!("Its game file couldn't be unpacked: {reason}.\nAny earlier version was kept."),
                });
            }
        }
    }
    if rescan {
        let roots = library.roots.clone();
        *library = Library::scan(roots);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw(
    mut commands: Commands,
    mut add: ResMut<AddGames>,
    roots: Query<Entity, With<AddGamesRoot>>,
    mut scope: ResMut<ModalScope>,
    mut focus: ResMut<InputFocus>,
    keys: Query<&RowKey>,
    fonts: Res<CouchFonts>,
) {
    if !add.redraw {
        return;
    }
    // Keep the focus on the same row when the list is redrawn (drives arriving one by one).
    let current = focus.get().and_then(|e| keys.get(e).ok()).cloned();
    add.redraw = false;
    add.rows_stale = true;
    let old: Vec<Entity> = roots.iter().collect();
    for e in &old {
        commands.entity(*e).despawn();
    }
    if !add.is_open() {
        if scope.0.is_some_and(|s| old.contains(&s)) {
            scope.0 = None;
        }
        focus.clear();
        return;
    }
    let focus_key = add.focus_key.take().or(current);
    let root = commands
        .spawn((
            AddGamesRoot,
            GlobalZIndex(400),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgb(0.04, 0.045, 0.06)),
        ))
        .id();
    match add.screen.clone() {
        Screen::Browse => draw_browse(&mut commands, root, &add, focus_key.as_ref(), &fonts),
        Screen::Confirm => draw_confirm(&mut commands, root, &add, &fonts),
        Screen::Copying => draw_message(
            &mut commands,
            root,
            &fonts,
            &format!("Installing {}", add.candidate.as_ref().map(|c| c.title.as_str()).unwrap_or("the game")),
            None,
            true,
            &[(Button::CancelCopy, "Cancel")],
        ),
        Screen::Done { title } => draw_message(
            &mut commands,
            root,
            &fonts,
            &format!("{title} is installed"),
            Some("It is getting ready in your library and will be playable in a moment."),
            false,
            &[(Button::Ok, "OK")],
        ),
        Screen::Failed { title, reason } => draw_message(
            &mut commands,
            root,
            &fonts,
            &format!("{title} wasn't installed"),
            Some(&format!("Because {reason}.")),
            false,
            &[(Button::Ok, "OK")],
        ),
        Screen::Closed => {}
    }
    scope.0 = Some(root);
    focus.clear();
}

fn place_tag(kind: PlaceKind) -> &'static str {
    match kind {
        PlaceKind::Downloads | PlaceKind::Desktop => "Folder",
        PlaceKind::Recent => "Used before",
        PlaceKind::Drive => "Drive",
    }
}

fn row(key: RowKey, order: usize) -> impl Bundle {
    (
        key,
        Focusable,
        FocusOrder(order as i32),
        Node { width: percent(100), flex_shrink: 0.0, ..item_node() },
        BackgroundColor(theme::BG_ITEM),
    )
}

fn draw_browse(commands: &mut Commands, root: Entity, add: &AddGames, focus_key: Option<&RowKey>, fonts: &CouchFonts) {
    let b = &add.browser;
    let (heading, place) = match &b.location {
        Location::Places => ("Add games".to_string(), "Choose where to look for a .couch game file".to_string()),
        Location::Folder(p) => ("Add games".to_string(), p.display().to_string()),
    };
    let status = match &b.location {
        Location::Places if b.places.is_empty() && b.places_loading => Some("Looking for drives\u{2026}".to_string()),
        Location::Places if b.places_loading => Some("Still looking for drives\u{2026}".to_string()),
        Location::Places => None,
        Location::Folder(p) if b.loading => Some(format!("Opening {}\u{2026}", short_name(p))),
        Location::Folder(_) => match &b.listing {
            Some(l) if l.error.is_some() => l.error.clone(),
            Some(l) if l.is_empty() => Some("No game files or folders here.".into()),
            Some(l) if l.more > 0 => {
                Some(format!("{} more not shown \u{2014} put your game files in a smaller folder to see them.", l.more))
            }
            _ => None,
        },
    };
    let mut rows: Vec<(RowKey, String, String)> = Vec::new();
    match &b.location {
        Location::Places => {
            for p in &b.places {
                rows.push((RowKey::Place(p.path.clone()), p.label.clone(), place_tag(p.kind).into()));
            }
        }
        Location::Folder(_) => {
            if let Some(l) = &b.listing {
                for f in &l.folders {
                    rows.push((RowKey::Folder(f.clone()), short_name(f), "Folder".into()));
                }
                for f in &l.files {
                    rows.push((RowKey::File(f.clone()), short_name(f), String::new()));
                }
            }
        }
    }
    let wanted = focus_key.filter(|k| rows.iter().any(|(r, ..)| r == *k));
    let hints: Vec<(CouchAction, &str)> = vec![
        (CouchAction::Confirm, "Open"),
        (CouchAction::Back, if b.location == Location::Places { "Close" } else { "Up a folder" }),
        (CouchAction::Extra, "Look again"),
    ];
    commands.entity(root).with_children(|r| {
        r.spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(20),
                width: px(1500),
                height: px(940),
                flex_shrink: 0.0,
                padding: UiRect::all(px(48)),
                border_radius: BorderRadius::all(px(24)),
                ..default()
            },
            FitToScreen::default(),
            BackgroundColor(theme::BG_PANEL),
        ))
        .with_children(|p| {
            p.spawn(bold_text(heading, theme::FONT_TITLE, theme::TEXT, fonts));
            p.spawn((
                text(place, theme::FONT_BODY, theme::TEXT_DIM),
                TextLayout { linebreak: LineBreak::AnyCharacter, ..default() },
            ));
            if let Some(s) = status {
                p.spawn(text(s, theme::FONT_MIN, WARN));
            }
            p.spawn((
                ScrollIntoView,
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(12),
                    flex_grow: 1.0,
                    min_height: px(0),
                    padding: UiRect::all(px(12)),
                    overflow: Overflow::scroll_y(),
                    ..default()
                },
            ))
            .with_children(|list| {
                for (i, (key, label, tag)) in rows.into_iter().enumerate() {
                    let focused = wanted == Some(&key);
                    let file = match &key {
                        RowKey::File(f) => Some(f.clone()),
                        _ => None,
                    };
                    let mut e = list.spawn(row(key, i));
                    if focused {
                        e.insert(DefaultFocus);
                    }
                    match file {
                        Some(f) => {
                            e.with_children(|c| {
                                c.spawn((
                                    FileArt(f.clone()),
                                    ArtSlot::new(None, Color::srgb(0.16, 0.17, 0.22)),
                                    Node {
                                        width: px(ART),
                                        height: px(ART),
                                        flex_shrink: 0.0,
                                        border_radius: BorderRadius::all(px(12)),
                                        ..default()
                                    },
                                ));
                                c.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6), ..default() })
                                    .with_children(|t| {
                                        t.spawn((FileTitle(f.clone()), text(label, theme::FONT_BODY, theme::TEXT)));
                                        t.spawn((
                                            FileStatus(f.clone()),
                                            text("Reading\u{2026}", theme::FONT_MIN, theme::TEXT_DIM),
                                        ));
                                    });
                            });
                        }
                        None => {
                            e.with_children(|c| {
                                c.spawn((
                                    text(label, theme::FONT_BODY, theme::TEXT),
                                    Node { flex_grow: 1.0, ..default() },
                                ));
                                c.spawn(text(tag, theme::FONT_MIN, theme::TEXT_DIM));
                            });
                        }
                    }
                }
            });
            p.spawn(hint_bar(&hints));
        });
    });
}

fn draw_confirm(commands: &mut Commands, root: Entity, add: &AddGames, fonts: &CouchFonts) {
    let Some(c) = &add.candidate else { return };
    let ok = c.can_install();
    let mut facts = Vec::new();
    if let Some(v) = &c.version {
        facts.push(format!("Version {v}"));
    }
    facts.push(install::human_size(c.size));
    let mut buttons: Vec<(Button, String)> = Vec::new();
    if let Some(label) = c.action_label() {
        buttons.push((Button::Install, label.to_string()));
    }
    buttons.push((Button::Back, if ok { "Cancel".into() } else { "Back".into() }));
    let from = c.path.parent().map(|p| format!("From {}", p.display())).unwrap_or_default();
    let space = ok.then(|| format!("Needs about {} of space.", install::human_size(c.space_needed())));
    commands.entity(root).with_children(|r| {
        r.spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(26),
                width: px(1200),
                flex_shrink: 0.0,
                padding: UiRect::all(px(56)),
                border_radius: BorderRadius::all(px(24)),
                ..default()
            },
            FitToScreen::default(),
            BackgroundColor(theme::BG_PANEL),
        ))
        .with_children(|p| {
            p.spawn(Node { column_gap: px(40), align_items: AlignItems::Center, ..default() }).with_children(|top| {
                top.spawn((
                    ArtSlot::new(c.preview.clone(), Color::srgb(0.16, 0.17, 0.22)),
                    Node {
                        width: px(220),
                        height: px(220),
                        flex_shrink: 0.0,
                        border_radius: BorderRadius::all(px(18)),
                        ..default()
                    },
                ));
                top.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(14), ..default() }).with_children(
                    |t| {
                        t.spawn(bold_text(c.title.clone(), theme::FONT_TITLE, theme::TEXT, fonts));
                        t.spawn(text(facts.join("  \u{00B7}  "), theme::FONT_BODY, theme::TEXT_DIM));
                        t.spawn(text(c.status_text(), theme::FONT_BODY, if ok { OK } else { WARN }));
                    },
                );
            });
            p.spawn((
                text(from, theme::FONT_MIN, theme::TEXT_DIM),
                TextLayout { linebreak: LineBreak::AnyCharacter, ..default() },
            ));
            if let Some(s) = space {
                p.spawn(text(s, theme::FONT_MIN, theme::TEXT_DIM));
            }
            p.spawn(Node {
                column_gap: px(24),
                justify_content: JustifyContent::Center,
                width: percent(100),
                ..default()
            })
            .with_children(|row| {
                for (i, (button, label)) in buttons.into_iter().enumerate() {
                    row.spawn((
                        RowKey::Button(button),
                        Focusable,
                        FocusOrder(i as i32),
                        Node { justify_content: JustifyContent::Center, min_width: px(260), ..item_node() },
                        BackgroundColor(theme::BG_ITEM),
                        children![text(label, theme::FONT_BODY, theme::TEXT)],
                    ));
                }
            });
            p.spawn(hint_bar(&[(CouchAction::Confirm, "Select"), (CouchAction::Back, "Back")]));
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn draw_message(
    commands: &mut Commands,
    root: Entity,
    fonts: &CouchFonts,
    title: &str,
    body: Option<&str>,
    progress: bool,
    buttons: &[(Button, &str)],
) {
    commands.entity(root).with_children(|r| {
        r.spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(28),
                width: px(1200),
                flex_shrink: 0.0,
                padding: UiRect::all(px(56)),
                border_radius: BorderRadius::all(px(24)),
                ..default()
            },
            FitToScreen::default(),
            BackgroundColor(theme::BG_PANEL),
        ))
        .with_children(|p| {
            p.spawn(bold_text(title.to_string(), theme::FONT_TITLE, theme::TEXT, fonts));
            if let Some(b) = body {
                p.spawn(text(b.to_string(), theme::FONT_BODY, theme::TEXT_DIM));
            }
            if progress {
                p.spawn((
                    Node { width: percent(100), height: px(28), border_radius: BorderRadius::all(px(14)), ..default() },
                    BackgroundColor(theme::BG_ITEM),
                ))
                .with_children(|track| {
                    track.spawn((
                        ProgressFill,
                        Node {
                            width: percent(0),
                            height: percent(100),
                            border_radius: BorderRadius::all(px(14)),
                            ..default()
                        },
                        BackgroundColor(theme::ACCENT),
                    ));
                });
                p.spawn((ProgressLabel, text("Starting\u{2026}", theme::FONT_BODY, theme::TEXT_DIM)));
            }
            p.spawn(Node {
                column_gap: px(24),
                justify_content: JustifyContent::Center,
                width: percent(100),
                ..default()
            })
            .with_children(|row| {
                for (i, (button, label)) in buttons.iter().enumerate() {
                    row.spawn((
                        RowKey::Button(*button),
                        Focusable,
                        FocusOrder(i as i32),
                        Node { justify_content: JustifyContent::Center, min_width: px(260), ..item_node() },
                        BackgroundColor(theme::BG_ITEM),
                        children![text(label.to_string(), theme::FONT_BODY, theme::TEXT)],
                    ));
                }
            });
        });
    });
}

/// Fill in file rows as their details arrive (no redraw, so focus stays put).
fn update_rows(
    mut add: ResMut<AddGames>,
    mut titles: Query<(&FileTitle, &mut Text), Without<FileStatus>>,
    mut statuses: Query<(&FileStatus, &mut Text, &mut TextColor), Without<FileTitle>>,
    mut arts: Query<(&FileArt, &mut ArtSlot)>,
) {
    if !add.rows_stale {
        return;
    }
    add.rows_stale = false;
    let details = &add.browser.details;
    for (FileTitle(path), mut t) in &mut titles {
        if let Some(c) = details.get(path)
            && t.0 != c.title
        {
            t.0 = c.title.clone();
        }
    }
    for (FileStatus(path), mut t, mut color) in &mut statuses {
        let Some(c) = details.get(path) else { continue };
        let mut parts = Vec::new();
        if let Some(v) = &c.version {
            parts.push(v.to_string());
        }
        parts.push(install::human_size(c.size));
        parts.push(c.status_text());
        let line = parts.join("  \u{00B7}  ");
        if t.0 != line {
            t.0 = line;
        }
        let want = if c.can_install() { OK } else { WARN };
        if color.0 != want {
            color.0 = want;
        }
    }
    for (FileArt(path), mut slot) in &mut arts {
        if let Some(c) = details.get(path) {
            let placeholder = slot.placeholder;
            slot.set(c.preview.clone(), placeholder, Color::WHITE);
        }
    }
}

fn update_progress(
    add: Res<AddGames>,
    worker: Res<UnpackWorker>,
    mut fills: Query<&mut Node, With<ProgressFill>>,
    mut labels: Query<&mut Text, With<ProgressLabel>>,
) {
    let Some(task) = &add.copy else { return };
    let p = &task.progress;
    let fraction = p.fraction();
    let label = if task.result.is_none() {
        if worker.busy() {
            "Waiting for another game to finish getting ready\u{2026}".to_string()
        } else {
            "Starting\u{2026}".to_string()
        }
    } else {
        format!(
            "{:.0}%  \u{00B7}  {} of {}",
            fraction * 100.0,
            install::human_size(p.copied.load(Ordering::Relaxed)),
            install::human_size(p.total.load(Ordering::Relaxed))
        )
    };
    for mut n in &mut fills {
        let want = percent(fraction * 100.0);
        if n.width != want {
            n.width = want;
        }
    }
    for mut t in &mut labels {
        if t.0 != label {
            t.0 = label.clone();
        }
    }
}

fn short_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::testkit;

    fn screen(w: &World) -> Screen {
        w.resource::<AddGames>().screen.clone()
    }

    #[test]
    fn a_file_from_outside_opens_its_confirmation_and_installs_on_confirm() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = testkit::app(tmp.path());
        app.add_systems(Update, (open_requests, pump_replies, run_copy).chain()).add_observer(on_activate);
        let file = testkit::couch_file(&tmp.path().join("Downloads/star.couch"), "org.test.star", "1.0.0", "Star");

        // Not over Settings.
        app.world_mut().resource_mut::<CouchPaused>().0 = true;
        app.world_mut().write_message(OpenAddGames { file: Some(file.clone()), folder: None });
        app.update();
        app.update();
        assert_eq!(screen(app.world()), Screen::Closed);
        app.world_mut().resource_mut::<CouchPaused>().0 = false;

        app.world_mut().write_message(OpenAddGames { file: Some(file.clone()), folder: None });
        testkit::update_until(&mut app, "the confirmation", |w| screen(w) == Screen::Confirm);
        let c = app.world().resource::<AddGames>().candidate.clone().unwrap();
        assert_eq!((c.id.as_deref(), c.can_install()), (Some("org.test.star"), true));
        assert!(matches!(c.verdict, Ok(install::Offer::New)), "{:?}", c.verdict);
        let installed = app.world().resource::<LauncherData>().paths.packages_dir().join("org.test.star-1.0.0.couch");
        assert!(!installed.exists(), "nothing installs before Confirm");

        let button = app.world_mut().spawn(RowKey::Button(Button::Install)).id();
        app.world_mut().trigger(Activate { entity: button });
        testkit::update_until(&mut app, "the install", |w| matches!(screen(w), Screen::Done { .. }));
        assert!(installed.is_file());
        assert!(file.is_file(), "the original is kept");
        assert_eq!(app.world().resource::<Selected>().0.as_deref(), Some("org.test.star"), "the new card is focused");
        let data = app.world().resource::<LauncherData>();
        assert_eq!(data.state.recent_folders, [tmp.path().join("Downloads")]);
        assert!(app.world().resource::<Library>().find("org.test.star").is_some());
        assert_eq!(app.world().resource::<AddGames>().pending.len(), 1, "waits to settle once unpacked");
    }

    #[test]
    fn a_dropped_game_file_opens_its_confirmation_and_anything_else_a_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path().join("Game.COUCH");
        let note = tmp.path().join("notes.txt");
        std::fs::write(&game, b"x").unwrap();
        std::fs::write(&note, b"x").unwrap();
        assert_eq!(drop_request(&game), OpenAddGames { file: Some(game.clone()), folder: None });
        assert_eq!(drop_request(&note), OpenAddGames { file: None, folder: Some(tmp.path().to_path_buf()) });
        assert_eq!(drop_request(tmp.path()), OpenAddGames { file: None, folder: Some(tmp.path().to_path_buf()) });
    }

    #[test]
    fn short_names() {
        assert_eq!(short_name(Path::new("/media/usb/game.couch")), "game.couch");
        assert_eq!(short_name(Path::new("/")), "/");
    }
}
