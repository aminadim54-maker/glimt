#![windows_subsystem = "windows"]
//! Glimt: a dock that replaces the taskbar, an island and widgets of glass, lit by the time of day.

mod ai;
mod bright;
mod calls;
mod clean;
mod commands;
mod desktop;
mod draw;
mod behind;
mod film;
mod flight;
mod folders;
mod lens;
mod glass;
mod lang;
mod lock;
mod look;
mod logic;
mod media;
mod net;
mod note;
mod settings;
mod shelf;
mod shell;
mod switch;
mod toolbox;
mod stage;
mod sound;
mod sys;
mod tray;
mod trust;
mod view;
mod volume;
mod ocr;
mod wallpaper;
mod pictures;
mod pointer;
mod update;
mod watch;
mod web;
mod ads;
mod apps;
mod pin;
mod snip;
mod hills;
mod news;

use std::cell::RefCell;
use std::panic::Location;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::os::windows::process::CommandExt;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::PtInRect;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::Threading::{CREATE_NO_WINDOW, CreateMutexW};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};

use draw::{Gfx, Picture, contains, rect};
use lang::{fill, t};
use logic::{LIVELY, QUICK, SOFT, Spring, State};
use settings::{Job, Power};
use wallpaper::Show;
use view::{Action, App, Ask, Hits, Kind, Page, Peek, Program, Setting, Splash, bar_at, level_at};

const SECOND: usize = 1;
const TUCK: usize = 2;
const BEAT: usize = 3;
const CARET: usize = 5;
const DANCE: usize = 6;
const WAVE: usize = 7;
const GLANCE: usize = 8;
const GLIDE: usize = 9;
/// Its step while the played part is a wave: 25 pictures a second.
const RIPPLE: u32 = 40;
/// The panels that change height with what is in them while they are open.
const GROWS: [Kind; 2] = [Kind::Mixer, Kind::Clean];
const LATE: usize = 10;
const FULL: usize = 11;
/// The rest of what `draw` did not have the time for.
const REST: usize = 12;
/// The wheel has been still over the windows of a program.
const MARK: usize = 13;
/// Every few milliseconds while Glimt's Alt+Tab is open.
const SWITCH: usize = 14;
/// Hides the stage of Alt+Tab, should its thread never say that the ending is over.
const STAGE_OFF: usize = 15;
const HOGS_DONE: u32 = WM_APP + 16;
const BIN_DONE: u32 = WM_APP + 17;
/// The Discord watch has been turned on or off, or the administrator said no: the code of the answer.
const WATCH_DONE: u32 = WM_APP + 19;
/// Somebody has read Discord's login, and `watch_news` says who.
const WATCH_READ: u32 = WM_APP + 42;
/// What lies on the desktop has been listed.
const FILES_READ: u32 = WM_APP + 43;
/// A thread has read something for the page that the panel of the tools shows.
const TOOL_READ: u32 = WM_APP + 34;
/// What was copied has been read, for the field where Ctrl+V was pressed.
const PASTE_READ: u32 = WM_APP + 45;
/// Ctrl+V, as a letter that is typed.
const PASTE: u32 = 22;
/// What was chosen under the tools could not be copied again.
const TOOL_COPIED: u32 = WM_APP + 35;
/// The window behind the island has told what it has there, or the window manager how thick the frame of a window is.
const TITLE_READ: u32 = WM_APP + 44;
/// The screen has told its brightness, as the bits of a number.
const BRIGHT_DONE: u32 = WM_APP + 20;
const ICON_DONE: u32 = WM_APP + 21;
const UPDATE_DONE: u32 = WM_APP + 24;
const SEEN: u32 = WM_APP + 25;
/// The sound, network or battery is no longer as it was.
const STATUS_DONE: u32 = WM_APP + 28;
/// The volume has been changed, and `SoundOrders` has what it became.
const VOLUME_DONE: u32 = WM_APP + 30;
/// The programs and loudspeakers that play sound have been listed.
const SOUNDS_DONE: u32 = WM_APP + 29;
/// A newer Glimt lies in the place of this one and is started when this one ends.
static RENEWED: AtomicBool = AtomicBool::new(false);
/// The most milliseconds that the desktop of Windows itself has kept a picture waiting since the last movement ended.
static STOOD: AtomicU32 = AtomicU32::new(0);
/// The list of open windows has come.
const WINDOWS_DONE: u32 = WM_APP + 22;
/// The time of the latest read of Discord's login that Glimt has told about.
const WATCH_SEEN: &str = "discord-seen.txt";
const KEYBOARD: i32 = 1;
const SEARCH: i32 = 2;
const START: i32 = 3;
const SONG_CHANGED: u32 = WM_APP + 1;
const CLEAN_DONE: u32 = WM_APP + 2;
const OUTSIDE_DONE: u32 = WM_APP + 3;
const PROGRAMS_DONE: u32 = WM_APP + 4;
const WORK_CHANGED: u32 = WM_APP + 5;
const TRUST_DONE: u32 = WM_APP + 6;
const LOCK_DONE: u32 = WM_APP + 7;
/// The work with the user's own pictures is done.
const PICTURES_DONE: u32 = WM_APP + 13;
/// A panel that has just been opened wants the keyboard once more.
const AGAIN: u32 = WM_APP + 14;
const FRAME: u32 = WM_APP + 8;
const CAPTURED: u32 = WM_APP + 15;
/// A piece of the screen has been taken, see `snip::DONE`.
const SNIP_DONE: u32 = WM_APP + 18;
const NEARBY_DONE: u32 = WM_APP + 10;
const TRAY_CHANGED: u32 = WM_APP + 11;
const ARRIVED: u32 = WM_APP + 9;
const DESKTOP: u32 = WM_APP + 12;
/// Saved among the places of the parts: the lower right corner of the writing window, and its size.
const NOTE_CORNER: &str = "Skrivrutans hörn";
const NOTE_SIZE: &str = "Skrivrutans storlek";
/// A file that a second copy of Glimt was asked to open.
const OPEN_TEXT: usize = 0x474C;

thread_local! {
    /// A frame has been ordered and not drawn yet.
    static FRAME_DUE: Arc<AtomicBool> = Arc::default();
}

struct Surface {
    kind: Kind,
    window: HWND,
    at: (i32, i32),
    /// The user wants to see it.
    visible: bool,
    /// It is on screen now. During a game only the island is.
    shown: bool,
    /// It is in place or on its way there, and not on its way out.
    wanted: bool,
    stale: bool,
    /// 0 = gone, 1 = in place and fully visible.
    progress: Spring,
    /// What it looks like while it grows or shrinks.
    snapshot: Option<ID2D1Bitmap>,
    /// What lies behind it shows through.
    glassy: bool,
    /// Its glass is left out, because it lies in a window under it, see `lens.rs`.
    hollow: bool,
    /// The glass on it, as it was painted last.
    orders: Vec<draw::Order>,
    /// Where the dock begins and ends along its edge in that picture.
    ends: (f32, f32),
    /// Middle of the button that it grows out of, if there is one.
    from: Option<(f32, f32)>,
    /// `progress` changed since it was last drawn.
    moved: bool,
    hits: Hits,
}

/// What a yes in the question panel does.
enum Question {
    /// The rows themselves and not their places, which a new look would change.
    Clean(Vec<clean::Row>),
    CleanBack,
    ClearTrail,
    DropPreset(usize),
    Unpair(net::Device),
    Forget(net::Network),
    Power(Power),
    LockPicture,
    Pin(String),
    Note(HWND, note::Then),
    RemoveGlimt,
    Update,
}

/// The windows of a program over the dock: which program the pointer rests on, and since when.
#[derive(Default)]
struct Glance {
    waits: Option<(String, Instant)>,
    /// The program whose windows show.
    open: Option<String>,
    /// The pointer has left both the icon and the windows.
    left: Option<Instant>,
    /// Its icon was clicked or its windows used, so they stay away until the pointer has been elsewhere.
    done: Option<String>,
    pictures: Option<shell::Pictures>,
}

/// Who has read Discord's login, what to tell about it and the time of the latest read.
type WatchNews = Arc<Mutex<Option<(Vec<view::Reader>, String, String)>>>;

struct Glimt {
    g: Gfx,
    app: App,
    /// The latest read already told about, so that only new ones are, also those while Glimt was not running.
    watch_since: Option<String>,
    /// Follows the notes of the Discord watch while it is on, and what it has found.
    watcher: Option<std::thread::JoinHandle<()>>,
    watch_news: WatchNews,
    tool_news: std::sync::Arc<std::sync::Mutex<Vec<toolbox::News>>>,
    ads: ads::Skipper,
    scale: f32,
    surfaces: Vec<Surface>,
    folder: PathBuf,
    note_time: Option<SystemTime>,
    unsaved: bool,
    /// Set when the settings could not be written.
    save_failed: Arc<AtomicBool>,
    /// Write in Glimt's own folder, look in the user's folders and ask about other programs. Any of them can take a second to answer.
    disk: shell::Jobs,
    files: shell::Jobs,
    asker: shell::Jobs,
    titles: shell::Jobs,
    /// When this Glimt began.
    began: Instant,
    /// A newer Glimt on GitHub, found on a thread, and when it was last asked.
    newer: Arc<Mutex<Option<update::Release>>>,
    update: Option<update::Release>,
    /// Glimt has begun with it by itself. Once for each answer from GitHub, so that one that fails is not fetched again and again.
    renews_itself: bool,
    asked: Option<Instant>,
    /// When the lock screen of Windows gets the scene of the wallpaper.
    lock_at: Option<Instant>,
    /// The notifications there were when a game or film covered the screen.
    before_game: Option<settings::Report>,
    /// The desktop changed: load the wallpaper and place everything again.
    rearrange: bool,
    /// How warm the night light has made the screens.
    warm: f32,
    /// The dock that is held has been moved further than a click, so it is being carried.
    dock_carried: bool,
    /// Where the hand with the friend has been lately, and when.
    hand: VecDeque<(i32, i32, u32)>,
    toss: Option<Toss>,
    /// An app in the dock that is held: its program, since the list can change meanwhile, where it was pressed, and whether it has been pulled.
    holding: Option<(String, (i32, i32), bool)>,
    /// A program pressed in Start's folders: its address, its place in the results, where the pointer was, whether it has been carried off, and
    /// whether it came out of an open folder.
    lift: Option<(String, usize, (i32, i32), bool, bool)>,
    /// What the menu of folders moves a program to, by id. The empty one lets it sort itself.
    menu_folders: Vec<String>,
    /// A desktop is being put on, so its own colour and dock style win over those that suit the wallpaper.
    dressing: bool,
    /// Read by the thread that orders the frames.
    moving: Arc<AtomicBool>,
    pacer: std::thread::Thread,
    last_frame: Instant,
    /// The pictures of the movement that goes on: all of them, those that came late, and the longest wait.
    gaps: (u32, u32, Duration),
    open: Spring,
    /// Width of the closed island, in hundreds.
    pill: Spring,
    /// How far the player in the island has opened.
    grow: Spring,
    /// The dock has moved aside for a window.
    tucked: bool,
    /// The island lies on top of a window, so every click goes through it.
    over_window: bool,
    /// The island has moved aside for the pointer.
    aside: bool,
    glance: Glance,
    /// Glimt's Alt+Tab, while it is open.
    switching: Option<switch::Session>,
    /// The window as large as the screen that the looks in three dimensions are shown on, see `stage`.
    stage: HWND,
    /// How many times in a row its thread has been stuck.
    stalls: u8,
    /// The island has become a window, and a new one comes at this time.
    reborn: Option<Instant>,
    /// The island fades where it is and grows out of its middle, instead of sliding in from above.
    pops: bool,
    /// The button was held down already when the pointer came to the island, so something is being dragged.
    carrying: bool,
    /// The shelf should be open. `App::shelf_open` stays until it has closed.
    shelf_wanted: bool,
    /// The same for the calendar and `App::days`.
    days_wanted: bool,
    /// The wallpaper that only shows until the user has chosen, see `view::Strip`.
    previewed: Option<usize>,
    /// The brightness that the screen has not been given yet, and whether a thread is busy with it.
    brightness: Arc<Mutex<(Option<f32>, bool)>>,
    bright_request: isize,
    /// What the sound, network and battery were last, from a thread.
    heard_status: shell::SharedStatus,
    /// When the user set the volume, and what that thread had heard then, which is older.
    volume_set: Option<(Instant, Option<u8>)>,
    sound_orders: Arc<Mutex<SoundOrders>>,
    /// The sounds and loudspeakers, from a thread.
    heard_sounds: Arc<Mutex<Option<Sounds>>>,
    /// Since when that is asked for, and whether the sound has been changed since.
    asking_sounds: Option<(Instant, bool)>,
    /// How high those panels were when they got their places.
    grown: [i32; GROWS.len()],
    /// Reads the graphics card while that is shown. Opening it takes a quarter of a second, and reading it is slow just when a game runs.
    graphics: Option<std::thread::JoinHandle<()>>,
    /// Whether that thread is to go on, and what it read last.
    load_wanted: Arc<AtomicBool>,
    load_read: Arc<AtomicU32>,
    /// Windows that share the screen, in order, and where they were before.
    tiled: Vec<isize>,
    before_tiles: HashMap<isize, RECT>,
    /// Windows that Glimt may not move.
    fixed: HashSet<isize>,
    /// How many more times they are put in place, because a new window often moves once more by itself.
    settling: u8,
    /// The pointer is at the island, and the window behind has nothing to click there.
    free: bool,
    /// The pointer has reached for the hidden dock.
    reached: bool,
    /// Open windows of other programs and notes.
    others: Vec<HWND>,
    front_reaches: bool,
    /// Windows have been given the strip of the taskbar.
    filled: bool,
    /// The same for the screens beside the main one.
    filled_others: bool,
    /// The invisible line at the bottom of the screen that brings the dock back.
    edge: HWND,
    edge_shown: bool,
    /// Shows what is being marked on the desktop.
    marking: HWND,
    /// The live wallpaper for the glass, blurred already, once a thread has taken it.
    captured: Arc<Mutex<Option<Option<draw::Backdrop>>>>,
    /// The window in front and the open windows with their programs, from a thread. See `list_windows`.
    listed: Arc<Mutex<Option<(isize, Vec<(isize, String)>)>>>,
    /// Since when a thread makes the list, and the window in front if something has changed after that.
    listing: Option<Instant>,
    list_again: Option<HWND>,
    /// How long `draw` may go on before the user is heard.
    patience: Duration,
    /// Whether `draw` has left widgets for later.
    unpainted: bool,
    /// Nothing is painted while this is on, see `set`.
    held: bool,
    followed: (u32, HWINEVENTHOOK),
    /// Surface being dragged, and the distance from its corner to the pointer.
    drag: Option<(Kind, i32, i32)>,
    /// Volume being dragged: the program and its slider.
    sliding: Option<(String, draw::Rect)>,
    /// When the song was moved to another place. See `song_changed`.
    sought: Option<Instant>,
    /// The files on the desktop and the boxes that were shown, when they were last put in them.
    on_desktop: Option<(Vec<OnDesktop>, Vec<usize>)>,
    /// What a thread has read for the widgets, whether it is at it, and whether it is time for the desktop and for the disks. See `read_files`.
    files_read: Arc<Mutex<Option<Read>>>,
    reading: Arc<AtomicBool>,
    due: (bool, bool),
    /// What is done every second waits for a movement to end, since then.
    late: Option<Instant>,
    /// How far the bar of the song had come when it was drawn. See `glide`.
    glided: f32,
    /// How often the timer for that runs, in milliseconds.
    gliding: Option<u32>,
    /// How busy the processor and the memory are, as a thread last heard.
    load: Arc<Mutex<(f32, f32)>>,
    /// What the window behind the island has answered.
    title: Arc<Mutex<shell::Title>>,
    media: Sender<Option<media::Command>>,
    song: media::Shared,
    /// None as long as the taskbar of Windows is there.
    tray: Option<tray::Shared>,
    /// The small icon that was clicked last, for a double click.
    tray_click: Option<((usize, u32), Instant)>,
    programs: Arc<Mutex<Vec<Program>>>,
    /// The Start menu is being read.
    loading: Arc<AtomicBool>,
    last_scan: Option<Instant>,
    outside: settings::Shared,
    outside_busy: bool,
    nearby: net::Shared,
    /// Whether Windows has been told to leave out its boxes for notifications, and when.
    boxes: Option<(bool, Instant)>,
    arrived: net::Arrived,
    /// Looks at devices or networks right now, without having been asked by the user.
    looking_near: bool,
    work: ai::Shared,
    work_wanted: Arc<AtomicBool>,
    beating: bool,
    dancing: bool,
    /// The sound wave moves while something plays.
    waving: bool,
    /// The thread of the hills, while it listens.
    hills: Option<hills::Hills>,
    heard: calls::Shared,
    calls: calls::Calls,
    recorders: calls::Others,
    /// When the last second was, while the computer is kept awake.
    awake_seen: u64,
    /// The microphones that Glimt has turned off.
    hush: calls::Hush,
    /// To the thread that listens, and how many have been sent: a look from before the last one says nothing.
    mic_orders: mpsc::Sender<calls::Order>,
    mic_told: u32,
    /// The microphones at the last look, and whether a press on "off" still waits for them to answer.
    mics: calls::Mics,
    mic_asked: bool,
    /// How loud the microphone and the speakers are during a call.
    ears: Vec<windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation>,
    quiet: u32,
    meter: Option<windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation>,
    /// Processor time of each process at the last look, when that was, and what was found.
    hogs: Arc<Mutex<(HashMap<u32, u64>, Instant, Option<Vec<shell::Hog>>)>>,
    measuring: Arc<AtomicBool>,
    /// Asking Windows about the recycle bin can take a tenth of a second.
    binning: Arc<AtomicBool>,
    trust: trust::Shared,
    /// The program that waits for a check before it goes into the dock.
    pinning: Option<String>,
    /// Pins that did not pass the check.
    blocked: HashSet<String>,
    question: Option<Question>,
    popup_since: Instant,
    menu_at: (i32, i32),
    /// The program in the dock that the menu is about.
    menu_program: String,
    /// The last thing that was opened: when, the window in use then and all windows that were open.
    launched: Option<(Instant, HWND, HashSet<isize>)>,
    /// The last window in use that is not Glimt's.
    last_front: HWND,
    /// How far the bar on the loading screen was when it was drawn last.
    boot_step: u32,
    /// Size of the main screen in pixels.
    screen: (i32, i32),
    reload: bool,
    wheel: i32,
    /// Whether the wheel moved between windows (or else changed the volume) a moment ago, and when.
    wheel_for: Option<(bool, Instant)>,
    cleaned: clean::Shared,
    /// Where in the registry the cleaner works: "" is Windows itself, and a test has a corner of its own.
    clean_root: String,
    /// When to look next for what has come back.
    look_again: Instant,
    came_back: Vec<String>,
    /// Without the guard the taskbar is never hidden, because nobody could bring it back after a crash.
    guarded: bool,
    /// A game or film covers the screen.
    full_screen: bool,
    /// The program that was in front a moment ago.
    in_use: String,
    /// Minutes since the wallpaper changed by itself.
    same_for: u16,
    /// Since when the live wallpaper has not answered.
    hung_since: Option<Instant>,
    /// Where the pointer rests on the island over a window, and since when. Without a time it is busy with what is behind.
    resting: Option<(POINT, Option<Instant>)>,
    /// The pointer has rested there long enough for the island to come back.
    called: bool,
    /// Windows has given Glimt the shortcut that the Windows key turns into.
    start_key: bool,
    /// The icon in the dock that the pointer came to last.
    over_item: Option<usize>,
    over_start: bool,
    /// One of Glimt's own windows is in front, for example Start on top of a game.
    own_front: bool,
    themed: HashMap<isize, (logic::Rgb, usize)>,
    /// The process that draws the moving wallpaper.
    wallpaper: Option<std::process::Child>,
    /// What that one was started with.
    shows: Option<Show>,
    /// The sound and the look that its process has been told, see `update_wallpaper`.
    told: (usize, usize),
    /// The ones before it, and when they are ended if they have not done so themselves.
    leaving: Vec<(std::process::Child, Instant)>,
    /// The same as in `app.pictures`, with their places on the disk.
    picture_files: Vec<PathBuf>,
    /// Wallpaper window of any program that the glass shows, and when to copy it next.
    behind: Option<HWND>,
    glass: glass::Glass,
    lens: lens::Lens,
    copy_at: Instant,
}

/// What is read for the sound panel: every program's sound, the loudspeakers and which programs have one of their own.
type Sounds = (Vec<shell::Sound>, Vec<shell::Speaker>, Option<Vec<shell::Route>>);

/// Something for Windows to do with the sound.
#[derive(Clone, PartialEq, Debug)]
enum SoundOrder {
    Set(shell::Sound),
    /// Louder or quieter by this part of the whole.
    Turn(f32),
    /// So many percent.
    Volume(u8),
    /// Silent or not, or the other way round.
    Mute(Option<bool>),
    /// A loudspeaker of its own for a program, or the computer's again.
    Route(String, Option<String>),
}

/// What Windows has not yet been told about the sound.
#[derive(Default)]
struct SoundOrders {
    waiting: Vec<SoundOrder>,
    /// A thread is telling it.
    busy: bool,
    /// How loud the last order made it, None when a line has been pulled since.
    volume: Option<u8>,
}

impl SoundOrders {
    /// The next one to carry out.
    fn next(&mut self) -> Option<SoundOrder> {
        self.busy = !self.waiting.is_empty();
        let next = self.busy.then(|| self.waiting.remove(0));
        if next.as_ref().is_some_and(SoundOrder::pulls) {
            self.volume = None;
        }
        next
    }

    /// How loud it is, unless a line that was pulled after the last answer says something newer.
    fn answer(&self) -> Option<u8> {
        self.volume.filter(|_| !self.waiting.iter().any(SoundOrder::pulls))
    }
}

impl SoundOrder {
    /// The line of the loudspeaker itself, which already shows what it will be.
    fn pulls(&self) -> bool {
        matches!(self, SoundOrder::Set(sound) if sound.program == shell::MASTER)
    }
}

/// A pulled line and a turned wheel give orders faster than Windows takes them, so those that still wait are put together.
fn add_order(waiting: &mut Vec<SoundOrder>, order: SoundOrder) {
    match (waiting.last_mut(), order) {
        (Some(SoundOrder::Turn(sum)), SoundOrder::Turn(by)) => *sum += by,
        (_, order) => {
            if let SoundOrder::Set(new) = &order {
                waiting.retain(|o| !matches!(o, SoundOrder::Set(old) if old.program == new.program));
            }
            if let SoundOrder::Route(new, _) = &order {
                waiting.retain(|o| !matches!(o, SoundOrder::Route(old, _) if old == new));
            }
            waiting.push(order);
        }
    }
}

/// Work that opens other windows or waits for the user. It must run after Glimt has been released,
/// because Windows sends new messages to our windows meanwhile.
enum After {
    Nothing,
    Launch(String),
    /// The programs of a mode.
    LaunchAll(Vec<String>),
    /// A small picture of the window on top, and the window to give the keyboard back to.
    Pin(HWND, Option<HWND>),
    /// The still screen, with the tool that is lit. True when a panel has just been hidden from it.
    Snip(snip::Tool, bool),
    JumpTo(String),
    ShowParts,
    Focus(HWND),
    Show(HWND),
    /// The window chosen with Glimt's Alt+Tab, which may have to insist.
    Switch(HWND),
    Minimise(HWND),
    /// Presses a key for a window, see `Action::MacKeys`.
    Keys(HWND, u16, u8),
    /// Closes a window with 0, and lets it fill the screen or not with 2.
    Window(HWND, u8),
    /// Shows a file in its folder.
    Reveal(String),
    /// The same two with a movement out of the icon at this place, true for out.
    Fly(HWND, RECT, bool, usize, usize),
    /// Lets a window unfold out of the island: the window, where the island is, its own window, the way and the pace.
    Unfold(HWND, RECT, HWND, usize, usize),
    Power(Power),
    /// The file, and for the note on the desktop its lower right corner and its size.
    OpenNote(PathBuf, Option<((i32, i32), Option<(i32, i32)>)>),
    Note(HWND, note::Then),
    /// Files from the shelf, with the pointer.
    Carry(HWND, Vec<String>),
    /// Lets the user choose an icon for a program in the dock.
    ChooseIcon(String),
    /// The same for pictures to have as wallpapers.
    ChoosePictures(HWND),
    /// Save a desktop to a file: the window to ask over, its name and its look.
    SharePreset(HWND, String, String),
    OpenPreset(HWND),
    /// True to remove Glimt as well.
    Quit(bool),
    /// Windows asks in a window of its own, so not while Glimt is in the middle of a message.
    EmptyBin(HWND),
}

thread_local! {
    static GLIMT: RefCell<Option<Glimt>> = const { RefCell::new(None) };
    /// When the latest step ended, and the place and the length of the longest one.
    static STEP: std::cell::Cell<(Instant, &'static Location<'static>, Duration)> = std::cell::Cell::new((Instant::now(), Location::caller(), Duration::ZERO));
}

/// None while Glimt is already busy with another message, and when it is gone: Windows may have one left to give while the thread ends.
#[track_caller]
fn with<R>(run: impl FnOnce(&mut Glimt) -> R) -> Option<R> {
    let (began, used, from) = (Instant::now(), sys::used(), Location::caller());
    let result = GLIMT.try_with(|cell| {
        let mut cell = cell.try_borrow_mut().ok()?;
        STEP.set((began, from, Duration::ZERO));
        cell.as_mut().map(run)
    }).ok().flatten();
    let took = began.elapsed();
    if took >= Duration::from_millis(40) {
        let (now, (_, step, most)) = (sys::used(), STEP.get());
        note_slow(format!("{} {} {} {} {} {}", from.line(), took.as_millis(), place(step), most.as_millis(), (now.0 - used.0) / 10_000, now.1.wrapping_sub(used.1)));
    }
    result
}

fn place(at: &Location) -> String {
    format!("{}:{}", at.file().rsplit(['/', '\\']).next().unwrap_or_default().trim_end_matches(".rs"), at.line())
}

/// Put after what can take its time, see `slow`.
#[track_caller]
pub fn mark() {
    let (last, step, most) = STEP.get();
    let took = last.elapsed();
    STEP.set(if took > most { (Instant::now(), Location::caller(), took) } else { (Instant::now(), step, most) });
}

/// Every moment the dock could not answer, so that a lag can be found afterwards: the line in this file that asked, its milliseconds,
/// the place after the longest step and its milliseconds, how many of them Glimt itself used the processor, and the pages of memory that had to be fetched.
/// Little of the processor means that something was waited for.
fn note_slow(text: String) {
    if cfg!(test) {
        return;
    }
    let when = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    // The disk may be what is slow, so nobody waits for this.
    std::thread::spawn(move || {
        static TURN: Mutex<()> = Mutex::new(());
        let _turn = TURN.lock();
        let file = data_folder().join("slow.txt");
        if std::fs::metadata(&file).is_ok_and(|m| m.len() > 256 * 1024) {
            _ = std::fs::rename(&file, file.with_file_name("slow-old.txt"));
        }
        _ = std::fs::OpenOptions::new().create(true).append(true).open(file).and_then(|mut f| std::io::Write::write_all(&mut f, format!("{when} {text}\n").as_bytes()));
    });
}

fn end(mut process: std::process::Child) {
    _ = process.kill();
    _ = process.wait();
}

/// The window that has the keyboard. In a test the test decides, so that it never depends on what the user has in front.
#[cfg(not(test))]
fn front_window() -> HWND {
    unsafe { GetForegroundWindow() }
}

#[cfg(test)]
fn front_window() -> HWND {
    tests::FRONT.get()
}

/// When the message that is being handled was sent, in milliseconds. The hand's speed is measured by this, not by when Glimt had time for it.
fn message_time() -> u32 {
    #[cfg(test)]
    return tests::CLOCK.get();
    #[cfg(not(test))]
    return unsafe { GetMessageTime() } as u32;
}

/// The friend that is out of the dock and not in the hand.
#[derive(Clone, Copy)]
enum Toss {
    Air { at: (f32, f32), speed: (f32, f32), since: Instant, tumbles: bool, hard: bool },
    /// On its back where it fell, since then. Nothing moves but its legs, so it needs no frames.
    Dizzy(Instant),
    /// The leap back to its place, from where and how far it has come.
    Home { from: (f32, f32), t: f32 },
}

/// From this speed of the hand the friend tumbles, and after meeting the floor at this one it lies dizzy.
const TUMBLE: f32 = 600.0;
const HARD: f32 = 1300.0;
const TURN: f32 = 0.15;
const DIZZY: Duration = Duration::from_millis(1200);
const AIRBORNE: Duration = Duration::from_millis(2500);
/// How long the leap home takes, in seconds.
const LEAP: f32 = 0.4;
/// The hand's speed is that of the last `HAND` milliseconds, and none if it has not moved for `STILL`.
const HAND: u32 = 100;
const STILL: u32 = 60;

fn pointer_now() -> POINT {
    #[cfg(test)]
    if let Some(at) = tests::POINTER.get() {
        return at;
    }
    let mut at = POINT::default();
    _ = unsafe { GetCursorPos(&mut at) };
    at
}

fn data_folder() -> PathBuf {
    std::env::var_os("GLIMT_DATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(".glimt"))
}

/// Says something in Glimt's own panel.
/// Glimt's own shortcuts. A game keeps them for itself: Alt held down and Space to jump must not open Start, which takes the keyboard.
fn shortcuts(window: HWND, on: bool) {
    if cfg!(test) {
        return; // a test must never take the user's keys
    }
    // Another program may own the keys already; the dock still works then.
    for (id, keys, key) in [(KEYBOARD, MOD_CONTROL | MOD_ALT, 'G' as u32), (SEARCH, MOD_ALT, VK_SPACE.0 as u32)] {
        _ = unsafe { if on { RegisterHotKey(Some(window), id, keys | MOD_NOREPEAT, key) } else { UnregisterHotKey(Some(window), id) } };
    }
}

/// A sound of Windows. Never from a test, which someone who is playing would hear out of nowhere.
fn beep(kind: MESSAGEBOX_STYLE) {
    if !cfg!(test) {
        _ = unsafe { MessageBeep(kind) };
    }
}

fn tell(title: &str, text: String) {
    run(with(|g| g.ask(title.into(), text, "", None)));
}

fn ask_about_note(window: HWND, title: String, text: &str, yes: &'static str, other: &'static str, then: note::Then) {
    run(with(|g| {
        let after = g.ask(title, text.into(), yes, Some(Question::Note(window, then)));
        if let Some(ask) = &mut g.app.ask {
            ask.other = other;
        }
        g.stale(Kind::Ask);
        g.draw();
        after
    }));
}

/// Hands a file over to the Glimt that is already running.
fn send_file(file: &Path) {
    let text: Vec<u16> = file.to_string_lossy().encode_utf16().collect();
    let parcel = COPYDATASTRUCT { dwData: OPEN_TEXT, cbData: size_of_val(&text[..]) as u32, lpData: text.as_ptr() as *mut _ };
    unsafe {
        if let Ok(glimt) = FindWindowW(w!("Glimt"), w!("Glimt – Docka")) {
            _ = AllowSetForegroundWindow(ASFW_ANY);
            SendMessageTimeoutW(glimt, WM_COPYDATA, WPARAM(0), LPARAM(&parcel as *const _ as isize), SMTO_ABORTIFHUNG, 5000, None);
        }
    }
}

fn main() -> Result<()> {
    let arguments: Vec<String> = std::env::args().collect();
    // An update asks this before it lets a new file take the place of the old one.
    if arguments.get(1).is_some_and(|a| a == "--hello") {
        println!(env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    // Windows talks to a screen saver this way: show it, show a small preview, or settings.
    match arguments.get(1).map(|a| a.to_lowercase()) {
        Some(flag) if flag.starts_with("/s") => return lock::run(&data_folder(), false),
        Some(flag) if flag == "--try-lock" => return lock::run(&data_folder(), true),
        Some(flag) if flag.starts_with("/p") || flag.starts_with("/c") => return Ok(()),
        _ => {}
    }
    if arguments.get(1).is_some_and(|a| a == "--discord-watch") {
        std::process::exit(watch::run(&arguments[2..]));
    }
    let file = arguments.get(1).filter(|a| !a.starts_with("--")).and_then(|a| std::path::absolute(a).ok());
    if let [_, flag, process] = &arguments[..]
        && (flag == "--guard" || flag == "--guarding")
        && let Ok(process) = process.parse()
    {
        if flag == "--guard" {
            // Starts the real one and leaves, so that it is no child of Glimt: Task Manager ends a program together with its children.
            _ = shell::start_guard("--guarding", process);
            return Ok(());
        }
        let began = Instant::now();
        let code = shell::guard(process);
        _ = settings::hide_boxes(settings::REAL, &data_folder(), false); // the notifications must not disappear with Glimt
        // The warm curve stays after Glimt, so it is taken away. It is left alone for those who never used it.
        if std::fs::read(data_folder().join("state.txt")).is_ok_and(|b| State::parse(&String::from_utf8_lossy(&b)).night != 0) {
            shell::warm_screens(0.0);
        }
        // Not when it crashes as soon as it starts, which would go on for ever.
        if shell::crashed(code) && began.elapsed() > Duration::from_secs(60) {
            _ = std::process::Command::new(std::env::current_exe()?).spawn();
        } else if shell::crashed(code) || code == 1 {
            calls::give_back(&data_folder()); // 1 is the Task Manager. By itself Glimt has done it, and after an update or a log-off it comes back
        }
        return Ok(());
    }
    if let [_, flag, show, process, sound, look] = &arguments[..]
        && let (Ok(process), Ok(sound), Ok(look)) = (process.parse(), sound.parse(), look.parse())
        && let Some(show) = match flag.as_str() {
            "--wallpaper" => show.parse().ok().filter(|scene| *scene < wallpaper::SCENES.len()).map(Show::Scene),
            "--film" => Some(Show::Film(show.into())),
            _ => None,
        }
    {
        return wallpaper::run(process, show, sound, look);
    }
    if let [_, flag, file, picture] = &arguments[..]
        && flag == "--poster"
    {
        return film::save_poster(file.as_ref(), picture);
    }
    if let [_, flag, family, number, file] = &arguments[..]
        && flag == "--still"
        && let (Ok(family), Ok(number)) = (family.parse(), number.parse())
        && wallpaper::stills().contains(&(family, number))
    {
        return wallpaper::save_still(family, number, file);
    }
    if let [_, flag, folder, scene] = &arguments[..]
        && flag == "--lock-picture"
    {
        return settings::lock_picture(folder.as_ref(), scene.parse().ok().filter(|s| *s < wallpaper::SCENES.len()));
    }
    unsafe {
        _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        _ = std::env::current_exe().map(|exe| update::tidy(&exe));
        let _only_one = CreateMutexW(None, true, w!("Glimt.SingleInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            file.iter().for_each(|file| send_file(file));
            return Ok(());
        }
        OleInitialize(None)?;
        // The dock answers before other programs even when the computer is busy, as the taskbar of Windows does.
        _ = windows::Win32::System::Threading::SetPriorityClass(windows::Win32::System::Threading::GetCurrentProcess(), windows::Win32::System::Threading::ABOVE_NORMAL_PRIORITY_CLASS);
        std::thread::spawn(sys::keep_code);

        let folder = data_folder();
        if let Err(error) = std::fs::create_dir_all(&folder) {
            MessageBoxW(None, &HSTRING::from(format!("{}\n{error}", fill("Glimt kan inte spara i {}.", folder.display()))), w!("Glimt"), MB_ICONWARNING);
        }
        // A virus scanner or a backup may hold the file for a moment at login. A fresh state is only for a file that is not there,
        // because it is saved over the old one within a minute.
        // shortcut: gives up after five seconds and starts fresh; keep a copy aside first if a longer lock is ever seen.
        let read = || std::fs::read(folder.join("state.txt"));
        let mut stored = read();
        for _ in 0..20 {
            if stored.as_ref().is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound) {
                std::thread::sleep(std::time::Duration::from_millis(250));
                stored = read();
            }
        }
        let first = stored.as_ref().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
        let existed = stored.is_ok();
        let mut state = stored.map(|b| State::parse(&String::from_utf8_lossy(&b))).unwrap_or_else(|_| {
            let mut state = State::new();
            state.hidden.insert(Kind::Trail.name().into()); // off until it is asked for
            state
        });
        lang::choose(state.language);
        // Not on one that could not be read: that would write a fresh state over it though nobody has changed anything.
        let stamped = (existed || first) && news::arrive(&mut state, existed);

        let mut glimt = build(state, folder)?;
        glimt.unsaved |= stamped;
        glimt.app.watch_on = watch::on();
        glimt.watch_since = std::fs::read_to_string(glimt.folder.join(WATCH_SEEN)).ok().map(|t| t.trim().to_string());
        let main_window = glimt.surfaces[0].window;
        glimt.set_light();
        glimt.second();
        glimt.load_programs(true); // in the background, so that Start has its icons when it first opens, in the size that suits the screen
        glimt.paint_old_pictures();
        let pins = glimt.app.items.iter().filter(|i| i.pinned).map(|i| i.launch.clone()).collect();
        trust::start(main_window, TRUST_DONE, glimt.trust.clone(), pins);
        // The copies that Windows uses follow along when Glimt has been replaced or moved. The disk and the registry are slow at a login, so nothing waits.
        let folder = glimt.folder.clone();
        std::thread::spawn(move || {
            if settings::own_lock(&folder) {
                _ = settings::copy_saver(&folder);
            }
            if settings::opens_text() {
                _ = settings::open_text(true);
            }
            if settings::starts() {
                _ = settings::set_starts(true);
            }
        });
        shell::OWN_START.store(!glimt.app.state.windows_start, Ordering::Relaxed);
        shell::SNIP_TO.store(if glimt.app.state.snip_key { main_window.0 as isize } else { 0 }, Ordering::Relaxed);
        pointer::wear(glimt.app.state.mac_pointer(), glimt.scale);
        switch::TO.store(main_window.0 as isize, Ordering::Relaxed);
        switch::ON.store(glimt.app.state.alt_tab, Ordering::Relaxed);
        if glimt.app.state.alt_tab && glimt.app.state.alt_look > 0 {
            stage::warm();
        }
        glimt.load_shelf();
        _ = shelf::listen(glimt.surface(Kind::Island).window, on_files);
        let (gaming, clips) = (glimt.app.game, glimt.app.state.clips);
        GLIMT.set(Some(glimt));
        shell::keep_clips(main_window, clips);
        SetTimer(Some(main_window), SECOND, 1000, None);
        shortcuts(main_window, !gaming); // it may have been started again after a crash in the middle of one
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_other_window), 0, 0, WINEVENT_OUTOFCONTEXT);
        SetWinEventHook(EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZESTART, None, Some(on_pull), 0, 0, WINEVENT_OUTOFCONTEXT);

        _ = with(|g| g.take_over(&arguments));
        if let Some(file) = file {
            run(Some(After::OpenNote(file, None)));
        } else if first {
            run(with(|g| {
                _ = g.act(Action::SettingsAt(None));
                g.act(Action::Set(Setting::Guide(0)))
            }));
        }

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            if note::shortcut(&message) {
                continue;
            }
            _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        with(|g| {
            // Gone at once. Giving Windows back what it had can take seconds, when other programs are slow to answer.
            g.surfaces.iter().for_each(|s| _ = ShowWindow(s.window, SW_HIDE));
            g.lens.show(vec![], g.screen, &None, || {}); // the glass has a window of its own
            g.save();
            g.saved();
            g.untile();
            if g.warm > 0.0 {
                shell::warm_screens(0.0); // also when Glimt is removed and its folder with what it chose
            }
        });
        shell::restore_windows();
        if message.wParam.0 == 1 {
            _ = with(|g| DestroyWindow(g.surfaces[0].window)); // the guard would take a long wait for the administrator for a hang
            let (folder, mut changed, mut cleaned) = with(|g| { g.stop_wallpaper(); (g.folder.clone(), g.app.state.before.clone(), g.app.state.cleaned.clone()) }).unwrap_or_default();
            if watch::on() {
                _ = watch::elevate(false); // asks for an administrator once more, to take the audit away
            }
            let removed = settings::remove(&folder, &mut changed, &mut cleaned);
            if removed.is_err() {
                // What was put back is struck from the lists, so that the next start does not call it back.
                with(|g| {
                    (g.app.state.before, g.app.state.cleaned) = (changed, cleaned);
                    g.save_now();
                });
            }
            match removed {
                Ok(()) => {
                    let exe = std::env::current_exe().unwrap_or_default();
                    _ = clean::system_program(r"..\explorer.exe").map(|mut explorer| explorer.raw_arg(format!("/select,\"{}\"", exe.display())).spawn());
                }
                Err(error) => _ = MessageBoxW(None, &HSTRING::from(format!("{}\n\n{error}", t("Allt i Windows gick inte att ställa tillbaka, så Glimts mapp finns kvar. Starta Glimt och försök igen."))), &HSTRING::from(t("Ta bort Glimt")), MB_ICONWARNING),
            }
        }
        if RENEWED.load(Ordering::Relaxed) && message.wParam.0 == 0 {
            let carried = with(|g| g.carried(sys::seconds())).unwrap_or_default();
            _ = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(carried).spawn());
        }
        // Everything is saved and given back. Windows can crash when it takes down the graphics after this, and the guard would start Glimt again.
        _ = windows::Win32::System::Threading::TerminateProcess(windows::Win32::System::Threading::GetCurrentProcess(), 0);
        Ok(())
    }
}

/// Something that lies on the desktop.
#[derive(Clone, PartialEq)]
struct OnDesktop {
    path: String,
    folder: bool,
    /// As Windows shows it.
    name: String,
}

/// What a thread has read from the disks for the widgets. Only what has changed.
#[derive(Default)]
struct Read {
    desktop: Option<Vec<OnDesktop>>,
    disks: Option<Vec<(char, f32, u64)>>,
    /// When the note was written, and what is in it.
    note: Option<(Option<SystemTime>, String)>,
}

/// Whether the screen is dark, from how long the waits for it take: two in a row are over at once. One alone also happens on a lit
/// screen, on the first picture of a movement and when the thread wakes late.
fn dark_screen(quick: bool, was_quick: &mut bool) -> bool {
    std::mem::replace(was_quick, quick) && quick
}

/// Makes all the windows and everything that they show, still hidden.
fn build(state: State, folder: PathBuf) -> Result<Glimt> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: instance, lpszClassName: w!("Glimt"), hIcon: LoadIconW(Some(instance), windows::core::PCWSTR(1 as _)).unwrap_or_default(), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
        RegisterClassW(&class);
        let mut surfaces = vec![];
        for kind in Kind::ALL {
            let style = WS_EX_LAYERED | WS_EX_TOOLWINDOW
                | match kind {
                    // A click here must not take the user out of a game.
                    Kind::Island => WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                    Kind::Splash => WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                    Kind::Windows | Kind::Switch => WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                    popup if popup.is_popup() => WS_EX_TOPMOST,
                    Kind::Hills => WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, // clicks and the files on the desktop work through it
                    Kind::Dock => WS_EX_TOPMOST | WS_EX_NOACTIVATE, // a click on the dock must not take over from the user's window
                    _ => Default::default(),
                };
            let title = HSTRING::from(format!("Glimt – {}", kind.name()));
            let window = CreateWindowExW(style, w!("Glimt"), &title, WS_POPUP, 0, 0, 1, 1, None, None, Some(instance), None)?;
            surfaces.push(Surface { kind, window, glassy: false, hollow: false, orders: vec![], at: (0, 0), visible: if kind == Kind::Clock { state.clock > 0 } else { !kind.is_panel() && !state.hidden.contains(kind.name()) }, shown: false, wanted: false, stale: true, progress: Spring::default(), snapshot: None, ends: (0.0, 0.0), from: None, moved: false, hits: vec![] });
        }
        let edge = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, w!("Glimt"), None, WS_POPUP, 0, 0, 1, 1, None, None, Some(instance), None)?;
        SetLayeredWindowAttributes(edge, COLORREF(0), 1, LWA_ALPHA)?; // as good as invisible, but it feels the pointer

        // It takes clicks, so not WS_EX_TRANSPARENT, and never the keyboard. Only Glimt's main thread shows and hides it, whatever the graphics thread does.
        let stage = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("Glimt"), w!("Glimt – Alt+Tab"), WS_POPUP, 0, 0, 1, 1, None, None, Some(instance), None)?;
        SetLayeredWindowAttributes(stage, COLORREF(0), 255, LWA_ALPHA)?;

        let marking = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE, w!("Glimt"), w!("Glimt – Marking"), WS_POPUP, 0, 0, 1, 1, None, None, Some(instance), None)?;

        let main_window = surfaces[0].window;
        _ = wallpaper::follow_screen(main_window);
        let (media, song) = media::start(main_window, SONG_CHANGED);
        let arrived = net::Arrived::default();
        if !cfg!(test) {
            net::watch(main_window, ARRIVED, arrived.clone());
        }
        let work_wanted = Arc::new(AtomicBool::new(!state.no_work));
        let work = ai::start(main_window, WORK_CHANGED, work_wanted.clone());
        let (heard, hush) = (calls::Shared::default(), calls::Hush::read(&std::fs::read_to_string(calls::note_file(&folder)).unwrap_or_default()));
        let (mic_orders, orders) = mpsc::channel();
        if !cfg!(test) {
            calls::start(heard.clone(), orders);
        }
        let (heard_status, load) = (shell::SharedStatus::default(), Arc::new(Mutex::new((0.0, sys::ram().round()))));
        if !cfg!(test) {
            shell::watch_status(heard_status.clone(), Arc::clone(&load), main_window, STATUS_DONE);
            // The dock would grow and change its symbols in sight if it were shown without the answer, but it does not wait for ever.
            let began = Instant::now();
            while heard_status.lock().unwrap().is_none() && began.elapsed() < Duration::from_millis(300) {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        // Orders a frame each time the screen is ready for one, whatever its speed, and sleeps when nothing moves.
        let moving = Arc::new(AtomicBool::new(false));
        let pacer = std::thread::Builder::new().name("pace".into()).spawn({
            let (moving, due, window) = (moving.clone(), FRAME_DUE.with(Arc::clone), main_window.0 as isize);
            move || {
                let mut was_quick = false;
                loop {
                    while !moving.load(Ordering::Acquire) {
                        std::thread::park();
                        was_quick = false;
                    }
                    let began = Instant::now();
                    let failed = DwmFlush().is_err();
                    STOOD.fetch_max(began.elapsed().as_millis() as u32, Ordering::Relaxed);
                    if dark_screen(began.elapsed() < Duration::from_millis(2), &mut was_quick) || failed {
                        std::thread::sleep(Duration::from_millis(5)); // the screen is off or locked
                    }
                    if !due.swap(true, Ordering::AcqRel) && PostMessageW(Some(HWND(window as _)), FRAME, WPARAM(0), LPARAM(0)).is_err() {
                        due.store(false, Ordering::Release); // or nothing would ever move again
                    }
                }
            }
        }).unwrap();
        let mut app = App::new(state, sys::now());
        let (send, jobs) = std::sync::mpsc::channel::<(bool, view::LoadIcon)>();
        app.icon_loader = Some(send);
        // Also after a start of the computer the sign is there from the first second, before anything has been asked.
        (app.mic_off, app.has_mic) = (!hush.noted.is_empty(), !hush.noted.is_empty());
        let window = main_window.0 as isize;
        std::thread::Builder::new().name("icons".into()).spawn(move || {
            _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            // Without memory for a drawing of its own it waits, and what is asked for stands in the queue meanwhile.
            let g = loop {
                match Gfx::new() {
                    Ok(g) => break g,
                    Err(_) => std::thread::sleep(Duration::from_secs(1)),
                }
            };
            let mut waiting: Vec<(bool, view::LoadIcon)> = vec![];
            loop {
                if waiting.is_empty() {
                    let Ok(job) = jobs.recv() else { break };
                    waiting.push(job);
                }
                waiting.extend(jobs.try_iter());
                // The icons of the dock before the small pictures of files, each kind in its own order.
                let next = waiting.iter().position(|(can_wait, _)| !can_wait).unwrap_or(0);
                (waiting.remove(next).1)(&g);
                _ = PostMessageW(Some(HWND(window as _)), ICON_DONE, WPARAM(0), LPARAM(0));
            }
        }).unwrap();
        Ok(Glimt {
            g: Gfx::new()?,
            app,
            watch_since: None,
            watcher: None,
            watch_news: Default::default(),
            tool_news: Default::default(),
            ads: ads::Skipper::default(),
            scale: 1.0,
            surfaces,
            folder,
            note_time: None,
            unsaved: false,
            save_failed: Default::default(),
            disk: shell::worker("disk"),
            files: shell::worker("files"),
            asker: shell::worker("asker"),
            titles: shell::worker("titles"),
            began: Instant::now(),
            newer: Arc::default(),
            renews_itself: false,
            update: None,
            asked: None,
            lock_at: None,
            before_game: None,
            rearrange: true,
            warm: 0.0,
            dock_carried: false,
            hand: VecDeque::new(),
            toss: None,
            holding: None,
            lift: None,
            menu_folders: vec![],
            dressing: false,
            moving,
            pacer: pacer.thread().clone(),
            last_frame: Instant::now(),
            gaps: Default::default(),
            open: Spring::default(),
            pill: Spring::default(),
            tucked: false,
            over_window: false,
            aside: false,
            glance: Glance::default(),
            switching: None,
            stage,
            stalls: 0,
            reborn: None,
            pops: false,
            tray: None,
            tray_click: None,
            carrying: false,
            shelf_wanted: false,
            days_wanted: false,
            previewed: None,
            brightness: Default::default(),
            bright_request: 0,
            heard_status,
            volume_set: None,
            sound_orders: Default::default(),
            heard_sounds: Default::default(),
            asking_sounds: None,
            grown: [0; GROWS.len()],
            graphics: None,
            load_wanted: Default::default(),
            load_read: Arc::new(AtomicU32::new(u32::MAX)), // nothing for the first two seconds, and nothing ever without a counter
            tiled: vec![],
            before_tiles: HashMap::new(),
            fixed: HashSet::new(),
            settling: 0,
            free: false,
            grow: Spring::default(),
            reached: false,
            others: vec![],
            front_reaches: false,
            filled: false,
            filled_others: false,
            edge,
            edge_shown: false,
            marking,
            captured: Default::default(),
            listed: Default::default(),
            listing: None,
            list_again: None,
            unpainted: false,
            held: false,
            patience: if cfg!(test) { Duration::MAX } else { Duration::from_millis(8) },
            followed: (0, HWINEVENTHOOK::default()),
            drag: None,
            sliding: None,
            sought: None,
            glided: 0.0,
            gliding: None,
            on_desktop: None,
            files_read: Default::default(),
            reading: Default::default(),
            due: (true, true),
            late: None,
            load,
            title: Default::default(),
            media,
            song,
            programs: Default::default(),
            loading: Default::default(),
            last_scan: None,
            outside: Default::default(),
            outside_busy: false,
            nearby: Default::default(),
            boxes: None,
            arrived,
            looking_near: false,
            work,
            work_wanted,
            beating: false,
            dancing: false,
            waving: false,
            hills: None,
            heard,
            calls: Default::default(),
            recorders: Default::default(),
            awake_seen: 0,
            hush,
            mic_orders,
            mic_told: 0,
            mics: vec![],
            mic_asked: false,
            ears: vec![],
            quiet: 0,
            meter: None,
            hogs: Arc::new(Mutex::new((HashMap::new(), Instant::now(), None))),
            measuring: Arc::new(AtomicBool::new(false)),
            binning: Arc::new(AtomicBool::new(false)),
            trust: Default::default(),
            pinning: None,
            blocked: HashSet::new(),
            question: None,
            popup_since: Instant::now(),
            menu_at: (0, 0),
            menu_program: String::new(),
            launched: None,
            last_front: HWND::default(),
            boot_step: 0,
            screen: (1, 1),
            reload: true,
            wheel: 0,
            wheel_for: None,
            cleaned: Default::default(),
            clean_root: if cfg!(test) { format!(r"Software\GlimtTestClean\{:?}\", std::thread::current().id()) } else { settings::REAL.into() },
            look_again: Instant::now() + Duration::from_secs(10 * 60),
            came_back: vec![],
            guarded: shell::start_guard("--guard", std::process::id()).is_ok(),
            full_screen: false,
            in_use: String::new(),
            same_for: 0,
            hung_since: None,
            resting: None,
            called: false,
            start_key: false,
            over_item: None,
            over_start: false,
            own_front: false,
            themed: HashMap::new(),
            wallpaper: None,
            shows: None,
            told: (0, 0),
            leaving: vec![],
            picture_files: vec![],
            behind: None,
            glass: Default::default(),
            lens: Default::default(),
            copy_at: Instant::now(),
        })
    }
}

extern "system" fn on_other_window(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    with(|g| g.windows_changed());
}

/// A window has begun to be pulled or sized.
extern "system" fn on_pull(_: HWINEVENTHOOK, _: u32, window: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object == OBJID_WINDOW.0 {
        with(|g| g.pull_begun(window));
    }
}

/// The window in use has moved or changed size.
extern "system" fn on_moved(_: HWINEVENTHOOK, _: u32, window: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object == OBJID_WINDOW.0 {
        with(|g| g.front_moved(window));
    }
}

extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let point = (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32);
    if let Some(dark) = unsafe { wallpaper::dark(message, wparam, lparam) } {
        wallpaper::DARK.store(dark, Ordering::Relaxed); // not in Glimt, which may be busy and never hear it
        with(|g| g.update_hills());
    }
    let after = match message {
        WM_MOUSEMOVE => with(|g| {
            // Windows never tells when something else has taken the pointer in the middle of a drag.
            if wparam.0 & 1 == 0 && (g.drag.is_some() || g.sliding.is_some()) {
                g.hand.clear(); // a friend in the hand is dropped, not thrown
                g.app.scrub = None; // the song goes on from where it is
                _ = g.released();
            }
            if wparam.0 & 1 == 0 && (g.holding.take().is_some() | g.lift.take().is_some()) {
                (g.app.carried, g.app.search.carried) = (None, None); // lost, so nothing is started
                g.stale(Kind::Search);
                _ = unsafe { ReleaseCapture() };
            }
            let after = g.pointer_moved(window, point);
            if g.app.pointer.is_some_and(|p| p.0 == Kind::Buddy) {
                g.update_dance(); // the friend wakes up
            }
            after
        }),
        WM_MOUSELEAVE => with(|g| {
            let after = g.pointer_left();
            g.update_dance();
            after
        }),
        WM_LBUTTONUP | WM_MBUTTONUP if with(|g| g.stage == window) == Some(true) => with(|g| g.stage_click(point, message == WM_MBUTTONUP)),
        WM_LBUTTONDOWN | WM_RBUTTONUP if with(|g| g.stage == window) == Some(true) => Some(After::Nothing),
        WM_MOUSEACTIVATE if with(|g| g.stage == window) == Some(true) => return LRESULT(MA_NOACTIVATE as isize),
        stage::NEWS => with(|g| g.stage_news(wparam.0, lparam.0 as u32)),
        WM_TIMER if wparam.0 == STAGE_OFF => with(|g| {
            g.stage_hide();
            After::Nothing
        }),
        WM_LBUTTONDOWN => with(|g| {
            if g.kind_of(window) == Some(Kind::Buddy) {
                g.app.poked = Some(Instant::now());
            }
            let after = g.pressed(window, point);
            g.update_dance();
            after
        }),
        WM_LBUTTONUP => with(|g| g.released()),
        WM_RBUTTONUP => with(|g| g.open_menu(window, point)),
        WM_MBUTTONUP if with(|g| g.kind_of(window)) == Some(Some(Kind::Switch)) => with(|g| {
            g.switch_middle(point);
            After::Nothing
        }),
        WM_MOUSEWHEEL => with(|g| g.wheel_turned((wparam.0 >> 16) as i16 as i32)),
        WM_MOUSEACTIVATE if matches!(with(|g| g.kind_of(window)), Some(Some(Kind::Dock | Kind::Island | Kind::Windows | Kind::Switch))) => return LRESULT(MA_NOACTIVATE as isize),
        // In the dock it is a part of the dock, and a click on it takes the keyboard from nobody.
        WM_MOUSEACTIVATE if with(|g| g.app.state.perch && g.kind_of(window) == Some(Kind::Buddy)) == Some(true) => return LRESULT(MA_NOACTIVATE as isize),
        WM_KEYDOWN => with(|g| g.key(window, VIRTUAL_KEY(wparam.0 as u16))),
        WM_CHAR if wparam.0 == PASTE as usize => {
            shell::ask_paste(window, PASTE_READ);
            Some(After::Nothing)
        }
        WM_CHAR => with(|g| g.typed(window, wparam.0 as u32)),
        PASTE_READ => with(|g| {
            let after = g.typed(window, PASTE);
            shell::PASTED.lock().unwrap().clear(); // there may have been no field for it
            after
        }),
        WM_SYSCHAR => return LRESULT(0), // Windows looks for a menu to every key with Alt, and makes its sound because there is none
        WM_HOTKEY if matches!(wparam.0 as i32, SEARCH | START) => with(|g| g.search_key()),
        WM_HOTKEY => {
            with(|g| g.start_keyboard());
            Some(After::ShowParts)
        }
        AGAIN => with(|g| if g.kind_of(window).is_some_and(|kind| g.surface(kind).visible) { After::Focus(window) } else { After::Nothing }),
        WM_KILLFOCUS => with(|g| g.focus_lost(window, HWND(wparam.0 as _))),
        // It takes longer than a frame, and would be seen as a jerk in the middle of a movement.
        WM_TIMER if wparam.0 == SECOND => with(|g| if g.moving.load(Ordering::Acquire) && g.late.is_none() {
            g.late = Some(Instant::now());
            _ = unsafe { SetTimer(Some(window), LATE, 600, None) };
            After::Nothing
        } else {
            g.second_now()
        }),
        // The user may already have begun the next movement, and then it waits for that one too, but never for long.
        WM_TIMER if wparam.0 == LATE => with(|g| if g.moving.load(Ordering::Acquire) && g.late.is_some_and(|since| since.elapsed() < Duration::from_millis(500)) {
            _ = unsafe { SetTimer(Some(window), LATE, 600, None) };
            After::Nothing
        } else {
            g.second_now()
        }),
        WM_TIMER if wparam.0 == REST => with(|g| {
            _ = unsafe { KillTimer(Some(window), REST) };
            g.draw();
            After::Nothing
        }),
        WINDOWS_DONE => with(|g| {
            g.listing = None;
            let list = g.listed.lock().unwrap().take();
            if let Some((front, windows)) = list {
                g.windows_listed(windows.into_iter().map(|(window, program)| (HWND(window as _), program)).collect(), HWND(front as _));
                g.tuck();
                g.draw();
            }
            if let Some(front) = g.list_again.take() {
                g.list_windows(front);
            }
            After::Nothing
        }),
        WM_TIMER if wparam.0 == FULL => with(|g| {
            g.look_for_full_screen();
            if !g.full_screen {
                _ = unsafe { KillTimer(Some(window), FULL) };
            }
            After::Nothing
        }),
        WATCH_DONE => with(|g| {
            g.app.watch_busy = false;
            g.app.watch_on = watch::on();
            if g.app.watch_on && wparam.0 == 0 {
                let (file, now) = (g.folder.join(WATCH_SEEN), watch::now()); // from now on
                g.watch_since = Some(now.clone());
                _ = g.disk.send(Box::new(move || _ = sys::write_whole(&file, &now)));
            }
            if !g.app.watch_on {
                g.app.readers.clear();
            }
            g.stale(Kind::Settings);
            g.draw();
            const SAID_NO: usize = 1223;
            match wparam.0 {
                0 | SAID_NO => After::Nothing,
                code => g.ask(t("Discord-vakten").into(), fill("Det gick inte, fel {}.", code), "", None),
            }
        }),
        TITLE_READ => with(|g| {
            g.front_reaches = shell::reaches(g.last_front, &g.dock_area(), &g.titles);
            g.tuck();
            g.draw();
            After::Nothing
        }),
        FILES_READ => with(|g| {
            g.take_files();
            g.draw();
            After::Nothing
        }),
        TOOL_READ => with(|g| g.tool_read()),
        TOOL_COPIED => with(|g| g.ask(t("Kopierat").into(), t("Det gick inte att kopiera. Försök igen.").into(), "", None)),
        WATCH_READ => with(|g| {
            let Some((readers, told, since)) = g.watch_news.lock().unwrap().take() else { return After::Nothing };
            // Kept only when it is told here: a Glimt that is closing hears nothing more, and then the next one tells it.
            if g.watch_since.as_ref() != Some(&since) {
                let (file, since) = (g.folder.join(WATCH_SEEN), since.clone());
                _ = g.disk.send(Box::new(move || _ = sys::write_whole(&file, &since)));
            }
            (g.app.readers, g.watch_since) = (readers, Some(since));
            g.stale(Kind::Settings);
            if told.is_empty() {
                return After::Nothing;
            }
            g.ask(t("Ett program läste Discords inloggning").into(), fill("{}\n\nDet är inte Discord. Känner du inte igen det: ta bort programmet, byt lösenord i Discord och logga ut alla enheter där.", told), "", None)
        }),
        WM_TIMER if wparam.0 == BEAT => with(|g| g.beat()),
        WM_TIMER if wparam.0 == CARET => with(|g| g.blink()),
        WM_TIMER if wparam.0 == GLIDE => with(|g| g.glide()),
        WM_TIMER if wparam.0 == GLANCE => with(|g| g.glance_step()),
        WM_TIMER if wparam.0 == SWITCH => with(|g| g.switch_tick()),
        switch::KEY => {
            let handled = with(|g| g.switch_key(wparam.0, lparam.0 as u32));
            if handled.is_some() {
                switch::answered(); // only now: a Glimt that is stuck lets Windows have the keys
            }
            handled
        }
        WM_TIMER if wparam.0 == MARK => with(|g| g.take_mark()),
        WM_TIMER if wparam.0 == WAVE => with(|g| g.wave_step()),
        ICON_DONE => with(|g| {
            if g.take_icons() {
                g.draw();
            }
            After::Nothing
        }),
        BRIGHT_DONE => with(|g| {
            // What is being chosen right now is newer than the answer.
            if lparam.0 >> 1 == g.bright_request && g.sliding.is_none() && !g.brightness.lock().unwrap().1 {
                g.app.bright = (lparam.0 & 1 != 0).then(|| f32::from_bits(wparam.0 as u32));
                g.stale(Kind::Mixer);
                g.draw();
            }
            After::Nothing
        }),
        STATUS_DONE => with(|g| {
            g.take_status();
            g.draw();
            After::Nothing
        }),
        VOLUME_DONE => with(|g| {
            let volume = g.sound_orders.lock().unwrap().answer();
            if let Some(volume) = volume {
                g.show_volume(volume);
            }
            After::Nothing
        }),
        SOUNDS_DONE => with(|g| {
            g.take_sounds();
            After::Nothing
        }),
        BIN_DONE => with(|g| {
            g.binning.store(false, Ordering::Release);
            let full = wparam.0 == 1;
            if full != g.app.bin_full {
                g.app.bin_full = full;
                g.stale(Kind::Dock);
                g.draw();
            }
            After::Nothing
        }),
        HOGS_DONE => with(|g| {
            let found = g.hogs.lock().unwrap().2.take();
            // The rows do not change places under the pointer, where a click ends a program.
            if let Some(found) = found.filter(|_| g.app.pointer.is_none_or(|p| p.0 != Kind::Hogs)) {
                let paths: Vec<String> = found.iter().take(5).map(|h| h.path.clone()).collect();
                g.load_small_icons(paths);
                g.app.hogs = found;
                g.stale(Kind::Hogs);
                g.draw();
            }
            After::Nothing
        }),
        WM_TIMER if wparam.0 == DANCE => with(|g| {
            g.get_up();
            g.app.dance = g.app.dance.wrapping_add(1);
            g.stale(Kind::Buddy);
            g.draw();
            After::Nothing
        }),
        WM_TIMER => with(|g| {
            // Most of the time the pointer is nowhere near, and then there is nothing to look at.
            if g.aside || !g.tucked || (pointer_now().y as f32) < 100.0 * g.scale {
                g.tuck();
                g.draw();
            }
            After::Nothing
        }),
        DESKTOP => {
            desktop::seen();
            with(|g| match wparam.0 {
                desktop::MENU => g.open_desktop_menu(),
                desktop::RING => g.open_ring(desktop::start()),
                desktop::PICK => g.pick_ring(),
                _ => {
                    g.mark();
                    After::Nothing
                }
            })
        }
        TRAY_CHANGED => with(|g| {
            g.read_tray();
            g.draw();
            After::Nothing
        }),
        CAPTURED => with(|g| {
            let taken = g.captured.lock().unwrap().take();
            if g.behind.is_some() && let Some(picture) = taken {
                g.g.set_backdrop(picture);
                g.all_stale();
                g.draw();
            }
            After::Nothing
        }),
        FRAME => {
            let after = with(|g| g.frame());
            // Only now may the next one be ordered. Windows hands over posted messages before clicks and keys, so a frame that is
            // slower than the screen would otherwise always have another one waiting, and Glimt would never hear the user again.
            FRAME_DUE.with(|due| due.store(false, Ordering::Release));
            after
        }
        WM_COPYDATA => {
            // SAFETY: Windows has copied the parcel into this process, and it lives until this message is answered.
            let parcel = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
            if parcel.dwData != OPEN_TEXT || parcel.lpData.is_null() {
                return LRESULT(0);
            }
            let units = unsafe { std::slice::from_raw_parts(parcel.lpData as *const u8, parcel.cbData as usize) };
            let units: Vec<u16> = units.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
            Some(After::OpenNote(String::from_utf16_lossy(&units).into(), None))
        }
        SONG_CHANGED => with(|g| g.song_changed()),
        CLEAN_DONE => with(|g| g.clean_done()),
        SEEN => with(|g| {
            g.seen_behind();
            After::Nothing
        }),
        UPDATE_DONE => with(|g| g.renewed(wparam.0 == 1)),
        OUTSIDE_DONE => with(|g| g.outside_done()),
        SNIP_DONE => with(|g| g.snip_done()),
        // Pressed again, it takes the whole screen. Else everything is taken as it is, open panels included.
        shell::SNIP_KEY => {
            if snip::is_open() {
                snip::whole(wparam.0 as u32);
                Some(After::Nothing)
            } else {
                Some(After::Snip(snip::Tool::Copy, false))
            }
        }
        ARRIVED => with(|g| g.device_arrived()),
        shell::VOLUME_KEY => with(|g| g.volume_key(wparam.0 as u16)),
        volume::HEARD => with(|g| g.volume_heard(wparam.0 as u8)),
        NEARBY_DONE => with(|g| g.nearby_done(wparam.0 == 1)),
        PROGRAMS_DONE => with(|g| g.programs_done()),
        WORK_CHANGED => with(|g| g.work_changed()),
        TRUST_DONE => with(|g| g.trust_done()),
        PICTURES_DONE => with(|g| g.pictures_done(wparam.0, lparam.0 == 1)),
        LOCK_DONE => with(|g| g.lock_done(wparam.0 == 1)),
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED => with(|g| {
            g.rearrange = true; // done at the next second, when the change is complete
            if message == WM_DISPLAYCHANGE {
                g.switch_end(); // its stage is as large as the screen was
            }
            // Windows has read its own pointers again, or wants them in another size.
            if message != WM_SETTINGCHANGE || matches!(wparam.0 as u32, 0x0057 | 0x2029) {
                pointer::wear(g.app.state.mac_pointer(), g.scale);
            }
            After::Nothing
        }),
        WM_CLIPBOARDUPDATE => {
            shell::remember_clip();
            None
        }
        WM_ENDSESSION => with(|g| {
            g.stop_skipping_ads();
            g.save();
            if wparam.0 != 0 && !settings::starts() {
                g.leave_mic(false); // Glimt does not come back by itself, so nothing would say that a microphone is off
            } else if wparam.0 != 0 && lparam.0 as u32 & ENDSESSION_LOGOFF != 0 {
                g.hush.lend();
            }
            if wparam.0 != 0 && g.app.state.no_boxes {
                // Glimt may not start with the computer next time. If nothing ends after all, they are hidden again in half a minute.
                _ = settings::hide_boxes(settings::REAL, &g.folder, false);
                g.boxes = Some((true, Instant::now()));
            }
            g.saved(); // last, for it waits for the disk, and Windows gives only a few seconds
            After::Nothing
        }),
        // Alt+F4, or taskkill without /f, would otherwise destroy a window that Glimt goes on using: then the dock or a panel is gone until Glimt starts again.
        WM_CLOSE => with(|g| match g.kind_of(window) {
            Some(kind) if kind.is_popup() => g.dismiss(kind),
            Some(kind) if kind.is_panel() => {
                g.close(kind);
                After::Nothing
            }
            _ => After::Nothing,
        }),
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    };
    // A result that comes while Glimt is busy, in a loop of Windows' own such as a drag, comes again a moment later instead of being lost.
    static RESENT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let busy = after.is_none() && matches!(message, SEEN | CAPTURED | WINDOWS_DONE | ICON_DONE | BIN_DONE | TRUST_DONE | PICTURES_DONE | LOCK_DONE | STATUS_DONE | VOLUME_DONE | SOUNDS_DONE | SNIP_DONE | WATCH_READ | FILES_READ | TITLE_READ | TOOL_READ | TOOL_COPIED | PASTE_READ);
    if !busy {
        RESENT.store(0, Ordering::Relaxed);
    } else if RESENT.fetch_add(1, Ordering::Relaxed) < 600 {
        let window = window.0 as isize;
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            _ = unsafe { PostMessageW(Some(HWND(window as _)), message, wparam, lparam) };
        });
    }
    run(after);
    LRESULT(0)
}

fn run(after: Option<After>) {
    match after {
        Some(After::Launch(path)) => sys::launch(&path),
        Some(After::LaunchAll(paths)) => paths.iter().for_each(|path| sys::launch(path)),
        Some(After::Pin(window, back)) => commands::pin(window, back),
        Some(After::Snip(tool, waited)) => {
            // Taken from the settings, as on the page about what is new, it goes back there.
            let front = unsafe { GetForegroundWindow() };
            if let Some((home, back)) = with(|g| (g.surfaces[0].window, if g.surface(Kind::Settings).window == front { front } else { g.last_front })) {
                snip::open(tool, waited, home, back);
            }
        }
        Some(After::EmptyBin(owner)) => {
            // A large bin takes minutes, and Glimt would look as if it hung.
            let owner = owner.0 as isize;
            std::thread::spawn(move || unsafe {
                _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                shell::empty_bin(HWND(owner as _));
                _ = PostMessageW(Some(HWND(owner as _)), BIN_DONE, WPARAM(shell::bin_full() as usize), LPARAM(0));
            });
        }
        Some(After::JumpTo(path)) => {
            if !sys::bring_to_front(&path) {
                sys::launch(&path);
            }
        }
        Some(After::ShowParts) => show_parts(),
        Some(After::Focus(window)) => focus(window),
        Some(After::Show(window)) => shell::show_window(window),
        Some(After::Switch(window)) => shell::switch_to(window),
        Some(After::Fly(window, icon, out, style, pace)) => shell::fly(window, icon, out, style, pace, None),
        Some(After::Unfold(window, pill, island, style, pace)) => shell::fly(window, pill, true, style, pace, Some(island)),
        Some(After::Minimise(window)) => shell::minimise(window),
        Some(After::Keys(window, key, with)) => shell::press(window, key, with),
        Some(After::Window(window, 0)) => shell::close(window),
        Some(After::Window(window, _)) => shell::zoom(window),
        Some(After::Reveal(path)) => _ = std::process::Command::new(sys::in_full("explorer.exe")).raw_arg(format!("/select,\"{path}\"")).spawn(),
        Some(After::Power(power)) => settings::power(power, &with(|g| g.folder.clone()).unwrap_or_default()),
        Some(After::OpenNote(path, place)) => {
            let (corner, size) = place.map_or((None, None), |(corner, size)| (Some(corner), size));
            if let Err(error) = note::open(&path, place.is_some(), corner, size) {
                tell(t("Anteckning"), format!("{}\n{error}", t("Fönstret kunde inte öppnas.")));
            }
        }
        Some(After::ChooseIcon(program)) => {
            if let Some(dock) = with(|g| g.surfaces[0].window)
                && let Some(icon) = note::choose_icon(dock)
            {
                with(|g| g.set_icon(&program, Some(icon)));
            }
        }
        Some(After::SharePreset(window, name, worn)) => {
            if let Some(path) = note::choose_place_for_desktop(window, &name)
                && let Err(error) = std::fs::write(&path, logic::shared_desktop(&name, &worn))
            {
                tell("Glimt", format!("{}\n{error}", fill("Kunde inte spara: {}", &path.display().to_string())));
            }
        }
        Some(After::OpenPreset(window)) => {
            if let Some(path) = note::choose_desktop(window) {
                match std::fs::read(&path).ok().and_then(|b| logic::read_shared(&String::from_utf8_lossy(&b))) {
                    Some((name, worn)) => _ = with(|g| g.add_preset(name, worn)),
                    None => tell("Glimt", t("Det är inget skrivbord från Glimt.").into()),
                }
            }
        }
        Some(After::ChoosePictures(window)) => {
            let files = note::choose_pictures(window);
            if !files.is_empty() {
                with(|g| g.work_with_pictures(pictures::Job::Add(files)));
            }
        }
        Some(After::Note(window, then)) => note::then(window, then),
        Some(After::Carry(window, files)) => match shelf::carry(window, &files) {
            shelf::Carried::Clicked => {
                if let [file] = &files[..] {
                    with(|g| g.start_splash_of(g.island_pill(), file));
                    sys::launch(file);
                }
            }
            shelf::Carried::Away => _ = with(|g| {
                g.app.state.shelf.retain(|file| !files.contains(file));
                g.load_shelf();
            }),
            // File Explorer says the same when it has moved the files.
            shelf::Carried::Back => _ = with(|g| g.load_shelf()),
        },
        Some(After::Quit(remove)) => match note::unsaved() {
            Some(window) => {
                focus(window);
                _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }; // asks what to do with the words
            }
            None => {
                _ = with(|g| {
                    g.stop_skipping_ads();
                    g.leave_mic(RENEWED.load(Ordering::Relaxed) && !remove);
                    After::Nothing
                });
                unsafe { PostQuitMessage(remove as i32) }
            }
        },
        Some(After::Nothing) | None => {}
    }
}

/// Files are being dragged to the island.
fn on_files(event: shelf::Event) {
    with(|g| {
        g.app.dropping = matches!(event, shelf::Event::Over);
        match event {
            shelf::Event::Over => g.open_shelf(),
            shelf::Event::Left => {}
            shelf::Event::Dropped(files) => {
                for file in files {
                    if !g.app.state.shelf.contains(&file) && g.app.state.shelf.len() < shelf::MOST {
                        g.app.state.shelf.push(file);
                    }
                }
                g.load_shelf();
            }
        }
        g.stale(Kind::Island);
        g.start_moving();
    });
}

fn focus(window: HWND) {
    unsafe {
        _ = ShowWindow(window, SW_SHOW);
        shell::take_keyboard(window);
        _ = SetFocus(Some(window));
    }
}

fn show_parts() {
    let Some(windows) = with(|g| g.surfaces.iter().filter(|s| s.shown && s.kind != Kind::Hills).map(|s| s.window).collect::<Vec<_>>()) else { return };
    if windows.is_empty() {
        return;
    }
    unsafe {
        _ = SetForegroundWindow(windows[0]);
        for window in windows {
            _ = SetWindowPos(window, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
    with(|g| g.lay_friend());
}


/// Slower than other things that leave, so that one sees how the dock does it.
const TUCKING: logic::Feel = (330.0, 35.0);

/// Where something begins and ends in a picture, across or from top to bottom. Shadows do not count.
fn ends(picture: &Picture, stands: bool, zoom: f32) -> (f32, f32) {
    let solid = picture.pixels.chunks_exact(4).enumerate().filter(|(_, pixel)| pixel[3] > 100);
    let (first, last) = solid.map(|(i, _)| if stands { i as u32 / picture.width } else { i as u32 % picture.width }).fold((u32::MAX, 0), |(a, b), n| (a.min(n), b.max(n)));
    if first > last { (0.0, if stands { picture.height } else { picture.width } as f32 / zoom) } else { (first as f32 / zoom, (last + 1) as f32 / zoom) }
}

/// Stands for the brightness among the programs whose sound is changed by pulling.
const SCREEN: &str = "\0screen";
/// And this for the place in the song.
const SONG: &str = "\0song";
/// And this for a line in the settings, see `view::Slider`.
const PULLED: &str = "\0pulled";

/// Any number below `most`, another one every time.
fn any(most: usize) -> usize {
    use std::hash::{BuildHasher, Hasher};
    std::hash::RandomState::new().build_hasher().finish() as usize % most.max(1)
}

impl Glimt {
    fn surface(&mut self, kind: Kind) -> &mut Surface {
        self.surfaces.iter_mut().find(|s| s.kind == kind).unwrap()
    }

    fn kind_of(&self, window: HWND) -> Option<Kind> {
        self.surfaces.iter().find(|s| s.window == window).map(|s| s.kind)
    }

    fn stale(&mut self, kind: Kind) {
        self.surface(kind).stale = true;
    }

    fn all_stale(&mut self) {
        self.surfaces.iter_mut().for_each(|s| s.stale = true);
        note::refresh_all();
    }

    /// Pixels per unit. The user can make the dock smaller or larger.
    fn zoom(&self, kind: Kind) -> f32 {
        if kind == Kind::Mixer && self.app.showing_controls() && self.screen.1 > 0 {
            // Reserve enough height for the editor so shortcuts never make the panel jump in size.
            let high = view::controls_max_height();
            return (self.scale * self.app.state.panels as f32 / 100.0)
                .min((self.screen.1 as f32 - 40.*self.scale).max(1.) / high);
        }
        if self.app.state.mac() && kind==Kind::Settings && self.screen.1>0 {
            let (w,h) = self.app.size(kind);
            let budget = (self.screen.0 as f32/w).min((self.screen.1 as f32-self.scale*106.).max(1.)/h);
            let preferred=self.scale*self.app.state.panels as f32 / 100.0;
            let normal=preferred.min(budget);
            return if self.app.prefs.zoomed {
                if budget>normal+0.03 {budget.min(preferred*1.35)} else {normal*0.88}
            } else { normal };
        }
        if kind == Kind::Settings && self.screen.1 > 0 {
            return (self.scale * self.app.state.panels as f32 / 100.0).min(self.screen.1 as f32 / self.app.size(kind).1); // it can always be made smaller again
        }
        self.scale * if kind == Kind::Hills || self.app.state.mac() && kind == Kind::Island {
            1.0
        } else if kind == Kind::Dock || kind == Kind::Buddy && self.app.state.perch {
            self.app.state.dock as f32 / 100.0 * if self.app.state.liquid() { 1.24 } else { 1.0 }
        } else if Kind::WIDGETS.contains(&kind) {
            view::WIDGET_SIZES[self.app.state.sizes.get(kind.name()).copied().unwrap_or(1).min(view::WIDGET_SIZES.len() - 1)]
        } else if kind.is_panel() && kind != Kind::Splash {
            self.app.state.panels as f32 / 100.0
        } else {
            1.0
        }
    }

    fn pixels(&self, kind: Kind) -> (i32, i32) {
        let ((w, h), zoom) = (self.app.size(kind), self.zoom(kind));
        if kind == Kind::Hills {
            return (self.screen.0, (h * zoom).ceil() as i32);
        }
        ((w * zoom).ceil() as i32, (h * zoom).ceil() as i32)
    }

    /// Tells the glass where on the screen it is.
    fn sheet_at(&mut self, at: (i32, i32), zoom: f32) {
        self.g.screen = (self.screen.0 as f32 / zoom, self.screen.1 as f32 / zoom);
        self.g.origin = (at.0 as f32 / zoom, at.1 as f32 / zoom);
    }

    fn draw(&mut self) {
        if self.held {
            return;
        }
        self.paint_all();
        self.look_behind();
    }

    /// Says which glass there is to look through. None in a game, so that nothing there gets slower.
    fn look_behind(&mut self) {
        self.g.surface.set(None); // what is painted elsewhere, such as the lock screen, has nothing behind it
        // In the macOS layout the glass is a lens whether it may look at the windows or not. Without them it bends the wallpaper.
        let (mac, liquid, windows) = (self.app.state.mac(), self.app.state.liquid(), self.app.state.sees());
        let off = self.full_screen || !windows && !liquid || cfg!(test);
        // Clear glass in the macOS layout, and how soft it is. What has words on it is softer.
        let clear = self.app.state.glass == 0;
        // The pages of the Control Center have as many words on them as a menu.
        let pages = !self.app.showing_controls();
        // The dock can be such a lens without the rest of that layout.
        let soft = |kind: Kind| if mac || liquid && matches!(kind, Kind::Dock | Kind::Windows) { glass::softness(if kind == Kind::Mixer && pages { Kind::Menu } else { kind }, clear) } else { 0 };
        // A wallpaper that moves is only copied now and then. The Control Center gets a new copy when it opens, and everything else lets it be seen as it is.
        // Where the graphics card draws the glass it is only seen like this for a moment.
        let still = self.behind.is_none();
        let places: Vec<glass::Place> = self.surfaces.iter().enumerate().filter(|(_, s)| !off && s.shown && s.wanted && s.glassy && (windows || soft(s.kind) > 0) && (!Kind::WIDGETS.contains(&s.kind) || mac && s.kind == Kind::Music) && !(s.kind == Kind::Switch && self.app.switch.look > 0)).map(|(i, s)| {
            let (w, h) = self.pixels(s.kind);
            // A dock over a window that may not be looked at, or over the hills of the sound, only bends its rim. The rest lets them through.
            let through = s.kind == Kind::Dock && (!windows && self.app.covered || self.over_hills());
            (i, s.window.0 as isize, [s.at.0, s.at.1, s.at.0 + w, s.at.1 + h], soft(s.kind), still && !through || s.kind == Kind::Mixer || self.on_card(i) && self.lens.works())
        }).collect();
        self.g.keep_behind(&places.iter().filter(|p| p.3 > 0).map(|p| p.0).collect::<Vec<_>>());
        if self.g.lost_behind() {
            self.glass.again();
        }
        // The dock and the Control Center have theirs drawn by the graphics card, as soon as they lie still.
        let desktop = self.behind.map_or(0, |window| unsafe { GetAncestor(window, GA_ROOT) }.0 as isize);
        let panes: Vec<lens::Pane> = self.surfaces.iter().enumerate().filter(|(i, s)| s.progress.at == 1.0 && !s.orders.is_empty() && places.iter().any(|p| p.0 == *i) && self.on_card(*i)).map(|(i, s)| {
            let (w, h) = self.pixels(s.kind);
            lens::Pane { surface: i, window: s.window.0 as isize, at: [s.at.0, s.at.1, s.at.0 + w, s.at.1 + h], orders: s.orders.clone(), soft: soft(s.kind), desktop }
        }).collect();
        self.glass.calm(self.surfaces.iter().enumerate().filter(|(_, s)| s.hollow).fold(0, |all, (i, _)| all | 1 << i));
        let own = self.surfaces[0].window.0 as isize;
        let told = move || _ = unsafe { PostMessageW(Some(HWND(own as _)), SEEN, WPARAM(0), LPARAM(0)) };
        self.lens.show(panes, self.screen, &self.g.backdrop, told);
        self.glass.look(places, self.screen, &self.g.backdrop, windows, move || _ = unsafe { PostMessageW(Some(HWND(own as _)), SEEN, WPARAM(0), LPARAM(0)) });
    }

    /// The hills of the sound are a window of Glimt's own, which is never looked at.
    fn over_hills(&self) -> bool {
        self.app.state.edge() == 0 && self.surfaces.iter().any(|s| s.kind == Kind::Hills && s.shown)
    }

    /// Whether the glass of this surface can be drawn by the graphics card, which has to know all that lies behind it.
    fn on_card(&self, i: usize) -> bool {
        let kind = self.surfaces[i].kind;
        self.app.state.liquid() && self.app.state.sees() && !self.full_screen && !self.dock_carried && !cfg!(test) && (self.behind.is_some() || self.g.backdrop.is_some())
            && self.surfaces[i].wanted && (kind == Kind::Dock && !self.over_hills() || self.app.state.mac() && kind == Kind::Mixer && self.app.showing_controls())
    }

    fn seen_behind(&mut self) {
        let began = Instant::now();
        for piece in self.glass.take() {
            let before = self.g.light_of(piece.surface);
            self.g.put_behind(&piece);
            // What is drawn by the graphics card only has to be painted again when its veil depends on it.
            let same = before.zip(self.g.light_of(piece.surface)).is_some_and(|(a, b)| (a - b).abs() < 0.012);
            let surface = &mut self.surfaces[piece.surface];
            surface.stale |= !surface.hollow || !same;
        }
        for i in 0..self.surfaces.len() {
            if self.lens.ready(i) != self.surfaces[i].hollow && self.on_card(i) {
                self.surfaces[i].moved = true; // so that it is looked at
            }
        }
        if self.app.state.liquid() {
            self.start_moving(); // the glass may have to go from dark to light
        }
        self.draw();
        self.glass.took(began.elapsed());
    }

    fn paint_all(&mut self) {
        if GROWS.iter().zip(self.grown).any(|(&kind, high)| self.surface(kind).visible && self.pixels(kind).1 != high) {
            self.arrange();
        }
        // Where the dock is now, the friend on it is too.
        let dock = &self.surfaces[0];
        if dock.stale || dock.moved {
            self.perch();
        }
        // What the user works with comes first. Widgets that only have a new look can wait for the next turn, so that clicks are heard in between.
        self.unpainted = false;
        let (began, pointed) = (Instant::now(), self.app.pointer.map(|p| p.0));
        let mut order: Vec<usize> = (0..self.surfaces.len()).collect();
        order.sort_by_key(|&i| { let kind = self.surfaces[i].kind; (Some(kind) != pointed, Kind::WIDGETS.contains(&kind)) });
        for i in order {
            let Surface { kind, window, at, shown, wanted, stale, progress, moved, hollow, .. } = self.surfaces[i];
            // A surface that is about to lose its live glass paints its own first.
            if !shown || !stale && !moved && (!hollow || self.on_card(i)) {
                continue;
            }
            if kind == Kind::Hills {
                (self.surfaces[i].stale, self.surfaces[i].moved) = (false, false); // a thread of its own paints it
                continue;
            }
            if !moved && wanted && progress.at == 1.0 && Kind::WIDGETS.contains(&kind) && Some(kind) != pointed && began.elapsed() > self.patience {
                self.unpainted = true;
                _ = unsafe { SetTimer(Some(self.surfaces[0].window), REST, USER_TIMER_MINIMUM, None) };
                continue;
            }
            mark();
            let (t, zoom, size) = (progress.at, self.zoom(kind), self.pixels(kind));
            if kind == Kind::Dock && stale {
                self.app.over_dock = self.surfaces.iter().filter(|s| s.kind.is_panel() && s.wanted).map(|s| {
                    let ((w, h), size) = (self.app.size(s.kind), self.zoom(s.kind));
                    let to = |from: i32, dock: i32, n: f32| ((from - dock) as f32 + n * size) / zoom;
                    draw::Rect { left: to(s.at.0, at.0, view::SIDE), top: to(s.at.1, at.1, view::TOP), right: to(s.at.0, at.0, w - view::SIDE), bottom: to(s.at.1, at.1, h - view::SIDE) }
                }).collect();
            }
            let settled = wanted && t == 1.0;
            let control = kind == Kind::Mixer && self.app.showing_controls();
            let opacity = if settled { 1.0 } else if control {
                view::controls_motion(t)
            } else { (t * 1.7).clamp(0.0, 1.0) };
            // Slide Start as a single layer so reversing it never needs a scaled copy.
            // The dock has ways of its own to hide, which take its picture apart.
            let tucks = kind == Kind::Dock && !settled && self.app.state.tuck != logic::GLIDE;
            let way = match kind {
                Kind::Dock => self.app.look().depth() + 10.0,
                Kind::Island if !self.pops => -60.0,
                Kind::Search => 6.0,
                _ => 0.0,
            };
            let way = ((1.0 - t) * way * zoom) as i32;
            let place = match self.app.state.edge() {
                1 if matches!(kind, Kind::Dock | Kind::Search) => (at.0, at.1 - way),
                2 if matches!(kind, Kind::Dock | Kind::Search) => (at.0 - way, at.1),
                3 if matches!(kind, Kind::Dock | Kind::Search) => (at.0 + way, at.1),
                _ => (at.0, at.1 + way),
            };
            let grows = !settled && match kind {
                Kind::Island if self.pops => wanted,
                Kind::Dock => tucks,
                Kind::Island | Kind::Search => false,
                Kind::Splash => !wanted && self.app.mac_boot.is_none(),
                _ => true,
            };
            self.surfaces[i].moved = false;
            if !grows {
                self.surfaces[i].snapshot = None;
                // What is on its way out keeps its last picture, unless the glass is missing in it.
                let hollow = settled && self.on_card(i) && self.lens.ready(i);
                if (stale || hollow != self.surfaces[i].hollow) && wanted || self.surfaces[i].hollow && !hollow {
                    self.g.hollow.set(hollow);
                    self.g.orders.take();
                    self.sheet_at(at, zoom);
                    self.g.glassy.set(false);
                    self.g.surface.set(Some(i));
                    let mut hits = vec![];
                    let drawn = self.g.show_clear(window, place, size, zoom, opacity, |g| {
                        hits = self.app.paint(g, kind);
                        hits.iter().map(|hit| hit.0).collect()
                    });
                    self.g.hollow.set(false);
                    self.surfaces[i].hollow = hollow && drawn.is_ok();
                    self.surfaces[i].orders = self.g.orders.take();
                    self.surfaces[i].hits = hits;
                    self.surfaces[i].glassy = self.g.glassy.get();
                    mark();
                    self.surfaces[i].stale = drawn.is_err(); // for example while the screen is locked: try again next time
                } else if moved {
                    _ = Gfx::fade(window, place, opacity);
                    mark();
                }
                continue;
            }
            // Painted once, and then only stretched.
            self.surfaces[i].hollow = false;
            if self.surfaces[i].snapshot.is_none() || stale && wanted {
                self.sheet_at(at, zoom);
                self.g.glassy.set(false);
                self.g.surface.set(Some(i));
                let mut hits = vec![];
                let picture = self.g.canvas(size.0, size.1, zoom, |g| hits = self.app.paint(g, kind), |_, pixels| {
                    let (width, height) = (size.0 as u32, size.1 as u32);
                    let bitmap = self.g.bitmap_of(width, height, pixels);
                    mark();
                    // Only a dock that comes apart has to know where it ends.
                    let copy = || {
                        #[cfg(test)]
                        tests::COPIES.set(tests::COPIES.get() + 1);
                        Picture { width, height, pixels: pixels.to_vec() }
                    };
                    Ok((tucks.then(copy), bitmap))
                });
                let edge = self.app.state.edge();
                let surface = &mut self.surfaces[i];
                surface.glassy = self.g.glassy.get();
                if let Ok((Some(picture), _)) = &picture {
                    surface.ends = ends(picture, edge >= 2, zoom);
                }
                mark();
                surface.snapshot = picture.and_then(|picture| picture.1).ok();
                surface.stale = false;
                if wanted {
                    surface.hits = hits;
                } else if tucks {
                    surface.hits.clear(); // nothing is where it was
                }
            }
            if tucks {
                let deep = self.app.look().depth() + 18.0;
                let pieces = logic::tuck_pieces(self.app.state.tuck, self.app.state.edge(), (size.0 as f32 / zoom, size.1 as f32 / zoom), self.surfaces[i].ends, deep, t);
                if let Some(snapshot) = &self.surfaces[i].snapshot {
                    _ = self.g.show(window, at, size, zoom, 1.0, |g| g.pieces(snapshot, zoom, pieces));
                    mark();
                }
                continue;
            }
            // What has a place it belongs to grows all the way out of it.
            let from = self.surfaces[i].from;
            let factor = if control {
                view::controls_scale(t)
            } else if kind == Kind::Splash { 1.0 + 0.12 * (1.0 - t) } else if from.is_some() { 0.06 + 0.94 * t } else { 0.86 + 0.14 * t };
            let from = from.unwrap_or((at.0 as f32 + size.0 as f32 / 2.0, at.1 as f32 + size.1 as f32 / 2.0));
            let (x, y) = (from.0 + (at.0 as f32 - from.0) * factor, from.1 + (at.1 as f32 - from.1) * factor);
            let place = (x.floor() as i32, y.floor() as i32);
            let (w, h) = (size.0 as f32 / zoom, size.1 as f32 / zoom);
            if let Some(snapshot) = &self.surfaces[i].snapshot {
                _ = self.g.show(window, place, size, zoom, opacity, |g| g.picture(snapshot, rect(x.fract().abs() / zoom, y.fract().abs() / zoom, w * factor, h * factor), 0.0, 1.0));
                mark();
            }
        }
    }

    /// The place of the friend in the dock, on the screen.
    fn perched_at(&self) -> (i32, i32) {
        let ((x, y), zoom, dock) = (self.app.perch_at(), self.zoom(Kind::Dock), self.surfaces[0].at);
        (dock.0 + (x * zoom).round() as i32, dock.1 + (y * zoom).round() as i32)
    }

    fn move_friend(&mut self, at: (i32, i32)) {
        let friend = self.surface(Kind::Buddy);
        if friend.at != at {
            (friend.at, friend.moved) = (at, true);
        }
    }

    /// Where the friend stands on the screen when it lives in the dock and has not left it.
    fn perch(&mut self) {
        if self.app.perched() && !self.out() {
            let at = self.perched_at();
            self.move_friend(at);
        }
    }

    fn carries_friend(&self) -> bool {
        self.app.state.perch && self.dock_carried && matches!(self.drag, Some((Kind::Buddy, ..)))
    }

    /// The friend is in the hand, in the air or lying somewhere.
    fn out(&self) -> bool {
        self.toss.is_some() || self.carries_friend()
    }

    fn can_fly(&mut self) -> bool {
        self.animated() && self.app.perched() && self.surface(Kind::Buddy).wanted
    }

    /// Nothing may leave it lying somewhere: without movements, or without the dock, it is home at once.
    fn keep_friend_safe(&mut self) {
        if self.toss.is_some() && !self.can_fly() || self.carries_friend() && !self.surface(Kind::Buddy).wanted {
            self.send_home();
        }
    }

    fn send_home(&mut self) {
        if self.app.state.perch && matches!(self.drag, Some((Kind::Buddy, ..))) {
            (self.drag, self.dock_carried) = (None, false);
            _ = unsafe { ReleaseCapture() };
        }
        self.toss = None;
        self.hand.clear();
        if self.app.tossed.take().is_some() {
            self.stale(Kind::Buddy);
        }
        self.perch();
        self.lay_friend();
        self.update_dance();
    }

    /// Takes it out of the dock. Its place there stays empty, and it is over everything until it is back.
    fn lift(&mut self) {
        self.show_tossed(false, false);
        _ = unsafe { SetWindowPos(self.surface(Kind::Buddy).window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
        self.update_dance();
    }

    fn show_tossed(&mut self, over: bool, dizzy: bool) {
        let tossed = Some(view::Tossed { over, dizzy });
        if self.app.tossed != tossed {
            self.app.tossed = tossed;
            self.stale(Kind::Buddy);
        }
    }

    /// The hand lets go of the friend it carried, with the speed it had.
    fn let_go(&mut self) {
        let (first, last) = (self.hand.front().copied(), self.hand.back().copied());
        let most = logic::FASTEST * self.scale;
        let speed = match (first, last) {
            (Some(first), Some(last)) if message_time().wrapping_sub(last.2) <= STILL && last.2 != first.2 => {
                let each = |from: i32, to: i32| ((to - from) as f32 * 1000.0 / last.2.wrapping_sub(first.2) as f32).clamp(-most, most);
                (each(first.0, last.0), each(first.1, last.1))
            }
            _ => (0.0, 0.0),
        };
        self.hand.clear();
        if !self.can_fly() {
            self.send_home();
        } else {
            let (at, hand) = (self.surface(Kind::Buddy).at, pointer_now());
            let at = (at.0 as f32, at.1 as f32);
            // The walls and the floor are those of the main screen. From another one it leaps home without a fall.
            self.toss = Some(if (0..self.screen.0).contains(&hand.x) && (0..self.screen.1).contains(&hand.y) {
                Toss::Air { at, speed, since: Instant::now(), tumbles: speed.0.hypot(speed.1) >= TUMBLE * self.scale, hard: false }
            } else {
                Toss::Home { from: at, t: 0.0 }
            });
            self.start_moving();
            self.update_dance();
        }
        self.draw();
    }

    /// One frame of the flight. Only the friend's window moves.
    fn fly(&mut self, time: f32) -> bool {
        if matches!(self.toss, None | Some(Toss::Dizzy(_))) {
            return false;
        }
        self.keep_friend_safe();
        let zoom = self.zoom(Kind::Buddy);
        match self.toss {
            Some(Toss::Air { mut at, mut speed, since, tumbles, hard }) => {
                let figure = self.app.figure(zoom).map(|v| v * zoom);
                let mut floor = if self.replaces_taskbar() { self.screen.1 } else { sys::work_area().bottom } as f32;
                // The top of the dock's glass, where the dock lies at the bottom and the friend comes from above it.
                // Let go inside the glass it does not fall through: it lands where its feet stand at home.
                if self.app.state.edge() == 0 {
                    let (dock_zoom, (dock, wide)) = (self.zoom(Kind::Dock), (self.surfaces[0].at, self.pixels(Kind::Dock).0));
                    let (top, side) = (dock.1 as f32 + self.app.dock_top() * dock_zoom, view::SIDE * dock_zoom);
                    let middle = at.0 + (figure[0] + figure[2]) / 2.0;
                    if (dock.0 as f32 + side..(dock.0 + wide) as f32 - side).contains(&middle) {
                        let (feet, stood) = (at.1 + figure[3], self.perched_at().1 as f32 + figure[3]);
                        if feet <= top + 1.0 {
                            floor = top;
                        } else if feet <= stood.max(top + self.app.look().depth() * dock_zoom) + 1.0 {
                            floor = stood;
                        }
                    }
                }
                let room = [-figure[0], -figure[1], self.screen.0 as f32 - figure[2], floor - figure[3]];
                let hit = logic::fall(&mut at, &mut speed, room, logic::GRAVITY * self.scale, logic::BOUNCE, time);
                let hard = hard || hit.is_some_and(|hit| hit >= HARD * self.scale);
                let rests = hit.is_some_and(|hit| hit < logic::SETTLE * self.scale);
                if rests && hard {
                    self.toss = Some(Toss::Dizzy(Instant::now()));
                    self.show_tossed(false, true);
                } else {
                    self.toss = Some(if rests || since.elapsed() >= AIRBORNE { Toss::Home { from: at, t: 0.0 } } else { Toss::Air { at, speed, since, tumbles, hard } });
                    self.show_tossed(tumbles && !rests && (since.elapsed().as_secs_f32() / TURN) as u32 % 2 == 1, false);
                }
                self.move_friend((at.0.round() as i32, at.1.round() as i32));
                true
            }
            Some(Toss::Home { from, t }) => {
                let t = t + time / LEAP;
                if t >= 1.0 {
                    self.send_home();
                    return false;
                }
                let to = self.perched_at();
                let to = (to.0 as f32, to.1 as f32);
                let high = 30.0 * zoom + 0.2 * (to.0 - from.0).hypot(to.1 - from.1);
                self.toss = Some(Toss::Home { from, t });
                self.show_tossed(false, false);
                self.move_friend(((from.0 + (to.0 - from.0) * t).round() as i32, (from.1 + (to.1 - from.1) * t - high * 4.0 * t * (1.0 - t)).round() as i32));
                true
            }
            _ => false,
        }
    }

    /// The dizziness passes. The timer of its legs looks, for nothing else runs meanwhile.
    fn get_up(&mut self) {
        if let Some(Toss::Dizzy(since)) = self.toss && since.elapsed() >= DIZZY {
            let at = self.surface(Kind::Buddy).at;
            self.toss = Some(Toss::Home { from: (at.0 as f32, at.1 as f32), t: 0.0 });
            self.show_tossed(false, false);
            self.start_moving();
        }
    }

    /// The friend in the dock lies on its glass, also where Windows' own taskbar stays and the dock is not on top of all.
    /// By its neighbour and not by the layer: asking a window that is not on top of all for that changes nothing,
    /// and the dock put under a friend that lies on the desktop would go down there with it.
    fn lay_friend(&mut self) {
        let friend = self.surface(Kind::Buddy);
        let (friend, shown) = (friend.window, friend.shown);
        if !shown || !self.app.state.perch || self.out() {
            return;
        }
        let dock = self.surfaces[0].window;
        unsafe {
            let on_top = |window| GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
            // Back from a flight over a dock that is not on top of all.
            if on_top(friend) && !on_top(dock) {
                _ = SetWindowPos(friend, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
            // Never between the dock and what it owns, such as the window of the input method: Windows then answers yes
            // when the dock is asked to be on top of all, and leaves it where it is.
            let mut above = GetWindow(dock, GW_HWNDPREV).unwrap_or_default();
            while !above.is_invalid() && above != friend && GetAncestor(above, GA_ROOTOWNER) == dock {
                above = GetWindow(above, GW_HWNDPREV).unwrap_or_default();
            }
            if above == friend {
                return;
            }
            let after = if !above.is_invalid() && (!on_top(above) || on_top(dock)) {
                above
            } else if on_top(dock) {
                HWND_TOPMOST
            } else {
                _ = SetWindowPos(friend, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                HWND_TOP
            };
            _ = SetWindowPos(friend, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    // ---------- opening and closing ----------

    fn animated(&self) -> bool {
        !self.app.state.still && sys::animations_on()
    }

    /// Starts showing or hiding what should be, with a movement unless a game takes over.
    /// In a game everything except the island goes away.
    fn update_shown(&mut self) {
        let (game, animated) = (self.full_screen, self.animated());
        let searching = self.surface(Kind::Search).visible;
        // Search opened over a game brings the dock with it, before Windows has given Glimt the keyboard.
        let (island, own_front) = (!self.app.state.mac() && !self.app.state.no_game_island, self.own_front || searching);
        let (tucked, aside, full_dock) = (self.tucked, self.aside || self.reborn.is_some(), self.app.state.full_dock);
        let control_open = self.app.state.mac() && self.app.quick && self.surface(Kind::Mixer).visible && self.app.page.is_none();
        if self.app.control_open != control_open {
            self.app.control_open = control_open;
            self.stale(Kind::Island);
        }
        if searching != self.app.searching {
            self.app.searching = searching;
            self.stale(Kind::Dock);
        }
        let (mut gone, mut panels, mut sunk) = (vec![], false, false);
        let dock_was_up = self.surface(Kind::Dock).wanted;
        let (perch, mut dock_up) = (self.app.state.perch, false);
        for surface in &mut self.surfaces {
            let friend = perch && surface.kind == Kind::Buddy;
            let show = surface.visible && (!game || surface.kind == Kind::Island && island || surface.kind == Kind::Dock && full_dock || (surface.kind.is_panel() || surface.kind == Kind::Dock) && own_front) && !(surface.kind == Kind::Dock && tucked) && !(surface.kind == Kind::Island && aside)
                // The friend in the dock comes and goes with it (the dock is the first), and is never over a game or a film.
                && !(friend && (!dock_up || game));
            if surface.kind == Kind::Dock {
                dock_up = show;
            }
            if (surface.kind == Kind::Search || surface.kind == Kind::Mixer && self.app.showing_controls()) && show != surface.wanted {
                surface.progress.speed = 0.0;
            }
            surface.stale |= show && !surface.wanted;
            panels |= surface.kind.is_panel() && show != surface.wanted;
            surface.wanted = show;
            if show && !surface.shown {
                (surface.shown, surface.stale, surface.progress) = (true, true, Spring::resting(if animated { 0.0 } else { 1.0 }));
                if Kind::WIDGETS.contains(&surface.kind) && !friend {
                    sunk = true;
                    // They belong to the desktop, so they must not come up on top of what is open.
                    _ = unsafe { SetWindowPos(surface.window, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
                }
                _ = unsafe { ShowWindowAsync(surface.window, SW_SHOWNOACTIVATE) };
            } else if !show && surface.shown && (game || !animated || surface.kind == Kind::Hills) {
                (surface.shown, surface.progress, surface.snapshot) = (false, Spring::default(), None);
                gone.push(surface.kind);
                _ = unsafe { ShowWindowAsync(surface.window, SW_HIDE) };
            }
        }
        gone.into_iter().for_each(|kind| self.forget(kind));
        self.keep_friend_safe();
        self.lay_friend();
        // The hills lie under the other widgets.
        if sunk && self.surface(Kind::Hills).shown {
            _ = unsafe { SetWindowPos(self.surface(Kind::Hills).window, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
        }
        self.update_hills(); // nothing of them goes on in a game
        if panels {
            self.stale(Kind::Dock); // a name in it may be in their way
        }
        if self.app.state.edge() == 1 && self.surface(Kind::Dock).wanted != dock_was_up {
            self.arrange(); // the island moves out of the way of the dock, or back
        }
        if self.surfaces.iter().any(|s| s.shown && s.progress != Spring::resting(s.wanted as u8 as f32)) {
            self.start_moving();
        }
        self.update_beat();
    }

    /// Gives back the memory of a panel that is out of sight.
    fn forget(&mut self, kind: Kind) {
        match kind {
            Kind::Search => {
                self.app.search = Default::default();
                self.app.bitmaps = Default::default(); // made again from the icons of `programs` in a moment
            }
            Kind::Splash => (self.app.splash, self.app.mac_boot) = (None, None),
            Kind::Windows => self.app.windows.clear(),
            // The panel of the time before has faded out, and this one waits for its first frame with its cards in place.
            Kind::Switch if self.switching.as_ref().is_some_and(|s| s.asked.is_some() && !s.shown) => {}
            Kind::Switch => self.app.switch = Default::default(), // no titles are kept
            Kind::Settings => {
                let app = &mut self.app;
                (app.scenes, app.stills, app.pictures, app.picture_before) = Default::default();
                app.news_pictures = Default::default();
                app.colour = None;
            }
            _ => {}
        }
    }

    /// Opens a panel with contents that are already in place.
    fn open(&mut self, kind: Kind) -> After {
        self.open_panel(kind, false)
    }

    /// A menu on a search result and its pin checks belong to the same search.
    fn open_panel(&mut self, kind: Kind, over_search: bool) -> After {
        self.end_glance();
        self.switch_end();
        for other in Kind::ALL.into_iter().filter(|k| k.is_popup() && *k != kind && !(over_search && *k == Kind::Search)) {
            self.close(other);
        }
        self.app.keyboard = (kind == Kind::Ask).then_some((kind, 0));
        (self.popup_since, self.own_front) = (Instant::now(), true);
        let button = match kind {
            Kind::Search => Some(Action::Search),
            Kind::Mixer => Some(if self.app.quick { Action::Quick } else { Action::Mixer }),
            Kind::Notices => Some(Action::Notices),
            Kind::Tray => Some(Action::Tray),
            Kind::Toolbox => Some(Action::Toolbox),
            _ => None,
        };
        let button = button.and_then(|button| {
            if self.app.state.mac() {
                self.place_of(Kind::Island,if button == Action::Search { Action::Spotlight } else { button })
            } else { self.place_of(Kind::Dock,button) }
        }).map(|r| ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0));
        let from = if kind == Kind::Menu { Some((self.menu_at.0 as f32, self.menu_at.1 as f32)) } else { button };
        if kind == Kind::Search {
            self.app.caret = true;
            _ = unsafe { SetTimer(Some(self.surfaces[0].window), CARET, 530, None) };
        }
        let surface = self.surface(kind);
        surface.from = from;
        surface.visible = true;
        if kind == Kind::Tray {
            self.read_tray();
        }
        let surface = self.surface(kind);
        surface.visible = true;
        let window = surface.window;
        self.update_shown();
        self.tuck();
        self.arrange_windows(kind == Kind::Search);
        self.draw();
        After::Focus(window)
    }

    fn close(&mut self, kind: Kind) {
        if !self.surface(kind).visible {
            return;
        }
        match kind {
            Kind::Search => {
                if self.lift.take().is_some() {
                    _ = unsafe { ReleaseCapture() };
                }
                (self.app.search.carried, self.app.search.naming) = (None, None);
            }
            Kind::Switch => self.switch_forget(),
            Kind::Toolbox => {
                (self.app.tools.entry, self.app.tools.find, self.app.tools.kind) = Default::default();
                self.app.tools.thumbs.clear();
                // A picture that has been forgotten meanwhile is not held on to. A test keeps what it has made up.
                if !cfg!(test) {
                    self.app.clips.clear();
                }
                let tab = toolbox::Tab::ALL.iter().position(|tab| *tab == self.app.tools.tab).map_or(0, |i| i + 1);
                if std::mem::replace(&mut self.app.state.tool_tab, tab) != tab {
                    self.unsaved = true;
                }
            }
            Kind::Mixer => {
                self.sliding.take_if(|s| s.0 != SONG); // that one is in the island
                (self.app.page, self.app.joining) = (None, None);
                (self.app.routing, self.app.mixer_scroll) = (None, 0);
            }
            Kind::Ask => (self.question, self.pinning) = (None, None),
            Kind::Settings => {
                self.g.forget();
                self.app.naming = None;
                (self.app.guide, self.app.news) = (None, None);
                self.app.sidebar = None;
                self.app.selection = None;
                self.app.finding.clear();
                // A line that is still held goes back to where it was.
                if let Some((which, _, before)) = self.app.pulling.take() {
                    self.sliding = None;
                    _ = unsafe { ReleaseCapture() };
                    self.try_out(which, before);
                }
            }
            Kind::Menu => {
                self.app.menu.clear();
                self.app.ring = None;
                desktop::TURNS.store(false, Ordering::Relaxed);
                if self.app.strip.take().is_some() {
                    self.preview(None); // not chosen, so back to the one before
                }
                self.app.pointer.take_if(|p| p.0 == Kind::Menu);
                self.stale(Kind::Dock);
            }
            _ => {}
        }
        self.app.keyboard = None;
        let surface = self.surface(kind);
        (surface.visible, surface.hits) = (false, vec![]);
        self.update_shown();
        self.tuck();
    }

    // ---------- the dock moves aside ----------

    /// Windows may use the whole screen, also where the dock is.
    fn fills(&self) -> bool {
        self.replaces_taskbar() && !self.app.state.keep_dock
    }

    /// Another program's window that may be thrown is followed, see `shell::follow_pull`.
    fn pull_begun(&mut self, window: HWND) {
        if !self.app.state.throw || !self.animated() || self.full_screen {
            return;
        }
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
        if process == std::process::id() || unsafe { GetWindowLongPtrW(window, GWL_STYLE) } as u32 & WS_CHILD.0 != 0 {
            return;
        }
        // A dock that waits out of sight for the pointer keeps no strip.
        let dock = (!self.app.state.hide_dock && self.surface(Kind::Dock).visible).then(|| (self.dock_area(), self.app.state.edge()));
        shell::follow_pull(window, dock);
    }

    /// The glass of the dock, in pixels on the screen.
    fn dock_area(&mut self) -> RECT {
        let (zoom, (w, h)) = (self.zoom(Kind::Dock), self.pixels(Kind::Dock));
        let (at, side) = (self.surface(Kind::Dock).at, (view::SIDE * zoom) as i32);
        // Reserve only pixels covered by the dock. Its window includes a transparent strip for labels.
        let deep = (self.app.look().depth() * zoom).floor() as i32;
        let top = (self.app.dock_top() * zoom).ceil() as i32;
        match self.app.state.edge() {
            0 => RECT { left: at.0 + side, top: at.1 + top, right: at.0 + w - side, bottom: at.1 + h },
            1 => RECT { left: at.0 + side, top: at.1, right: at.0 + w - side, bottom: at.1 + ((self.app.dock_top() + self.app.look().depth()) * zoom).floor() as i32 },
            2 => RECT { left: at.0, top: at.1, right: at.0 + deep, bottom: at.1 + h },
            _ => RECT { left: at.0 + w - deep, top: at.1, right: at.0 + w, bottom: at.1 + h },
        }
    }

    /// Over a window the island only shows itself. It leaves when the pointer comes, because there may be tabs behind it.
    fn step_aside(&mut self) {
        if self.app.state.mac() {
            if self.over_window || self.aside {
                (self.over_window, self.aside) = (false, false);
                self.let_clicks_through();
                self.update_shown();
            }
            return;
        }
        let (zoom, (w, _)) = (self.zoom(Kind::Island), self.pixels(Kind::Island));
        let margin = if self.aside { 50.0 } else { 12.0 }; // a little more, so it does not flutter at the border
        let width = self.app.pill + (self.app.open_pill() - self.app.pill) * self.app.open;
        let (at, half) = (self.surface(Kind::Island).at, ((width / 2.0 + margin) * zoom) as i32);
        let ball = if self.app.shelf.is_empty() { 0 } else { (45.0 * zoom) as i32 };
        let area = RECT { left: at.0 + w / 2 - half, top: at.1, right: at.0 + w / 2 + half + ball, bottom: at.1 + ((46.0 + 120.0 * self.app.grow + margin / 2.0) * zoom) as i32 };
        let wanted = !self.full_screen && self.surface(Kind::Island).visible;
        let pointer = pointer_now();
        let at_it = unsafe { PtInRect(&area, pointer) }.as_bool();
        let behind = self.others.iter().copied().find(|window| wanted && shell::reaches(*window, &area, &self.titles));
        // It stays when there is only a title bar behind it, also as wide as it gets. Tabs and buttons are at least this wide.
        let (wide, y) = ((self.app.open_pill() * zoom) as i32, at.1 + (14.0 * zoom) as i32);
        self.free = if let Some(window) = behind.filter(|_| at_it) {
            let mut places: Vec<(i32, i32)> = (0..=20).map(|i| (at.0 + (w - wide) / 2 + wide * i / 20, y)).collect();
            places.insert(0, (pointer.x, y));
            let own = self.surfaces[0].window.0 as isize;
            if note::windows().contains(&window) {
                shell::only_title_bar(window, &places) // Glimt's own answers at once, and only here
            } else {
                let Some(free) = shell::ask_title(&self.title, &self.titles, window, places, move || _ = unsafe { PostMessageW(Some(HWND(own as _)), TITLE_READ, WPARAM(0), LPARAM(0)) }) else {
                    return; // all is as it was until the window has answered
                };
                free
            }
        } else {
            *self.title.lock().unwrap() = Default::default();
            false
        };
        // Someone who wants a tab behind it clicks at once. Someone who wants the island waits for it.
        let down = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0;
        self.carrying = down && (self.carrying || !at_it);
        if !at_it || behind.is_none() || self.free {
            (self.resting, self.called) = (None, false);
        } else if self.carrying {
            self.called = true; // files on their way to the shelf
        } else if down {
            self.resting = Some((POINT { x: -1, y: -1 }, None)); // used for the tabs until the pointer has left
        } else {
            match self.resting {
                Some((_, None)) => {}
                Some((place, Some(since))) if (place.x - pointer.x).abs() <= 3 && (place.y - pointer.y).abs() <= 3 => self.called |= since.elapsed() > Duration::from_millis(400),
                _ => self.resting = Some((pointer, Some(Instant::now()))),
            }
        }
        let over = behind.is_some() && !self.free && !self.called && unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) } >= 0;
        let aside = over && at_it;
        if over != self.over_window {
            self.over_window = over;
            self.let_clicks_through();
        }
        if aside != self.aside {
            self.aside = aside;
            self.update_shown();
        }
    }

    /// Hides the dock when a window reaches into its place, unless the user is at it.
    fn tuck(&mut self) {
        self.step_aside();
        let (area, fills) = (self.dock_area(), self.fills() && !self.full_screen);
        let covered = fills && (self.app.state.hide_dock || self.others.iter().any(|window| shell::reaches(*window, &area, &self.titles)));
        let near = unsafe { PtInRect(&area, pointer_now()) }.as_bool();
        let used = near && (self.reached || !self.tucked)
            || self.out() // thrown from the dock, it has to have one to come back to
            || self.app.keyboard.is_some_and(|k| k.0 == Kind::Dock)
            || self.news_seen() // that page changes it, and it is to be seen
            || [Kind::Search, Kind::Mixer, Kind::Notices, Kind::Tray, Kind::Toolbox, Kind::Menu, Kind::Windows].into_iter().any(|kind| self.surface(kind).visible);
        self.reached = false;
        if std::mem::replace(&mut self.app.covered, covered || self.front_reaches) != (covered || self.front_reaches) {
            self.stale(Kind::Dock);
        }
        let tucked = covered && !used;
        if tucked != self.tucked {
            self.tucked = tucked;
            self.update_shown();
        }
        unsafe {
            let window = Some(self.surfaces[0].window);
            // Looks again soon, as long as the dock or the island lies on top of a window.
            if self.over_window || self.free || self.called { SetTimer(window, TUCK, 90, None); } else if covered && !tucked { SetTimer(window, TUCK, 350, None); } else { _ = KillTimer(window, TUCK); }
            if covered != self.edge_shown {
                self.edge_shown = covered;
                _ = ShowWindowAsync(self.edge, if covered { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
            if covered {
                let (x, y, w, h) = match self.app.state.edge() {
                    0 => (area.left, self.screen.1 - 2, area.right - area.left, 2),
                    1 => (area.left, 0, area.right - area.left, 2),
                    2 => (area.left, area.top, 2, area.bottom - area.top),
                    _ => (self.screen.0 - 2, area.top, 2, area.bottom - area.top),
                };
                _ = SetWindowPos(self.edge, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
            }
        }
    }

    /// Whether the page about what is new is open and has no other program over it, which it can be left behind.
    fn news_seen(&mut self) -> bool {
        let (page, visible, mut area) = (self.surface(Kind::Settings).window, self.surface(Kind::Settings).visible, RECT::default());
        if self.app.news.is_none() || !visible || unsafe { GetWindowRect(page, &mut area) }.is_err() {
            return false;
        }
        let above = |window: &HWND| unsafe { GetWindow(*window, GW_HWNDPREV) }.ok();
        !std::iter::successors(above(&page), above).any(|window| self.others.contains(&window) && shell::reaches(window, &area, &self.titles))
    }

    fn reach(&mut self) -> After {
        if self.tucked {
            self.reached = true;
            self.tuck();
            self.draw();
        }
        After::Nothing
    }

    fn front_moved(&mut self, window: HWND) {
        let area = self.dock_area();
        if window == self.last_front && shell::reaches(window, &area, &self.titles) != self.front_reaches {
            self.front_reaches ^= true;
            self.tuck();
            self.draw();
        }
        if window == self.last_front {
            self.look_for_full_screen();
            // Once more when it has come to rest, because it can lose its frame after it has got its size.
            _ = unsafe { SetTimer(Some(self.surfaces[0].window), FULL, 100, None) };
        }
    }

    /// The window in use can fill the screen, or stop doing it, without another one coming in front.
    fn look_for_full_screen(&mut self) {
        if sys::fills_screen(self.last_front) != self.full_screen {
            self.windows_changed();
        }
    }

    /// Hears about every movement of the window in use, so that the dock reacts at once.
    fn follow(&mut self, front: HWND) {
        unsafe {
            let mut process = 0;
            let thread = GetWindowThreadProcessId(front, Some(&mut process));
            if thread == self.followed.0 || process == std::process::id() {
                return;
            }
            if !self.followed.1.is_invalid() {
                _ = UnhookWinEvent(self.followed.1);
            }
            self.followed = (thread, if thread == 0 { Default::default() } else { SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, Some(on_moved), process, thread, WINEVENT_OUTOFCONTEXT) });
        }
    }

    /// Closes a panel and goes back to the game, if there is one.
    fn dismiss(&mut self, kind: Kind) -> After {
        if kind == Kind::Search && self.app.searching {
            self.close(Kind::Menu);
            self.close(Kind::Ask);
        }
        if matches!(kind, Kind::Menu | Kind::Ask) && self.app.searching {
            self.close(kind);
            return After::Focus(self.surface(Kind::Search).window);
        }
        self.own_front &= !self.full_screen; // the dock leaves together with the panel
        self.close(kind);
        self.update_shown(); // also when the panel was already closed, since the dock may have to go
        // Otherwise Windows picks the next window by itself, and that can be the dock.
        let back = self.last_front;
        if unsafe { IsWindowVisible(back).as_bool() && !IsIconic(back).as_bool() } { After::Show(back) } else { After::Nothing }
    }

    /// The Windows key on its own, and Alt and Space. In the macOS layout both of them open Spotlight, and the view of all apps is in the menu bar.
    fn search_key(&mut self) -> After {
        if self.app.state.mac() { self.carry_out(Action::Spotlight) } else { self.toggle(Kind::Search) }
    }

    /// Opens a panel, or closes it if it is open.
    fn toggle(&mut self, kind: Kind) -> After {
        if self.surface(kind).visible && kind.is_popup() {
            return self.dismiss(kind);
        }
        match kind {
            Kind::Search => {
                self.app.search = Default::default();
                self.load_programs(true); // picks up newly installed programs as well
                mark();
                self.find();
                mark();
            }
            Kind::Mixer => {
                if self.app.showing_controls() {
                    self.app.tweaks[0] = settings::is_on(settings::REAL, &logic::TWEAKS[0]);
                    self.app.mac_press = None;
                    if self.behind.is_some() {
                        self.copy_at = Instant::now(); // what moves on the desktop is seen through it as it is now
                    }
                }
                self.read_sounds();
                mark();
                self.read_brightness();
                self.ask_windows(Job::Look);
            }
            Kind::Notices => self.ask_windows(Job::Look),
            Kind::Toolbox => {
                (self.app.tools.chosen, self.app.tools.scroll) = (None, 0);
                self.caret_on();
                self.read_tool();
            }
            Kind::Settings => {
                if self.surface(kind).visible {
                    self.app.news = None; // the settings themselves are asked for
                }
                self.read_tweaks();
                mark();
            }
            Kind::Clean if !self.app.clean.busy => {
                self.app.clean = Default::default();
                self.clean(Default::default(), false);
            }
            _ => {}
        }
        self.open(kind)
    }

    /// Asks before something that matters. Without a question there is only an OK button.
    fn ask(&mut self, title: String, text: String, yes: &'static str, question: Option<Question>) -> After {
        self.ask_over(title, text, yes, question, false)
    }

    fn ask_over(&mut self, title: String, text: String, yes: &'static str, question: Option<Question>, over_search: bool) -> After {
        self.app.ask = Some(Ask { title, text, yes, other: "" });
        (self.question, self.pinning) = (question, None);
        self.stale(Kind::Ask);
        self.open_panel(Kind::Ask, over_search)
    }

    fn answer(&mut self, yes: bool) -> After {
        let question = self.question.take();
        self.close(Kind::Ask);
        if let Some(Question::Note(window, then)) = question {
            return if yes { After::Note(window, then) } else { After::Focus(window) };
        }
        match question.filter(|_| yes) {
            Some(Question::Note(..)) => {} // answered above
            Some(Question::Clean(rows)) => self.clean_rows(rows),
            Some(Question::CleanBack) => self.clean_back(),
            Some(Question::Unpair(device)) => self.connect(device.name.clone(), net::Job::Unpair(device)),
            Some(Question::Forget(network)) => self.connect(network.name.clone(), net::Job::Forget(network)),
            Some(Question::ClearTrail) => {
                self.app.state.trail = logic::Trail::new(0);
                self.app.trail_bar = None;
                self.trail_changed();
            }
            Some(Question::DropPreset(i)) => {
                if i < self.app.state.presets.len() {
                    self.app.state.presets.remove(i);
                }
                self.app.naming = None;
                self.unsaved = true;
                self.save();
                self.stale(Kind::Settings);
                self.draw();
            }
            Some(Question::Power(power)) => return After::Power(power),
            Some(Question::LockPicture) => {
                let scene = wallpaper::SCENES.iter().position(|name| *name == self.app.state.wallpaper).unwrap_or(0);
                self.change_lock_picture(&scene.to_string());
            }
            Some(Question::RemoveGlimt) => return After::Quit(true),
            Some(Question::Update) => {
                self.renews_itself = false;
                self.renew();
            }
            Some(Question::Pin(launch)) => {
                self.pin(&launch, true);
                return self.resume_search();
            }
            None => {}
        }
        // Back to the panel that the question came from.
        let behind = [Kind::Search, Kind::Clean, Kind::Settings].into_iter().find(|k| self.surface(*k).visible);
        behind.map_or(After::Nothing, |kind| After::Focus(self.surface(kind).window))
    }

    /// Takes over what programs have said about their small icons.
    fn read_tray(&mut self) {
        let Some(shared) = self.tray.clone() else { return };
        // The pictures only matter while somebody looks.
        let open = self.surface(Kind::Tray).visible;
        let size = (view::TRAY_ICON * self.scale).round() as u32;
        let before = self.app.tray.len();
        self.app.tray = if self.replaces_taskbar() {
            let icons = shared.lock().unwrap();
            icons.iter().filter(|i| !i.hidden).map(|i| view::Small { key: i.key(), tip: i.tip.clone(), picture: open.then(|| self.g.picture_from_icon(i.picture.handle(), size).and_then(|p| self.g.bitmap(&p)).ok()).flatten() }).collect()
        } else {
            vec![]
        };
        self.stale(Kind::Tray);
        if (before == 0) != self.app.tray.is_empty() || open && before != self.app.tray.len() {
            self.arrange(); // the button in the dock comes or goes, or the panel has a new size
        }
    }

    fn click_tray(&mut self, i: usize, right: bool) {
        let (Some(shared), Some(key)) = (&self.tray, self.app.tray.get(i).map(|s| s.key)) else { return };
        let double = !right && self.tray_click.is_some_and(|(last, at)| last == key && at.elapsed().as_millis() < unsafe { GetDoubleClickTime() } as u128);
        self.tray_click = (!right && !double).then(|| (key, Instant::now()));
        if let Some(icon) = shared.lock().unwrap().iter().find(|i| i.key() == key) {
            icon.click(if right { tray::Click::Right } else if double { tray::Click::Double } else { tray::Click::Left }, pointer_now());
        }
    }

    fn open_menu(&mut self, window: HWND, (x, y): (i32, i32)) -> After {
        if self.kind_of(window) == Some(Kind::Tray) {
            let zoom = self.zoom(Kind::Tray);
            if let Some((_, Action::TrayIcon(i))) = self.hit(Kind::Tray, x as f32 / zoom, y as f32 / zoom) {
                self.click_tray(i, true);
            }
            return After::Nothing;
        }
        if self.kind_of(window) == Some(Kind::Search) {
            if self.lift.is_some() {
                return After::Nothing; // one thing at a time
            }
            if self.app.search.naming.is_some() {
                self.stop_naming();
                return After::Nothing; // a click beside the field only leaves the naming
            }
            let zoom = self.zoom(Kind::Search);
            let Some((_, Action::Result(i))) = self.hit(Kind::Search, x as f32 / zoom, y as f32 / zoom) else { return After::Nothing };
            let Some((target, name)) = self.app.search.results.get(i).map(|r| (r.target.clone(), r.name.clone())) else { return After::Nothing };
            // A folder of the user's own can be renamed and taken away.
            if target.strip_prefix(view::FOLDER).is_some_and(|id| self.app.state.folders.iter().any(|f| f.0 == id)) {
                self.app.menu = vec![("\u{E8AC}", t("Byt namn…").into(), Action::RenameFolder), ("\u{E74D}", t("Ta bort mappen").into(), Action::RemoveFolder)];
                self.menu_program = target;
                let at = self.surface(Kind::Search).at;
                self.menu_at = (at.0 + x, at.1 + y);
                self.stale(Kind::Menu);
                return self.open_panel(Kind::Menu, true);
            }
            if target.starts_with(view::COPY) || target.starts_with(commands::DO) || target.starts_with(view::FOLDER) {
                return After::Nothing; // the answer to a sum, or a command
            }
            let pinned = self.app.items.iter().any(|item| item.pinned && item.launch == target);
            self.app.menu = vec![if pinned { ("\u{E77A}", t("Ta bort från dockan").into(), Action::Pin(false)) } else { ("\u{E718}", fill("Lägg {} i dockan", &name), Action::Pin(true)) }];
            if self.app.is_grid() && self.app.state.shelved() && self.programs.lock().unwrap().iter().any(|p| p.target == target) {
                self.app.menu.push(("\u{E8DE}", t("Flytta till mapp…").into(), Action::MoveMenu(0)));
            }
            self.menu_program = target;
            let at = self.surface(Kind::Search).at;
            self.menu_at = (at.0 + x, at.1 + y);
            self.stale(Kind::Menu);
            return self.open_panel(Kind::Menu, true);
        }
        let Some(kind) = self.kind_of(window).filter(|k| !k.is_panel()) else { return After::Nothing };
        if self.app.state.mac() && matches!(kind, Kind::Dock | Kind::Island) {
            // The same kind of menu everywhere, about what was clicked and nothing else.
            let zoom = self.zoom(kind);
            let hit = self.hit(kind, x as f32 / zoom, y as f32 / zoom).map(|h| h.1);
            let item = self.item_at(window, (x, y)).and_then(|i| self.app.items.get(i));
            let program = item.map(|i| i.launch.clone());
            self.app.menu = item.map_or_else(|| view::part_menu(kind, hit, self.app.state.hide_dock), |item| view::dock_menu(item, self.app.state.icons.contains_key(&item.launch)));
            if let Some(program) = program {
                self.menu_program = program;
            }
            let at = self.surface(kind).at;
            self.menu_at = (at.0 + x, at.1 + y);
            self.stale(Kind::Menu);
            self.stale(Kind::Dock);
            return self.open(Kind::Menu);
        }
        let mut menu = vec![];
        if let Some(item) = self.item_at(window, (x, y)).and_then(|i| self.app.items.get(i)) {
            if !item.windows.is_empty() {
                menu.push(("\u{E711}", fill("Stäng {}", &item.name), Action::CloseProgram));
                menu.push(("\u{E90C}", t("Till vänster halva").into(), Action::Half(true)));
                menu.push(("\u{E90D}", t("Till höger halva").into(), Action::Half(false)));
                menu.push(("\u{E718}", t("Håll överst i litet format").into(), Action::PinWindow));
            }
            menu.push(if item.pinned { ("\u{E77A}", t("Ta bort från dockan").into(), Action::Pin(false)) } else { ("\u{E718}", t("Fäst i dockan").into(), Action::Pin(true)) });
            menu.push(("\u{E70F}", t("Byt ikon…").into(), Action::Icon(true)));
            if self.app.state.icons.contains_key(&item.launch) {
                menu.push(("\u{E7A7}", t("Ta tillbaka ikonen").into(), Action::Icon(false)));
            }
            menu.push(("\u{ED1A}", fill("Dölj {}", &item.name), Action::HideProgram));
            self.menu_program = item.launch.clone();
        }
        if Kind::WIDGETS.contains(&kind) {
            let locked = self.app.state.locked.contains(kind.name());
            menu.push(if locked { ("\u{E785}", t("Lås upp platsen").into(), Action::Set(Setting::Lock(kind))) } else { ("\u{E72E}", t("Lås platsen").into(), Action::Set(Setting::Lock(kind))) });
            let size = self.app.state.sizes.get(kind.name()).copied().unwrap_or(1).min(view::WIDGET_SIZES.len() - 1);
            let step = view::SIZE_LADDER.iter().position(|s| *s == size).unwrap_or(2);
            // In the dock it has the size of the dock.
            let docked = kind == Kind::Buddy && self.app.state.perch;
            if !docked && step + 1 < view::SIZE_LADDER.len() {
                menu.push(("\u{E740}", fill("Större ({})", t(view::SIZE_NAMES[size])), Action::Set(Setting::Size(kind, true))));
            }
            if !docked && step > 0 {
                menu.push(("\u{E73F}", fill("Mindre ({})", t(view::SIZE_NAMES[size])), Action::Set(Setting::Size(kind, false))));
            }
            if !matches!(kind, Kind::Clock | Kind::Buddy | Kind::Frame) {
                let look = self.app.state.widget_looks.get(kind.name()).copied().unwrap_or(0);
                menu.push(("\u{E790}", fill("Utseende: {}", t(view::WIDGET_LOOKS[look % view::WIDGET_LOOKS.len()])), Action::Set(Setting::WidgetLook(kind))));
            }
        }
        if kind == Kind::Island {
            if self.app.has_mic {
                menu.push(if self.app.mic_off { ("\u{E720}", t("Sätt på mikrofonen").into(), Action::Mic) } else { ("\u{EC54}", t("Stäng av mikrofonen").into(), Action::Mic) });
            }
            if self.app.timer.is_some() {
                menu.push(("\u{E71A}", t("Stoppa timern").into(), Action::Timer(0)));
            }
            for minutes in [5, 15, 25] {
                menu.push(("\u{E916}", fill("Timer {} min", &minutes.to_string()), Action::Timer(minutes)));
            }
            menu.push(("\u{E823}", t("Pomodoro 25 + 5").into(), Action::Timer(view::POMODORO)));
            menu.push(("\u{E8C8}", t("Text från skärmen…").into(), Action::Snip(snip::Tool::Text)));
        }
        let zoom = self.zoom(kind);
        if kind == Kind::Dock && matches!(self.hit(kind, x as f32 / zoom, y as f32 / zoom), Some((_, Action::Bin))) {
            menu.push(("\u{E8B7}", t("Öppna papperskorgen").into(), Action::Bin));
            menu.push(("\u{E74D}", t("Töm papperskorgen").into(), Action::EmptyBin));
        }
        if kind == Kind::Trail {
            menu.push(("\u{E769}", if self.app.state.paused { t("Fortsätt spåra") } else { t("Pausa Ljusspåret") }.into(), Action::Set(Setting::PauseTrail)));
        }
        if kind == Kind::Dock {
            let hidden = self.app.state.no_apps;
            menu.push((if hidden { "\u{E7B3}" } else { "\u{ED1A}" }, if hidden { t("Visa apparna") } else { t("Dölj alla appar") }.into(), Action::Set(Setting::Apps)));
        } else {
            menu.push(("\u{ED1A}", fill("Dölj {}", if kind == Kind::Island { t("Ön").to_lowercase() } else { t(kind.name()).to_lowercase() }), Action::Set(Setting::Part(kind))));
        }
        menu.push(("\u{E713}", t("Inställningar").into(), Action::Settings));
        menu.push(("\u{E7E8}", t("Avsluta Glimt").into(), Action::Quit));
        self.app.menu = menu;
        let at = self.surface(kind).at;
        self.menu_at = (at.0 + x, at.1 + y);
        self.stale(Kind::Menu);
        self.stale(Kind::Dock);
        self.open(Kind::Menu)
    }

    /// What a right click on the empty desktop gives.
    fn open_desktop_menu(&mut self) -> After {
        let state = &self.app.state;
        if state.mac() {
            let line = || ("", String::new(), Action::Line);
            let mut menu = vec![
                ("\u{E91B}", t("Byt bakgrund…").into(), Action::SettingsAt(Some(view::page::WALLPAPER))),
                ("\u{ECA5}", t("Redigera widgetar").into(), Action::SettingsAt(Some(view::page::PARTS))),
            ];
            if !settings::hides_icons() {
                menu.push(if state.no_desktop_icons { ("\u{E7B3}", t("Visa skrivbordets ikoner").into(), Action::Set(Setting::DesktopIcons)) } else { ("\u{ED1A}", t("Dölj skrivbordets ikoner").into(), Action::Set(Setting::DesktopIcons)) });
            }
            menu.extend([
                line(), ("\u{E7F4}", t("Bildskärmens inställningar").into(), Action::Screen), ("\u{E713}", t("Systeminställningar").into(), Action::SettingsAt(None)),
                line(), ("\u{E712}", t("Fler val från Windows…").into(), Action::WindowsMenu),
            ]);
            self.app.menu = menu;
            let at = desktop::start();
            self.menu_at = (at.x, at.y);
            self.stale(Kind::Menu);
            return self.open(Kind::Menu);
        }
        let mut menu: Vec<(&'static str, String, Action)> = vec![
            ("\u{E713}", t("Inställningar").into(), Action::SettingsAt(None)),
            ("\u{E91B}", t("Byt bakgrund…").into(), Action::Ring),
        ];
        if let Some(scene) = wallpaper::SCENES.iter().position(|name| *name == state.wallpaper) {
            menu.push(("\u{E893}", t("Nästa bakgrund").into(), Action::Set(Setting::Wallpaper((scene + 1) % wallpaper::SCENES.len() + 1))));
            menu.push(if state.sound { ("\u{E74F}", t("Stäng av ljudet").into(), Action::Set(Setting::Sound)) } else { ("\u{E767}", t("Sätt på ljudet").into(), Action::Set(Setting::Sound)) });
        }
        let locked = Kind::WIDGETS.iter().all(|kind| state.locked.contains(kind.name()));
        menu.push(if locked { ("\u{E785}", t("Lås upp alla delar").into(), Action::Set(Setting::LockAll)) } else { ("\u{E72E}", t("Lås alla delar").into(), Action::Set(Setting::LockAll)) });
        if !settings::hides_icons() {
            menu.push(if state.no_desktop_icons { ("\u{E7B3}", t("Visa skrivbordets ikoner").into(), Action::Set(Setting::DesktopIcons)) } else { ("\u{ED1A}", t("Dölj skrivbordets ikoner").into(), Action::Set(Setting::DesktopIcons)) });
        }
        menu.push(("\u{E8C6}", t("Skärmklipp…").into(), Action::Snip(snip::Tool::Copy)));
        menu.push(("\u{E8C8}", t("Text från skärmen…").into(), Action::Snip(snip::Tool::Text)));
        menu.push(("\u{E7F4}", t("Bildskärmens inställningar").into(), Action::Screen));
        menu.push(("\u{E712}", t("Fler val från Windows…").into(), Action::WindowsMenu));
        self.app.menu = menu;
        let at = desktop::start();
        self.menu_at = (at.x, at.y);
        self.stale(Kind::Menu);
        self.open(Kind::Menu)
    }

    fn saved_scene(&self) -> Option<usize> {
        wallpaper::SCENES.iter().position(|name| *name == self.app.state.wallpaper)
    }

    /// Shows a wallpaper without choosing it, or the chosen one again.
    fn preview(&mut self, scene: Option<usize>) {
        let before = self.previewed.or(self.saved_scene());
        self.previewed = scene;
        let after = scene.or(self.saved_scene());
        if before != after {
            if after.is_some() {
                self.leave_wallpaper();
            }
            self.update_wallpaper();
        }
    }

    /// Turns the row of wallpapers to this place.
    fn turn_strip(&mut self, to: i32) {
        let Some(strip) = &mut self.app.strip else { return };
        (strip.chosen, strip.since) = (to, Instant::now());
        self.stale(Kind::Menu);
        self.start_moving();
    }

    fn keep_strip(&mut self) -> After {
        let Some(strip) = self.app.strip.take() else { return After::Nothing };
        self.close(Kind::Menu);
        let scene = strip.scene(strip.chosen);
        // Nothing to do for the one that was there all the time.
        if strip.chosen == strip.began && self.saved_scene() == Some(scene) { After::Nothing } else { self.act(Action::Set(Setting::Wallpaper(scene + 1))) }
    }

    /// The pointer in the ring, also when it is outside of it: only the direction counts.
    fn aim_ring(&mut self, at: POINT) {
        let (zoom, place) = (self.zoom(Kind::Menu), self.surface(Kind::Menu).at);
        self.point_at(Some((Kind::Menu, (at.x - place.0) as f32 / zoom, (at.y - place.1) as f32 / zoom)));
    }

    /// The ring of wallpapers around the pointer on the desktop, or the row of them.
    fn open_ring(&mut self, at: POINT) -> After {
        self.close(Kind::Menu);
        desktop::TURNS.store(!cfg!(test), Ordering::Relaxed);
        self.start_moving(); // follows the pointer
        self.app.load_scenes(&self.g);
        // Every slice starts at the wallpaper of today if it is of its kind.
        let now = wallpaper::SCENES.iter().position(|name| *name == self.app.state.wallpaper);
        let shown = std::array::from_fn(|slice| now.and_then(|scene| view::ring_scenes(slice).iter().position(|s| *s == scene)).unwrap_or(0));
        if self.app.state.picker > 0 {
            self.app.strip = Some(view::Strip::new(now));
            self.menu_at = (self.screen.0 / 2, self.screen.1); // it comes from below
            self.stale(Kind::Menu);
            return self.open(Kind::Menu);
        }
        self.app.ring = Some(view::Ring { shown });
        self.menu_at = (at.x, at.y);
        self.stale(Kind::Menu);
        self.open(Kind::Menu)
    }

    fn pick_ring(&mut self) -> After {
        // The button was held while the row was turned. After a short click it stays open.
        if self.app.strip.as_ref().is_some_and(|strip| strip.chosen != strip.began) {
            return self.keep_strip();
        }
        if self.app.ring.is_none() {
            return After::Nothing;
        }
        if !cfg!(test) {
            self.aim_ring(pointer_now()); // may have moved since the last frame
        }
        let scene = self.app.ring_pointed().and_then(|slice| self.app.ring_scene(slice));
        self.close(Kind::Menu);
        match scene {
            Some(scene) => self.set(Setting::Wallpaper(scene + 1)),
            None => After::Nothing,
        }
    }

    /// The area that the user pulls up over the desktop, and the icons in it.
    fn mark(&mut self) {
        if !desktop::marking() {
            // Asked every second, and it is all but never there.
            if unsafe { IsWindowVisible(self.marking) }.as_bool() {
                _ = unsafe { ShowWindow(self.marking, SW_HIDE) };
            }
            return;
        }
        let (from, to) = (desktop::start(), pointer_now());
        let area = RECT { left: from.x.min(to.x), top: from.y.min(to.y), right: from.x.max(to.x) + 1, bottom: from.y.max(to.y) + 1 };
        desktop::mark(area);
        let (wide, high) = (area.right - area.left, area.bottom - area.top);
        let light = self.g.light;
        _ = self.g.show_pulled(self.marking, (area.left, area.top), (wide, high), |g| {
            let (wide, high) = (wide as f32, high as f32);
            let radius = (wide.min(high) / 2.0).min(12.0 * self.scale);
            g.fill(rect(0.0, 0.0, wide, high), radius, draw::tone(light, 0.16));
            g.sheen(rect(0.0, 0.0, wide, high), radius, draw::tone([1.0; 3], 0.10), draw::tone([1.0; 3], 0.0), false);
            g.outline(rect(1.0, 1.0, wide - 2.0, high - 2.0), radius - 1.0, draw::tone(light, 0.85), 1.5 * self.scale);
        });
        _ = unsafe { SetWindowPos(self.marking, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW) };
    }

    /// Where a button is on the screen. The one under the pointer, if there are several.
    fn place_of(&self, kind: Kind, action: Action) -> Option<RECT> {
        let surface = self.surfaces.iter().find(|s| s.kind == kind && s.shown)?;
        let mut same = surface.hits.iter().filter(|h| h.1 == action).map(|h| h.0);
        let first = same.clone().next()?;
        let area = same.find(|r| self.app.pointer.is_some_and(|p| p.0 == kind && draw::contains(r, p.1, p.2))).unwrap_or(first);
        let (at, zoom) = (surface.at, self.zoom(kind));
        Some(RECT { left: at.0 + (area.left * zoom) as i32, top: at.1 + (area.top * zoom) as i32, right: at.0 + (area.right * zoom) as i32, bottom: at.1 + (area.bottom * zoom) as i32 })
    }

    /// Shows that a program is on its way, from the place that was clicked.
    fn start_splash(&mut self, place: Option<RECT>, path: &str, name: String) {
        if self.app.mac_boot.is_some() { return; }
        if self.app.state.liquid() {
            // Its icon in the dock bounces until its window has come, as in macOS.
            if let Some(item) = self.app.items.iter().find(|i| i.launch == path || i.program == path) && self.animated() && item.windows.is_empty() {
                self.app.bounce = Some((item.launch.clone(), Instant::now()));
                self.start_moving();
                return;
            }
            if self.app.state.mac() { return; }
        }
        let Some(place) = place.filter(|_| self.animated() && !self.full_screen) else { return };
        let from = ((place.left + place.right) as f32 / 2.0, (place.top + place.bottom) as f32 / 2.0);
        let icon = self.app.cached_icon(&self.g, path, (96.0 * self.scale).round(), true);
        mark();
        self.app.splash = Some(Splash { icon, name, from, t: Spring::default(), since: Instant::now(), front: self.last_front });
        self.surface(Kind::Splash).visible = true;
        self.stale(Kind::Splash);
        self.place_splash();
        self.update_shown();
    }

    fn place_splash(&mut self) {
        let area = sys::work_area();
        let Some(splash) = &self.app.splash else { return };
        let to = ((area.left + area.right) as f32 / 2.0, (area.top + area.bottom) as f32 / 2.0);
        let half = view::SPLASH / 2.0 * self.scale;
        let (x, y) = (splash.from.0 + (to.0 - splash.from.0) * splash.t.at, splash.from.1 + (to.1 - splash.from.1) * splash.t.at);
        self.surface(Kind::Splash).at = ((x - half - view::SIDE * self.scale) as i32, (y - half - view::TOP * self.scale) as i32);
    }

    /// The tile goes away when the program has opened its window, and never stays for long.
    fn end_splash(&mut self, front: HWND) {
        let arrived = |s: &Splash| s.t.at > 0.9 && front != s.front && !front.is_invalid();
        if self.app.splash.as_ref().is_some_and(|s| arrived(s) && self.kind_of(front).is_none() || s.since.elapsed() > Duration::from_millis(3500)) {
            self.close(Kind::Splash);
        }
    }

    // ---------- time ----------

    fn second_now(&mut self) -> After {
        if self.late.take().is_some() {
            _ = unsafe { KillTimer(Some(self.surfaces[0].window), LATE) };
        }
        self.second()
    }

    fn second(&mut self) -> After {
        self.news_due();
        self.take_volume_keys();
        self.skip_ads();
        mark();
        self.look_for_calls();
        mark();
        if !self.surface(Kind::Menu).visible {
            desktop::TURNS.store(false, Ordering::Relaxed); // or no program could be scrolled
        }
        // All that was drawn went with the drawing, so Glimt starts again as after an update, when there is memory for a new one.
        // Not while words in a note are not saved: the question about them could not be drawn. A new drawing is made and painted on first,
        // for a Glimt that cannot draw at its start ends at once, and nothing would start it again. An update that is on its way starts it by itself.
        let draws = || Gfx::new().and_then(|new| new.canvas(64, 64, 1.0, |_| {}, |_, _| Ok(()))).is_ok();
        if self.g.lost() && !self.full_screen && self.began.elapsed() > Duration::from_secs(60) && note::unsaved().is_none() && !self.app.newer.as_ref().is_some_and(|n| n.1) && draws() {
            RENEWED.store(true, Ordering::Relaxed);
            return After::Quit(false);
        }
        self.read_files(self.app.now.wSecond.is_multiple_of(3), false); // files come and go on the desktop all the time
        self.look_for_update();
        self.update_hills();
        self.tick_timer();
        self.tick_awake(sys::seconds());
        mark();
        // Windows changes the wallpaper a moment after it has been asked to, so the still that is marked can be an old one.
        if self.surface(Kind::Settings).visible && self.app.tab == view::page::WALLPAPER && self.app.gallery == 0 {
            let now = pictures::still_now(&self.folder);
            if now != self.app.still_now {
                self.app.still_now = now;
                self.stale(Kind::Settings);
            }
        }
        self.look_for_returns();
        let before = std::mem::replace(&mut self.app.now, sys::now());
        let now = self.app.now;
        // A guard that was ended on its own is started again, else nothing would put the taskbar back after Glimt.
        if self.guarded && now.wSecond.is_multiple_of(10) && now.wSecond != before.wSecond && !shell::guarded() {
            _ = shell::start_guard("--guard", std::process::id());
        }
        // Windows puts the plain curve back after a game, sleep or a change of screens, so it is given again each minute.
        let warmth = logic::night_warmth(self.app.state.night, self.app.state.night_strength, now.wHour as f32 + now.wMinute as f32 / 60.0);
        // Not over a game, which may have a curve of its own; it gets the warm one again when it leaves.
        if (warmth - self.warm).abs() > 0.01 || (warmth > 0.0 && now.wMinute != before.wMinute && !self.full_screen) {
            shell::warm_screens(warmth);
            self.warm = warmth;
        }
        if self.lock_at.take_if(|at| *at <= Instant::now()).is_some() && let Some(scene) = wallpaper::SCENES.iter().position(|name| *name == self.app.state.wallpaper) {
            self.change_lock_picture(&scene.to_string());
        }
        // Tried again until it works, because a Glimt that is just closing can still have it.
        if !cfg!(test) && !self.start_key && unsafe { RegisterHotKey(Some(self.surfaces[0].window), START, MOD_WIN | MOD_NOREPEAT, shell::START.0 as u32) }.is_ok() {
            self.start_key = true;
            shell::watch_windows_key();
        }
        // Windows says nothing when a part lets go of the pointer by becoming see-through.
        let mut at = RECT::default();
        if let Some((kind, ..)) = self.app.pointer
            && unsafe { GetWindowRect(self.surface(kind).window, &mut at).is_ok() && !PtInRect(&at, pointer_now()).as_bool() }
        {
            self.pointer_left();
        }
        if self.rearrange {
            self.rearrange = false;
            self.place_everything();
            mark();
        }
        if before.wMinute != now.wMinute {
            self.set_light();
            mark();
            self.fill_slowly();
            mark();
            self.all_stale();
            mark();
            self.save();
            mark();
            self.change_by_itself();
            mark();
        }

        // Nothing is recorded while neither Ljusspåret nor the screen time is shown.
        let trail_visible = self.surface(Kind::Trail).visible || self.surface(Kind::Screen).visible;
        if trail_visible && !self.app.state.paused && let Some(program) = sys::program_in_use() {
            let (day, minute) = self.app.day_and_minute();
            if self.app.state.trail.record(day, minute, &program) {
                self.unsaved = true;
                self.stale(Kind::Trail);
                self.stale(Kind::Screen);
            }
        }
        if self.surface(Kind::Screen).visible {
            let (day, _) = self.app.day_and_minute();
            let paths = self.app.state.trail.totals(day).iter().take(4).map(|t| self.app.state.trail.apps[t.0].clone()).collect();
            self.load_small_icons(paths);
            mark();
        }
        if !self.app.state.paused && let Some(program) = sys::program_in_use() && program != self.in_use {
            if let Some(name) = sys::known_name(&program) {
                self.app.state.use_program(&name, sys::seconds());
                self.in_use = program;
                self.unsaved = true;
            } else {
                _ = self.files.send(Box::new(move || _ = sys::name_of(&program))); // it is there in a second
            }
            mark();
        }
        self.app.look_up_programs();
        mark();

        let load = *self.load.lock().unwrap();
        self.app.loads.push_back(load);
        if self.app.loads.len() > view::LOADS {
            self.app.loads.pop_front();
        }
        self.stale(Kind::Graph);
        if self.app.song.as_ref().is_some_and(|song| song.playing) {
            self.stale(Kind::Music);
        }
        if load != (self.app.cpu, self.app.ram) {
            (self.app.cpu, self.app.ram) = load;
            self.stale(Kind::Computer);
            if self.app.shows_load() {
                self.stale(Kind::Island);
            }
        }
        self.update_graphics();

        if let Some(end) = self.app.focus.end {
            self.app.focus.left = end.saturating_duration_since(Instant::now());
            if self.app.focus.left.is_zero() {
                self.app.focus.end = None;
                beep(MB_ICONEXCLAMATION);
            }
            self.stale(Kind::Focus);
            if self.app.control_open { self.stale(Kind::Mixer); }
        }

        if self.app.work_done.is_some_and(|(_, since)| since.elapsed() > Duration::from_secs(8)) {
            self.app.work_done = None;
            self.stale(Kind::Island);
            self.stale(Kind::Buddy); // or it would stand there awake
            self.start_moving();
        }

        mark();
        self.take_icons(); // also an answer whose message was lost, and what there was no memory for
        self.take_status();
        if self.surface(Kind::Mixer).visible && self.sliding.is_none() {
            self.read_sounds();
            mark();
        }
        if self.system_shown() {
            self.read_system();
            self.stale(Kind::Toolbox);
        }
        if self.surface(Kind::Toolbox).visible && self.app.tools.tab == toolbox::Tab::Timer && self.app.timer.is_some() {
            self.stale(Kind::Toolbox);
        }
        // Somebody may have put a picture of their own in the folder, or taken one away.
        let size = self.zoom(Kind::Dock);
        if self.app.state.liquid() && !cfg!(test) && self.app.own_icons.read(&self.g, &data_folder().join("icons"), size) {
            self.stale(Kind::Dock);
        }
        if now.wSecond.is_multiple_of(3) {
            self.measure_hogs();
            mark();
        }
        // Asking takes a tenth of a second of the processor, so only twice a minute.
        if (now.wSecond.is_multiple_of(30) || before.wYear == 0) && !self.app.state.no_bin && !cfg!(test) && !self.binning.swap(true, Ordering::AcqRel) {
            let window = self.surfaces[0].window.0 as isize;
            _ = self.files.send(Box::new(move || _ = unsafe { PostMessageW(Some(HWND(window as _)), BIN_DONE, WPARAM(shell::bin_full() as usize), LPARAM(0)) }));
        }
        if now.wSecond.is_multiple_of(4) && (self.surface(Kind::Mixer).visible || self.surface(Kind::Notices).visible) {
            self.ask_windows(Job::Look);
            self.look_around(false);
            mark();
        }
        // What comes during a game is counted when it is over. Each look costs Glimt and Windows 80 ms of the processor together,
        // so it may wait some seconds when nobody is at the computer.
        if now.wSecond.is_multiple_of(if sys::away() { 10 } else { 2 }) && !self.app.state.no_news && self.surface(Kind::Island).shown && !self.quiet() {
            self.ask_windows(Job::Listen);
        }
        self.keep_boxes();
        self.update_glide();
        mark();
        if !self.moving.load(Ordering::Acquire) {
            self.g.rest();
        }
        if self.app.player {
            self.stale(Kind::Island); // the time goes on
        }
        if self.app.peek.as_ref().is_some_and(|p| p.until <= Instant::now()) {
            self.start_moving(); // it closes again
            if self.app.state.mac() {
                self.stale(Kind::Island); // the words leave the menu bar
            }
        }
        self.windows_changed();
        mark();
        self.update_wallpaper();
        mark();
        self.follow_watch();
        After::Nothing
    }

    /// Shows what the thread has heard from Windows, if it is not what is shown.
    fn take_status(&mut self) {
        let Some(mut status) = *self.heard_status.lock().unwrap() else { return };
        // The volume that the user has just set is newer than what was heard, also after a while if nothing else has been heard since: Windows can be slow.
        let newer = |(at, heard): (Instant, Option<u8>)| at.elapsed() < Duration::from_secs(if status.volume == heard { 5 } else { 2 });
        if self.sliding.is_some() || self.volume_set.is_some_and(newer) {
            status.volume = self.app.status.volume;
        }
        if status != self.app.status {
            let resized = status.battery.is_some() != self.app.status.battery.is_some();
            self.app.status = status;
            self.stale(Kind::Dock);
            if resized {
                self.arrange();
            }
        }
    }

    /// The thread that opens the query reads it and closes it, every other second for as long as the load is shown.
    fn update_graphics(&mut self) {
        let wanted = self.app.shows_load() || self.system_shown();
        self.load_wanted.store(wanted, Ordering::Release);
        if !wanted {
            return;
        }
        // Running already, or about to be started: then there is nothing to read yet.
        let starts = self.graphics.as_ref().is_none_or(|thread| thread.is_finished());
        let read = self.load_read.load(Ordering::Relaxed);
        self.app.tools.no_gpu = read == u32::MAX;
        let gpu = if read == u32::MAX { 0.0 } else { read as f32 };
        if std::mem::replace(&mut self.app.gpu, gpu) != gpu {
            self.stale(Kind::Island);
        }
        // One that has not yet seen that it was not wanted goes on, so there are never two.
        if starts {
            let (wanted, read) = (self.load_wanted.clone(), self.load_read.clone());
            self.graphics = std::thread::Builder::new().name("load".into()).spawn(move || {
                let Some(graphics) = sys::Graphics::new() else { return };
                loop {
                    std::thread::sleep(Duration::from_secs(2));
                    if !wanted.load(Ordering::Acquire) {
                        return;
                    }
                    read.store(graphics.read().round() as u32, Ordering::Relaxed);
                }
            }).ok();
        }
    }

    /// Windows leaves out its boxes only while the island can show the notifications instead. Programs that are new get it within half a minute.
    fn keep_boxes(&mut self) {
        let state = &self.app.state;
        let hide = state.no_boxes && !state.no_news && !state.hidden.contains(Kind::Island.name()) && self.app.outside.as_ref().is_some_and(|o| o.allowed);
        if cfg!(test) || self.boxes.is_some_and(|(hidden, at)| hidden == hide && (!hide || at.elapsed() < Duration::from_secs(30))) {
            return;
        }
        self.boxes = Some((hide, Instant::now()));
        let folder = self.folder.clone();
        _ = self.disk.send(Box::new(move || _ = settings::hide_boxes(settings::REAL, &folder, hide)));
    }

    /// Lets a thread follow the notes of the Discord watch for as long as it is on, see `watch::follow`.
    fn follow_watch(&mut self) {
        // It ends when the watch is off, which another user of the computer can have done. What Glimt itself does ends with WATCH_DONE.
        if !self.app.watch_busy && self.watcher.take_if(|thread| thread.is_finished()).is_some() {
            self.app.watch_on = watch::on();
            if !self.app.watch_on {
                self.app.readers.clear();
            }
            self.stale(Kind::Settings);
        }
        if !self.app.watch_on || self.watcher.is_some() {
            return;
        }
        let since = self.watch_since.clone().unwrap_or_else(watch::now);
        let (news, window) = (self.watch_news.clone(), self.surfaces[0].window.0 as isize);
        self.watcher = std::thread::Builder::new().name("watch".into()).spawn(move || watch::follow(since, |readers, told, latest| {
            let mut news = news.lock().unwrap();
            // What nobody has been told yet is told together with this.
            let told: Vec<String> = news.take().map(|(_, before, _)| before).into_iter().chain([told]).filter(|text| !text.is_empty()).collect();
            *news = Some((readers, told.join("\n\n"), latest));
            _ = unsafe { PostMessageW(Some(HWND(window as _)), WATCH_READ, WPARAM(0), LPARAM(0)) };
        })).ok();
    }

    /// Lets a thread read what the widgets show of the disks: a busy one can take a second to answer, and one that sleeps several. `take_files` gets what it finds.
    /// `desktop` and `disks` say what it is time for. The note is looked at every time.
    fn read_files(&mut self, desktop: bool, disks: bool) {
        self.due = (self.due.0 | desktop, self.due.1 | disks);
        let shown = |kind| self.surfaces.iter().any(|s| s.kind == kind && s.visible);
        let (desktop, disks, note) = (self.due.0 && (0..view::BOXES).any(|b| shown(Kind::Box(b))), self.due.1 && shown(Kind::Disks), shown(Kind::Note));
        if !(desktop || disks || note) || self.reading.swap(true, Ordering::AcqRel) {
            return; // what is due is asked for in a second
        }
        self.due = (self.due.0 && !desktop, self.due.1 && !disks);
        let (reading, found, window) = (self.reading.clone(), self.files_read.clone(), self.surfaces[0].window.0 as isize);
        let (file, written, before) = (self.folder.join("note.txt"), self.note_time, self.on_desktop.as_ref().map(|d| d.0.clone()));
        _ = self.files.send(Box::new(move || {
            let mut read = Read::default();
            if note {
                let changed = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
                if changed != written {
                    read.note = Some((changed, toolbox::note_of(&file)));
                }
            }
            if desktop {
                let files = sys::desktop_files();
                // The names take the shell a twentieth of a second, so it is only asked when something has come or gone.
                if before.is_none_or(|before| !before.iter().map(|f| (&f.path, f.folder)).eq(files.iter().map(|f| (&f.0, f.1)))) {
                    read.desktop = Some(files.into_iter().map(|(path, folder)| OnDesktop { name: sys::display_name(&path), path, folder }).collect());
                }
            }
            read.disks = disks.then(sys::disks);
            let news = read.note.is_some() || read.desktop.is_some() || read.disks.is_some();
            if news {
                *found.lock().unwrap() = Some(read);
            }
            reading.store(false, Ordering::Release);
            if news {
                _ = unsafe { PostMessageW(Some(HWND(window as _)), FILES_READ, WPARAM(0), LPARAM(0)) };
            }
        }));
        if cfg!(test) {
            let (done, wait) = std::sync::mpsc::channel();
            _ = self.files.send(Box::new(move || _ = done.send(())));
            _ = wait.recv();
            self.take_files();
        }
    }

    /// Shows what `read_files` has found.
    fn take_files(&mut self) {
        let Some(read) = self.files_read.lock().unwrap().take() else { return };
        if let Some(note) = read.note {
            (self.note_time, self.app.note) = note;
            self.stale(Kind::Note);
        }
        if let Some(disks) = read.disks {
            self.rearrange |= disks.len() != self.app.disks.len(); // it is as high as it has to be
            self.app.disks = disks;
            self.stale(Kind::Disks);
        }
        if let Some(files) = read.desktop {
            self.fill_boxes(files);
        }
        // Before it is drawn, or what is new would be cut off for a moment.
        if std::mem::take(&mut self.rearrange) {
            self.place_everything();
        }
    }

    /// Puts what lies on the desktop in the boxes that are shown. Only a box that has changed is drawn again.
    fn fill_boxes(&mut self, mut files: Vec<OnDesktop>) {
        let shown: Vec<usize> = (0..view::BOXES).filter(|b| self.surface(Kind::Box(*b)).visible).collect();
        let now = (files.clone(), shown.clone());
        if shown.is_empty() || self.on_desktop.as_ref() == Some(&now) {
            return;
        }
        self.on_desktop = Some(now);
        if !std::mem::replace(&mut self.app.desktop_read, true) {
            shown.iter().for_each(|b| self.stale(Kind::Box(*b))); // one that is empty says so now
        }
        files.sort_by_cached_key(|file| file.name.to_lowercase());
        let size = (32.0 * self.scale).round();
        for b in shown {
            let paths: Vec<&OnDesktop> = files.iter().filter(|file| logic::box_of(&file.path, file.folder) == b).collect();
            if paths.iter().map(|p| &p.path).eq(self.app.boxes[b].iter().map(|f| &f.target)) {
                continue;
            }
            let rows = |n: usize| n.clamp(1, view::BOXED).div_ceil(4);
            self.rearrange |= rows(paths.len()) != rows(self.app.boxes[b].len());
            let mut before = std::mem::take(&mut self.app.boxes[b]);
            // Icons only for what is shown; the shell is slow with large pictures.
            self.app.boxes[b] = paths.into_iter().enumerate().map(|(i, OnDesktop { path, folder, name })| {
                let icon = before.iter_mut().find(|old| old.target == *path).and_then(|old| old.icon.take());
                if icon.is_none() && i < view::BOXED {
                    if b == 3 { self.late_preview(view::Late::Boxed, path, size as i32) } else { self.app.late_icon(&self.g, view::Late::Boxed, path, size) }
                }
                let name = if *folder || b == 2 { None } else { Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()) }.unwrap_or_else(|| name.clone());
                view::Found { name, target: path.clone(), icon, symbol: if *folder { "\u{E8B7}" } else { "\u{E7C3}" } }
            }).collect();
            self.stale(Kind::Box(b));
        }
    }

    /// Puts in what the thread of the icons has made. True if something looks different.
    fn take_icons(&mut self) -> bool {
        let (programs, icons) = (self.app.finish_programs(), self.app.finish_icons(&self.g));
        if programs {
            self.stale(Kind::Screen);
            self.stale(Kind::Trail);
        }
        if icons {
            self.stale(Kind::Dock);
            self.stale(Kind::Settings);
            self.stale(Kind::Island);
        }
        self.take_late() || programs || icons
    }

    /// Puts the pictures in that have come from the thread of the icons. Returns true if any has.
    fn take_late(&mut self) -> bool {
        let parts = self.app.take_late(&self.g);
        parts.iter().for_each(|kind| self.stale(*kind));
        !parts.is_empty()
    }

    /// A small picture of what is in a file, see `App::later`.
    fn late_preview(&self, place: view::Late, path: &str, size: i32) {
        let path = path.to_string();
        self.app.later(&self.g, place, move |_| {
            let picture = sys::preview(&path, size).ok();
            (path, picture)
        });
    }

    fn fill_widgets(&mut self) {
        // What was read last is there at once, also in a box that has just been shown.
        if let Some((files, _)) = self.on_desktop.clone() {
            self.fill_boxes(files);
        }
        self.fill_slowly();
    }

    /// What the widgets show that is too slow to ask for every second, and only for those that can be seen.
    fn fill_slowly(&mut self) {
        self.read_files(true, true);
        if self.surface(Kind::Often).visible {
            let programs = self.programs.clone();
            self.app.look_up_often(&self.g, (30.0 * self.scale).round(), &programs.lock().unwrap());
            self.stale(Kind::Often);
        }
        if self.surface(Kind::Frame).visible {
            let (folder, now, before) = (self.folder.clone(), self.app.now, self.app.photo.is_some().then(|| self.app.photo_of.clone()));
            self.app.later(&self.g, view::Late::Photo, move |g| {
                let mut files = pictures::list(&folder);
                files.retain(|file| !film::is_film(file));
                let file = files.get((now.wDay as usize * 24 + now.wHour as usize) % files.len().max(1)).map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                let picture = if before.as_ref() == Some(&file) { None } else { g.picture_from_file(&file, 560, 336).ok() };
                (file, picture)
            });
        }
    }

    /// Another wallpaper of the same kind, when the user wants that and the time has come.
    fn change_by_itself(&mut self) {
        let Some(wait) = self.app.state.change.checked_sub(1).and_then(|i| logic::CHANGES.get(i)) else { return };
        self.same_for += 1;
        if self.same_for < *wait || self.full_screen || self.app.other_wallpaper {
            return;
        }
        self.same_for = 0;
        let other = |now: usize, all: usize| (now + 1 + any(all - 1)) % all;
        if let Some(scene) = wallpaper::SCENES.iter().position(|name| *name == self.app.state.wallpaper) {
            self.set(Setting::Wallpaper(other(scene, wallpaper::SCENES.len()) + 1));
        } else if let Some(still) = pictures::still_now(&self.folder) {
            self.work_with_pictures(pictures::Job::Still(other(still, wallpaper::stills().len())));
        } else {
            let files = pictures::list(&self.folder);
            if let Some(now) = pictures::now(&files) && files.len() > 1 {
                self.work_with_pictures(pictures::Job::Use(files[other(now, files.len())].clone()));
            }
        }
        self.unsaved = true;
    }

    // ---------- moving wallpaper ----------

    /// Keeps Glimt's wallpaper running only while it is wanted, and the glass in step with whatever wallpaper there is.
    fn update_wallpaper(&mut self) {
        if cfg!(test) {
            return;
        }
        let (own, other) = wallpaper::running();
        mark();
        let hung = match (own, &self.wallpaper) {
            (Some(window), Some(process)) if unsafe { IsHungAppWindow(window) }.as_bool() => {
                let mut owner = 0;
                unsafe { GetWindowThreadProcessId(window, Some(&mut owner)) };
                owner == process.id()
            }
            _ => false,
        };
        // One that has stopped answering holds up the desktop, which waits for it. If it does not come back, it is started again.
        if !hung {
            self.hung_since = None;
        } else if self.hung_since.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(10) {
            self.hung_since = None;
            self.wallpaper.take().into_iter().for_each(end);
        }
        let show = self.previewed.or(self.saved_scene()).map(Show::Scene).or_else(|| pictures::film_now(&self.folder).map(Show::Film));
        mark();
        // Back from a look at another wallpaper, or on to another film. A new scene has already sent the one before it away.
        if matches!(show, Some(Show::Film(_))) && show != self.shows {
            self.leave_wallpaper();
        }
        // Another wallpaper program always wins, and a game gets all of the memory back.
        if std::mem::replace(&mut self.app.other_wallpaper, other.is_some()) != other.is_some() {
            self.stale(Kind::Settings);
        }
        let wanted = show.clone().filter(|_| other.is_none() && !self.full_screen);
        let running = self.wallpaper.as_mut().is_some_and(|process| matches!(process.try_wait(), Ok(None)));
        let gone: Vec<_> = self.leaving.extract_if(.., |(process, until)| !matches!(process.try_wait(), Ok(None)) || *until < Instant::now()).collect();
        if !gone.is_empty() && self.leaving.is_empty() {
            self.copy_at = Instant::now(); // the new one is all there is, so the glass can show it
        }
        gone.into_iter().for_each(|(process, _)| end(process));
        match wanted {
            None if show.is_some() => self.stop_wallpaper(),
            None => {
                if let Some(process) = &self.wallpaper {
                    let mut owner = 0;
                    if let Some(window) = own {
                        unsafe {
                            GetWindowThreadProcessId(window, Some(&mut owner));
                            _ = PostMessageW(Some(window), wallpaper::LEAVE, WPARAM(0), LPARAM(0));
                        }
                    }
                    // One that has not come yet does not have to.
                    if owner == process.id() { self.leave_wallpaper() } else { self.wallpaper.take().into_iter().for_each(end) }
                }
            }
            Some(wanted) => {
                let told = (wallpaper::loudness(&self.app.state), if let Show::Scene(scene) = wanted { wallpaper::look_of(&self.app.state, wallpaper::SCENES[scene]) } else { 0 });
                if !running {
                    // After a failure it waits a while before the next attempt.
                    if self.wallpaper.is_none() || self.app.now.wSecond.is_multiple_of(10) {
                        self.wallpaper = wallpaper::start(&wanted, told.0, told.1).ok();
                        (self.shows, self.told) = (Some(wanted), told);
                    }
                } else if told != self.told && let Some(window) = own {
                    // What was changed while it was still on its way has reached nobody. The window can also be of the one before it.
                    let mut owner = 0;
                    unsafe { GetWindowThreadProcessId(window, Some(&mut owner)) };
                    if self.wallpaper.as_ref().is_some_and(|process| process.id() == owner) {
                        self.told = told;
                        for (message, number) in [(wallpaper::SOUND, told.0), (wallpaper::LOOK, told.1)] {
                            _ = unsafe { PostMessageW(Some(window), message, WPARAM(number), LPARAM(0)) };
                        }
                    }
                }
            }
        }
        self.hide_clock();
        if !desktop::marking() {
            self.mark(); // if Glimt was too busy to hear that it ended
        }
        self.listen_to_desktop(own.filter(|_| other.is_none()));
        if self.full_screen {
            return;
        }
        let behind = other.or(own);
        let bends = self.app.state.mac() || self.app.look().bends();
        if bends != self.g.bends || behind != self.behind {
            self.captured = Default::default(); // an older worker can only write to its own slot
        }
        if bends != self.g.bends {
            self.g.bends = bends;
            self.copy_at = Instant::now(); // with more details, or fewer again
            if behind.is_none() {
                self.g.load_wallpaper(&sys::wallpaper_path());
                self.all_stale();
                self.draw();
            }
        }
        if behind != self.behind {
            self.behind = behind;
            self.copy_at = Instant::now() + Duration::from_millis(1000); // when it has covered the one before
            if behind.is_none() {
                self.g.load_wallpaper(&sys::wallpaper_path());
                self.all_stale();
                self.draw();
            }
        }
        if let Some(window) = behind && Instant::now() >= self.copy_at {
            self.copy_at = Instant::now() + Duration::from_secs(60);
            // Away from the dock, because the wallpaper can take a while to draw itself for it.
            let (width, height) = self.g.small_screen();
            self.captured = Default::default();
            let (captured, window, own) = (self.captured.clone(), window.0 as isize, self.surfaces[0].window.0 as isize);
            let mac = self.app.state.mac();
            std::thread::spawn(move || {
                let picture = wallpaper::capture(HWND(window as _), width as i32, height as i32).or_else(|| {
                    // Others, such as Wallpaper Engine, draw in a way that only the graphics card can see.
                    _ = unsafe { CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
                    let desktop = unsafe { GetAncestor(HWND(window as _), GA_ROOT) };
                    mac.then(|| flight::gpu().and_then(|gpu| gpu.copy(desktop, (width, height))).ok()).flatten()
                }).map(draw::Backdrop::new);
                *captured.lock().unwrap() = Some(picture);
                _ = unsafe { PostMessageW(Some(HWND(own as _)), CAPTURED, WPARAM(0), LPARAM(0)) };
            });
        }
    }

    fn listen_to_desktop(&self, wallpaper: Option<HWND>) {
        desktop::listen(!self.app.state.plain_desktop && !self.full_screen, self.surfaces[0].window, DESKTOP, wallpaper);
    }

    /// The wallpaper stays until the next one has covered it.
    fn leave_wallpaper(&mut self) {
        let Some(process) = self.wallpaper.take() else { return };
        // The new one closes it when it lies on top, but if it never comes this one is ended anyway.
        self.leaving.push((process, Instant::now() + Duration::from_secs(8)));
    }

    fn stop_wallpaper(&mut self) {
        self.wallpaper.take().into_iter().chain(self.leaving.drain(..).map(|l| l.0)).for_each(end);
    }

    // ---------- other programs ----------

    fn replaces_taskbar(&self) -> bool {
        self.guarded && !self.app.state.windows_taskbar
    }

    /// Runs every second and at once when the user switches window.
    fn windows_changed(&mut self) {
        self.look_in_front();
        // The friend and the wave may have been shown, hidden or covered.
        self.update_dance();
        self.update_wave();
        mark();
    }

    fn look_in_front(&mut self) {
        let front = front_window();
        if wallpaper::is_desktop(front) {
            self.over_desktop(front);
            mark();
        }
        // The right one comes in a moment, and until then nothing should flash up over a game.
        // Only nothing in front after a game that has ended is the desktop: Windows does not always pick a window then.
        if shell::is_passing(front) && !(front.is_invalid() && !sys::fills_screen(self.last_front)) {
            return;
        }
        // A game is still there while Start is open on top of it, Glimt's or that of Windows, and the dock comes as the taskbar would.
        let panel = sys::is_shell_panel(front);
        let settings_active = self.app.state.mac() && self.kind_of(front)==Some(Kind::Settings);
        if self.app.prefs.active != settings_active {
            self.app.prefs.active=settings_active;
            self.stale(Kind::Island);
        }
        self.own_front = self.kind_of(front).is_some() || panel;
        self.full_screen = sys::fills_screen(if self.own_front || pin::is(front) || snip::is(front) { self.last_front } else { front });
        shell::bent_flights(self.app.state.mac() && !self.full_screen);
        mark();
        if !self.own_front || panel {
            // Panels close as soon as the user goes on with something else, even if Windows never gave them the keyboard.
            if (self.full_screen || self.app.pointer.is_none()) && self.popup_since.elapsed() > Duration::from_millis(700) {
                Kind::ALL.into_iter().filter(|k| k.is_popup()).for_each(|kind| self.close(kind));
            }
        }
        if !self.own_front {
            if !pin::is(front) && !snip::is(front) {
                self.last_front = front; // a clicked pin is not the window that a command means
                if std::mem::replace(&mut self.app.last, front) != front && self.app.state.mac() {
                    self.stale(Kind::Island);
                }
            }
            // Games are left alone completely. A look at their size now and then tells when they leave the full screen.
            self.follow(if self.full_screen || !self.replaces_taskbar() { HWND::default() } else { front });
            if self.full_screen && !cfg!(test) {
                _ = unsafe { SetTimer(Some(self.surfaces[0].window), FULL, 100, None) };
            }
            mark();
        }
        self.take_volume_keys();
        self.end_splash(front);
        mark();
        if std::mem::replace(&mut self.app.game, self.full_screen) != self.full_screen {
            shortcuts(self.surfaces[0].window, !self.full_screen);
            mark();
            // One that ends and begins again before anything could be told goes on as the same.
            if self.quiet() && self.before_game.is_none() {
                self.before_game = self.app.outside.clone();
            }
            if self.app.state.game_load {
                self.stale(Kind::Island);
                self.start_moving();
            }
        }
        if self.tray.is_none() && self.replaces_taskbar() {
            self.tray = Some(tray::start(self.surfaces[0].window, TRAY_CHANGED));
        }
        self.update_shown();
        mark();
        self.let_clicks_through();
        mark();
        if !self.full_screen {
            shell::show_taskbar(!self.replaces_taskbar()); // Windows sometimes shows it again by itself
            // In the Mac style the other screens show nothing at all, so windows get all of them.
            let fill = self.replaces_taskbar() && self.app.state.mac();
            if fill || self.filled_others {
                self.filled_others = fill;
                shell::fill_other_screens(fill);
            }
            mark();
            let top = if self.app.state.mac() && self.surface(Kind::Island).visible { (30.0 * self.scale).ceil() as i32 } else { 0 };
            let whole = RECT { left: 0, top, right: self.screen.0, bottom: self.screen.1 };
            let space = if self.fills() {
                Some(whole)
            } else if self.replaces_taskbar() && self.surface(Kind::Dock).visible {
                // Maximised windows end at the dock, as they do at the taskbar of Windows.
                let dock = self.dock_area();
                Some(match self.app.state.edge() {
                    0 => RECT { bottom: dock.top, ..whole },
                    1 => RECT { top: dock.bottom, ..whole },
                    2 => RECT { left: dock.right, ..whole },
                    _ => RECT { right: dock.left, ..whole },
                })
            } else if top > 0 {
                // The menu bar never steps aside, beside the taskbar of Windows either.
                let plain = shell::plain_area();
                Some(RECT { top: plain.top.max(top), ..plain })
            } else {
                None
            };
            if space.is_some() || self.filled {
                self.filled = space.is_some();
                shell::fill_screen(space);
                mark();
                if space.is_some() {
                    shell::fill_halves(self.app.items.iter().flat_map(|i| i.windows.iter().copied()));
                    mark();
                }
            }
            if self.app.state.no_desktop_icons {
                shell::show_desktop_icons(false); // Explorer shows them again when it restarts
                mark();
            } else {
                // A dock at the left or at the top would lie on the first icons.
                let dock = self.dock_area();
                shell::move_desktop_icons(match self.app.state.edge() {
                    1 if self.fills() && !self.app.state.hide_dock => (0, dock.bottom),
                    2 if self.fills() && !self.app.state.hide_dock => (dock.right, 0),
                    _ => (0, 0),
                });
                mark();
            }
        }
        if self.full_screen && self.app.state.full_dock && !snip::is_open() {
            let dock = self.surface(Kind::Dock).window; // the program in full screen may have put itself on top
            _ = unsafe { SetWindowPos(dock, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) };
        }
        if !self.full_screen || self.own_front || self.app.state.full_dock {
            self.list_windows(front);
            mark();
        }
        self.tuck();
        mark();
        let area = self.dock_area();
        self.front_reaches = shell::reaches(self.last_front, &area, &self.titles);
        mark();
        self.draw();
    }

    /// Windows can take a fifth of a second to tell which windows there are, just when a game begins or ends. So a thread asks.
    fn list_windows(&mut self, front: HWND) {
        if cfg!(test) {
            return self.windows_listed(shell::app_windows(), front);
        }
        if self.listing.is_some_and(|since| since.elapsed() < Duration::from_secs(5)) {
            self.list_again = Some(front);
            return;
        }
        if self.listing.replace(Instant::now()).is_some() {
            self.asker = shell::worker("asker"); // the one before hangs
        }
        self.listed = Default::default(); // one that took too long can only write to its own
        let (listed, own, front) = (self.listed.clone(), self.surfaces[0].window.0 as isize, front.0 as isize);
        _ = self.asker.send(Box::new(move || {
            let windows = shell::app_windows().into_iter().map(|(window, program)| (window.0 as isize, program)).collect();
            *listed.lock().unwrap() = Some((front, windows));
            _ = unsafe { PostMessageW(Some(HWND(own as _)), WINDOWS_DONE, WPARAM(0), LPARAM(0)) };
        }));
    }

    fn windows_listed(&mut self, windows: Vec<(HWND, String)>, front: HWND) {
        if self.full_screen && !self.own_front && !self.app.state.full_dock {
            return; // a game has begun since it was asked for
        }
        self.others = windows.iter().map(|w| w.0).chain(note::windows()).collect();
        mark();
        let places = self.app.items.len();
        if self.app.set_windows(&self.g, self.zoom(Kind::Dock), &windows, front) {
            mark();
            self.stale(Kind::Dock);
            self.stale(Kind::Island); // it shows the program in use
            self.start_moving();
        }
        if self.app.items.len() != places {
            self.stale(Kind::Settings); // it lists them
        }
        if self.follow_row() {
            self.arrange();
        }
        mark();
        if !self.full_screen {
            self.bring_launched(&windows, front);
            mark();
            self.theme_windows(&windows);
            mark();
            self.tile(&windows);
            mark();
        }
    }

    /// Show desktop (Win+D) lays the desktop over every window that is not on top, the widgets too. They go back just above it,
    /// and not above the windows that are still open when only the desktop was clicked.
    fn over_desktop(&self, desktop: HWND) {
        unsafe {
            let above = GetWindow(desktop, GW_HWNDPREV).unwrap_or_default();
            let on_top = above.is_invalid() || GetWindowLongW(above, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
            let mut widgets: Vec<_> = self.surfaces.iter().filter(|s| s.shown && Kind::WIDGETS.contains(&s.kind) && !(s.kind == Kind::Buddy && self.app.state.perch)).collect();
            widgets.sort_by_key(|s| s.kind != Kind::Hills); // lowest of them
            for surface in widgets {
                _ = SetWindowPos(surface.window, Some(if on_top { HWND_TOP } else { above }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    /// In a game and over other windows, clicks go through the island.
    fn let_clicks_through(&mut self) {
        let through = self.over_window;
        let window = self.surface(Kind::Island).window;
        unsafe {
            let style = GetWindowLongW(window, GWL_EXSTYLE);
            let wanted = if through { style | WS_EX_TRANSPARENT.0 as i32 } else { style & !(WS_EX_TRANSPARENT.0 as i32) };
            if style != wanted {
                SetWindowLongW(window, GWL_EXSTYLE, wanted);
            }
        }
    }

    /// Windows share the screen, if the user wants that. They are only moved when one has come or gone.
    fn tile(&mut self, windows: &[(HWND, String)]) {
        // shortcut: the seventh window and on stay where they are, because six is what fits
        const MOST: usize = 6;
        if !self.app.state.tiles {
            return;
        }
        let open: Vec<isize> = windows.iter().map(|w| w.0).filter(|w| !self.fixed.contains(&(w.0 as isize)) && shell::can_share(*w)).map(|w| w.0 as isize).collect();
        let before = self.tiled.clone();
        self.tiled.retain(|window| open.contains(window));
        let new: Vec<isize> = open.into_iter().filter(|window| !self.tiled.contains(window)).collect();
        self.tiled.extend(new);
        if self.tiled != before {
            self.settling = 3;
        }
        if self.settling == 0 {
            return;
        }
        self.settling -= 1;
        let area = sys::work_area();
        let places = logic::tiles([area.left, area.top, area.right, area.bottom], self.tiled.len().min(MOST), (8.0 * self.scale) as i32);
        for (window, place) in self.tiled.iter().zip(places) {
            let (mut r, at) = (RECT::default(), HWND(*window as _));
            if unsafe { GetWindowRect(at, &mut r) }.is_ok() {
                self.before_tiles.entry(*window).or_insert(r);
            }
            if !shell::place(at, place) {
                self.fixed.insert(*window);
            }
        }
    }

    /// Every window goes back to where it was.
    fn untile(&mut self) {
        for (window, r) in self.before_tiles.drain() {
            let window = HWND(window as _);
            if shell::can_share(window) {
                shell::put(window, &r);
            }
        }
        (self.tiled, self.settling) = (vec![], 0);
    }

    // ---------- the shelf ----------

    /// Looks up what is on the shelf. Files that have gone away leave it.
    fn load_shelf(&mut self) {
        let mut old = std::mem::take(&mut self.app.shelf);
        let (before, count): (Vec<String>, _) = (old.iter().map(|o| o.path.clone()).collect(), self.app.state.shelf.len());
        self.app.state.shelf.retain(|file| sys::far(file) || Path::new(file).exists());
        let size = (52.0 * self.scale).round() as i32;
        self.app.shelf = self.app.state.shelf.iter().map(|path| match old.iter().position(|o| o.path == *path) {
            Some(i) => old.swap_remove(i),
            None => {
                if !sys::far(path) {
                    self.late_preview(view::Late::Shelf, path, size);
                }
                view::Shelved { path: path.clone(), name: Path::new(path).file_name().map_or(path.clone(), |n| n.to_string_lossy().into_owned()), picture: None }
            }
        }).collect();
        self.unsaved |= before != self.app.state.shelf || count != before.len();
        self.stale(Kind::Island);
        self.start_moving();
    }

    fn open_shelf(&mut self) {
        (self.shelf_wanted, self.days_wanted, self.app.player) = (true, false, false);
        self.load_shelf();
    }

    /// The window in use gets a frame in the colour of the light, the others a quiet one.
    fn theme_windows(&mut self, windows: &[(HWND, String)]) {
        if self.app.state.plain_windows {
            for (window, _) in self.themed.drain() {
                shell::theme(HWND(window as _), None, 1);
            }
            return;
        }
        self.themed.retain(|window, _| windows.iter().any(|w| w.0.0 as isize == *window));
        for (window, _) in windows {
            // The light of macOS is white, and no window there has a frame of it.
            let used = *window == self.app.front && !self.app.state.mac();
            let look = (if used { self.g.light } else { [0.20, 0.21, 0.25] }, self.app.state.corners);
            if self.themed.insert(window.0 as isize, look) != Some(look) {
                shell::theme(*window, Some(look.0), look.1);
            }
        }
    }

    fn item_at(&mut self, window: HWND, (x, y): (i32, i32)) -> Option<usize> {
        let kind = self.kind_of(window)?;
        match self.hit(kind, x as f32 / self.zoom(kind), y as f32 / self.zoom(kind))?.1 {
            Action::Item(i) => Some(i),
            _ => None,
        }
    }

    fn set_icon(&mut self, program: &str, icon: Option<PathBuf>) {
        match icon {
            Some(icon) => _ = self.app.state.icons.insert(program.into(), icon.to_string_lossy().into_owned()),
            None => _ = self.app.state.icons.remove(program),
        }
        (self.unsaved, self.reload) = (true, true);
        self.save();
        self.place_everything();
        self.draw();
    }

    fn pin(&mut self, program: &str, pinned: bool) {
        for item in self.app.items.iter_mut().filter(|i| i.launch == program) {
            item.pinned = pinned;
        }
        let mut pins: Vec<String> = self.app.items.iter().filter(|i| i.pinned).map(|i| i.launch.clone()).collect();
        // From Start it may not be in the dock yet.
        if pinned && !pins.iter().any(|p| p == program) {
            pins.push(program.into());
            self.reload = true;
        }
        self.app.state.pins = Some(pins);
        self.unsaved = true;
        self.save();
        if self.reload {
            self.place_everything();
        }
        self.windows_changed();
    }

    fn resume_search(&mut self) -> After {
        if self.app.searching {
            self.programs_done();
            After::Focus(self.surface(Kind::Search).window)
        } else {
            After::Nothing
        }
    }

    /// A program only stays in the dock if it passes a check first.
    fn check_and_pin(&mut self, mut launch: String) -> After {
        // The folder of an app from the Store gets another name with every version, so its name in Start is pinned instead.
        let same: Vec<String> = self.programs.lock().unwrap().iter().map(|p| p.target.clone()).filter(|target| *target != launch && view::same_program(target, &launch)).collect();
        if let [target] = &same[..] {
            launch = target.clone();
        }
        let name = sys::display_name(&launch);
        trust::start(self.surfaces[0].window, TRUST_DONE, self.trust.clone(), vec![launch.clone()]);
        let after = self.ask_over(fill("Kontrollerar {}…", &name), t("Glimt tittar på signaturen och låter Microsoft Defender söka efter virus innan programmet får ligga i dockan.").into(), "", None, self.app.searching);
        self.pinning = Some(launch);
        after
    }

    fn trust_done(&mut self) -> After {
        use trust::Verdict::*;
        let mut after = After::Nothing;
        let found = std::mem::take(&mut *self.trust.lock().unwrap());
        for (launch, verdict) in found {
            let name = sys::display_name(&launch);
            if self.pinning.as_ref() == Some(&launch) {
                after = match verdict {
                    Trusted => {
                        self.close(Kind::Ask);
                        self.pin(&launch, true);
                        self.resume_search()
                    }
                    Unknown(why) => self.ask_over(fill("Fästa {}?", &name), format!("{} {}", t(why), t("Fäst bara program som du själv har valt och litar på.")), t("Fäst ändå"), Some(Question::Pin(launch)), self.app.searching),
                    Dangerous(why) => self.ask_over(fill("{} fästes inte", &name), t(why).into(), "", None, self.app.searching),
                };
            } else if let Dangerous(why) = verdict && self.app.items.iter().any(|i| i.pinned && i.launch == launch) {
                self.blocked.insert(launch);
                self.reload = true;
                self.place_everything();
                after = self.ask(fill("{} togs bort från dockan", &name), format!("{} {}", t(why), t("Själva programmet är orört.")), "", None);
            }
        }
        after
    }

    // ---------- search ----------

    /// Reads the Start menu on a thread of its own, so that nothing waits for it. The icons come a few at a time.
    fn load_programs(&mut self, with_icons: bool) {
        // Reopening Start in quick succession can reuse the same list and icons.
        if self.last_scan.is_some_and(|at| at.elapsed() < Duration::from_secs(8)) || self.loading.swap(true, Ordering::AcqRel) {
            return;
        }
        self.last_scan = Some(Instant::now());
        let mac = self.app.state.mac(); // Spotlight has only apps, and Start finds the manuals and what removes a program too
        let (programs, loading, window, size) = (self.programs.clone(), self.loading.clone(), self.surfaces[0].window.0 as isize, (if mac { 48.0 } else { view::BIG } * self.scale).round() as i32);
        std::thread::spawn(move || {
            _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let tell = || _ = unsafe { PostMessageW(Some(HWND(window as _)), PROGRAMS_DONE, WPARAM(0), LPARAM(0)) };
            if let Ok(mut found) = shell::all_programs(!mac) {
                found.sort_by_cached_key(|p| p.0.to_lowercase());
                let mut list = programs.lock().unwrap();
                let mut icons: HashMap<String, _> = list.drain(..).map(|p| (p.target, p.icon)).collect();
                *list = found.into_iter().map(|(name, target, folder, tool)| Program { icon: icons.remove(&target).flatten(), name, target, folder, tool }).collect();
                let missing: Vec<(usize, String)> = list.iter().enumerate().filter(|(_, p)| with_icons && p.icon.is_none()).map(|(i, p)| (i, p.target.clone())).collect();
                drop(list);
                tell();
                for part in missing.chunks(24) {
                    let icons: Vec<_> = part.iter().map(|(i, target)| (*i, sys::icon(target, size).or_else(|_| sys::icon(target, 48)).ok())).collect();
                    let mut list = programs.lock().unwrap();
                    icons.into_iter().for_each(|(i, icon)| list[i].icon = icon);
                    drop(list);
                    tell();
                }
            }
            loading.store(false, Ordering::Release);
        });
    }

    fn programs_done(&mut self) -> After {
        self.load_work_icons();
        if self.surface(Kind::Often).visible && self.app.often.is_empty() {
            self.fill_widgets();
            self.draw();
        }
        if self.surface(Kind::Search).visible {
            self.refind();
        }
        After::Nothing
    }

    fn search(&mut self) {
        self.find();
        self.arrange_windows(true);
        self.draw();
    }

    fn find(&mut self) {
        self.app.find(&self.g, &self.programs.lock().unwrap());
    }

    /// Opens a folder of Start over the rest of it, or closes the one that is open.
    fn open_folder(&mut self, id: Option<String>) {
        self.app.open_folder(id);
        self.spring_folder();
        self.stale(Kind::Search);
        self.draw();
    }

    /// Sets the sheet of a folder that was just opened or closed on its way, or puts it there at once while nothing may move.
    fn spring_folder(&mut self) {
        if !self.animated() {
            (self.app.search.closing, self.app.search.unfold) = (None, Spring::resting(1.0));
            return;
        }
        if self.app.search.open.is_some() {
            self.app.search.unfold = Spring::default();
        }
        self.start_moving();
    }

    /// A carried program is let go: on a folder it moves there, and one that came out of a folder is otherwise out of it. Beside Start nothing changes.
    fn drop_program(&mut self, target: &str, out: bool) {
        let at = self.app.pointer.filter(|p| p.0 == Kind::Search);
        let (wide, high) = self.app.size(Kind::Search);
        let card = rect(view::SIDE, view::TOP, wide - 2.0 * view::SIDE, high - view::TOP - view::SIDE); // not the shadow around it
        let inside = at.is_some_and(|(_, x, y)| contains(&card, x, y));
        let under = at.and_then(|(kind, x, y)| self.hit(kind, x, y)).map(|hit| hit.1);
        let place = match under {
            Some(Action::Result(i)) => Some(i),
            _ => None,
        };
        let on = place.and_then(|i| self.app.search.results.get(i)).and_then(|r| r.target.strip_prefix(view::FOLDER)).map(String::from);
        // One program let go on another in the list makes a folder of the two, when it has been named.
        let other = place.filter(|i| *i >= self.app.search.pins).and_then(|i| self.app.search.results.get(i)).map(|r| r.target.clone());
        // Something typed while it was carried has put a list of results there, which makes and takes nothing.
        if !self.app.is_grid() {
            return;
        }
        // Let go on the open folder itself, it stays where it is.
        let kept = self.app.search.open.is_some();
        match on {
            Some(folder) if !kept => self.move_program(target, Some(&folder)),
            None if out && !kept && inside => self.move_program(target, Some(logic::NO_FOLDER)),
            None if !out && !kept && self.app.state.folders.len() < logic::MOST_FOLDERS => {
                let listed = |wanted: &str| self.programs.lock().unwrap().iter().any(|p| p.target == wanted);
                if let Some(other) = other.filter(|other| other != target && listed(other) && listed(target)) {
                    self.start_naming(None, vec![target.into(), other]);
                }
            }
            _ => {}
        }
        self.stale(Kind::Search);
        self.draw();
    }

    /// Turns the search field into the field for the name of a folder.
    fn start_naming(&mut self, of: Option<String>, programs: Vec<String>) {
        let text = of.as_ref().and_then(|id| self.app.state.folders.iter().find(|f| f.0 == *id)).map_or_else(String::new, |f| f.1.clone());
        (self.app.search.open, self.app.search.closing) = (None, None);
        self.app.search.naming = Some(view::Naming { text, of, programs, bad: false });
        self.app.caret = true;
        self.stale(Kind::Search);
        self.draw();
    }

    fn stop_naming(&mut self) {
        if self.app.search.naming.take().is_some() {
            self.stale(Kind::Search);
            self.draw();
        }
    }

    /// Enter in the field with the name of a folder: makes it or renames it, unless the name is not taken.
    fn name_folder(&mut self) {
        let Some(mut naming) = self.app.search.naming.take() else { return };
        let done = match &naming.of {
            Some(id) => {
                let free = self.app.state.name_free(&naming.text, Some(id));
                if let Some(folder) = self.app.state.folders.iter_mut().find(|f| f.0 == *id).filter(|_| free) {
                    folder.1 = naming.text.trim().into();
                }
                free
            }
            // One without a program that is installed is not shown, and its name means that one. The name of one that is shown is taken.
            None => match self.app.state.own_folder(&naming.text).filter(|id| !self.app.search.folders.iter().any(|shown| shown.id == *id)).or_else(|| self.app.state.new_folder(&naming.text)) {
                Some(id) => {
                    for target in &naming.programs {
                        self.move_program(target, Some(&id));
                    }
                    true
                }
                None => false,
            },
        };
        if done {
            self.unsaved = true;
            self.save();
            self.refind();
        } else {
            naming.bad = true;
            self.app.search.naming = Some(naming);
        }
        self.stale(Kind::Search);
        self.draw();
    }

    /// Moves a program to the folder with this id, or with `None` lets it sort itself.
    fn move_program(&mut self, target: &str, folder: Option<&str>) {
        let (name, only) = {
            let programs = self.programs.lock().unwrap();
            let Some(program) = programs.iter().find(|p| p.target == target) else { return };
            let lower = program.name.to_lowercase();
            (program.name.clone(), programs.iter().filter(|p| p.name.to_lowercase() == lower).count() == 1)
        };
        self.app.state.put(&folders::key(target), &name, folder, only);
        self.unsaved = true;
        self.save();
        if let Some(folder) = folder.filter(|_| self.animated()) {
            self.app.search.pop = Some((folder.into(), Spring::resting(1.0)));
            self.start_moving();
        }
        self.refind();
    }

    /// Finds again what Start shows, and leaves the choice and the scrolling where they were.
    fn refind(&mut self) {
        if !self.surface(Kind::Search).visible {
            return;
        }
        let (chosen, scroll) = (self.app.search.chosen, self.app.search.scroll);
        let target = self.app.search.results.get(chosen).map(|r| r.target.clone());
        self.find();
        let results = &self.app.search.results;
        // By its address: a folder that comes or goes moves every place after it.
        let found = if results.get(chosen).map(|r| &r.target) == target.as_ref() { Some(chosen) } else { results.iter().position(|r| Some(&r.target) == target.as_ref()) };
        self.app.search.chosen = found.unwrap_or(chosen.min(results.len().saturating_sub(1)));
        if let Some(members) = self.app.inside() && !members.contains(&self.app.search.chosen) {
            self.app.search.chosen = members.first().copied().unwrap_or(0);
        }
        self.app.scroll_folder(0); // it can have fewer rows now
        self.app.search.scroll = scroll.min(self.app.last_scroll());
        self.arrange_windows(true);
        self.draw();
    }

    /// The menu of the folders that a program can be moved to.
    fn move_menu(&mut self, from: usize) -> After {
        const PAGE: usize = 10;
        let own = self.app.state.folders.iter().map(|f| ("\u{E8B7}", f.1.clone(), f.0.clone()));
        let folders: Vec<(&'static str, String, String)> = folders::Folder::ALL.iter().map(|f| ("\u{E8B7}", f.name().to_string(), f.id().to_string())).chain(own).collect();
        let from = if from < folders.len() { from } else { 0 };
        let shown = if folders.len() <= PAGE + 1 { folders.len() } else { PAGE };
        let mut entries: Vec<_> = folders.iter().skip(from).take(shown).cloned().collect();
        let more = (folders.len() > shown).then_some(from + shown);
        let after_folders = entries.len();
        entries.push(("\u{E711}", t("Ingen mapp").into(), logic::NO_FOLDER.into()));
        // Asked as Start asks it, so that the way back is there also for one that an update has moved.
        let put = {
            let programs = self.programs.lock().unwrap();
            let keys: Vec<String> = programs.iter().map(|p| folders::key(&p.target)).collect();
            programs.iter().find(|p| p.target == self.menu_program).is_some_and(|program| {
                let alone = programs.iter().filter(|p| p.name.to_lowercase() == program.name.to_lowercase()).count() == 1;
                view::put_by_user(&self.app.state.own, &folders::key(&program.target), &program.name, alone, &keys).is_some()
            })
        };
        if put {
            entries.push(("\u{E72C}", t("Låt den sortera sig själv").into(), String::new()));
        }
        self.menu_folders = entries.iter().map(|e| e.2.clone()).collect();
        self.app.menu = entries.into_iter().enumerate().map(|(i, (symbol, text, _))| (symbol, text, Action::MoveTo(i))).collect();
        if let Some(more) = more {
            self.app.menu.insert(after_folders, ("\u{E712}", t("Fler mappar…").into(), Action::MoveMenu(more)));
        }
        if self.app.state.folders.len() < logic::MOST_FOLDERS {
            self.app.menu.insert(after_folders + more.is_some() as usize, ("\u{E8F4}", t("Ny mapp…").into(), Action::NewFolder));
        }
        self.stale(Kind::Menu);
        self.open_panel(Kind::Menu, true)
    }

    fn wheel_turned(&mut self, turn: i32) -> After {
        const NOTCH: i32 = 120;
        self.wheel += turn;
        let rows = self.wheel / NOTCH;
        self.wheel %= NOTCH;
        if self.switching.is_some() {
            let step = if rows > 0 { switch::Step::Back } else { switch::Step::Next };
            return (0..rows.abs()).fold(After::Nothing, |_, _| self.switch_key(step as usize, unsafe { GetTickCount() }));
        }
        if let Some(strip) = &self.app.strip {
            let to = strip.chosen - rows;
            if rows != 0 {
                self.turn_strip(to);
            }
            return After::Nothing;
        }
        // In the ring it turns through the wallpapers of the slice that is pointed at.
        if rows != 0 && let Some(slice) = self.app.ring_pointed() && let Some(ring) = &mut self.app.ring {
            ring.shown[slice] = (ring.shown[slice] as i32 - rows).rem_euclid(view::ring_scenes(slice).len().max(1) as i32) as usize;
            self.stale(Kind::Menu);
            self.draw();
            return After::Nothing;
        }
        // It goes on with what it began with until it has rested. The windows of a program can open over the dock while the volume is turned, and close while the wheel still goes.
        const RESTED: Duration = Duration::from_secs(1);
        let windows = self.wheel_for.filter(|w| w.1.elapsed() < RESTED).map(|w| w.0);
        if rows != 0 && windows != Some(false) && self.turn_mark(rows) {
            self.wheel_for = Some((true, Instant::now()));
            return After::Nothing;
        }
        if rows != 0 && !self.app.state.no_wheel && matches!(self.app.pointer, Some((Kind::Dock | Kind::Island, ..))) {
            if windows != Some(true) {
                self.turn_volume(rows);
            }
            self.wheel_for = Some((windows == Some(true), Instant::now()));
            return After::Nothing;
        }
        // Nobody behind a question gets the wheel, and Start and the cleaner have it alone unless the settings were clicked and lie in front.
        if rows == 0 || self.surface(Kind::Ask).visible {
            return After::Nothing;
        }
        let turned = if self.surface(Kind::Search).visible {
            let moved = if self.app.search.open.is_some() { self.app.scroll_folder(-rows as isize) } else { self.app.scroll(if self.app.state.mac() { -rows } else { -2 * rows } as isize) };
            moved.then_some(Kind::Search)
        } else if self.surface(Kind::Clean).visible && self.kind_of(front_window()) != Some(Kind::Settings) {
            self.app.scroll_clean(-2 * rows as isize).then_some(Kind::Clean)
        } else if self.surface(Kind::Toolbox).visible {
            self.tool_wheel(rows);
            None
        } else if self.surface(Kind::Mixer).visible && !self.app.quick && self.app.page.is_none() && self.app.mixer.len() > self.app.channels_shown().1 {
            self.app.scroll_mixer(-rows as isize).then_some(Kind::Mixer)
        } else {
            (self.surface(Kind::Settings).visible && self.app.scroll_page(-rows as isize)).then_some(Kind::Settings)
        };
        if let Some(kind) = turned {
            self.stale(kind);
            self.draw();
        }
        After::Nothing
    }

    /// Over a program with several windows showing, or over their pictures, the wheel moves a mark between them instead.
    fn turn_mark(&mut self, rows: i32) -> bool {
        let count = self.app.windows.len() as i32;
        if self.glance.open.is_none() || count < 2 || !(self.app.pointer.is_some_and(|p| p.0 == Kind::Windows) || self.glanced() == self.glance.open) {
            return false;
        }
        let place = |window: HWND| self.app.windows.iter().position(|w| w.0 == window).map(|i| i as i32);
        let to = match self.app.marked.and_then(place) {
            Some(here) => here - rows,
            // The first notch goes to the one after that in front.
            None => self.app.items.iter().find(|i| Some(&i.launch) == self.glance.open.as_ref()).and_then(|i| place(*i.windows.first()?)).unwrap_or(0) + 1,
        };
        self.app.marked = Some(self.app.windows[to.rem_euclid(count) as usize].0);
        _ = unsafe { SetTimer(Some(self.surfaces[0].window), MARK, 350, None) };
        self.stale(Kind::Windows);
        self.draw();
        true
    }

    /// Brings the marked window forward, as a click on its picture does.
    fn take_mark(&mut self) -> After {
        _ = unsafe { KillTimer(Some(self.surfaces[0].window), MARK) };
        let marked = self.app.marked.take();
        match marked.and_then(|window| self.app.windows.iter().position(|w| w.0 == window)) {
            Some(i) => self.act(Action::Window(i)),
            None => After::Nothing,
        }
    }

    /// The wheel over the dock or the island. The island tells how loud it became.
    fn turn_volume(&mut self, steps: i32) {
        let by = steps as f32 * 0.02;
        self.order_volume(SoundOrder::Turn(by), (50.0 + 100.0 * by).clamp(0.0, 100.0) as u8);
    }

    /// Changes the volume of the computer, and the island tells how loud it became. A test must never touch the user's sound, so there it `became` this.
    fn order_volume(&mut self, order: SoundOrder, became: u8) {
        // The headphones card gives way to what is done here, but not to the volume that a headset brings with it.
        if self.app.buds_shown().is_some() {
            self.peek_away();
        }
        if cfg!(test) { self.show_volume(became) } else { self.order_sound(order) }
    }

    /// The keys for the volume, which Windows would answer with a box of its own.
    fn volume_key(&mut self, key: u16) -> After {
        match VIRTUAL_KEY(key) {
            VK_VOLUME_UP => self.turn_volume(1),
            VK_VOLUME_DOWN => self.turn_volume(-1),
            _ => self.order_volume(SoundOrder::Mute(None), 0),
        }
        After::Nothing
    }

    /// A headset has changed the volume. A line that is being pulled says something newer.
    fn volume_heard(&mut self, level: u8) -> After {
        if self.sliding.is_none() {
            // What a headset brings with it comes in the first moments of its card. After that somebody has turned it.
            if self.app.buds_shown().is_some_and(|card| card.since.elapsed() > Duration::from_secs(2)) {
                self.peek_away();
            }
            self.show_volume(level);
        }
        After::Nothing
    }

    /// The user has just set the volume, see `take_status`.
    fn volume_was_set(&mut self) {
        self.volume_set = Some((Instant::now(), self.heard_status.lock().unwrap().and_then(|s| s.volume)));
    }

    fn show_volume(&mut self, volume: u8) {
        self.app.status.volume = Some(volume);
        self.volume_was_set();
        self.stale(Kind::Dock);
        // It does not push away something that is being read.
        if self.app.peek.as_ref().is_none_or(|p| p.notice.as_ref().is_none_or(|n| n.app == t("Ljud")) || p.until < Instant::now()) {
            self.peek(Some(settings::Notice::own(t("Ljud"), fill("Volym {}%", &volume.to_string()))));
            if let Some(peek) = &mut self.app.peek {
                peek.until = Instant::now() + Duration::from_millis(1600);
            }
            self.stale(Kind::Island);
        }
        self.draw();
    }

    /// The keys go to Glimt only while the island can show what they do. In the Mac style a notice keeps its line until it has been read.
    fn take_volume_keys(&mut self) {
        let read = self.app.state.mac() && self.app.buds_shown().is_none() && self.app.peek.as_ref().is_some_and(|p| p.until > Instant::now() && p.notice.as_ref().is_some_and(|n| n.app != t("Ljud")));
        let shows = self.surface(Kind::Island).visible && !self.full_screen && !read;
        // A game keeps Windows' own Alt+Tab and Print Screen, on another screen too.
        switch::FULL.store(self.full_screen || sys::fills_its_screen(self.last_front), Ordering::Relaxed);
        shell::VOLUME_TO.store(if shows { self.surfaces[0].window.0 as isize } else { 0 }, Ordering::Relaxed);
    }

    /// Writing in the settings searches them. All pages are drawn once where nobody sees them, so that each knows its rows.
    fn find_typed(&mut self, code: u32) -> After {
        let was_empty = self.app.finding.is_empty();
        // The page about what is new has nothing to search, but what was tried there can be taken back with Ctrl+Z.
        if was_empty && code == ' ' as u32 || self.app.guide.is_some() || self.app.news.is_some() && code != 26 {
            return After::Nothing;
        }
        if code == 26 {
            return if was_empty { self.set(Setting::Undo) } else { After::Nothing }; // Ctrl+Z
        }
        let finding = &mut self.app.finding;
        match code {
            8 => _ = finding.pop(),
            127 => finding.clear(),
            PASTE => finding.extend(std::mem::take(&mut *shell::PASTED.lock().unwrap()).chars().filter(|c| !c.is_control())),
            _ => finding.extend(char::from_u32(code).filter(|c| !c.is_control())),
        }
        if was_empty && !self.app.finding.is_empty() {
            let (tab, finding) = (self.app.tab, std::mem::take(&mut self.app.finding));
            let (w, h) = self.app.size(Kind::Settings);
            let (gallery, own) = (self.app.gallery, self.app.own_ready);
            self.app.seen_rows.borrow_mut().clear(); // what a page has depends on the layout and the other choices
            for page in view::all_pages() {
                match page {
                    Setting::Gallery(gallery) => (self.app.tab, self.app.gallery) = (view::page::WALLPAPER, gallery),
                    Setting::OwnReady(own) => (self.app.tab, self.app.own_ready) = (view::page::READY, own == 1),
                    Setting::Tab(tab) => self.app.tab = tab,
                    _ => {}
                }
                _ = self.g.canvas(w as i32, h as i32, 1.0, |g| _ = self.app.paint(g, Kind::Settings), |_, _| Ok(()));
            }
            (self.app.tab, self.app.finding, self.app.gallery, self.app.own_ready) = (tab, finding, gallery, own);
        }
        self.app.row = 0;
        self.stale(Kind::Settings);
        After::Nothing
    }

    /// A letter for the field of this window, or `PASTE` when what was copied lies in `shell::PASTED`.
    fn typed(&mut self, window: HWND, code: u32) -> After {
        const BACKSPACE: u32 = 8;
        const CLEAR: u32 = 127; // Ctrl+Backspace
        let kind = self.kind_of(window);
        let folder = self.app.search.naming.is_some() && kind == Some(Kind::Search);
        let query = match (kind, &mut self.app.joining) {
            (Some(Kind::Search), _) => self.app.search.naming.as_mut().map_or(&mut self.app.search.query, |naming| &mut naming.text),
            // A space presses the button that the keyboard has reached.
            (Some(Kind::Mixer), Some(_)) if self.app.keyboard.is_some() && code == ' ' as u32 => return After::Nothing,
            (Some(Kind::Mixer), Some((_, password))) => password,
            (Some(Kind::Toolbox), _) if self.app.keyboard.is_some() && code == ' ' as u32 => return After::Nothing,
            (Some(Kind::Toolbox), _) => {
                let Some(words) = self.app.tool_words() else { return After::Nothing };
                words
            }
            (Some(Kind::Settings), _) => {
                let Some((i, all)) = self.app.naming else { return self.find_typed(code) };
                let Some((name, _)) = self.app.state.presets.get_mut(i) else { return After::Nothing };
                if all && (code == BACKSPACE || code == PASTE || char::from_u32(code).is_some_and(|c| !c.is_control())) {
                    name.clear();
                    self.app.naming = Some((i, false));
                }
                name
            }
            _ => return After::Nothing,
        };
        match code {
            BACKSPACE => _ = query.pop(),
            CLEAR => query.clear(),
            PASTE => query.extend(std::mem::take(&mut *shell::PASTED.lock().unwrap()).chars().filter(|c| !c.is_control())),
            _ => match char::from_u32(code) {
                Some(letter) if !letter.is_control() => query.push(letter),
                _ => return After::Nothing,
            },
        }
        *query = query.chars().take(if kind == Some(Kind::Settings) { 18 } else if folder { logic::FOLDER_NAME } else { 200 }).collect();
        if let Some(naming) = self.app.search.naming.as_mut().filter(|_| folder) {
            naming.bad = false;
            self.app.caret = true;
            self.stale(Kind::Search);
            self.draw();
            return After::Nothing;
        }
        if kind == Some(Kind::Settings) {
            self.unsaved = true;
            self.stale(Kind::Settings);
            self.draw();
            return After::Nothing;
        }
        self.app.caret = true;
        if kind == Some(Kind::Toolbox) {
            (self.app.keyboard, self.app.tools.chosen, self.app.tools.scroll) = (None, None, 0);
            self.stale(Kind::Toolbox);
            self.draw();
            return After::Nothing;
        }
        self.stale(Kind::Dock); // its field shows the same words
        if kind == Some(Kind::Mixer) {
            self.app.keyboard = None;
            self.stale(Kind::Mixer);
            self.draw();
            return After::Nothing;
        }
        self.search();
        After::Nothing
    }

    // ---------- sound ----------

    /// Radios and notifications, answered by `outside_done`.
    fn ask_windows(&mut self, job: Job) {
        if self.outside_busy && matches!(job, Job::Look | Job::Listen) {
            return;
        }
        self.outside_busy = true;
        settings::start(self.surfaces[0].window, OUTSIDE_DONE, self.outside.clone(), job);
    }

    /// Looks at what the open page shows, answered by `nearby_done`.
    fn look_around(&mut self, scan: bool) {
        let Some(page) = self.app.page.filter(|_| !self.looking_near && self.app.connecting.is_empty()) else { return };
        self.looking_near = true;
        self.ask_nearby(match page {
            Page::Devices => net::Job::Devices,
            Page::New => net::Job::Search,
            Page::Networks => net::Job::Networks { scan },
        });
    }

    fn ask_nearby(&self, job: net::Job) {
        net::start(self.surfaces[0].window, NEARBY_DONE, self.nearby.clone(), job);
    }

    /// Headphones or something else has just been connected, or headphones have left.
    fn device_arrived(&mut self) -> After {
        let arrived = std::mem::take(&mut *self.arrived.lock().unwrap());
        // What else leaves is not told about.
        if let Some(device) = arrived.into_iter().rfind(|d| d.connected || d.shape != view::buds::Shape::Other).filter(|_| !self.app.state.no_news && !self.quiet()) {
            self.tell_of(device);
            self.draw();
        }
        After::Nothing
    }

    /// The card of the headphones, or a line about anything else.
    pub(crate) fn tell_of(&mut self, device: net::Device) {
        let known = device.shape != view::buds::Shape::Other;
        let mut notice = settings::Notice::own("Bluetooth", device.name.clone());
        notice.text = t(if device.connected { "Ansluten" } else { "Frånkopplad" }).into();
        self.peek(Some(notice));
        // A game gets no more than the line, and the menu bar hangs its card by itself.
        let card = device.connected && known && !self.full_screen && !self.app.state.mac();
        if let Some(peek) = &mut self.app.peek {
            peek.battery = device.battery;
            peek.card = card;
            peek.until = Instant::now() + Duration::from_secs(if device.connected { 7 } else { 3 });
        }
        // Anything else leaves the old one, which its card needs while it shrinks.
        if known {
            self.app.buds = Some(view::buds::Card { device, since: Instant::now() });
        }
    }

    /// Something the user asked for, with the name that is shown meanwhile.
    fn connect(&mut self, name: String, job: net::Job) {
        self.app.connecting = name;
        self.ask_nearby(job);
    }

    fn nearby_done(&mut self, asked: bool) -> After {
        if asked { self.app.connecting.clear() } else { self.looking_near = false }
        let nearby = self.nearby.lock().unwrap().clone();
        if asked || self.app.nearby != nearby {
            self.app.nearby = nearby;
            self.stale(Kind::Mixer);
            self.arrange();
            self.draw();
        }
        // What was paired is in the list of devices now.
        if asked && self.app.page == Some(Page::New) && self.app.nearby.message.is_empty() {
            self.app.page = Some(Page::Devices);
            self.stale(Kind::Mixer);
            self.arrange();
            self.draw();
        }
        // The user may have gone to the other page meanwhile.
        match self.app.page {
            Some(Page::Devices) if self.app.nearby.devices.is_none() => self.look_around(false),
            Some(Page::New) if self.app.nearby.fresh.is_none() => self.look_around(false),
            Some(Page::Networks) if self.app.nearby.networks.is_none() => self.look_around(false),
            _ => {}
        }
        After::Nothing
    }

    fn snip_done(&mut self) -> After {
        let Some(done) = snip::DONE.lock().unwrap().take() else { return After::Nothing };
        let own = |title: &str| settings::Notice::own("Glimt", title.into());
        let said = |title: &str, text: String| {
            let mut notice = own(title);
            notice.text = text;
            notice
        };
        let notice = match done {
            snip::Done::Copied(true, wide, high) => said(t("Bilden är kopierad"), format!("{wide} × {high}")),
            snip::Done::Copied(..) => own(t("Det gick inte att kopiera")),
            // A click on the notice opens the file.
            snip::Done::Saved(Some(file)) => {
                let mut notice = said(t("Bilden är sparad"), file.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()));
                notice.target = file.to_string_lossy().into_owned();
                notice
            }
            snip::Done::Saved(None) => own(t("Det gick inte att spara bilden")),
            snip::Done::Colour(Some(hex)) => said(t("Färgen är kopierad"), hex),
            snip::Done::Colour(None) => own(t("Det gick inte att kopiera")),
            snip::Done::Text(Ok(Some(words))) => said(t("Texten är kopierad"), words.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect()),
            snip::Done::Text(Ok(None)) => own(t("Ingen text hittades i bilden")),
            snip::Done::Text(Err(())) => own(t("Windows kan inte läsa text på ditt språk")),
        };
        self.peek(Some(notice));
        After::Nothing
    }

    fn outside_done(&mut self) -> After {
        self.outside_busy = false;
        let report = self.outside.lock().unwrap().clone();
        // A minute older is only seen in the panel Notices, so nothing else is placed or painted again.
        if self.app.outside.as_ref().is_some_and(|before| *before != report && report.same_but_ages(before)) {
            self.app.outside = Some(report);
            self.stale(Kind::Notices);
            self.draw();
        } else if self.app.outside.as_ref() != Some(&report) {
            let news = self.app.outside.as_ref().and_then(|before| report.news(before)).cloned();
            // Someone who called has given up, or been answered.
            if self.app.peek.take_if(|p| p.notice.as_ref().is_some_and(|n| !n.target.is_empty() && calls::rings(&n.title, &n.text) && !report.notices.iter().any(|r| (&r.title, &r.text) == (&n.title, &n.text)))).is_some() {
                self.stale(Kind::Island);
                self.start_moving();
            }
            self.app.outside = Some(report);
            if let Some(notice) = news.filter(|_| !self.app.state.no_news && !self.quiet() && self.before_game.is_none()) {
                self.peek(Some(notice));
            }
            self.arrange();
            self.draw();
        }
        if !self.full_screen && let Some(before) = self.before_game.take() {
            self.tell_missed(&before);
        }
        After::Nothing
    }

    /// Nothing opens the island by itself while a game or a film covers the screen.
    fn quiet(&self) -> bool {
        self.full_screen && !self.app.state.no_quiet
    }

    /// What came while the island was quiet: the notification itself if it is one, and otherwise how many.
    fn tell_missed(&mut self, before: &settings::Report) {
        let Some(report) = self.app.outside.as_ref().filter(|_| !self.app.state.no_news) else { return };
        let missed = report.since(before);
        let notice = match missed[..] {
            [] => return,
            [only] => only.clone(),
            _ => {
                let mut apps: Vec<&str> = vec![];
                for notice in &missed {
                    if !notice.app.is_empty() && !apps.contains(&notice.app.as_str()) {
                        apps.push(&notice.app);
                    }
                }
                let mut notice = settings::Notice::own(t("Medan skärmen var full"), fill("{} nya notiser", missed.len()));
                (notice.text, notice.target) = (apps.join(", "), view::ALL_NOTICES.into());
                notice
            }
        };
        self.peek(Some(notice));
        self.draw();
    }

    /// Asks on a thread, one question at a time, answered by `take_sounds`. The panel shows what it had meanwhile.
    fn read_sounds(&mut self) {
        // One that takes too long is given up, and can only write to its own place. What Windows has not been told yet it cannot answer about.
        if self.asking_sounds.is_some_and(|(since, _)| since.elapsed() < Duration::from_secs(5)) || self.telling_sounds() {
            return;
        }
        self.ask_sounds(None);
    }

    /// Whether Windows is being told something about the sound.
    fn telling_sounds(&self) -> bool {
        let orders = self.sound_orders.lock().unwrap();
        orders.busy || !orders.waiting.is_empty()
    }

    /// Asks at once, after another loudspeaker has been chosen if there is one to choose.
    fn ask_sounds(&mut self, speaker: Option<String>) {
        if cfg!(test) {
            return; // a test must never touch the user's sound
        }
        self.asking_sounds = Some((Instant::now(), false));
        self.heard_sounds = Default::default();
        let (heard, window) = (self.heard_sounds.clone(), self.surfaces[0].window.0 as isize);
        // Only the sound panel itself shows which programs have a loudspeaker of their own.
        let known = (self.app.quick || self.app.page.is_some()).then(|| self.app.routes.clone());
        std::thread::spawn(move || {
            _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            if let Some(speaker) = speaker {
                _ = shell::use_speaker(&speaker);
            }
            let sounds = shell::sounds();
            sounds.iter().filter(|s| s.program.contains('\\')).for_each(|s| _ = sys::name_of(&s.program)); // read here, where nobody waits
            *heard.lock().unwrap() = Some((sounds, shell::speakers(), known.unwrap_or_else(shell::routes)));
            _ = unsafe { PostMessageW(Some(HWND(window as _)), SOUNDS_DONE, WPARAM(0), LPARAM(0)) };
        });
    }

    fn take_sounds(&mut self) {
        let Some((sounds, speakers, routes)) = self.heard_sounds.lock().unwrap().take() else { return };
        let changed_since = self.asking_sounds.take().is_some_and(|asked| asked.1);
        // A line that is held, or still on its way to Windows, is newer than the answer. The next second asks again.
        if changed_since || self.sliding.is_some() || self.telling_sounds() {
            return;
        }
        let rows = self.app.mixer.len();
        if self.app.set_sounds(&self.g, self.scale, sounds) {
            self.stale(Kind::Mixer);
        }
        if std::mem::replace(&mut self.app.routes, routes.clone()) != routes {
            self.stale(Kind::Mixer);
        }
        if std::mem::replace(&mut self.app.speakers, speakers.clone()) != speakers {
            self.stale(Kind::Mixer);
            self.arrange();
        }
        if self.app.mixer.len() != rows {
            self.arrange();
        }
        self.draw();
    }

    /// Hands the order to a thread of its own, which takes them in turn as fast as Windows does.
    fn order_sound(&mut self, order: SoundOrder) {
        // An answer that is on its way was asked for before this.
        if let Some(asked) = &mut self.asking_sounds {
            asked.1 = true;
        }
        let mut orders = self.sound_orders.lock().unwrap();
        add_order(&mut orders.waiting, order);
        if cfg!(test) || std::mem::replace(&mut orders.busy, true) {
            return; // a test must never touch the user's sound
        }
        let (orders, window) = (self.sound_orders.clone(), self.surfaces[0].window.0 as isize);
        std::thread::Builder::new().name("sound".into()).spawn(move || {
            _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            loop {
                let next = orders.lock().unwrap().next();
                let volume = match next {
                    None => return,
                    Some(SoundOrder::Set(sound)) => {
                        _ = shell::set_sound(&sound); // a program that just ended disappears at the next second
                        continue;
                    }
                    Some(SoundOrder::Route(program, device)) => {
                        _ = shell::route(&program, device.as_deref()); // the next look shows where it stands
                        continue;
                    }
                    Some(SoundOrder::Turn(by)) => shell::turn_volume(by),
                    Some(SoundOrder::Volume(percent)) => shell::set_volume(percent),
                    Some(SoundOrder::Mute(Some(silent))) => shell::set_mute(silent),
                    Some(SoundOrder::Mute(None)) => shell::turn_mute(),
                };
                if let Ok(volume) = volume {
                    orders.lock().unwrap().volume = Some(volume);
                    _ = unsafe { PostMessageW(Some(HWND(window as _)), VOLUME_DONE, WPARAM(0), LPARAM(0)) };
                }
            }
        }).unwrap();
    }

    fn change_sound(&mut self, program: &str, change: impl FnOnce(&mut shell::Sound)) {
        if let Some(channel) = self.app.mixer.iter_mut().find(|c| c.sound.program == program) {
            change(&mut channel.sound);
            let sound = channel.sound.clone();
            if sound.program == shell::MASTER {
                let percent = if sound.muted { 0 } else { (sound.level * 100.0).round() as u8 };
                let before = view::speaker_symbol(self.app.status.volume.replace(percent));
                self.volume_was_set();
                if view::speaker_symbol(Some(percent)) != before {
                    self.stale(Kind::Dock);
                }
            }
            self.order_sound(SoundOrder::Set(sound));
            self.stale(Kind::Mixer);
            self.draw();
        }
    }

    /// Asks in a thread of its own, because a screen takes its time.
    fn read_brightness(&mut self) {
        self.bright_request += 1;
        let request = self.bright_request;
        if cfg!(test) {
            return;
        }
        let window = self.surfaces[0].window.0 as isize;
        std::thread::spawn(move || {
            let level = bright::read();
            _ = unsafe { PostMessageW(Some(HWND(window as _)), BRIGHT_DONE, WPARAM(level.unwrap_or(0.0).to_bits() as usize), LPARAM((request << 1) | level.is_some() as isize)) };
        });
    }

    /// Shown at once. The screen gets the latest one as soon as it has taken the one before.
    fn set_brightness(&mut self, level: f32) {
        self.bright_request += 1;
        self.app.bright = Some(level);
        self.stale(Kind::Mixer);
        self.draw();
        if cfg!(test) {
            return;
        }
        let mut wanted = self.brightness.lock().unwrap();
        wanted.0 = Some(level);
        if !std::mem::replace(&mut wanted.1, true) {
            let brightness = self.brightness.clone();
            std::thread::spawn(move || loop {
                let next = {
                    let mut wanted = brightness.lock().unwrap();
                    wanted.1 = wanted.0.is_some();
                    wanted.0.take()
                };
                let Some(level) = next else { return };
                bright::write(level);
            });
        }
    }

    fn slide(&mut self, x: f32) {
        if let Some((program, slider)) = self.sliding.clone() {
            if program == SCREEN {
                return self.set_brightness(level_at(&slider, x));
            }
            if program == PULLED {
                return self.pull(level_at(&slider, x));
            }
            // Only shown until it is let go: a player that jumps at every movement stutters.
            if program == SONG {
                self.app.scrub = Some(level_at(&slider, x));
                self.stale(Kind::Island);
                self.stale(Kind::Music);
                return self.draw();
            }
            self.change_sound(&program, |sound| (sound.level, sound.muted) = (level_at(&slider, x), false));
        }
    }

    /// A line in the settings is dragged. The dock follows with the icons it has. New ones, the windows around it and the saving wait until
    /// it is let go, and so do the panels, because the line itself is on one of them.
    fn pull(&mut self, part: f32) {
        let Some((which, now, _)) = self.app.pulling else { return };
        let value = which.at(part);
        if value == now {
            return;
        }
        self.app.pulling = self.app.pulling.map(|p| (which, value, p.2));
        self.try_out(which, value);
        self.stale(Kind::Settings);
        self.draw();
    }

    fn try_out(&mut self, which: view::Slider, value: usize) {
        match which {
            view::Slider::Panels => {}
            view::Slider::Volume => {
                self.app.state.volume = value;
                self.tell_wallpaper();
            }
            view::Slider::Long => {
                self.app.state.long = value;
                self.arrange();
            }
            view::Slider::Dock => {
                let before = self.zoom(Kind::Dock);
                self.app.state.dock = value;
                self.app.room *= before / self.zoom(Kind::Dock);
                let (wide, high) = self.pixels(Kind::Dock);
                self.surface(Kind::Dock).at = (self.dock_left(wide), self.dock_top(high));
                self.stale(Kind::Dock);
            }
        }
    }

    // ---------- the cleaner ----------

    /// Looks at what there is, after the work if there is any. A quiet look is one that nobody has asked for.
    fn clean(&mut self, work: clean::Work, quiet: bool) {
        let owner = self.surface(Kind::Clean).window.0 as isize;
        let state = &self.app.state;
        let job = clean::Job { work, root: self.clean_root.clone(), before: state.before.keys().cloned().collect(), cleaned: state.cleaned.clone(), quiet, game: self.app.game, owner };
        if !quiet {
            self.app.clean.busy = true;
        }
        clean::start(self.surfaces[0].window, CLEAN_DONE, self.cleaned.clone(), job);
        if !quiet {
            self.stale(Kind::Clean);
            self.arrange();
            self.draw();
        }
    }

    pub(crate) fn show_cleaner(&mut self) -> After {
        let after = if self.surface(Kind::Clean).visible { After::Focus(self.surface(Kind::Clean).window) } else { self.toggle(Kind::Clean) };
        self.app.clean.back = std::mem::take(&mut self.came_back);
        self.stale(Kind::Clean);
        self.draw();
        after
    }

    fn clean_done(&mut self) -> After {
        let reports = std::mem::take(&mut *self.cleaned.lock().unwrap());
        reports.into_iter().for_each(|report| self.take_report(report));
        After::Nothing
    }

    fn take_report(&mut self, report: clean::Report) {
        if report.asking {
            self.app.clean.asking = true;
            self.stale(Kind::Clean);
            return self.draw();
        }
        // Not over somebody who is reading the list or the question.
        if report.quiet && (self.surface(Kind::Clean).visible || self.question.is_some() || self.app.clean.busy) {
            return;
        }
        let state = &mut self.app.state;
        report.strike.iter().for_each(|key| _ = state.cleaned.remove(key));
        let mut back = vec![];
        if report.quiet {
            let before = state.before.keys().cloned().collect();
            back = clean::returned(&report.rows, &before, &state.cleaned, &state.told);
            state.told.extend(back.iter().map(|b| b.0.clone()));
        }
        clean::settle(&report.rows, report.starts.as_ref(), &mut state.cleaned, &mut state.told);
        self.save_now();
        if !report.quiet {
            let (tab, back) = (self.app.clean.tab, if report.message.is_empty() { std::mem::take(&mut self.app.clean.back) } else { vec![] });
            self.app.clean = view::Clean { rows: report.rows, message: report.message, tab, back, ..Default::default() };
            self.stale(Kind::Clean);
            self.arrange();
            self.draw();
        } else if !back.is_empty() {
            let mut notice = settings::Notice::own(t("Rensa Windows"), if back.len() == 1 { t("1 sak som du rensade är tillbaka").into() } else { fill("{} saker som du rensade är tillbaka", back.len()) });
            notice.target = view::CLEAN_BACK.into();
            self.came_back = back.into_iter().map(|b| b.1).collect();
            self.peek(Some(notice));
        }
    }

    /// The first look comes a while after the start, and then a few times a day, but only when there is something to look for.
    fn look_for_returns(&mut self) {
        if Instant::now() < self.look_again || self.full_screen || self.app.game || self.app.clean.busy {
            return;
        }
        self.look_again = Instant::now() + Duration::from_secs(6 * 60 * 60);
        let state = &self.app.state;
        if !state.cleaned.is_empty() || state.before.keys().any(|id| id != "dark") {
            self.clean(Default::default(), true);
        }
    }

    /// The last run's words and what came back have been read.
    fn clean_touched(&mut self) {
        self.app.clean.message.clear();
        self.app.clean.back.clear();
    }

    /// Saves at once. False if the file could not be written.
    fn save_now(&mut self) -> bool {
        self.unsaved = true;
        self.save();
        self.saved()
    }

    /// Nothing is removed without a yes, and the keyboard stands on the no.
    fn confirm_clean(&mut self) -> After {
        let clean = &self.app.clean;
        let rows: Vec<clean::Row> = clean.ticked.iter().filter_map(|&i| clean.rows.get(i).cloned()).collect();
        if rows.is_empty() || clean.busy {
            return After::Nothing;
        }
        let (title, text) = clean::question(&rows);
        self.ask(title, text, t("Rensa valda"), Some(Question::Clean(rows)))
    }

    /// What was there before is written down and saved, and only then changed.
    fn clean_rows(&mut self, rows: Vec<clean::Row>) {
        let root = self.clean_root.clone();
        let (mut work, mut noted) = (clean::Work::default(), vec![]);
        for row in &rows {
            let state = &mut self.app.state;
            state.told.remove(&row.key);
            state.told.remove(&clean::fetched(&row.key));
            match row.what {
                clean::What::App(_) | clean::What::Start(_) | clean::What::Sleep => {
                    if state.cleaned.insert(row.key.clone()) {
                        work.noted.push(row.key.clone());
                    }
                }
                clean::What::Fix => {
                    let tweak = &logic::TWEAKS[row.order];
                    // The first values are never written over. Only the newer one for offers is added, when Windows has got it since.
                    if !settings::is_on(&root, tweak) && let Ok(values) = settings::values(&root, tweak) {
                        let old = state.before.get(tweak.id).cloned();
                        let mut saved = old.clone().unwrap_or_else(|| values.clone());
                        if tweak.id == "offers" && saved[1].is_none() {
                            saved[1] = values[1];
                        }
                        if old.as_ref() != Some(&saved) {
                            state.before.insert(tweak.id.into(), saved);
                            noted.push((tweak.id, old));
                        }
                    }
                }
                _ => {}
            }
        }
        if !self.save_now() {
            work.noted.iter().for_each(|key| _ = self.app.state.cleaned.remove(key));
            noted.into_iter().for_each(|(id, old)| self.forget_noted(id, old));
            self.app.clean.message = fill("Glimt kan inte spara i {}.", self.folder.display());
            self.stale(Kind::Clean);
            return self.draw();
        }
        for row in rows {
            match &row.what {
                clean::What::App(_) => work.apps.push(row),
                clean::What::Junk => work.junk.push(row.order),
                clean::What::Sleep => work.sleep = Some(false),
                clean::What::Fix => {
                    let tweak = &logic::TWEAKS[row.order];
                    if settings::is_on(&root, tweak) || settings::turn_on(&root, tweak).is_ok() {
                        (work.done, work.switched) = (work.done + 1, true);
                    } else {
                        work.refused.push(row.name.clone());
                        if let Some((id, old)) = noted.iter().find(|n| n.0 == tweak.id) {
                            self.forget_noted(id, old.clone());
                        }
                    }
                }
                clean::What::Start(name) => {
                    if settings::set_autostart(&root, name, false).is_ok() {
                        work.done += 1;
                    } else {
                        work.refused.push(row.name.clone());
                        self.app.state.cleaned.remove(&row.key);
                    }
                }
                clean::What::Gone | clean::What::Link => {}
            }
        }
        self.save_now();
        self.app.clean.ticked.clear();
        self.clean_touched();
        self.clean(work, false);
    }

    /// The saved values as they were before a change that did not happen.
    fn forget_noted(&mut self, id: &str, old: Option<Vec<Option<u32>>>) {
        match old {
            Some(old) => _ = self.app.state.before.insert(id.into(), old),
            None => _ = self.app.state.before.remove(id),
        }
    }

    /// Windows would not let go of what was to be put back.
    fn refused_back(&mut self, name: &str) -> After {
        self.app.clean.message = fill("Windows vägrade: {}", name);
        self.stale(Kind::Clean);
        self.draw();
        After::Nothing
    }

    /// Ångra or Hämta on one row.
    fn put_back(&mut self, i: usize) -> After {
        let Some(row) = self.app.clean.rows.get(i).filter(|r| r.done && r.ours && !self.app.clean.busy).cloned() else { return After::Nothing };
        let root = self.clean_root.clone();
        let state = &mut self.app.state;
        match &row.what {
            // It stays in the list until a look has seen it installed again, and that is then no news.
            clean::What::Gone => {
                if row.store().is_empty() {
                    return After::Nothing;
                }
                state.told.insert(clean::fetched(&row.key));
                self.save_now();
                return After::Launch(logic::store_page(row.store()));
            }
            clean::What::Sleep => {
                self.clean(clean::Work { sleep: Some(true), ..Default::default() }, false);
                return After::Nothing;
            }
            clean::What::Fix => {
                let tweak = &logic::TWEAKS[row.order];
                let Some(values) = state.before.get(tweak.id) else { return After::Nothing };
                if settings::turn_off(&root, tweak, Some(values)).is_err() {
                    return self.refused_back(&row.name);
                }
                state.before.remove(tweak.id);
            }
            clean::What::Start(name) => {
                if settings::set_autostart(&root, name, true).is_err() {
                    return self.refused_back(&row.name);
                }
                state.cleaned.remove(&row.key);
            }
            _ => return After::Nothing,
        }
        state.told.remove(&row.key);
        let saved = self.save_now();
        // The places stay as they are, so only this row is told apart.
        let changed = &mut self.app.clean.rows[i];
        changed.ours = false;
        changed.done = changed.what == clean::What::Fix && settings::is_on(&root, &logic::TWEAKS[row.order]);
        self.app.scroll_clean(0);
        self.clean_touched();
        if !saved {
            self.app.clean.message = fill("Glimt kan inte spara i {}.", self.folder.display());
        }
        self.stale(Kind::Clean);
        self.draw();
        After::Nothing
    }

    /// Whether the list shows hibernation as turned off by Glimt, with the file still missing.
    fn slept_by_glimt(&self) -> bool {
        self.app.clean.rows.iter().any(|r| r.what == clean::What::Sleep && r.done && r.ours)
    }

    fn confirm_clean_back(&mut self) -> After {
        let count = self.app.clean.rows.iter().filter(|r| r.done && r.ours && r.what != clean::What::Gone).count();
        let mut text = if count == 1 {
            t("1 inställning eller program som startar blir som förut. Appar hämtar du en i taget, de som går att hämta. Raderade filer kommer inte tillbaka.").to_string()
        } else {
            fill("{} inställningar och program som startar blir som de var. Appar hämtar du en i taget, de som går att hämta. Raderade filer kommer inte tillbaka.", count)
        };
        // It is asked for nothing that has not been said first.
        if self.slept_by_glimt() {
            text = format!("{text}\n\n{}", t("Windows frågar efter administratör för vilolägesfilen. Säger du nej görs allt annat ändå."));
        }
        self.ask(t("Sätta tillbaka allt?").into(), text, t("Sätt tillbaka"), Some(Question::CleanBack))
    }

    /// Everything that can be put back at once. The dark look has its own switch and is left as it is.
    fn clean_back(&mut self) {
        let root = self.clean_root.clone();
        let sleep = self.slept_by_glimt();
        let state = &mut self.app.state;
        let dark = state.before.remove("dark");
        let result = settings::put_back(&root, &mut state.before, &mut state.cleaned);
        if let Some(dark) = dark {
            state.before.insert("dark".into(), dark);
        }
        state.told.retain(|key| key.starts_with("get ")); // what was fetched again is still on its way
        self.save_now();
        self.clean_touched();
        let refused = result.err().map(|e| e.message().trim_end_matches('.').to_string()).into_iter().collect();
        self.clean(clean::Work { sleep: sleep.then_some(true), refused, ..Default::default() }, false);
    }

    // ---------- AI at work ----------

    fn work_changed(&mut self) -> After {
        let before = self.app.working().filter(|w| w.1);
        self.app.work = *self.work.lock().unwrap();
        match (before, self.app.working().is_some_and(|w| w.1)) {
            (None, true) => (self.app.work_since, self.app.work_done) = (Some(Instant::now()), None),
            (Some((name, _)), false) => (self.app.work_since, self.app.work_done) = (None, (!self.app.state.no_work).then(|| (name, Instant::now()))),
            _ => {}
        }
        self.load_work_icons();
        self.stale(Kind::Island);
        self.stale(Kind::Buddy);
        self.update_beat();
        self.update_dance();
        self.start_moving();
        self.draw();
        After::Nothing
    }

    /// The icons come from the programs themselves, if they are installed.
    fn load_work_icons(&mut self) {
        let Some((name, _)) = self.app.working() else { return };
        let place = (name == "Codex") as usize;
        if self.app.work_icons[place].get().flatten().is_none() {
            let target = self.programs.lock().unwrap().iter().find(|p| p.name.eq_ignore_ascii_case(name)).map(|p| p.target.clone());
            self.app.work_icons[place] = target.map_or(None.into(), |t| self.app.cached_icon(&self.g, &t, (18.0 * self.scale).round(), false));
            self.stale(Kind::Island);
        }
    }

    /// Whether a window in front lies over the main screen. With nothing in front the desktop may well be seen.
    fn hidden_behind(&self) -> bool {
        let front = front_window();
        !front.is_invalid() && wallpaper::covered_by(front)
    }

    /// Whether that window lies over this widget. One on another screen than the main one is never behind it.
    fn behind(&mut self, kind: Kind) -> bool {
        self.hidden_behind() && {
            let (at, size) = (self.surface(kind).at, self.pixels(kind));
            (0..self.screen.0).contains(&(at.0 + size.0 / 2)) && (0..self.screen.1).contains(&(at.1 + size.1 / 2))
        }
    }

    /// What moves to the sound and can be seen: the widget, and the clock with a line of its own.
    fn waves(&mut self) -> impl Iterator<Item = Kind> + use<> {
        let shown = [self.surface(Kind::Wave).visible, self.surface(Kind::Clock).visible && self.app.state.clock == view::SOUND_CLOCK];
        [Kind::Wave, Kind::Clock].into_iter().zip(shown).filter_map(|(kind, shown)| shown.then_some(kind))
    }

    /// How loud the speaker is right now.
    fn peak(&mut self) -> f32 {
        if self.meter.is_none() {
            self.meter = shell::meter();
        }
        let level = self.meter.as_ref().map(|m| unsafe { m.GetPeakValue() });
        match level {
            Some(Err(_)) => self.meter = None, // another speaker, found again next second
            // One that is no longer the chosen output gives no error, only silence. Never None here: a wave that runs reads it too.
            Some(Ok(silent)) if silent == 0.0 && self.app.now.wSecond % 5 == 0 => self.meter = shell::meter(),
            _ => {}
        }
        level.and_then(|l| l.ok()).unwrap_or(0.0)
    }

    /// Starts the hills when something plays and they can be seen. They end by themselves after a silence.
    fn update_hills(&mut self) {
        let surface = self.surface(Kind::Hills);
        let (wanted, window) = (surface.wanted, surface.window);
        let seen = !wallpaper::DARK.load(Ordering::Relaxed) && !wallpaper::covered() && unsafe { GetSystemMetrics(SM_REMOTESESSION) } == 0;
        let shown = wanted && !cfg!(test) && self.animated() && seen;
        let size = self.pixels(Kind::Hills);
        // Not where the surface is, which `arrange` may not have said yet when the widget is turned on. Windows' own taskbar would hide their feet.
        let floor = if self.replaces_taskbar() { self.screen.1 } else { sys::work_area().bottom };
        let place = ((0, floor - size.1), size, self.scale);
        if let Some(hills) = &self.hills {
            if !shown || hills.place != place { hills.stop() } else { hills.set_light(self.g.light) }
            if hills.ended() {
                self.hills = None;
            }
        }
        if self.hills.is_none() && shown && self.peak() > 0.001 {
            self.hills = Some(hills::Hills::start(window, place, self.g.light));
        }
    }

    /// Starts the wave when something plays and the wave can be seen.
    fn update_wave(&mut self) {
        let shown = !self.full_screen && self.animated() && self.waves().any(|kind| !self.behind(kind));
        if shown && !self.waving && !cfg!(test) {
            if self.peak() > 0.001 {
                (self.waving, self.quiet) = (true, 0);
                unsafe { SetTimer(Some(self.surfaces[0].window), WAVE, view::WAVE_STEP, None) };
            }
        } else if !shown && self.waving {
            self.stop_wave();
        }
    }

    fn stop_wave(&mut self) {
        self.waving = false;
        _ = unsafe { KillTimer(Some(self.surfaces[0].window), WAVE) };
        self.app.wave.clear();
        self.waves().for_each(|kind| self.stale(kind));
        self.draw();
    }

    fn wave_step(&mut self) -> After {
        let level = self.meter.as_ref().and_then(|m| unsafe { m.GetPeakValue() }.ok()).unwrap_or(0.0);
        self.quiet = if level > 0.001 { 0 } else { self.quiet + 1 };
        if self.quiet > 50 || self.waves().next().is_none() {
            self.stop_wave(); // two seconds of silence
            return After::Nothing;
        }
        self.app.wave.push_back(level);
        if self.app.wave.len() > 2 * view::WAVE {
            self.app.wave.pop_front();
        }
        self.waves().for_each(|kind| self.stale(kind));
        self.draw();
        After::Nothing
    }

    /// Icons that are not loaded yet, once each.
    fn load_small_icons(&mut self, paths: Vec<String>) {
        let size = (18.0 * self.scale).round();
        for path in paths.into_iter().filter(|p| !p.is_empty()) {
            if !self.app.small_icons.contains_key(&path) {
                self.app.late_icon(&self.g, view::Late::Small, &path, size);
                self.app.small_icons.insert(path, None);
            }
        }
    }

    /// Looks at what the programs take, away from the window so that nothing waits for it.
    fn measure_hogs(&mut self) {
        if !self.surface(Kind::Hogs).visible || self.measuring.swap(true, Ordering::AcqRel) {
            return;
        }
        let (hogs, measuring, window) = (self.hogs.clone(), self.measuring.clone(), self.surfaces[0].window.0 as isize);
        std::thread::spawn(move || {
            let mut shared = hogs.lock().unwrap();
            let seconds = shared.1.elapsed().as_secs_f32().max(0.5);
            let found = shell::hogs(&mut shared.0, seconds);
            shared.2 = Some(found); // the processor of the first look is 0, there is nothing to compare with
            shared.1 = Instant::now();
            drop(shared);
            measuring.store(false, Ordering::Release);
            _ = unsafe { PostMessageW(Some(HWND(window as _)), HOGS_DONE, WPARAM(0), LPARAM(0)) };
        });
    }

    /// Counts down the timer of the island, and says when it is over.
    fn tick_timer(&mut self) {
        let Some((until, work, pause, minutes)) = self.app.timer.as_ref().map(|t| (t.until, t.work, t.pause, t.total.as_secs() / 60)) else { return };
        self.stale(Kind::Island);
        if until > Instant::now() {
            return;
        }
        let (title, text) = if work {
            (t("Dags för paus"), t("Fem minuter, sedan säger jag till").to_string())
        } else if pause {
            (t("Pausen är slut"), t("Dags att köra igen").to_string())
        } else {
            (t("Tiden är ute"), fill("Timer {} min", &minutes.to_string()))
        };
        self.stale(Kind::Toolbox); // its page would stand still on the last seconds
        self.app.timer = work.then(|| view::Timer { until: Instant::now() + Duration::from_secs(5 * 60), total: Duration::from_secs(5 * 60), work: false, pause: true });
        beep(MB_ICONASTERISK);
        let mut notice = settings::Notice::own(t("Timer"), title.into());
        notice.text = text;
        self.peek(Some(notice));
    }

    /// The friend dances only while it can be seen and someone works.
    fn update_dance(&mut self) {
        self.keep_friend_safe();
        let awake = self.app.tossed.is_some() || matches!(self.app.pointer, Some((Kind::Buddy, ..))) || self.app.poked.is_some_and(|at| at.elapsed().as_secs_f32() < view::POKE);
        // In the dock it rests while the dock is away. A dock that is on top of all has no window over it.
        let perch = self.app.state.perch;
        let there = !perch || self.surface(Kind::Buddy).wanted;
        let covered = !(perch && self.replaces_taskbar()) && self.behind(Kind::Buddy);
        let wanted = self.surface(Kind::Buddy).visible && there && self.animated() && (awake || self.app.working().is_some_and(|w| w.1) && !self.full_screen && !covered);
        if wanted != self.dancing {
            self.dancing = wanted;
            self.stale(Kind::Buddy);
            self.draw();
            let window = Some(self.surfaces[0].window);
            unsafe { if wanted { SetTimer(window, DANCE, view::DANCE_STEP, None); } else { _ = KillTimer(window, DANCE); } }
        }
    }

    /// Shows the call that the user is in, and what it became when it ends.
    fn look_for_calls(&mut self) {
        let Some(heard) = self.heard.lock().unwrap().clone() else { return };
        let before = self.calls.now.clone();
        let items = &self.app.items;
        self.calls.step(&heard, Instant::now(), &|program| items.iter().filter(|i| i.program.eq_ignore_ascii_case(program)).flat_map(|i| &i.windows).map(|w| media::title_of(*w)).collect());
        calls::CALLING.store(self.calls.now.is_some(), Ordering::Relaxed);
        self.mic_dot(&heard);
        self.watch_mics(&heard);
        let Some(call) = self.calls.now.clone() else {
            // An "off" from the button of a call ends with the call.
            if self.calls.none() && !self.hush.stays && !self.hush.noted.is_empty() {
                self.mic_switch(false, true);
            }
            self.ears.clear();
            if self.app.talk.take().is_some() {
                self.stale(Kind::Island);
                self.start_moving();
                self.update_beat();
                if let Some(call) = before.filter(|_| !self.app.state.no_news && !self.quiet()) {
                    let mut notice = settings::Notice::own(&call.name, t("Samtalet är slut").into());
                    notice.text = calls::length(call.since);
                    self.peek(Some(notice));
                }
            }
            return;
        };
        // While the program itself has let go of the microphone it is as it was.
        let known = heard.muted.iter().find(|m| m.0 == call.device).filter(|_| heard.told >= self.mic_told);
        let muted = known.map_or_else(|| self.app.talk.as_ref().map_or(self.app.mic_off, |t| t.muted), |m| m.1);
        if self.app.talk.as_ref().is_none_or(|t| t.call.device != call.device) {
            self.ears = calls::meter(&call.device).into_iter().chain(shell::meter()).collect();
        }
        match &mut self.app.talk {
            Some(talk) => {
                (talk.call, talk.muted) = (call, muted);
                if talk.until <= Instant::now() && self.app.open > 0.0 {
                    self.start_moving(); // it has shown itself long enough
                }
            }
            None => {
                let until = Instant::now() + Duration::from_secs(if self.quiet() { 0 } else { 4 });
                let icon = self.app.cached_icon(&self.g, &call.program, (52.0 * self.scale).round(), false);
                mark();
                // Whoever called has been answered.
                self.app.peek.take_if(|p| p.notice.as_ref().is_some_and(|n| calls::rings(&n.title, &n.text)));
                self.app.talk = Some(view::Talk { call, icon, muted, level: 0.0, until });
                self.start_moving();
                self.update_beat();
            }
        }
        self.stale(Kind::Island);
    }

    /// The dot in the island for a program that uses the microphone and is no call.
    fn mic_dot(&mut self, heard: &calls::Heard) {
        let now = Instant::now();
        let own = std::env::current_exe().unwrap_or_default();
        self.recorders.step(heard, now, &own.to_string_lossy(), &std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()), &sys::display_name);
        let told = |since: Instant| now - since < Duration::from_secs(4);
        let dot = self.recorders.shown(now).filter(|_| !self.app.state.no_news && !self.full_screen).map(|(name, since)| (name.to_string(), told(since)));
        if dot != self.app.mic {
            self.app.mic = dot;
            self.stale(Kind::Island);
            self.start_moving();
        }
    }

    /// Follows the microphones: what Windows says is what shows, and what Glimt keeps off stays off.
    fn watch_mics(&mut self, heard: &calls::Heard) {
        if heard.told < self.mic_told {
            return;
        }
        let before = std::mem::replace(&mut self.mics, heard.muted.clone());
        let has = !heard.muted.is_empty();
        if std::mem::replace(&mut self.app.has_mic, has) != has {
            self.stale(Kind::Mixer);
            self.arrange();
        }
        // One that was away when Glimt let go is turned on when it comes. It stays noted until it is seen on.
        let waiting = self.hush.wake.len();
        self.hush.wake.retain(|id| !heard.muted.contains(&(id.clone(), false)));
        if self.hush.wake.len() != waiting {
            _ = self.hush.write(&self.folder);
        }
        // shortcut: asked once each time it comes; one whose "on" fails stays off until it comes again. Ask again if that is ever met.
        let back = heard.muted.iter().filter(|m| m.1 && self.hush.wake.contains(&m.0) && !before.iter().any(|b| b.0 == m.0)).map(|m| m.0.clone()).collect();
        self.order_mics(back, false);
        let asked = std::mem::take(&mut self.mic_asked);
        if !self.hush.noted.is_empty() && (self.hush.stays || !self.calls.none()) {
            // One that refuses is heard all the same. Right after the press that is said, and nothing is left off; later it is asked again and again.
            let failed = asked && !heard.refused.is_empty();
            match calls::keep_off(&before, &heard.muted, &heard.refused).filter(|_| !failed) {
                None => {
                    // Turned on somewhere else: the others that Glimt turned off go on with it.
                    let mut ids = self.hush.let_go(&heard.muted);
                    ids.retain(|id| heard.muted.contains(&(id.clone(), true)));
                    _ = self.hush.write(&self.folder);
                    self.order_mics(ids, false);
                }
                Some(on) if !on.is_empty() => {
                    let new: Vec<_> = on.iter().filter(|id| !self.hush.noted.contains(id)).cloned().collect();
                    if !new.is_empty() {
                        self.hush.noted.extend(new);
                        _ = self.hush.write(&self.folder);
                        self.flush_hush();
                    }
                    self.order_mics(on, true);
                    if !heard.refused.is_empty() {
                        self.set_mic_off(false);
                    }
                    return;
                }
                Some(_) => {}
            }
            if failed {
                if let Some(talk) = &mut self.app.talk {
                    talk.muted = false;
                }
                self.set_mic_off(false);
                self.mic_said(t("Mikrofonen gick inte att stänga av"));
                return;
            }
        }
        self.set_mic_off(calls::all_off(&self.mics));
    }

    /// Shows that the microphones are off or on, and says so in the island when that is news.
    fn set_mic_off(&mut self, off: bool) {
        if std::mem::replace(&mut self.app.mic_off, off) == off {
            return;
        }
        // A call has the sign of its own, and a microphone that is just gone is not on.
        if (off || self.app.has_mic) && self.app.talk.is_none() && !self.app.state.no_news && !self.quiet() {
            self.mic_said(if off { t("Mikrofonen är av") } else { t("Mikrofonen är på") });
        }
        self.stale(Kind::Island);
        self.stale(Kind::Mixer);
        self.start_moving();
        self.draw();
    }

    fn mic_said(&mut self, words: &str) {
        self.peek(Some(settings::Notice::own(t("Mikrofon"), words.into())));
        self.stale(Kind::Island);
        self.start_moving();
        self.draw();
    }

    /// The thread that listens is told, and what it last heard says so at once.
    fn order_mics(&mut self, ids: Vec<String>, muted: bool) {
        if ids.is_empty() {
            return;
        }
        let change = |mics: &mut calls::Mics| mics.iter_mut().filter(|m| ids.contains(&m.0)).for_each(|m| m.1 = muted);
        change(&mut self.mics);
        if let Some(heard) = self.heard.lock().unwrap().as_mut() {
            change(&mut heard.muted);
        }
        self.mic_told += 1;
        _ = self.mic_orders.send((ids, muted));
    }

    /// The note lies on the disk in a moment. A power cut could else leave an empty one, and microphones that are off with nothing to say so.
    fn flush_hush(&self) {
        let file = calls::note_file(&self.folder);
        _ = self.disk.send(Box::new(move || if let Ok(note) = std::fs::File::options().write(true).open(file) {
            _ = note.sync_all();
        }));
    }

    /// Turns every microphone off or on, for all programs: only a program itself could do it for its call alone. `for_call`: an "off"
    /// that ends with the call, or the "on" that ends it.
    fn mic_switch(&mut self, off: bool, for_call: bool) {
        let Some(heard) = self.heard.lock().unwrap().clone() else { return };
        let mut still_off = off;
        if off {
            calls::LEAVING.store(false, Ordering::Relaxed); // nothing ended after all
            let ids = calls::to_hush(&heard.muted);
            if heard.muted.is_empty() {
                return self.mic_said(t("Ingen mikrofon hittades"));
            }
            // What Glimt has turned off before stays noted, and an "off" by hand stays one.
            let mut hush = self.hush.clone();
            hush.stays = !for_call || hush.stays && !hush.noted.is_empty();
            for id in hush.wake.drain(..).chain(ids.iter().cloned()) {
                if !hush.noted.contains(&id) {
                    hush.noted.push(id);
                }
            }
            if !hush.noted.is_empty() && hush != self.hush {
                if hush.write(&self.folder).is_err() {
                    return self.mic_said(t("Mikrofonen gick inte att stänga av")); // it could stay off after a crash
                }
                (self.hush, self.mic_asked) = (hush, true);
                self.flush_hush();
                self.order_mics(ids, true);
            }
        } else {
            let ours = !self.hush.noted.is_empty();
            let mut ids = self.hush.let_go(&heard.muted);
            // None of Glimt's own is there. A press must still give a microphone, but the end of a call turns on no other.
            if ids.is_empty() && (!ours || !for_call && calls::all_off(&heard.muted)) {
                ids = calls::usual_off(&heard.muted, &heard.usual);
            }
            // The one of a call that was turned off somewhere else.
            if let Some(talk) = self.app.talk.as_ref().filter(|talk| !ours && !ids.contains(&talk.call.device)) {
                ids.push(talk.call.device.clone());
            }
            _ = self.hush.write(&self.folder);
            // Where nothing is there to turn on, they are still off.
            still_off = ids.is_empty() && calls::all_off(&heard.muted);
            self.order_mics(ids, false);
        }
        if let Some(talk) = &mut self.app.talk {
            talk.muted = off;
        }
        self.set_mic_off(still_off);
        self.stale(Kind::Island);
        self.draw();
    }

    /// Glimt ends: what it turned off is on again, because nothing would say that it is off. Not at an update, where the new one takes over.
    fn leave_mic(&mut self, renewed: bool) {
        if renewed || self.hush == Default::default() {
            return;
        }
        calls::LEAVING.store(true, Ordering::Relaxed);
        self.hush.leave(&self.folder);
    }

    /// Keeps the computer and screen awake: None lets them rest, 0 goes on until told otherwise, and any other number is so many minutes.
    fn keep_awake(&mut self, minutes: Option<u16>) {
        self.awake_seen = sys::seconds();
        self.app.awake = minutes.map(|minutes| match minutes {
            0 => (None, String::new()),
            _ => {
                let end = (self.app.now.wHour * 60 + self.app.now.wMinute + minutes) % 1440;
                (Some(self.awake_seen + minutes as u64 * 60), format!("{:02}:{:02}", end / 60, end % 60))
            }
        });
        sys::keep_awake(minutes.is_some());
        if let Some((until, clock)) = &self.app.awake && !self.app.state.no_news {
            let mut notice = settings::Notice::own(t("Håll vaken"), t("Datorn och skärmen hålls vakna").into());
            if until.is_some() {
                notice.text = fill("till {}", clock);
            }
            self.peek(Some(notice));
        }
        self.stale(Kind::Island);
        self.stale(Kind::Mixer);
        self.start_moving();
        self.draw();
    }

    /// What a Glimt that is started in the place of this one has to know: a computer that is kept awake must not go to sleep in the
    /// middle of its work, a timer goes on, and a still piece on top has its picture nowhere else.
    fn carried(&self, now: u64) -> Vec<String> {
        let awake = self.app.awake.as_ref().map(|(until, _)| format!("--awake={}", until.map_or(0, |until| until.saturating_sub(now).div_ceil(60).max(1))));
        let timer = self.app.timer.as_ref().map(|t| format!("--timer={},{},{},{}", t.until.saturating_duration_since(Instant::now()).as_secs(), t.total.as_secs(), t.work, t.pause));
        awake.into_iter().chain(timer).chain(pin::leave_stills(&self.folder)).collect()
    }

    fn take_over(&mut self, arguments: &[String]) {
        for (picture, at) in pin::take_stills(&self.folder, arguments) {
            pin::open_still(picture, at, true);
        }
        for argument in arguments {
            if let Some(minutes) = argument.strip_prefix("--awake=").and_then(|minutes| minutes.parse().ok()) {
                self.keep_awake(Some(minutes));
            }
            if let Some((left, total, work, pause)) = argument.strip_prefix("--timer=").and_then(|timer| {
                let mut parts = timer.split(',');
                Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
            }) {
                self.app.timer = Some(view::Timer { until: Instant::now() + Duration::from_secs(left), total: Duration::from_secs(total), work, pause });
            }
        }
    }

    /// Lets the computer rest when the time is up, and when it has slept: whoever pressed Sleep wanted it to.
    fn tick_awake(&mut self, now: u64) {
        let Some((until, _)) = self.app.awake else { return };
        let slept = now > std::mem::replace(&mut self.awake_seen, now) + 30;
        if slept || until.is_some_and(|until| now >= until) {
            self.keep_awake(None);
            if !slept && !self.app.state.no_news {
                self.peek(Some(settings::Notice::own(t("Håll vaken"), t("Tiden är ute").into())));
                self.stale(Kind::Island);
                self.start_moving();
                self.draw();
            }
        }
    }

    fn update_beat(&mut self) {
        // Nothing blinks over a game, which needs the computer for itself.
        let wanted = (self.app.working().is_some_and(|w| w.1) || self.app.talk.is_some()) && !self.full_screen && self.animated() && self.surface(Kind::Island).shown;
        if wanted != self.beating {
            self.beating = wanted;
            let window = Some(self.surfaces[0].window);
            unsafe { if wanted { SetTimer(window, BEAT, 220, None); } else { _ = KillTimer(window, BEAT); } }
        }
    }

    fn blink(&mut self) -> After {
        let tools = self.surface(Kind::Toolbox).visible && self.app.tool_words().is_some();
        if self.surface(Kind::Search).visible || tools {
            self.app.caret ^= true;
            self.stale(if tools { Kind::Toolbox } else { Kind::Search });
            self.draw();
        } else {
            _ = unsafe { KillTimer(Some(self.surfaces[0].window), CARET) };
        }
        After::Nothing
    }

    fn beat(&mut self) -> After {
        self.app.beat = (self.app.beat + 1) % 4;
        if let Some(talk) = &mut self.app.talk {
            talk.level = self.ears.iter().skip(talk.muted as usize).filter_map(|ear| unsafe { ear.GetPeakValue() }.ok()).fold(0.0, f32::max);
        }
        self.stale(Kind::Island);
        self.draw();
        After::Nothing
    }

    // ---------- settings ----------

    fn read_tweaks(&mut self) {
        self.app.tweaks = std::array::from_fn(|i| settings::is_on(settings::REAL, &logic::TWEAKS[i]));
        self.app.lock_back = self.folder.join(settings::LOCK_BEFORE).exists();
        self.app.lock_note = "";
        self.app.own_lock = settings::own_lock(&self.folder);
        self.app.opens_text = settings::opens_text();
        self.app.starts = settings::starts();
        if self.app.stills.is_empty() {
            self.load_pictures();
            let app = &mut self.app;
            app.gallery = (app.state.wallpaper.is_empty() && app.still_now.is_none() && app.picture_now.is_some()) as usize;
            // The page about what is new shows none of these, and they take a moment and some memory.
            if app.news.is_none() {
                app.load_stills(&self.g);
                app.load_scenes(&self.g);
            }
            app.show_chosen();
        }
    }

    fn load_pictures(&mut self) {
        let files = pictures::list(&self.folder);
        self.app.picture_now = pictures::now(&files);
        self.app.still_now = pictures::still_now(&self.folder);
        self.app.picture_before = pictures::can_go_back(&self.folder).then(|| self.g.bitmap(&pictures::small_before(&self.g, &self.folder)?).ok());
        self.app.pictures = files.iter().map(|file| (if film::is_film(file) { file.file_name() } else { file.file_stem() }.unwrap_or_default().to_string_lossy().into_owned(), pictures::small(&self.g, file).and_then(|p| self.g.bitmap(&p)).ok())).collect();
        self.picture_files = files;
        self.app.scroll_page(0); // there may be fewer now
    }

    fn work_with_pictures(&mut self, job: pictures::Job) -> After {
        self.app.picture_note = t("Arbetar…").into();
        pictures::start(self.surfaces[0].window, PICTURES_DONE, self.folder.clone(), job);
        self.stale(Kind::Settings);
        self.draw();
        After::Nothing
    }

    fn pictures_done(&mut self, failed: usize, shown: bool) -> After {
        let dressed = std::mem::take(&mut self.dressing);
        // The picture takes the place of the live wallpaper.
        if shown {
            self.app.state.wallpaper.clear();
            self.update_wallpaper();
            if self.app.state.match_style && !dressed {
                self.wear_suiting(self.g.picture_from_file(&sys::wallpaper_path(), 48, 27).ok()); // a still, or one of the user's own
            }
            self.unsaved = true;
            self.save();
        }
        self.app.picture_note = if failed > 0 { fill("Windows kunde inte använda {} av filerna", &failed.to_string()) } else { String::new() };
        if self.surface(Kind::Settings).visible {
            self.load_pictures();
        }
        self.fill_widgets();
        self.rearrange = true; // the glass shows the new wallpaper
        self.stale(Kind::Settings);
        self.draw();
        After::Nothing
    }

    /// The name has been written. Without one the desktop gets a name of its own.
    fn named(&mut self) {
        let Some((i, _)) = self.app.naming.take() else { return };
        if self.app.state.presets.get(i).is_some_and(|p| p.0.trim().is_empty()) {
            self.app.state.presets[i].0 = self.new_name();
        }
        self.stale(Kind::Settings);
        self.unsaved = true;
        self.save();
    }

    /// After the wallpaper, with a number if there is one already.
    fn new_name(&self) -> String {
        let state = &self.app.state;
        let own = self.app.picture_now.and_then(|i| self.app.pictures.get(i)).map(|p| if film::is_film(p.0.as_ref()) { p.0.rsplit_once('.').map_or("", |n| n.0) } else { p.0.as_str() });
        let name = wallpaper::SCENES.iter().find(|name| **name == state.wallpaper).map(|name| t(name)).or(own).unwrap_or(t("Mitt skrivbord"));
        let name: String = name.chars().take(14).collect();
        (1..).map(|n| if n == 1 { name.clone() } else { format!("{name} {n}") }).find(|name| state.presets.iter().all(|p| p.0 != *name)).unwrap_or(name)
    }

    /// Remembers the look, unless it can be found among the desktops anyway.
    fn keep_mine(&mut self) {
        let (now, here, state) = (self.app.worn(), self.app.worn_here(), &mut self.app.state);
        if state.ready().is_none() && !state.presets.iter().any(|p| State::matches_desktop(&p.1, &now)) {
            state.mine = here;
        }
    }

    /// Through the same way as each setting alone, and only what differs, so that nothing starts again for no reason.
    /// A colour, glass and a dock style that suit a live wallpaper: its own colour, dark glass on a dark one,
    /// and one of the three styles nearest to it, so that it is never the same but always fits.
    fn suiting(&self, picture: Option<Picture>) -> Option<(usize, usize, usize)> {
        let picture = picture?;
        let (mean, accent) = logic::picture_colours(&picture.pixels);
        let light = mean.iter().sum::<f32>() / 3.0;
        let mut near: Vec<(f32, usize)> = look::LOOKS.iter().enumerate().map(|(i, l)| {
            let s = l.colour().unwrap_or([0.1, 0.1, 0.12]);
            let dark = (s.iter().sum::<f32>() / 3.0 - light).abs();
            (logic::colour_distance(s, accent).min(logic::colour_distance(s, mean)) + dark * 2.0, i)
        }).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        Some((logic::nearest_colour(accent), if light < 0.22 { 2 } else { 1 }, near[any(3.min(near.len()))].1))
    }

    fn scene_picture(&self, scene: usize) -> Option<Picture> {
        self.g.picture_from_bytes(wallpaper::PICTURES[scene], 48, 27).ok()
    }

    fn wear_suiting(&mut self, picture: Option<Picture>) {
        let Some((colour, glass, look)) = self.suiting(picture) else { return };
        for setting in [Setting::Colour(colour), Setting::Glass(glass), Setting::Look(look)] {
            self.set(setting);
        }
    }

    fn dress(&mut self, wanted: &str) {
        let (Some(wanted), Some(now)) = (logic::pieces(wanted), logic::pieces(&self.app.state.outfit())) else { return };
        self.dressing = true;
        for (i, setting) in [Setting::Wallpaper, Setting::Colour, Setting::Glass, Setting::Look, Setting::Clock].into_iter().enumerate() {
            if wanted[i] != now[i] {
                self.set(setting(wanted[i]));
            }
        }
        self.dressing = false;
    }

    /// The same for everything that is saved with a desktop.
    fn wear(&mut self, worn: &str) {
        let (wanted, picture) = logic::State::from_worn(worn);
        // Back to the dock of one's own first, or leaving the glass one later would undo what the desktop says.
        let glass = self.app.state.liquid();
        self.app.state.leave_glass_dock();
        if worn.split('\t').any(|line| line == "glass_dock") {
            self.app.state.look = wanted.look;
            self.app.state.bring_glass_dock();
            // What the user's own dock was like, when the desktop says so.
            if self.app.state.liquid_before.is_some() && let Some(own) = wanted.liquid_before.clone().filter(|own| !own.is_empty()) {
                self.app.state.liquid_before = Some(own);
            }
        }
        let still = picture.and_then(App::still_named);
        let picture = picture.and_then(|name| self.app.pictures.iter().position(|p| p.0 == name));
        let mut steps = vec![];
        {
            let now = &self.app.state;
            let mut step = |differs: bool, setting: Setting| steps.extend(differs.then_some(setting));
            // The live wallpaper leaves by itself when Windows shows the picture.
            step(picture.is_some() && (picture != self.app.picture_now || !now.wallpaper.is_empty()), Setting::Picture(picture.map_or(0, |i| i + 1)));
            step(still.is_some() && (still != self.app.still_now || !now.wallpaper.is_empty()), Setting::StillPicture(still.unwrap_or(0)));
            step(wanted.dock != now.dock, Setting::Dock(wanted.dock));
            if State::includes_layout(worn) {
                step(now.wide != wanted.wide, Setting::Wide(wanted.wide));
                step(now.long != wanted.long && State::has(worn, "long"), Setting::Long(wanted.long));
                step(now.full_dock != wanted.full_dock, Setting::FullDock);
                step((now.keep_dock, now.hide_dock) != (wanted.keep_dock, wanted.hide_dock),
                    Setting::Aside(if wanted.hide_dock { 0 } else if wanted.keep_dock { 2 } else { 1 }));
                step(now.no_bin != wanted.no_bin, Setting::Bin);
                step(now.no_apps != wanted.no_apps, Setting::Apps);
                step(now.corners != wanted.corners, Setting::Corners(wanted.corners));
                step(now.panels != wanted.panels, Setting::Panels(wanted.panels));
                step(now.style_all != wanted.style_all, Setting::StyleAll);
                step(now.pace != wanted.pace, Setting::Pace(wanted.pace));
                step(now.opening != wanted.opening && State::has(worn, "opening"), Setting::Opening(wanted.opening));
                step(now.flight != wanted.flight && State::has(worn, "flight"), Setting::Flight(wanted.flight));
                step(now.unfold != wanted.unfold && State::has(worn, "unfold"), Setting::Unfold(wanted.unfold));
                step(now.tuck != wanted.tuck && State::has(worn, "tuck"), Setting::Tuck(wanted.tuck));
                step(now.tap != wanted.tap && State::has(worn, "tap"), Setting::Tap(wanted.tap));
                step(now.still != wanted.still, Setting::Still);
            }
            // Choosing a wide dock can move it to the bottom. Restore the saved edge last.
            step(wanted.place != now.place || wanted.wide != now.wide && now.edge() >= 2, Setting::Place(wanted.place));
            step(wanted.play != now.play, Setting::Play(wanted.play));
            step(wanted.no_field != now.no_field, Setting::Field);
            step(wanted.icon_look != now.icon_look, Setting::IconLook(wanted.icon_look));
            step(wanted.dock_song != now.dock_song, Setting::DockSong);
            step(wanted.lights != now.lights, Setting::Lights);
            step((wanted.square, wanted.no_hover) != (now.square, now.no_hover), Setting::Shape(if wanted.square { 1 } else if wanted.no_hover { 2 } else { 0 }));
            for kind in Kind::WIDGETS.into_iter().chain([Kind::Island]).filter(|kind| *kind != Kind::Clock) {
                step(wanted.hidden.contains(kind.name()) != now.hidden.contains(kind.name()), Setting::Part(kind));
            }
        }
        // The picture comes later, and then it must not change the look of the desktop.
        let waits = steps.iter().any(|s| matches!(s, Setting::Picture(_) | Setting::StillPicture(_)));
        for setting in steps {
            self.set(setting);
        }
        let mut outfit = wanted.outfit();
        if picture.is_some() || still.is_some() {
            outfit = format!("{}{outfit}", self.app.state.wallpaper);
        }
        self.dress(&outfit);
        self.dressing = waits;
        if State::includes_layout(worn) {
            let state = &mut self.app.state;
            // Do not let automatic colour matching overwrite the saved style.
            state.match_style = wanted.match_style;
            (state.no_tiles, state.square, state.no_hover) = (wanted.no_tiles, wanted.square, wanted.no_hover);
            state.sizes = wanted.sizes;
            state.widget_looks = wanted.widget_looks;
            state.locked = wanted.locked;
            if !wanted.wallpaper.is_empty() {
                if let Some(tuning) = wanted.scene_looks.get(&wanted.wallpaper) {
                    state.scene_looks.insert(wanted.wallpaper, *tuning);
                } else {
                    state.scene_looks.remove(&wanted.wallpaper);
                }
                self.tell_wallpaper();
            }
        }
        for kind in Kind::WIDGETS.into_iter().chain([Kind::Island]) {
            match wanted.positions.get(kind.name()) {
                Some(at) => _ = self.app.state.positions.insert(kind.name().into(), *at),
                None => _ = self.app.state.positions.remove(kind.name()),
            }
        }
        // Leaving the glass dock and bringing it again changes its size without a word.
        if glass || self.app.state.liquid() {
            self.redock();
        }
    }

    /// Another dock altogether: its size, its icons and what is on it.
    fn redock(&mut self) {
        self.g.forget_behind();
        self.reload = true;
        self.place_everything();
        self.windows_changed();
        self.all_stale();
    }

    /// Many settings move things and look at the windows on the way, but only what comes out of it is painted.
    fn set(&mut self, setting: Setting) -> After {
        let held = std::mem::replace(&mut self.held, true);
        let after = self.change(setting);
        self.held = held;
        self.draw();
        after
    }

    fn change(&mut self, setting: Setting) -> After {
        if !matches!(setting, Setting::NamePreset(_)) {
            self.named();
        }
        let state = &mut self.app.state;
        match setting {
            Setting::Tab(tab) => {
                (self.app.tab, self.app.naming, self.app.list_open, self.app.adjusting) = (tab, None, 0, false);
                self.app.finding.clear();
                self.app.sought.clear();
                self.app.show_chosen();
            }
            Setting::Gallery(gallery) => {
                self.set(Setting::Tab(view::page::WALLPAPER));
                self.app.gallery = gallery;
                if gallery == 2 && self.app.classics.is_empty() {
                    self.app.classics = (0..pictures::CLASSICS.len()).map(|i| {
                        let bytes = pictures::classic_bytes(i)?;
                        self.g.bitmap(&self.g.picture_from_bytes(&bytes, 376, 212).ok()?).ok()
                    }).collect();
                }
                self.app.show_chosen();
            }
            Setting::Undo => {
                let Some(back) = self.app.undo.pop() else { return After::Nothing };
                back.settings.into_iter().for_each(|setting| _ = self.set(setting));
                if let Some(worn) = back.worn {
                    self.wear(&worn);
                }
            }
            Setting::ResetPage => {
                // All of it is taken back in one step, in the opposite order.
                let changed = self.app.changed_on_page();
                let (mut settings, mut worn) = (vec![], None);
                for setting in changed {
                    if let Some(back) = self.app.back_from(setting) {
                        settings.splice(0..0, back.settings);
                        worn = worn.or(back.worn);
                    }
                    self.set(setting);
                }
                self.app.undo.push(view::Back { settings, worn });
            }
            Setting::Kinds(kinds) => {
                (self.app.kinds, self.app.adjusting) = (kinds, false);
                self.app.show_chosen();
            }
            Setting::Hue(colour) => {
                (self.app.colour, self.app.adjusting) = ((self.app.colour != Some(colour)).then_some(colour), false);
                self.app.show_chosen();
            }
            Setting::Scroll(down) => _ = self.app.scroll_page(if down { 4 } else { -4 }),
            Setting::StillPicture(i) => return self.work_with_pictures(pictures::Job::Still(i)),
            Setting::Change(change) => (state.change, self.same_for) = (change, 0),
            Setting::Surprise => {
                self.keep_mine();
                let scene = any(wallpaper::SCENES.len());
                let (colour, glass, look) = self.suiting(self.scene_picture(scene)).unwrap_or((0, 1, 0));
                self.dress(&format!("{}|{colour}|{glass}|{}|{}", wallpaper::SCENES[scene], look::LOOKS[look].name, 1 + any(logic::CLOCKS - 1))); // not the one that only some wallpapers can show
            }
            Setting::Picture(0) => return self.work_with_pictures(pictures::Job::Back),
            Setting::Picture(i) => return self.picture_files.get(i - 1).cloned().map_or(After::Nothing, |file| self.work_with_pictures(pictures::Job::Use(file))),
            Setting::DropPicture(i) => return self.picture_files.get(i).cloned().map_or(After::Nothing, |file| self.work_with_pictures(pictures::Job::Remove(file))),
            Setting::AddPictures => return After::ChoosePictures(self.surface(Kind::Settings).window),
            Setting::Colour(colour) => {
                state.colour = colour;
                self.set_light();
            }
            Setting::Glass(glass) => {
                state.glass = glass;
                self.set_light();
            }
            Setting::Dock(size) => {
                state.dock = size.clamp(logic::DOCK_RANGE.0, logic::DOCK_RANGE.1);
                self.reload = true;
                self.place_everything();
                self.windows_changed(); // the bar is as high as the dock
            }
            Setting::Place(place) => {
                state.place = place;
                self.place_everything();
                self.windows_changed();
                self.arrange();
                self.draw();
            }
            Setting::Edge(edge) => {
                let place = logic::place_at(edge, state.along());
                return self.set(Setting::Place(place));
            }
            Setting::Along(along) => {
                let place = logic::place_at(state.edge(), along);
                return self.set(Setting::Place(place));
            }
            Setting::Behind(what) => {
                (state.no_tiles, state.no_hover) = (what > 0, what == 3);
                if matches!(what, 1 | 2) {
                    state.square = what == 2;
                }
            }
            Setting::Lock(kind) => self.lock(kind, !self.app.state.locked.contains(kind.name())),
            Setting::Friend(chosen) => {
                self.send_home();
                let (was, hidden, perched) = (self.app.state.perch, self.app.state.hidden.contains(Kind::Buddy.name()), self.app.perched());
                if chosen > 0 {
                    self.app.state.perch = chosen == 2;
                }
                if hidden != (chosen == 0) {
                    self.toggle_widget(Kind::Buddy);
                } else if chosen > 0 && perched != (chosen == 2) {
                    // It stays on the screen and only changes place and size, so the picture that moves is made anew.
                    let friend = self.surface(Kind::Buddy);
                    (friend.stale, friend.snapshot) = (true, None);
                }
                // Back on the desktop it belongs under the windows again, and the hills under it.
                if was && chosen == 1 {
                    for kind in [Kind::Buddy, Kind::Hills] {
                        _ = unsafe { SetWindowPos(self.surface(kind).window, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
                    }
                }
            }
            Setting::LockAll => {
                let lock = !Kind::WIDGETS.iter().all(|kind| state.locked.contains(kind.name()));
                Kind::WIDGETS.into_iter().for_each(|kind| self.lock(kind, lock));
            }
            Setting::Volume(volume) => {
                state.volume = volume;
                self.tell_wallpaper();
            }
            Setting::Wheel => state.no_wheel ^= true,
            Setting::Menu(menu) => {
                self.app.list_open = if self.app.list_open == menu { 0 } else { menu };
                let (w, h) = (view::SMALL_DOCK.0 as i32 * 2, view::SMALL_DOCK.1 as i32 * 2);
                self.app.small_dock = if self.app.list_open == view::MENU_TUCK {
                    self.g.canvas(w, h, 2.0, |g| self.app.paint_small_dock(g), |_, pixels| self.g.bitmap(&Picture { width: w as u32, height: h as u32, pixels: pixels.to_vec() })).ok().map(|dock| (dock, 2.0))
                } else {
                    None
                };
                self.app.preview = (Spring::default(), Spring::default(), 0.0);
                self.start_moving();
            }
            Setting::Pace(pace) => state.pace = pace,
            Setting::Opening(opening) => state.opening = opening,
            Setting::Flight(flight) => state.flight = flight,
            Setting::Unfold(unfold) => (state.unfold, self.app.preview.2) = (unfold, 0.0),
            Setting::Picker(picker) => state.picker = picker,
            // The preview begins in its place and hides at once.
            Setting::Tuck(tuck) => (state.tuck, self.app.preview) = (tuck, (Spring::resting(1.0), Spring::default(), 0.9)),
            Setting::Tap(tap) => state.tap = tap,
            Setting::Watch => {
                if self.app.watch_busy {
                    return After::Nothing;
                }
                let on = !self.app.watch_on;
                if on && watch::targets().is_empty() {
                    return self.ask(t("Discord-vakten").into(), t("Discord finns inte på den här datorn, eller har aldrig startats.").into(), "", None);
                }
                self.app.watch_busy = true;
                let window = self.surfaces[0].window.0 as isize;
                // The question of Windows waits for the user, so not here.
                std::thread::spawn(move || {
                    let code = watch::elevate(on).err().unwrap_or(0) as usize;
                    _ = unsafe { PostMessageW(Some(HWND(window as _)), WATCH_DONE, WPARAM(code), LPARAM(0)) };
                });
                self.stale(Kind::Settings);
                self.draw();
                return After::Nothing;
            }
            Setting::Wide(wide) => {
                state.wide = wide;
                if wide > 0 && state.edge() >= 2 {
                    state.place = logic::place_at(0, 1); // a standing dock cannot lie from edge to edge
                }
                self.place_everything();
                self.windows_changed();
                self.arrange();
                self.draw();
            }
            Setting::Long(long) => {
                state.long = long.min(100);
                self.arrange();
                self.windows_changed(); // a longer dock lies in the way of more windows
                self.draw();
            }
            Setting::Night(night) => {
                state.night = night;
                self.stale(Kind::Mixer); // has a tile for it
            }
            Setting::NightStrength(strength) => state.night_strength = strength,
            Setting::Panels(size) => {
                state.panels = size.clamp(logic::PANEL_RANGE.0, logic::PANEL_RANGE.1);
                self.rearrange = true;
                for kind in Kind::ALL.into_iter().filter(|k| k.is_panel()) {
                    self.stale(kind);
                }
            }
            Setting::Corners(corners) => state.corners = corners,
            Setting::StartView(view) => state.start_list = view == 1,
            Setting::StyleAll => state.style_all ^= true,
            Setting::Pointer => {
                let on = !state.mac_pointer();
                state.pointer = (on != state.mac()).then_some(on);
                pointer::wear(on, self.scale);
            }
            Setting::Through => {
                if state.liquid() { state.no_through ^= true } else { state.through ^= true }
                self.g.forget_behind();
            }
            Setting::Mac => {
                let before = state.mac_before.clone();
                state.switch_mac();
                // The card with one's own desktop must not bring the dock of the macOS layout with it, nor may undo.
                if let Some(before) = before && let Some(mine) = state.mine.strip_suffix("\tmac_layout") {
                    let (mut own, picture) = State::from_worn(mine);
                    own.mac_before = Some(before);
                    own.switch_mac();
                    state.mine = own.worn_here(picture);
                }
                self.app.undo.clear();
                (self.app.finding, self.app.sought) = Default::default(); // the rows that were found belong to the other style
                self.last_scan = None; // Spotlight has fewer programs than Start, and larger icons
                self.programs.lock().unwrap().iter_mut().for_each(|p| p.icon = None);
                pointer::wear(state.mac_pointer(), self.scale);
                self.app.prefs=Default::default();
                self.app.sidebar=None;
                self.app.selection=None;
                shell::bent_flights(state.mac());
                shell::OWN_START.store(!state.windows_start, Ordering::Relaxed);
                let (mac, island, dock) = (state.mac(), !state.hidden.contains(Kind::Island.name()), !state.hidden.contains(Kind::Dock.name()));
                self.surface(Kind::Island).visible = island;
                self.surface(Kind::Dock).visible = dock;
                self.g.forget_behind(); // the two styles can see different things through their glass
                self.reload = true;
                self.place_everything();
                self.load_programs(true);
                self.step_aside();
                self.windows_changed();
                if mac && self.animated() && !self.full_screen {
                    self.app.splash = None;
                    self.app.mac_boot = Some(Instant::now());
                    let splash = self.surface(Kind::Splash);
                    splash.visible = true;
                    splash.stale = true;
                    splash.at = (0, 0);
                    self.start_moving();
                }
            }
            Setting::MacStatus(i) => {
                state.mac_status ^= 1 << i;
                self.stale(Kind::Island);
            }
            Setting::PairWallpaper => state.pair_wallpaper ^= true,
            Setting::MatchStyle => {
                state.match_style ^= true;
                if self.app.state.match_style {
                    let picture = match wallpaper::SCENES.iter().position(|name| *name == self.app.state.wallpaper) {
                        Some(scene) => self.scene_picture(scene),
                        None => self.g.picture_from_file(&sys::wallpaper_path(), 48, 27).ok(),
                    };
                    self.wear_suiting(picture);
                }
            }
            Setting::Bin => {
                state.no_bin ^= true;
                self.stale(Kind::Dock);
                self.rearrange = true;
            }
            Setting::Countdown(i) => {
                let (month, day) = &mut state.countdown;
                match i {
                    0 => *month = (*month + 10) % 12 + 1,
                    1 => *month = *month % 12 + 1,
                    2 => *day = if *day > 1 { *day - 1 } else { logic::days_in_month(2024, *month) },
                    _ => *day = *day % logic::days_in_month(2024, *month) + 1,
                }
                *day = (*day).min(logic::days_in_month(2024, *month));
                self.stale(Kind::Countdown);
            }
            Setting::WidgetLook(kind) => {
                let look = (state.widget_looks.get(kind.name()).copied().unwrap_or(0) + 1) % view::WIDGET_LOOKS.len();
                if look == 0 { state.widget_looks.remove(kind.name()) } else { state.widget_looks.insert(kind.name().into(), look) };
                self.stale(kind);
            }
            Setting::Size(kind, larger) => {
                let now = state.sizes.get(kind.name()).copied().unwrap_or(1);
                let step = view::SIZE_LADDER.iter().position(|s| *s == now).unwrap_or(2);
                let size = view::SIZE_LADDER[if larger { (step + 1).min(view::SIZE_LADDER.len() - 1) } else { step.saturating_sub(1) }];
                if size == 1 { state.sizes.remove(kind.name()) } else { state.sizes.insert(kind.name().into(), size) };
                self.rearrange = true; // the window gets its new size at the next second
                self.stale(kind);
            }
            Setting::City(i) => state.cities[i % 4] = (state.cities[i % 4] + 1) % sys::CITIES.len(),
            Setting::Effects => {
                state.no_effects ^= true;
                self.tell_wallpaper();
            }
            Setting::Mouse => {
                state.plain_desktop ^= true;
                self.update_wallpaper();
            }
            Setting::Wallpaper(scene) => {
                if scene == 0 && let Some(last) = wallpaper::SCENES.iter().position(|name| *name == state.wallpaper) {
                    self.app.last_scene = last + 1;
                }
                let state = &mut self.app.state;
                state.wallpaper = scene.checked_sub(1).map_or("", |i| wallpaper::SCENES[i]).into();
                // The new one starts at once, unless it is the one that already shows.
                if self.previewed.take().is_none_or(|shown| shown + 1 != scene) && scene > 0 {
                    self.leave_wallpaper();
                }
                self.update_wallpaper();
                if scene > 0 && self.app.state.match_style && !self.dressing {
                    self.wear_suiting(self.scene_picture(scene - 1));
                }
                // The lock screen of Windows shows the same scene, once it has been asked to and the user has stopped looking through them.
                self.lock_at = (scene > 0 && self.app.lock_back).then(|| Instant::now() + Duration::from_secs(3));
            }
            Setting::Still => state.still ^= true,
            Setting::Field => state.no_field ^= true,
            Setting::Look(look) => {
                let resized = look::LOOKS[state.look].depth() != look::LOOKS[look].depth();
                let liquid = state.liquid();
                state.wear_look(look);
                if state.liquid() != liquid {
                    self.redock();
                } else if resized {
                    self.arrange();
                    self.windows_changed();
                } else {
                    self.all_stale();
                }
            }
            Setting::FullDock => {
                state.full_dock ^= true;
                self.update_shown(); // at once, also while a game is in front
            }
            Setting::Sound => {
                state.sound ^= true;
                self.tell_wallpaper();
            }
            Setting::Play(play) => {
                state.play = play;
                self.app.preview = (Spring::default(), Spring::default(), 0.0);
                self.load_icons();
            }
            Setting::Clock(clock) => {
                // Every clock has its own width, and all of them keep the same middle.
                let before = self.pixels(Kind::Clock).0;
                self.app.state.clock = clock;
                let wider = self.pixels(Kind::Clock).0 - before;
                if let Some(at) = self.app.state.positions.get_mut(Kind::Clock.name()) {
                    at.0 -= wider / 2;
                }
                self.hide_clock();
                self.tell_wallpaper();
            }
            Setting::Ready(i) => match logic::READY.get(i) {
                Some((name, outfit, manners)) => {
                    self.keep_mine();
                    self.dress(outfit);
                    self.app.state.lights = *name == logic::CHRISTMAS;
                    let now = self.app.state.manners();
                    for (i, setting) in [Setting::Corners, Setting::Tap, Setting::Play, Setting::Pace, Setting::Opening, Setting::Flight, Setting::Unfold].into_iter().enumerate() {
                        if manners[i] != now[i] {
                            self.set(setting(manners[i]));
                        }
                    }
                }
                None => {
                    state.lights = false; // unless they are in what was worn before
                    let mine = state.mine.clone();
                    if logic::pieces(&mine).is_some() { self.dress(&mine) } else { self.wear(&mine) }
                }
            },
            Setting::OwnReady(own) => {
                self.set(Setting::Tab(view::page::READY));
                self.app.own_ready = own == 1;
            }
            Setting::Preset(i) => {
                let Some((_, worn)) = state.presets.get(i).cloned() else { return After::Nothing };
                self.keep_mine();
                self.wear(&worn);
            }
            Setting::SavePreset => {
                if state.presets.len() < logic::PRESETS {
                    let saved = (self.new_name(), self.app.worn());
                    self.app.naming = Some((self.app.state.presets.len(), true));
                    self.app.state.presets.push(saved);
                }
            }
            Setting::SharePreset(i) => {
                let Some((name, worn)) = state.presets.get(i).cloned() else { return After::Nothing };
                return After::SharePreset(self.surface(Kind::Settings).window, name, worn);
            }
            Setting::OpenPreset => return After::OpenPreset(self.surface(Kind::Settings).window),
            Setting::NamePreset(i) => {
                self.named();
                self.app.naming = Some((i, true));
            }
            Setting::DropPreset(i) => {
                let Some((name, _)) = state.presets.get(i).cloned() else { return After::Nothing };
                return self.ask(fill("Ta bort {}?", &name), t("Ditt sparade skrivbord försvinner. Det du har framme nu ändras inte.").into(), t("Ta bort"), Some(Question::DropPreset(i)));
            }
            Setting::DockSong => state.dock_song ^= true,
            Setting::Lights => state.lights ^= true,
            Setting::Festive => state.no_festive ^= true,
            Setting::GameLoad => state.game_load ^= true,
            Setting::Update => return self.ask_renew(),
            Setting::WhatsNew(button) => return self.news_set(button),
            Setting::Guide(step) => {
                self.app.news = None;
                self.app.guide = Some(step).filter(|step| *step < view::GUIDE);
                if self.app.guide.is_none() {
                    self.close(Kind::Settings);
                }
                self.arrange(); // the welcome is lower than the settings
            }
            Setting::SpotifyWeb => {
                if !cfg!(test) && !web::open_spotify(&self.folder, self.app.state.ads) {
                    tell("Glimt", t("Det behövs Edge eller Chrome").into());
                }
            }
            Setting::Ads(how) => {
                state.ads = how.min(2);
                if self.app.state.ads == 0 {
                    self.stop_skipping_ads();
                }
            }
            Setting::Throw => state.throw ^= true,
            Setting::Tiles => {
                state.tiles ^= true;
                if self.app.state.tiles { self.windows_changed() } else { self.untile() }
            }
            Setting::IconLook(look) => {
                state.icon_look = look.min(logic::ICON_LOOKS - 1);
                self.load_icons();
            }
            Setting::Language(language) => {
                self.app.seen_rows.borrow_mut().clear(); // their words are in the language before
                state.language = language;
                lang::choose(language);
                self.all_stale();
            }
            Setting::Shape(shape) => (state.square, state.no_hover) = (shape == 1, shape == 2),
            Setting::GameIsland => {
                state.no_game_island ^= true;
                self.update_shown();
            }
            Setting::News => state.no_news ^= true,
            Setting::AutoUpdate => {
                state.auto_update ^= true;
                self.renews_itself = false;
            }
            Setting::Boxes => {
                state.no_boxes ^= true;
                self.boxes = None; // now and not in half a minute
            }
            Setting::Quiet => {
                state.no_quiet ^= true;
                self.before_game = None;
            }
            Setting::LockPart(kind) => {
                if !state.lock_parts.remove(kind.name()) {
                    state.lock_parts.insert(kind.name().into());
                }
            }
            Setting::Clips => {
                state.clips ^= true;
                let on = state.clips;
                self.app.clips.clear();
                self.app.pinned_clips.clear();
                shell::keep_clips(self.surfaces[0].window, on);
                // The page of the tools shows the same switch.
                self.app.tools.thumbs.clear();
                (self.app.tools.chosen, self.app.tools.scroll) = (None, 0);
                if self.surface(Kind::Toolbox).visible {
                    self.caret_on();
                    self.stale(Kind::Toolbox);
                }
            }
            Setting::Glance => state.no_glance ^= true,
            Setting::Adjust => self.app.adjusting ^= true,
            Setting::Find => self.app.finding.clear(),
            Setting::Found(i) => {
                let Some((page, name, _)) = self.app.found_settings().into_iter().nth(i) else { return After::Nothing };
                self.set(page);
                self.app.sought = name;
            }
            Setting::SceneLook(part, value) => {
                let name = state.wallpaper.clone();
                let look = state.scene_looks.entry(name.clone()).or_insert(wallpaper::PLAIN_LOOK);
                look[part.min(4)] = value;
                if *look == wallpaper::PLAIN_LOOK {
                    state.scene_looks.remove(&name);
                }
                self.tell_wallpaper();
            }
            Setting::Work => {
                state.no_work ^= true;
                self.work_wanted.store(!state.no_work, Ordering::Relaxed);
            }
            Setting::Part(Kind::Clock) => return self.set(Setting::Clock(0)), // from its menu
            Setting::Part(kind) => self.toggle_widget(kind),
            Setting::PauseTrail => state.paused ^= true,
            Setting::ClearTrail => return self.ask(t("Rensa Ljusspåret?").into(), t("Dagens ljusspår tas bort. Det går inte att ångra.").into(), t("Rensa"), Some(Question::ClearTrail)),
            Setting::Apps => state.no_apps ^= true,
            Setting::App(i) => {
                let Some(item) = self.app.items.get(i) else { return After::Nothing };
                if item.hidden(&state.away) {
                    state.away.remove(&item.program);
                    state.away.remove(&item.launch);
                } else {
                    state.away.insert(item.program.clone());
                    if item.from_start() {
                        state.away.insert(item.launch.clone());
                    }
                }
            }
            Setting::DesktopIcons => {
                state.no_desktop_icons ^= true;
                shell::show_desktop_icons(!state.no_desktop_icons);
            }
            Setting::WindowsKey => {
                state.windows_start ^= true;
                shell::OWN_START.store(!state.windows_start, Ordering::Relaxed);
            }
            Setting::SnipKey => {
                state.snip_key ^= true;
                shell::SNIP_TO.store(if state.snip_key { self.surfaces[0].window.0 as isize } else { 0 }, Ordering::Relaxed);
            }
            Setting::AltTab => {
                state.alt_tab ^= true;
                switch::ON.store(state.alt_tab, Ordering::Relaxed);
                let wanted = state.alt_tab && state.alt_look > 0;
                self.switch_end();
                stage::set(|w| w.keep = wanted);
            }
            // A look chosen here turns Glimt's Alt+Tab on.
            Setting::AltLook(look) => {
                state.alt_look = look.min(stage::LOOKS - 1);
                state.alt_tab = true;
                switch::ON.store(true, Ordering::Relaxed);
                let wanted = state.alt_look > 0;
                self.switch_end();
                stage::set(|w| w.keep = wanted);
            }
            Setting::Start => {
                _ = settings::set_starts(!self.app.starts);
                self.read_tweaks();
            }
            Setting::Taskbar => {
                state.windows_taskbar ^= true;
                self.rearrange = true;
                self.second();
            }
            Setting::Theme => {
                state.plain_windows ^= true;
                self.theme_windows(&shell::app_windows());
            }
            Setting::Tweak(i) => {
                let tweak = &logic::TWEAKS[i];
                // If Windows refuses, the switch stays where it was, because it shows what Windows says.
                if settings::is_on(settings::REAL, tweak) {
                    _ = settings::turn_off(settings::REAL, tweak, state.before.remove(tweak.id).as_ref());
                } else if let Ok(before) = settings::turn_on(settings::REAL, tweak) {
                    state.before.insert(tweak.id.into(), before);
                }
                if self.surface(Kind::Settings).visible {
                    self.read_tweaks(); // it can come from Start as well
                }
                if tweak.id == "dark" {
                    settings::announce();
                }
            }
            Setting::LockPicture(true) => {
                let text = t("Windows visar Glimts bild när du trycker Win+L och när datorn startar, i stället för den du har nu. Klockan och koden är fortfarande Windows egna. Har du växlande bilder från Windows stängs de av.\n\nInloggningen är precis som förut, och du kan ta tillbaka din förra bild med knappen bredvid.");
                return self.ask(t("Byta bild på låsskärmen?").into(), text.into(), t("Byt bild"), Some(Question::LockPicture));
            }
            Setting::Aside(mode) => {
                (state.hide_dock, state.keep_dock) = (mode == 0, mode == 2);
                self.windows_changed();
                self.arrange();
            }
            // If Windows refuses, these switches stay where they were as well.
            Setting::OpenText => {
                _ = settings::open_text(!self.app.opens_text);
                self.read_tweaks();
            }
            Setting::OwnLock => {
                _ = settings::set_own_lock(&self.folder, !self.app.own_lock);
                self.read_tweaks();
            }
            Setting::TryLock => _ = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg("--try-lock").spawn()),
            Setting::RemoveGlimt => {
                let mut text = t("Aktivitetsfältet, temat, låsskärmen och inställningarna du ändrat i Windows blir som förut.\n\nDina val och anteckningen på skrivbordet hamnar i papperskorgen. Till sist visas Glimt.exe i Utforskaren, så att du kan slänga den.").to_string();
                if !state.cleaned.is_empty() || state.before.keys().any(|id| id != "dark") {
                    text = format!("{text}\n\n{}", t("Appar du har rensat kommer inte tillbaka av sig själva: hämta dem först under Rensat, de som går att hämta."));
                }
                if state.cleaned.contains("sleep") && clean::hiber_size().is_none() {
                    text = format!("{text}\n\n{}", t("Viloläget förblir avstängt."));
                }
                return self.ask(t("Ta bort Glimt?").into(), text, t("Ta bort"), Some(Question::RemoveGlimt));
            }
            Setting::LockPicture(false) => {
                self.lock_at = None;
                self.change_lock_picture("back");
            }
        }
        self.unsaved = true;
        self.save();
        self.update_shown();
        self.arrange();
        After::Nothing
    }

    /// Keeps a part where it is, or lets it be moved again.
    fn lock(&mut self, kind: Kind, lock: bool) {
        let name = kind.name().to_string();
        if !lock {
            self.app.state.locked.remove(&name);
            return;
        }
        let docked = kind == Kind::Buddy && self.app.state.perch; // the dock says where it is
        let surface = self.surface(kind);
        if surface.visible && !docked {
            let at = surface.at;
            self.app.state.positions.insert(name.clone(), at);
        }
        self.app.state.locked.insert(name);
    }

    fn tell_wallpaper(&self) {
        // The tests never speak to the wallpaper of the computer they run on.
        if cfg!(test) {
            return;
        }
        if let Some(window) = wallpaper::running().0 {
            let state = &self.app.state;
            _ = unsafe { PostMessageW(Some(window), wallpaper::SOUND, WPARAM(wallpaper::loudness(state)), LPARAM(0)) };
            _ = unsafe { PostMessageW(Some(window), wallpaper::LOOK, WPARAM(wallpaper::look_of(state, &state.wallpaper)), LPARAM(0)) };
        }
    }

    fn load_icons(&mut self) {
        self.reload = true;
        self.place_everything();
    }

    /// What lies painted on disk stays as it was drawn, so a newer Glimt paints it anew: the still that Windows shows, and the lock screen.
    fn paint_old_pictures(&mut self) {
        // Not under a live wallpaper: a new still takes its place.
        if self.app.state.wallpaper.is_empty()
            && let Some(still) = pictures::still_now(&self.folder).filter(|_| pictures::outdated(Path::new(&sys::wallpaper_path())))
        {
            self.dressing = true; // the same picture, so the style stays as it has been chosen
            self.work_with_pictures(pictures::Job::Still(still));
        }
        if self.folder.join(settings::LOCK_BEFORE).exists()
            && pictures::outdated(&self.folder.join("lock.png"))
            && let Some(scene) = wallpaper::SCENES.iter().position(|name| *name == self.app.state.wallpaper)
        {
            self.change_lock_picture(&scene.to_string());
        }
    }

    /// Draws and sets the picture in a process of its own. `scene` is a number, or "back" for the earlier picture.
    fn change_lock_picture(&mut self, scene: &str) {
        self.app.lock_note = t("Byter bild…");
        self.stale(Kind::Settings);
        let window = self.surfaces[0].window.0 as isize;
        let process = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg("--lock-picture").arg(&self.folder).arg(scene).creation_flags(CREATE_NO_WINDOW.0).spawn());
        std::thread::spawn(move || {
            let worked = process.and_then(|mut p| p.wait()).is_ok_and(|code| code.success());
            _ = unsafe { PostMessageW(Some(HWND(window as _)), LOCK_DONE, WPARAM(worked as usize), LPARAM(0)) };
        });
    }

    fn lock_done(&mut self, worked: bool) -> After {
        self.read_tweaks();
        self.app.lock_note = if worked { t("Klart, den syns nästa gång du låser") } else { t("Windows tillät inte bytet av bild") };
        self.stale(Kind::Settings);
        self.draw();
        After::Nothing
    }

    fn set_light(&mut self) {
        self.g.set_hour(self.app.now.wHour as f32 + self.app.now.wMinute as f32 / 60.0);
        if self.app.state.colour != logic::DAYLIGHT {
            self.g.light = logic::colour(self.app.state.colour).unwrap_or(logic::WHITE);
        }
        self.g.tint = view::TINTS[self.app.state.glass];
    }

    /// Handed to a thread, for nothing would move while a busy disk takes its time. `saved` waits for it.
    fn save(&mut self) {
        self.unsaved |= self.save_failed.swap(false, Ordering::AcqRel); // tries again
        if self.app.tools.unsaved {
            self.write_todo();
        }
        if !self.unsaved {
            return;
        }
        let (text, folder, failed) = (self.app.state.to_text(), self.folder.clone(), self.save_failed.clone());
        self.unsaved = self.disk.send(Box::new(move || {
            if sys::write_whole(&folder.join("state.txt"), &text).is_err() {
                failed.store(true, Ordering::Release);
            }
        })).is_err();
        if cfg!(test) {
            self.saved();
        }
    }

    /// Waits until what has been handed to the thread of the disk is done.
    fn disk_done(&self) {
        let (done, wait) = std::sync::mpsc::channel();
        _ = self.disk.send(Box::new(move || _ = done.send(())));
        _ = wait.recv();
    }

    /// Waits until the settings lie on the disk. False if they could not be written.
    fn saved(&mut self) -> bool {
        self.disk_done();
        self.unsaved |= self.save_failed.swap(false, Ordering::AcqRel);
        !self.unsaved
    }

    /// Opens the island for a moment, for a notification or a new song.
    fn peek(&mut self, notice: Option<settings::Notice>) {
        let now = Instant::now();
        // A song does not push away something that is being read. The headphones card gives way to it.
        if notice.is_none() && self.app.buds_shown().is_none() && self.app.peek.as_ref().is_some_and(|p| p.notice.is_some() && p.until > now) {
            return;
        }
        // A game is not covered more than it has to be.
        let card = notice.as_ref().is_some_and(|n| !n.target.is_empty()) && !self.full_screen;
        let icon = notice.as_ref().filter(|n| !n.target.is_empty()).map_or(None.into(), |n| self.app.cached_icon(&self.g, &n.target, (if card { 46.0 } else { 24.0 } * self.scale).round(), false));
        mark();
        self.app.peek = Some(Peek { until: now + Duration::from_secs(if notice.as_ref().is_some_and(|n| calls::rings(&n.title, &n.text)) { 25 } else if card { 8 } else if notice.is_some() { 6 } else { 4 }), notice, icon, battery: None, card });
        self.take_volume_keys();
        self.stale(Kind::Island);
        self.start_moving();
    }

    /// Takes away what the island tells before its time is up.
    fn peek_away(&mut self) {
        self.app.peek = None;
        self.stale(Kind::Island);
        self.start_moving();
    }

    /// Spotify's ads: quiet at once, started again if one goes on, and playing again afterwards.
    fn skip_ads(&mut self) {
        if self.app.state.ads == 0 || cfg!(test) {
            return;
        }
        let song = self.song.lock().unwrap().clone();
        (self.ads.gaming, self.ads.skips) = (self.full_screen, self.app.state.ads == 2);
        let todo = self.ads.next(song.as_ref(), Instant::now());
        let spotify = || shell::sounds().into_iter().find(|s| s.program.to_lowercase().ends_with(r"\spotify.exe"));
        match todo {
            ads::Do::Quiet | ads::Do::Loud => {
                if let Some(mut sound) = spotify() {
                    sound.muted = todo == ads::Do::Quiet;
                    _ = shell::set_sound(&sound);
                }
            }
            ads::Do::Restart => {
                // Windows would remember the sound as off for the next Spotify, so it is on again before this one ends.
                let sound = spotify();
                if let Some(mut sound) = sound.clone() {
                    sound.muted = false;
                    _ = shell::set_sound(&sound);
                }
                ads::restart(sound.map(|s| s.program).unwrap_or_default());
            }
            ads::Do::Play => _ = self.media.send(Some(media::Command::Toggle)),
            ads::Do::PlayWindow => {
                const PLAY_PAUSE: isize = 14 << 16;
                if let Some((window, _)) = shell::app_windows().into_iter().find(|(_, path)| path.to_lowercase().ends_with(r"\spotify.exe")) {
                    _ = unsafe { PostMessageW(Some(window), WM_APPCOMMAND, WPARAM(window.0 as usize), LPARAM(PLAY_PAUSE)) };
                }
            }
            ads::Do::Nothing => {}
        }
    }

    /// A desktop from a file, next to the user's own.
    fn add_preset(&mut self, name: String, worn: String) -> After {
        if self.app.state.presets.len() >= logic::PRESETS {
            tell("Glimt", t("Ta bort ett sparat skrivbord först. Det får plats nio.").into());
            return After::Nothing;
        }
        self.app.state.presets.push((name, worn));
        self.unsaved = true;
        self.stale(Kind::Settings);
        self.draw();
        After::Nothing
    }

    /// Asks GitHub once a day which Glimt is the newest, and tells in the island if it is newer than this one.
    /// Nothing about the user is sent. Not asked at all while notices in the island are off, unless Glimt is to update by itself.
    fn look_for_update(&mut self) {
        let auto = self.app.state.auto_update;
        if cfg!(test) || self.app.state.no_news && !auto || self.quiet() {
            return;
        }
        let found = self.newer.lock().unwrap().take();
        if let Some(new) = found.filter(|_| self.app.newer.as_ref().is_none_or(|n| !n.1)) {
            let silent = auto && new.can_be_checked();
            self.app.newer = Some((new.version().into(), false));
            (self.update, self.renews_itself) = (Some(new), false);
            self.stale(Kind::Settings);
            if !silent {
                self.tell_update();
            }
        }
        if self.may_renew_itself() && sys::away() && note::unsaved().is_none() {
            self.renews_itself = true;
            self.renew();
        }
        if self.asked.is_some_and(|at| at.elapsed() < Duration::from_secs(24 * 3600)) {
            return;
        }
        self.asked = Some(Instant::now());
        let newer = self.newer.clone();
        std::thread::spawn(move || {
            use std::os::windows::process::CommandExt;
            let Some(mut curl) = clean::system_program("curl.exe") else { return };
            let Ok(answer) = curl.args(["-s", "-m", "15", "-H", "User-Agent: Glimt", "https://api.github.com/repos/aminadim54-maker/glimt/releases/latest"]).creation_flags(0x0800_0000).output() else { return };
            let text = String::from_utf8_lossy(&answer.stdout);
            if let Some(new) = update::Release::read(&text) && logic::is_newer(&new.tag, env!("CARGO_PKG_VERSION")) {
                *newer.lock().unwrap() = Some(new);
            }
        });
    }

    fn tell_update(&mut self) {
        let Some(new) = self.update.as_ref().filter(|_| !self.app.state.no_news) else { return };
        let mut notice = settings::Notice::own("Glimt", fill("Glimt {} finns", new.version()));
        notice.text = t("Klicka för att uppdatera").into();
        notice.target = new.page();
        self.peek(Some(notice));
    }

    /// Whether there is a newer Glimt to put in place without a question, and nothing that a new start would disturb.
    fn may_renew_itself(&self) -> bool {
        self.app.state.auto_update && !self.renews_itself && !self.full_screen && self.app.timer.is_none() && self.app.awake.is_none() && self.question.is_none()
            && self.app.newer.as_ref().is_some_and(|n| !n.1) && self.update.as_ref().is_some_and(|new| new.can_be_checked())
    }

    fn ask_renew(&mut self) -> After {
        let Some(new) = self.update.as_ref().filter(|_| self.app.newer.as_ref().is_some_and(|n| !n.1)) else { return After::Nothing };
        let after = self.ask(fill("Uppdatera till Glimt {}?", new.version()), t("Glimt hämtar den från GitHub, kontrollerar att filen är hel och startar om.").into(), t("Uppdatera"), Some(Question::Update));
        if let Some(ask) = &mut self.app.ask {
            ask.other = t("Se vad som är nytt");
        }
        after
    }

    fn renew(&mut self) {
        let (Some(new), Some(newer)) = (self.update.clone(), &mut self.app.newer) else { return };
        newer.1 = true;
        self.stale(Kind::Settings);
        self.peek(Some(settings::Notice::own("Glimt", t("Hämtar och kontrollerar…").into())));
        let window = self.surfaces[0].window.0 as isize;
        std::thread::spawn(move || {
            let done = std::env::current_exe().is_ok_and(|exe| new.install(&exe));
            _ = unsafe { PostMessageW(Some(HWND(window as _)), UPDATE_DONE, WPARAM(done as usize), LPARAM(0)) };
        });
    }

    /// The new one is in place and starts when this one has ended, or the old one goes on and the user can fetch it by hand.
    fn renewed(&mut self, done: bool) -> After {
        if done {
            RENEWED.store(true, Ordering::Relaxed);
            return After::Quit(false);
        }
        let Some(newer) = &mut self.app.newer else { return After::Nothing };
        newer.1 = false;
        self.stale(Kind::Settings);
        if self.renews_itself {
            self.tell_update(); // nobody is there to see a page open
            return After::Nothing;
        }
        self.peek(Some(settings::Notice::own("Glimt", t("Uppdateringen gick inte. Hämta den på GitHub i stället").into())));
        self.update.as_ref().map_or(After::Nothing, |new| After::Launch(new.page()))
    }

    /// Gives Spotify its sound back if an ad had taken it, when ads are no longer skipped or Glimt ends.
    fn stop_skipping_ads(&mut self) {
        if self.ads.let_go() && let Some(mut sound) = shell::sounds().into_iter().find(|s| s.program.to_lowercase().ends_with(r"\spotify.exe")) {
            sound.muted = false;
            _ = shell::set_sound(&sound);
        }
    }

    fn song_changed(&mut self) -> After {
        self.skip_ads();
        let mut song = self.song.lock().unwrap().clone();
        let same = song.as_ref().zip(self.app.song.as_ref()).is_some_and(|(new, old)| (&new.title, &new.artist, &new.source) == (&old.title, &old.artist, &old.source));
        if !same && self.app.scrub.take().is_some() {
            self.sliding = None; // the place belonged to the song before
            _ = unsafe { ReleaseCapture() };
        }
        // Until the player has moved it still tells the old place, and the bar would jump back and forth. What it says after that is how it went.
        if same && self.sought.is_some_and(|at| at.elapsed() < media::SETTLES - Duration::from_millis(100)) && let Some(new) = &mut song {
            new.time = self.app.song.as_ref().and_then(|old| old.time);
        }
        if let Some(new) = &song && new.playing && self.app.song.as_ref().is_none_or(|old| old.title != new.title) && !self.quiet() {
            self.peek(None);
        }
        let room = self.app.song_room();
        self.app.set_song(&self.g, song);
        self.stale(Kind::Island);
        self.stale(Kind::Music);
        self.stale(Kind::Mixer);
        if self.app.state.dock_song {
            self.stale(Kind::Dock);
        }
        if self.app.song_room() != room {
            self.arrange();
            self.windows_changed(); // the bar follows the dock
        }
        self.update_glide();
        self.draw();
        After::Nothing
    }

    /// The bar of the song moves on between the seconds too, while somebody can see it.
    fn update_glide(&mut self) {
        let seen = (self.app.player || self.surface(Kind::Music).visible) && !self.full_screen && self.animated();
        let playing = self.app.song.as_ref().is_some_and(|s| s.playing && s.time.is_some());
        // The wave of what has been played moves while the song does, and goes down when it stops. Otherwise it is straight at once.
        let ripples = seen && !self.app.status.saver && (self.app.player || !wallpaper::covered());
        if !ripples {
            self.app.swell = 0.0;
        }
        // The slow steps of the widget rest behind a window. Those of the player in the island never do.
        let every = if ripples && (playing || self.app.swell > 0.0) { Some(RIPPLE) } else { (seen && playing && (self.app.player || !self.behind(Kind::Music))).then_some(100) };
        if every != self.gliding {
            self.gliding = every;
            let window = Some(self.surfaces[0].window);
            unsafe { if let Some(every) = every { SetTimer(window, GLIDE, every, None); } else { _ = KillTimer(window, GLIDE); } }
        }
    }

    /// Draws it again only when it has come half a pixel further, so a few times a second for an ordinary song.
    fn glide(&mut self) -> After {
        const WIDE: f32 = 420.0; // about as wide as the larger of the two bars
        let rippling = self.gliding == Some(RIPPLE);
        if rippling {
            let playing = self.app.song.as_ref().is_some_and(|s| s.playing && s.time.is_some());
            // All the way up or down in a little over a quarter of a second.
            self.app.swell = (self.app.swell + if playing { 0.13 } else { -0.13 }).clamp(0.0, 1.0);
            self.app.ripple = (self.app.ripple + 0.16) % std::f32::consts::TAU;
            if self.app.swell == 0.0 {
                self.update_glide();
            }
        }
        let Some((now, length)) = self.app.song.as_ref().and_then(|s| s.position()).filter(|p| p.1 > 0.0) else { return After::Nothing };
        let at = now / length * WIDE;
        if rippling || (at - self.glided).abs() >= 0.5 && self.app.scrub.is_none() {
            self.glided = at;
            if self.app.player {
                self.stale(Kind::Island);
            }
            self.stale(Kind::Music);
            self.draw();
        }
        After::Nothing
    }

    // ---------- placing ----------

    fn place_everything(&mut self) {
        let scale = unsafe { GetDpiForWindow(self.surfaces[0].window) }.max(96) as f32 / 96.0;
        if scale != self.scale || self.reload {
            if scale != std::mem::replace(&mut self.scale, scale) {
                // The icons of Start come again in the new size.
                self.programs.lock().unwrap().iter_mut().for_each(|p| p.icon = None);
                self.last_scan = None;
                self.load_programs(true);
            }
            self.reload = false;
            self.app.icon_cache.clear(); // another size or look, or an icon of the user's own
            pointer::wear(self.app.state.mac_pointer(), scale);
            let before = self.app.load_pins(&self.g, self.zoom(Kind::Dock));
            self.app.items.retain(|i| !self.blocked.contains(&i.launch));
            let windows = shell::app_windows();
            self.app.set_windows(&self.g, self.zoom(Kind::Dock), &windows, self.app.front);
            self.app.keep_icons(before);
        }
        self.screen = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        self.g.screen = (self.screen.0 as f32 / scale, self.screen.1 as f32 / scale);
        let area = sys::work_area();
        // A floating dock lies in the work area, which the taskbar of Windows narrows when it stands at a side and stays.
        let room = if self.app.stands() {
            if self.replaces_taskbar() { self.screen.1 } else { area.bottom - area.top }
        } else if self.app.wide() || self.replaces_taskbar() { self.screen.0 } else { area.right - area.left };
        self.app.room = room as f32 / self.zoom(Kind::Dock);
        self.app.desktop_size = (self.screen.0 as f32 / scale, self.screen.1 as f32 / scale);
        if self.behind.is_none() {
            self.g.load_wallpaper(&sys::wallpaper_path());
        }
        self.arrange();
    }

    fn arrange(&mut self) {
        self.arrange_windows(false);
    }

    /// The programs in the dock come and go with a movement when somebody can see it. True if any has.
    fn follow_row(&mut self) -> bool {
        let animated = self.animated() && !self.full_screen && self.surfaces.iter().any(|s| s.kind == Kind::Dock && s.shown && s.wanted);
        let changed = self.app.follow_row(animated);
        if self.app.row_moves() {
            self.start_moving();
        }
        changed
    }

    /// The left end of a dock that is this wide.
    fn dock_left(&self, wide: i32) -> i32 {
        let area = sys::work_area();
        let (left, end) = if self.replaces_taskbar() { (0, self.screen.0) } else { (area.left, area.right) };
        let beyond = ((view::SIDE - 2.0) * self.zoom(Kind::Dock)) as i32;
        match (self.app.state.edge(), self.app.state.along()) {
            _ if self.app.wide() => (self.screen.0 - wide).div_euclid(2),
            (2, _) => left,
            (3, _) => end - wide,
            (_, 0) => left - beyond,
            (_, 1) => (area.left + area.right - wide) / 2,
            _ => end - wide + beyond,
        }
    }

    /// And its upper end. The hidden taskbar still keeps its strip of the screen free, and the dock stands there.
    fn dock_top(&self, high: i32) -> i32 {
        let (area, replaces) = (sys::work_area(), self.replaces_taskbar());
        match self.app.state.edge() {
            1 if replaces => 0,
            1 => area.top,
            2.. if !replaces => area.top,
            _ => (if replaces { self.screen.1 } else { area.bottom }) - high,
        }
    }

    fn arrange_windows(&mut self, search_only: bool) {
        self.follow_row();
        let mut area = sys::work_area();
        let shadow = (view::SIDE * self.scale) as i32;
        let whole = area;
        let middle = |width: i32| (whole.left + whole.right - width) / 2;
        let (replaces, zoom) = (self.replaces_taskbar(), self.zoom(Kind::Dock));
        let (stands, edge, along) = (self.app.stands(), self.app.state.edge(), self.app.state.along());
        // The hidden taskbar still keeps its strip of the screen free, and the dock stands there.
        let floor = if replaces { unsafe { GetSystemMetrics(SM_CYSCREEN) } } else { area.bottom };
        let (dock_wide, dock_high) = self.pixels(Kind::Dock);
        let dock_top = self.dock_top(dock_high);
        let (left, end) = if replaces { (0, self.screen.0) } else { (area.left, area.right) };
        let dock_left = self.dock_left(dock_wide);
        // Glimt's own parts stay clear of the dock.
        let above_dock = if stands { floor + shadow - (10.0 * self.scale) as i32 } else { dock_top + (view::DOCK_TOP * zoom + 10.0 * self.scale) as i32 };
        let deep = (self.app.look().depth() * zoom).ceil() as i32;
        match edge {
            // Widgets have room beside a short dock over the taskbar of Windows.
            0 if replaces || self.app.long() => area.bottom = area.bottom.min(dock_top + (view::DOCK_TOP * zoom) as i32),
            0 => {}
            1 => area.top = area.top.max(dock_top + deep + (self.app.dock_top() * zoom) as i32),
            2 => area.left = area.left.max(dock_left + deep),
            _ => area.right = area.right.min(end - deep),
        }
        // Where a panel starts that stands beside the dock, or at its left end. The same at the other side.
        let away = (if stands { 14.0 } else { 2.0 } * self.scale) as i32;
        let first = if stands { area.left } else { left } + away - shadow;
        let last = if stands { area.right } else { end } - away + shadow;
        let below_dock = area.top + (2.0 * self.scale) as i32;
        // The sound panel shows as many programs as there is room for between the dock and the other end of the screen.
        let room = if edge == 1 && !stands { floor - below_dock } else { above_dock - area.top };
        self.app.mixer_room = room as f32 / self.zoom(Kind::Mixer);
        if !search_only {
            self.grown = GROWS.map(|kind| self.pixels(kind).1);
        }
        // At the top of the screen the dock goes first, and the island hangs below it.
        let dock_up = self.surface(Kind::Dock).wanted;
        let island = self.pixels(Kind::Island).0;
        let side = (view::SIDE * zoom) as i32;
        let meets = dock_left + side < middle(island) + island && dock_left + dock_wide - side > middle(island);
        let island_top = if edge == 1 && !(dock_up && meets) { whole.top } else { area.top };
        let layer = if replaces { HWND_TOPMOST } else { HWND_NOTOPMOST };
        // The stage of Alt+Tab lies over the dock, also when a window closes under it.
        if !search_only && !snip::is_open() && !self.switching.as_ref().is_some_and(|s| s.look > 0 && s.shown) {
            _ = unsafe { SetWindowPos(self.surfaces[0].window, Some(layer), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) };
        }
        let (mut right, mut top) = (area.right, area.top);
        let mut taken = vec![];
        // What is locked has its place before the others, which then have to give way.
        let mut order = Kind::ALL;
        order.sort_by_key(|kind| Kind::WIDGETS.contains(kind) && !self.app.state.locked.contains(kind.name()));
        for kind in order {
            if search_only && kind != Kind::Search {
                continue;
            }
            let (w, h) = self.pixels(kind);
            // The friend in the dock is placed after the dock, see `perch`, and the widgets do not make way for it.
            if !self.surface(kind).visible || matches!(kind, Kind::Splash | Kind::Windows | Kind::Switch) || kind == Kind::Buddy && self.app.state.perch {
                continue;
            }
            let dock_right = dock_left + dock_wide;
            let saved = self.app.state.positions.get(kind.name()).copied();
            let at = match (kind, saved) {
                (Kind::Dock, _) => (dock_left, dock_top),
                (Kind::Hills, _) => (0, floor - h), // the edge of the screen, whatever is saved
                (Kind::Island, _) if self.app.state.mac() => (0, 0),
                (Kind::Island, _) => (middle(w), island_top),
                (Kind::Search, _) if self.app.state.mac() && !self.app.search.spotlight => (middle(w), ((area.top + area.bottom - h) / 2).max(area.top)),
                (Kind::Search, _) if self.app.state.mac() => (middle(w), (self.screen.1 / 5).min(area.bottom - h).max(area.top)),
                (Kind::Mixer | Kind::Notices | Kind::Tray | Kind::Toolbox, _) if self.app.state.mac() => ((last - w).max(first), area.top.max((30.0 * self.scale) as i32) - (view::TOP * self.scale) as i32 + 5),
                (Kind::Search, _) if stands => (if edge == 2 { first } else { last - w }, area.top),
                (Kind::Search, _) => ([first, middle(w), last - w][if self.app.wide() { self.app.state.wide - 1 } else { along }], if edge == 1 { below_dock } else { (above_dock - h).max(area.top) }),
                (Kind::Mixer | Kind::Notices | Kind::Tray | Kind::Toolbox, _) if stands => (if edge == 2 { first } else { last - w }, (above_dock - h).max(area.top)),
                // Beside their buttons, at the right end of the dock.
                (Kind::Mixer | Kind::Notices | Kind::Tray | Kind::Toolbox, _) => ((dock_right - w).min(last - w).max(first), if edge == 1 { below_dock } else { (above_dock - h).max(area.top) }),
                (Kind::Settings, _) if self.app.state.mac() && self.app.prefs.zoomed =>
                    (middle(w), ((self.screen.1-h-(38.*self.scale) as i32)/2).max((30.*self.scale) as i32)),
                (Kind::Settings, Some((x, y))) => (x.min(area.right - w + shadow).max(area.left - shadow), y.min(area.bottom - h + shadow).max(area.top)),
                (Kind::Clean | Kind::Settings | Kind::Ask, _) => (middle(w), ((area.top + area.bottom - h) / 2).max(area.top)),
                (Kind::Menu, _) if self.app.strip.is_some() && self.app.state.picker == view::DEPTH => (middle(w), ((area.top + area.bottom - h) / 2).max(area.top)),
                (Kind::Menu, _) if self.app.strip.is_some() => (middle(w), (if edge == 1 { area.bottom - h + shadow } else { above_dock - h }).max(area.top)),
                (Kind::Menu, _) if self.app.ring.is_some() => {
                    let (x, y) = self.menu_at;
                    (((x - w / 2).min(area.right - w)).max(area.left), ((y - h / 2).min(area.bottom - h)).max(area.top))
                }
                (Kind::Menu, _) => {
                    let ((x, y), top) = (self.menu_at, (view::TOP * self.scale) as i32);
                    let y = if y + h - top > area.bottom { y - h + shadow } else { y - top };
                    let (x, y) = ((x - shadow).clamp(area.left, (area.right - w).max(area.left)), y.max(area.top));
                    // The dock lies above every other window, so a menu that reaches under it goes beside it.
                    let (dx, dy) = logic::beside_dock([x + shadow, y + top, x + w - shadow, y + h - shadow], [dock_left, dock_top, dock_left + dock_wide, dock_top + dock_high], edge);
                    (x + dx, y + dy)
                }
                // Kept on screen, because the screen may have become smaller since.
                (_, Some((x, y))) => (x.min(area.right - w).max(area.left), y.min(area.bottom - h).max(area.top)),
                (Kind::Trail, None) => (middle(w), if edge == 1 { area.bottom - h + shadow } else { above_dock - h }), // nothing fits above a dock at the top
                (Kind::Clock, None) => (middle(w), area.top + (110.0 * self.scale) as i32),
                _ => {
                    if top > area.top && top + h > area.bottom {
                        (right, top) = (right - w + shadow, area.top);
                    }
                    let at = (right - w, top);
                    top += h - shadow;
                    at
                }
            };
            let mut at = at;
            if Kind::WIDGETS.contains(&kind) && kind != Kind::Hills {
                // Compared by their glass, without the shadow around it.
                let head = (view::TOP * self.scale) as i32;
                let glass = [at.0 + shadow, at.1 + head, at.0 + w - shadow, at.1 + h - shadow];
                let place = logic::free_place(glass, &taken, [area.left, area.top, area.right, area.bottom], head);
                at = (at.0 + place[0] - glass[0], at.1 + place[1] - glass[1]);
                taken.push(place);
            }
            self.surface(kind).at = at;
        }
        if search_only {
            self.stale(Kind::Search);
        } else {
            self.perch();
            self.lay_friend();
            self.all_stale();
        }
    }

    fn toggle_widget(&mut self, kind: Kind) {
        let visible = !self.surface(kind).visible;
        self.surface(kind).visible = visible;
        if visible {
            self.app.state.hidden.remove(kind.name());
            self.fill_widgets();
        } else {
            self.app.state.hidden.insert(kind.name().into());
        }
        self.unsaved = true;
        self.save();
        self.update_shown();
        self.arrange();
        self.windows_changed();
    }

    /// The writing window has a new place or size.
    fn note_moved(&mut self, r: &RECT) {
        self.app.state.positions.insert(NOTE_CORNER.into(), (r.right, r.bottom));
        self.app.state.positions.insert(NOTE_SIZE.into(), (r.right - r.left, r.bottom - r.top));
        self.unsaved = true;
    }

    fn trail_changed(&mut self) {
        self.unsaved = true;
        self.save();
        self.stale(Kind::Trail);
        self.draw();
    }

    // ---------- pointer ----------

    // The popup is scaled inside a moving layered window. Win32 already
    // accounts for the translation when it sends client coordinates.
    fn local_pointer(&mut self, kind: Kind, x: i32, y: i32) -> (f32, f32) {
        let scale = if kind == Kind::Mixer && self.app.showing_controls() {
            view::controls_scale(self.surface(kind).progress.at)
        } else { 1. };
        let zoom = self.zoom(kind) * scale;
        (x as f32 / zoom, y as f32 / zoom)
    }

    fn pointer_moved(&mut self, window: HWND, (x, y): (i32, i32)) -> After {
        if window == self.stage {
            self.stage_pointed((x, y));
            return After::Nothing;
        }
        if window == self.edge {
            return self.reach();
        }
        let Some(kind) = self.kind_of(window) else { return After::Nothing };
        if kind == Kind::Switch {
            self.switch_pointed((x, y));
            return After::Nothing;
        }
        if self.app.ring.is_some() {
            // Whatever part of Glimt lies under the pointer, it still belongs to the ring.
            let place = self.surface(kind).at;
            self.aim_ring(POINT { x: place.0 + x, y: place.1 + y });
            return After::Nothing;
        }
        if let Some((target, i, from, pulled, out)) = self.lift.clone() {
            if !pulled && (x - from.0).abs().max((y - from.1).abs()) < (8.0 * self.scale) as i32 {
                return After::Nothing; // still a click
            }
            let zoom = self.zoom(Kind::Search);
            let at = (x as f32 / zoom, y as f32 / zoom);
            (self.lift, self.app.search.carried) = (Some((target.clone(), i, from, true, out)), Some(target));
            self.point_at(Some((Kind::Search, at.0, at.1)));
            // Carried off an open folder, that closes, so that the others can be reached.
            let on_sheet = self.surface(Kind::Search).hits.iter().any(|(area, action)| *action == Action::Sheet && contains(area, at.0, at.1));
            if self.app.search.open.is_some() && !on_sheet {
                self.open_folder(None);
            }
            self.stale(Kind::Search);
            self.draw();
            return After::Nothing;
        }
        if let Some((launch, from, pulled)) = self.holding.clone() {
            let Some(mut item) = self.app.items.iter().position(|i| i.launch == launch) else { return After::Nothing };
            if !pulled && (x - from.0).abs().max((y - from.1).abs()) < (8.0 * self.scale) as i32 {
                return After::Nothing; // still a click
            }
            // The app under the pointer, where the dock was drawn last, gives up its place.
            let (stands, count) = (self.app.stands(), self.app.items.len());
            let along = if stands { y } else { x } as f32 / self.zoom(Kind::Dock);
            let under = self.surface(Kind::Dock).hits.iter().find_map(|(area, action)| match action {
                Action::Item(j) if (if stands { area.top..area.bottom } else { area.left..area.right }).contains(&along) => Some(*j),
                _ => None,
            });
            if let Some(to) = under.filter(|to| *to != item && item < count && *to < count) {
                let moved = self.app.items.remove(item);
                self.app.items.insert(to, moved);
                item = to;
            }
            (self.holding, self.app.carried) = (Some((launch, from, true)), Some(item));
            self.stale(Kind::Dock);
            self.draw();
            return After::Nothing;
        }
        if let Some((dragged, dx, dy)) = self.drag {
            let at = pointer_now();
            let docked = dragged == Kind::Buddy && self.app.state.perch;
            if docked {
                let now = message_time();
                self.hand.push_back((at.x, at.y, now));
                while self.hand.front().is_some_and(|from| now.wrapping_sub(from.2) > HAND) {
                    self.hand.pop_front();
                }
            }
            // A click on the dock beside its icons is no move, and one on the friend in it is no throw.
            if (dragged == Kind::Dock || docked) && !self.dock_carried {
                let held = self.surface(dragged).at;
                let far = (at.x - held.0 - dx).abs().max((at.y - held.1 - dy).abs());
                if far < (12.0 * self.scale) as i32 {
                    return After::Nothing;
                }
                self.dock_carried = true;
                if docked {
                    self.lift();
                }
            }
            let (middle, near) = ((self.screen.0 - self.pixels(dragged).0) / 2, (14.0 * self.scale) as i32);
            let surface = self.surface(dragged);
            surface.at = (at.x - dx, at.y - dy);
            // The clock finds the middle of the screen by itself.
            if dragged == Kind::Clock && (surface.at.0 - middle).abs() < near {
                surface.at.0 = middle;
            }
            // The larger ones only get new glass when they are let go.
            // Without glass the picture is the same wherever it lies.
            if docked || matches!(dragged, Kind::Settings | Kind::Dock) || !surface.glassy { surface.moved = true } else { surface.stale = true }
            self.draw();
            return After::Nothing;
        }
        let at = self.local_pointer(kind,x,y);
        if self.sliding.is_some() {
            if kind == Kind::Mixer && self.app.showing_controls() {
                self.app.pointer = Some((kind,at.0,at.1));
            }
            self.slide(at.0);
            return After::Nothing;
        }
        if self.app.pointer.is_none_or(|p| p.0 != kind) {
            let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
            _ = unsafe { TrackMouseEvent(&mut track) };
        }
        self.point_at(Some((kind, at.0, at.1)));
        After::Nothing
    }

    fn pointer_left(&mut self) -> After {
        if self.app.ring.is_some() {
            return After::Nothing; // it still has a direction
        }
        // The pointer may already be over another part, whose move message came first.
        let at = pointer_now();
        let under = unsafe { WindowFromPoint(at) };
        if self.app.pointer.is_some_and(|p| self.kind_of(under) != Some(p.0)) {
            self.point_at(None);
        }
        After::Nothing
    }

    fn point_at(&mut self, pointer: Option<(Kind, f32, f32)>) {
        let old = self.app.pointer;
        // Windows reports a move after every redraw under the pointer, so drawing again without a change would never end.
        if pointer == old {
            return;
        }
        let slice = self.app.ring_pointed();
        let mut spot = |p: Option<(Kind, f32, f32)>| p.map(|(kind, x, y)| (kind, self.hit(kind, x, y).map(|(area, _)| (area.left, area.top))));
        let changed = spot(old) != spot(pointer);
        self.app.pointer = pointer;
        // The ring is one place to click, but each of its slices lights up.
        if self.app.ring.is_some() && self.app.ring_pointed() != slice {
            self.stale(Kind::Menu);
        }
        for (kind, ..) in old.into_iter().chain(pointer) {
            let spot = kind == Kind::Dock && (self.app.state.tap == view::SPOT || self.app.state.liquid() && self.app.look().name == "Liquid Glass")
                || kind == Kind::Mixer && self.app.showing_controls()
                || kind == Kind::Music && self.app.state.mac();
            if (changed || spot) && (kind.is_panel() || matches!(kind, Kind::Dock | Kind::Island) || Kind::WIDGETS.contains(&kind)) {
                self.stale(kind);
            }
        }
        // Coalesce mouse reports on the same piece of glass to one redraw per frame.
        if !changed && pointer.is_some_and(|(kind,..)| kind == Kind::Mixer && self.app.showing_controls()
            || kind == Kind::Music && self.app.state.mac()) {
            self.start_moving();
            return;
        }
        let bar = pointer.and_then(|(kind, x, y)| self.hit(kind, x, y)).filter(|(_, action)| *action == Action::Trail).map(|(area, _)| bar_at(&area, pointer.unwrap().1));
        if bar != self.app.trail_bar {
            self.app.trail_bar = bar;
            self.stale(Kind::Trail);
        }
        if old.into_iter().chain(pointer).any(|p| matches!(p.0, Kind::Dock | Kind::Island)) {
            self.start_moving();
        }
        if changed && !self.app.state.no_glance && self.glanced().is_some() {
            _ = unsafe { SetTimer(Some(self.surfaces[0].window), GLANCE, 50, None) };
        }
        self.draw();
    }

    // ---------- the windows of a program, over the dock ----------

    /// The program with open windows that the pointer is at in the dock.
    fn glanced(&mut self) -> Option<String> {
        let (_, x, y) = self.app.pointer.filter(|p| p.0 == Kind::Dock)?;
        let Action::Item(i) = self.hit(Kind::Dock, x, y)?.1 else { return None };
        self.app.items.get(i).filter(|item| !item.windows.is_empty()).map(|item| item.launch.clone())
    }

    fn glance_step(&mut self) -> After {
        let at = self.glanced();
        if self.glance.done.is_some() && self.glance.done != at {
            self.glance.done = None;
        }
        let busy = self.app.state.no_glance || self.full_screen || self.holding.is_some() || self.drag.is_some() || self.switching.is_some() || self.surfaces.iter().any(|s| s.visible && s.kind.is_popup());
        if busy || at.is_none() && self.glance.open.is_none() {
            self.glance.waits = None;
            self.end_glance();
            if at.is_none() {
                _ = unsafe { KillTimer(Some(self.surfaces[0].window), GLANCE) };
            }
            self.draw();
            return After::Nothing;
        }
        let now = Instant::now();
        if self.app.marked.is_some() && at.is_some() && at != self.glance.open {
            return self.take_mark(); // on to another program
        }
        match at {
            Some(program) if self.glance.open.as_ref() == Some(&program) => (self.glance.left, self.glance.waits) = (None, None),
            Some(program) if self.glance.done.as_ref() != Some(&program) => {
                self.glance.left = None;
                let since = self.glance.waits.as_ref().filter(|w| w.0 == program).map_or(now, |w| w.1);
                // From one program to the next it goes faster.
                if now - since >= Duration::from_millis(if self.glance.open.is_some() { 120 } else { 400 }) {
                    self.glance.waits = None;
                    self.start_glance(program);
                } else {
                    self.glance.waits = Some((program, since));
                }
            }
            _ => {
                self.glance.waits = None;
                let left = *self.glance.left.get_or_insert(now);
                if self.app.pointer.is_some_and(|p| p.0 == Kind::Windows) {
                    self.glance.left = None;
                } else if now - left > Duration::from_millis(250) {
                    if self.app.marked.is_some() {
                        return self.take_mark();
                    }
                    self.end_glance(); // there is time to come from the icon to the windows
                }
            }
        }
        // Windows come, go and get other names while they show.
        if let Some(program) = self.glance.open.clone() {
            let now = self.windows_of(&program);
            if now.iter().map(|w| w.0).ne(self.app.windows.iter().map(|w| w.0)) {
                self.start_glance(program);
            } else if now != self.app.windows {
                self.app.windows = now;
                self.stale(Kind::Windows);
            }
        }
        self.draw();
        After::Nothing
    }

    /// In an order that stays the same whichever is in front.
    fn windows_of(&self, program: &str) -> Vec<(HWND, String)> {
        let mut windows = self.app.items.iter().find(|item| item.launch == program).map_or(vec![], |item| item.windows.clone());
        windows.sort_by_key(|window| window.0 as isize);
        let room = (self.screen.0 as f32 / self.zoom(Kind::Windows) - 80.0) / (view::PICTURE.0 + view::PICTURE_GAP);
        windows.truncate((room as usize).clamp(1, view::PICTURES));
        windows.into_iter().map(|window| (window, media::title_of(window))).collect()
    }

    fn start_glance(&mut self, program: String) {
        let windows = self.windows_of(&program);
        let icon = self.app.items.iter().position(|item| item.launch == program).and_then(|i| self.place_of(Kind::Dock, Action::Item(i)));
        let (Some(icon), false) = (icon, windows.is_empty()) else { return self.end_glance() };
        // They share the room, so that as many are shown as in 0.11.1.
        let most = ((self.screen.0 as f32 / self.zoom(Kind::Windows) - 80.0) / windows.len() as f32 - 10.0).floor();
        self.app.windows_wide = windows.iter().map(|w| shell::shape_of(w.0).map_or(view::PICTURE.0, view::picture_wide).min(most)).collect();
        (self.app.windows, self.app.glancing) = (windows, true);
        let (dock, (w, h), zoom) = (self.dock_area(), self.pixels(Kind::Windows), self.zoom(Kind::Windows));
        // The icon that is pointed at grows out of the dock, and must not reach into the panel.
        let grown = if self.animated() { view::rises(self.app.state.play) * self.zoom(Kind::Dock) } else { 0.0 };
        let (side, top, gap) = ((view::SIDE * zoom) as i32, (view::TOP * zoom) as i32, (8.0 * self.scale + grown) as i32);
        let (x, y) = ((icon.left + icon.right) / 2, (icon.top + icon.bottom) / 2);
        let along = (x - w / 2).min(self.screen.0 - w + side).max(-side);
        let down = (y - h / 2).min(self.screen.1 - h + side).max(-top);
        let at = match self.app.state.edge() {
            0 => (along, dock.top - gap - h + side),
            1 => (along, dock.bottom + gap - top),
            2 => (dock.right + gap - side, down),
            _ => (dock.left - gap - w + side, down),
        };
        let place = |i: usize| {
            let r = self.app.picture_place(i);
            RECT { left: at.0 + (r.left * zoom) as i32, top: at.1 + (r.top * zoom) as i32, right: at.0 + (r.right * zoom) as i32, bottom: at.1 + (r.bottom * zoom) as i32 }
        };
        let places: Vec<(HWND, RECT)> = self.app.windows.iter().enumerate().map(|(i, w)| (w.0, place(i))).collect();
        let surface = self.surface(Kind::Windows);
        (surface.at, surface.visible, surface.from, surface.snapshot) = (at, true, Some((x as f32, y as f32)), None);
        self.glance.open = Some(program);
        self.glance.left = None;
        self.stale(Kind::Windows);
        self.stale(Kind::Dock);
        self.update_shown();
        self.draw();
        self.glance.pictures = None; // the old ones go first
        self.glance.pictures = shell::Pictures::new(&places, self.app.rounded()).ok();
        self.fade_pictures();
        self.start_moving();
    }

    /// The pictures come when their frames are almost in place.
    fn fade_pictures(&mut self) {
        let t = self.surface(Kind::Windows).progress.at;
        if let Some(pictures) = &self.glance.pictures {
            pictures.show((t - 0.6) / 0.4);
        }
        self.switch_fade();
    }

    fn end_glance(&mut self) {
        if self.glance.open.take().is_some() {
            (self.glance.pictures, self.glance.left, self.app.glancing, self.app.marked) = (None, None, false, None);
            self.stale(Kind::Dock);
            self.close(Kind::Windows);
            self.start_moving();
        }
    }

    /// The places to click are those of the latest painting, so nothing may wait for it when they are used.
    fn finish_painting(&mut self) {
        if self.unpainted {
            let patience = std::mem::replace(&mut self.patience, Duration::MAX);
            self.draw();
            self.patience = patience;
        }
    }

    fn hit(&mut self, kind: Kind, x: f32, y: f32) -> Option<(draw::Rect, Action)> {
        self.finish_painting();
        self.surface(kind).hits.iter().find(|(area, _)| contains(area, x, y)).copied()
    }

    fn pressed(&mut self, window: HWND, (x, y): (i32, i32)) -> After {
        let Some(kind) = self.kind_of(window) else { return After::Nothing };
        if !self.surface(kind).visible {
            return After::Nothing; // on its way out
        }
        let at = self.local_pointer(kind,x,y);
        (self.holding, self.app.carried) = (None, None); // a new press, so an old hold is over
        (self.lift, self.app.search.carried) = (None, None);
        self.point_at(Some((kind, at.0, at.1))); // a touch arrives without the pointer moving here first
        self.hand.clear();
        // Caught in the air it is in the hand at once, or letting go would be a click and leave it there.
        if kind == Kind::Buddy && self.toss.is_some() && !self.app.state.locked.contains(kind.name()) {
            (self.toss, self.drag, self.dock_carried) = (None, Some((kind, x, y)), true);
            unsafe { SetCapture(window) };
            self.lift();
            self.draw();
            return After::Nothing;
        }
        if kind == Kind::Search && self.app.search.naming.is_some() && !matches!(self.hit(kind, at.0, at.1), Some((_, Action::NameField))) {
            self.stop_naming();
            return After::Nothing; // and does nothing else
        }
        if let Some((area, action)) = self.hit(kind, at.0, at.1) {
            if kind == Kind::Mixer && self.app.showing_controls() && self.animated()
                && !matches!(action, Action::Bright | Action::Level(_)) {
                self.app.press_control(at.0, at.1);
                self.stale(Kind::Mixer);
                self.start_moving();
            }
            if matches!(action, Action::Level(_) | Action::Bright | Action::Seek | Action::Slide(_)) {
                let program = match action {
                    Action::Level(i) => self.app.mixer.get(i).map(|m| m.sound.program.clone()),
                    Action::Seek => Some(SONG.into()),
                    Action::Slide(which) => {
                        let value = which.value(&self.app.state);
                        self.app.pulling = Some((which, value, value));
                        Some(PULLED.into())
                    }
                    _ => Some(SCREEN.into()),
                };
                let Some(program) = program else { return After::Nothing };
                self.sliding = Some((program, area));
                unsafe { SetCapture(window) };
                self.slide(at.0);
                return After::Nothing;
            }
            if kind == Kind::Dock {
                self.glance.done = self.glanced();
                self.end_glance();
            }
            if kind == Kind::Dock && self.app.state.tap > 0 && self.animated() {
                self.app.tap = Some(view::Tap { x: at.0, y: at.1, item: if let Action::Item(i) = action { Some(i) } else { None }, t: 0.0 });
                self.stale(Kind::Dock);
                self.start_moving();
            }
            // An app starts when it is let go, so that it can be pulled to another place first.
            if kind == Kind::Dock && let Action::Item(i) = action {
                self.holding = Some((self.app.items[i].launch.clone(), (x, y), false));
                // The one in front is going to be minimised.
                if let [only] = self.app.items[i].windows[..] && !cfg!(test) && self.animated() && only == front_window() {
                    shell::prepare_flight(only);
                }
                unsafe { SetCapture(window) };
                return After::Nothing;
            }
            // So does a program in Start, where it can be carried to a folder. With the list alone there are none.
            if kind == Kind::Search && let Action::Result(i) = action && self.app.is_grid() && self.app.state.shelved()
                // Only what can be moved: a pinned program is often known by another address than in the list.
                && let Some(target) = self.app.search.results.get(i).map(|r| r.target.clone()).filter(|t| self.programs.lock().unwrap().iter().any(|p| p.target == *t))
            {
                self.lift = Some((target, i, (x, y), false, self.app.search.open.is_some()));
                unsafe { SetCapture(window) };
                return After::Nothing;
            }
            return self.act(action);
        }
        if Kind::WIDGETS.contains(&kind) && kind != Kind::Hills && !self.app.state.locked.contains(kind.name()) || !self.full_screen && (kind == Kind::Settings || kind == Kind::Dock && !self.app.wide()) {
            self.drag = Some((kind, x, y));
            unsafe { SetCapture(window) };
        }
        After::Nothing
    }

    fn released(&mut self) -> After {
        if self.sliding.take().is_some() {
            _ = unsafe { ReleaseCapture() };
            if let Some((which, value, before)) = self.app.pulling.take() {
                self.stale(Kind::Settings);
                if value != before {
                    self.try_out(which, before); // as it was, so that this is one step to take back
                    return self.act(Action::Set(which.setting(value)));
                }
            }
            let place = self.app.scrub.take().zip(self.app.song.as_ref().and_then(|s| s.position()));
            _ = self.pointer_left(); // the pointer may have been let go outside
            self.start_moving();
            if let Some((part, (_, length))) = place {
                return self.act(Action::Media(media::Command::Seek(length * part)));
            }
            self.stale(Kind::Island);
            self.stale(Kind::Music);
            self.draw();
        }
        if let Some((target, i, _, pulled, out)) = self.lift.take() {
            _ = unsafe { ReleaseCapture() };
            self.app.search.carried = None;
            if !pulled {
                // The list may have been read again while the button was held.
                let at = |r: &view::Found| r.target == target;
                let found = if self.app.search.results.get(i).is_some_and(at) { Some(i) } else { self.app.search.results.iter().position(at) };
                return found.map_or(After::Nothing, |i| self.act(Action::Result(i)));
            }
            self.drop_program(&target, out);
            return After::Nothing;
        }
        if let Some((launch, _, pulled)) = self.holding.take() {
            _ = unsafe { ReleaseCapture() };
            self.app.carried = None;
            if !pulled {
                let Some(item) = self.app.items.iter().position(|i| i.launch == launch) else { return After::Nothing };
                return self.act(Action::Item(item));
            }
            // The pinned ones keep their new order, also after a restart.
            if self.app.items.iter().any(|i| i.pinned) {
                self.app.state.pins = Some(self.app.items.iter().filter(|i| i.pinned).map(|i| i.launch.clone()).collect());
                self.unsaved = true;
                self.save();
            }
            self.stale(Kind::Dock);
            self.draw();
            return After::Nothing;
        }
        if let Some((kind, dx, dy)) = self.drag.take() {
            _ = unsafe { ReleaseCapture() };
            if kind == Kind::Dock && !std::mem::take(&mut self.dock_carried) {
                return After::Nothing;
            }
            // The friend of the dock has no place to save. Not carried, the press was only a click.
            if kind == Kind::Buddy && self.app.state.perch {
                if std::mem::take(&mut self.dock_carried) {
                    self.let_go();
                }
                return After::Nothing;
            }
            if kind == Kind::Dock {
                let (pointer, at) = (pointer_now(), self.surface(Kind::Dock).at);
                self.arrange();
                let home = self.surface(Kind::Dock).at;
                let carried = (at.0 - home.0).abs().max((at.1 - home.1).abs()) > (30.0 * self.scale) as i32;
                let mut place = if carried { logic::dropped_at((pointer.x, pointer.y), self.screen) } else { self.app.state.place };
                // A long dock is taken anywhere along its edge, so the place there says nothing, and dropped on itself it stays.
                if self.app.long() {
                    let own = self.dock_area();
                    let stays = (own.left..own.right).contains(&pointer.x) && (own.top..own.bottom).contains(&pointer.y);
                    place = if stays { self.app.state.place } else { logic::place_at(logic::PLACES[place].0, self.app.state.along()) };
                }
                return self.set(Setting::Place(place));
            }
            _ = (dx, dy);
            let at = self.surface(kind).at;
            self.app.state.positions.insert(kind.name().into(), at);
            self.arrange(); // moves it aside if it was dropped on another part
            self.draw();
            let at = self.surface(kind).at;
            self.app.state.positions.insert(kind.name().into(), at);
            self.unsaved = true;
            self.save();
        }
        After::Nothing
    }

    fn act(&mut self, action: Action) -> After {
        // Where it was clicked, before that has closed. The dock looks after itself.
        let pointed = self.app.pointer.map(|p| p.0);
        let from = pointed.into_iter().chain(Kind::ALL).filter(|kind| *kind != Kind::Dock).find_map(|kind| Some((kind, self.place_of(kind, action)?))).filter(|_| self.animated() && !self.full_screen);
        let after = self.carry_out(action);
        if matches!(after, After::Launch(_)) {
            // The windows of the last listing: asking again here would hold up the start.
            self.launched = Some((Instant::now(), self.last_front, self.others.iter().map(|w| w.0 as isize).collect()));
        }
        match (after, from) {
            // Also one that is only behind the others. The one in front has nowhere to come from.
            (After::Show(window), Some((Kind::Island, _))) if window != self.last_front || unsafe { IsIconic(window) }.as_bool() => {
                let (style, pace, pill) = (shell::UNFOLDS[self.app.state.unfold], self.app.state.pace, self.island_pill());
                if style == shell::BECOME {
                    self.reborn = Some(Instant::now() + Duration::from_secs_f32(shell::flight_time(style, pace) + 0.1));
                    self.pops = true;
                    self.surface(Kind::Island).from = Some(((pill.left + pill.right) as f32 / 2.0, (pill.top + pill.bottom) as f32 / 2.0));
                    self.update_shown();
                }
                After::Unfold(window, pill, self.surface(Kind::Island).window, style, pace)
            }
            // Windows would let it grow out of the taskbar, which is not there.
            (After::Show(window), Some((_, from))) if unsafe { IsIconic(window) }.as_bool() => After::Fly(window, from, true, self.app.state.flight, self.app.state.pace),
            (After::Launch(target), Some((Kind::Island, _))) if !self.app.state.mac() => {
                self.start_splash_of(self.island_pill(), &target);
                After::Launch(target)
            }
            (after, _) => after,
        }
    }

    /// Where the island is on the screen, a little narrower than it looks, so that what comes from behind it does not show at the round ends.
    fn island_pill(&self) -> RECT {
        let (Some(surface), zoom) = (self.surfaces.iter().find(|s| s.kind == Kind::Island), self.zoom(Kind::Island)) else { return RECT::default() };
        let (middle, half) = (self.app.size(Kind::Island).0 / 2.0, (self.app.pill + (self.app.open_pill() - self.app.pill) * self.app.open) * 0.42);
        let place = |x: f32, y: f32| (surface.at.0 + (x * zoom) as i32, surface.at.1 + (y * zoom) as i32);
        let ((left, top), (right, bottom)) = (place(middle - half, 8.0), place(middle + half, 46.0));
        RECT { left, top, right, bottom }
    }

    /// The splash for something that is known by its address only. Pages on the web and in the settings have no picture.
    fn start_splash_of(&mut self, from: RECT, target: &str) {
        if target.contains(r":\") || target.starts_with("shell:") {
            let known = self.programs.lock().unwrap().iter().find(|p| p.target == target).map(|p| p.name.clone());
            self.start_splash(Some(from), target, known.unwrap_or_else(|| sys::name_of(target)));
        }
    }

    /// Brings a program forward that Windows opened behind the others, unless the user has gone on to something else meanwhile.
    // shortcut: takes the first new window within 15 s, so a window that another program happens to open then comes forward instead
    fn bring_launched(&mut self, windows: &[(HWND, String)], front: HWND) {
        let Some((since, before, open)) = &self.launched else { return };
        let new = windows.iter().map(|w| w.0).find(|w| !open.contains(&(w.0 as isize)));
        if since.elapsed() > Duration::from_secs(15) || new == Some(front) || self.own_front && self.popup_since > *since || !self.own_front && front != *before && !wallpaper::is_desktop(front) {
            self.launched = None;
        } else if let Some(new) = new.filter(|_| !cfg!(test)) {
            self.launched = None;
            let new = new.0 as isize;
            std::thread::spawn(move || shell::show_window(HWND(new as _))); // Glimt is in the middle of a message here
        }
    }

    fn carry_out(&mut self, action: Action) -> After {
        let open = self.surface(Kind::Menu).visible.then_some(self.menu_at);
        // The menu has done its work, whatever was chosen.
        if !matches!(action, Action::RingPick | Action::StripTo(_) | Action::StripKeep) {
            self.close(Kind::Menu); // the ring is in it, and closes it itself
        }
        let focus = &mut self.app.focus;
        match action {
            Action::MacOpen(path) => {
                if self.surface(Kind::Mixer).visible { self.close(Kind::Mixer); }
                return After::Launch(path.into());
            }
            Action::Finder => return match self.app.finder() {
                Some(i) => self.carry_out(Action::Item(i)),
                None => After::Launch("explorer.exe".into()),
            },
            Action::MacMenu(index) => {
                let at = (self.place_of(Kind::Island, action).map_or(6, |r| r.left), (31.0 * self.scale) as i32);
                if open == Some(at) {
                    return self.dismiss(Kind::Menu); // a second click on its title
                }
                let app = self.app.mac_app().map(|item| (item.name.clone(), item.launch.clone()));
                self.app.menu = view::mac_menu(index, app.as_ref().map(|a| a.0.as_str()));
                if let Some((_, launch)) = app {
                    self.menu_program = launch;
                }
                self.menu_at = at;
                self.stale(Kind::Menu);
                return self.open(Kind::Menu);
            }
            Action::Line => {}
            Action::MacKeys(..) | Action::MacWindow(_) => {
                // The window that was used last, if the program has several.
                let Some(item) = self.app.items.iter().find(|i| i.launch == self.menu_program) else { return After::Nothing };
                let Some(window) = item.windows.iter().copied().find(|w| *w == self.last_front).or(item.windows.first().copied()) else { return After::Nothing };
                return match action {
                    Action::MacKeys(key, with) => After::Keys(window, key, with),
                    Action::MacWindow(1) => After::Minimise(window),
                    Action::MacWindow(what) => After::Window(window, what),
                    _ => After::Nothing,
                };
            }
            Action::Reveal => {
                let program = self.app.items.iter().find(|i| i.launch == self.menu_program).map(|i| i.program.clone());
                return program.filter(|p| Path::new(p).is_absolute()).map_or(After::Nothing, After::Reveal);
            }
            Action::MacZoom => {
                self.app.prefs.zoomed ^= true;
                self.stale(Kind::Settings);
                self.arrange();
                self.draw();
                return After::Focus(self.surface(Kind::Settings).window);
            }
            Action::MacMinimise => return self.dismiss(Kind::Settings),
            Action::MacHistory(forward) => {
                let current=self.app.current_page();
                if let Some(page)=self.app.prefs.go(current,forward) {
                    if self.animated() {
                        self.app.sidebar=Some(Spring::resting(self.app.sidebar_index()));
                        self.app.selection=Some((current,page,0.));
                        self.start_moving();
                    }
                    return self.set(page);
                }
                return After::Nothing;
            }
            Action::MacWifi | Action::MacBluetooth => {
                let page = if action == Action::MacWifi { Page::Networks } else { Page::Devices };
                if self.surface(Kind::Mixer).visible && self.app.page == Some(page) {
                    return self.dismiss(Kind::Mixer);
                }
                self.close(Kind::Mixer);
                self.app.quick = true;
                self.app.mac_edit = false;
                let after = self.toggle(Kind::Mixer);
                self.carry_out(Action::Page(Some(page)));
                return after;
            }
            Action::Classic(i) => {
                if cfg!(test) { return After::Nothing; }
                self.dressing = true;
                return self.work_with_pictures(pictures::Job::Classic(i));
            }
            Action::MacRecord => {
                self.close(Kind::Mixer);
                if !shell::recording_picker() && !cfg!(test) {
                    return After::Launch("SnippingTool.exe".into());
                }
            }
            Action::MacEditControls => {
                self.close(Kind::Mixer);
                self.app.quick=true;
                self.app.mac_edit=true;
                return self.toggle(Kind::Mixer);
            }
            Action::MacEdit(tool) => {
                if let Some(i) = tool {
                    self.app.state.mac_tools ^= 1 << i;
                    self.unsaved = true;
                    self.save();
                } else { self.app.mac_edit ^= true; }
                self.app.keyboard = None;
                self.stale(Kind::Mixer);
                self.draw();
            }
            Action::Spotlight => {
                if self.surface(Kind::Search).visible { return self.dismiss(Kind::Search); }
                self.app.search = Default::default();
                self.app.search.spotlight = true;
                self.load_programs(true);
                self.find();
                return self.open(Kind::Search);
            }
            Action::Search => return self.toggle(Kind::Search),
            Action::Mixer | Action::Quick => {
                let quick = action == Action::Quick;
                if self.surface(Kind::Mixer).visible && self.app.quick != quick {
                    self.close(Kind::Mixer); // the other one takes its place
                }
                self.app.mac_edit = false;
                self.app.quick = quick;
                if quick {
                    (self.app.layouts, self.app.layout) = (sys::keyboard_layouts(), sys::keyboard_layout(self.last_front));
                }
                return self.toggle(Kind::Mixer);
            }
            Action::Keyboard(false) => return After::Launch("ms-settings:regionlanguage".into()),
            Action::Keyboard(true) => {
                let layouts = &self.app.layouts;
                let at = layouts.iter().position(|l| l.0 == self.app.layout).unwrap_or(0);
                if let Some(next) = layouts.get((at + 1) % layouts.len().max(1)).map(|l| l.0) {
                    // The program that was written in before the panel opened, or Glimt itself.
                    sys::switch_keyboard(if self.last_front.is_invalid() { self.surfaces[0].window } else { self.last_front }, next);
                    self.app.layout = next;
                    self.stale(Kind::Mixer);
                    self.draw();
                }
            }
            Action::Notices => return self.toggle(Kind::Notices),
            Action::Tray => return self.toggle(Kind::Tray),
            Action::TrayIcon(i) => self.click_tray(i, false),
            Action::Settings => return self.toggle(Kind::Settings),
            Action::SettingsAt(page) => {
                if self.app.state.mac() && self.surface(Kind::Settings).visible && self.app.news.is_none() {
                    if let Some(tab)=page {
                        self.carry_out(Action::Set(Setting::Tab(tab)));
                    }
                    return After::Focus(self.surface(Kind::Settings).window);
                }
                if let Some(page) = page {
                    self.app.tab = page;
                    self.app.show_chosen();
                    self.stale(Kind::Settings);
                }
                return self.toggle(Kind::Settings);
            }
            Action::Screen => return After::Launch("ms-settings:display".into()),
            Action::Ring => return self.open_ring(POINT { x: self.menu_at.0, y: self.menu_at.1 }),
            Action::RingPick => return self.pick_ring(),
            Action::StripTo(place) => self.turn_strip(place),
            Action::StripKeep => return self.keep_strip(),
            Action::Snip(tool) => {
                // A panel would be in the picture, so it goes at once and without its movement.
                let mut waited = false;
                for i in 0..self.surfaces.len() {
                    let kind = self.surfaces[i].kind;
                    if kind.is_popup() && (self.surfaces[i].visible || self.surfaces[i].shown) {
                        self.close(kind);
                        let surface = &mut self.surfaces[i];
                        waited |= surface.shown;
                        (surface.shown, surface.wanted, surface.progress, surface.snapshot) = (false, false, Spring::default(), None);
                        _ = unsafe { ShowWindow(surface.window, SW_HIDE) };
                        self.forget(kind);
                    }
                }
                return if cfg!(test) { After::Nothing } else { After::Snip(tool, waited) };
            }
            Action::WindowsMenu => desktop::windows_menu(POINT { x: self.menu_at.0, y: self.menu_at.1 }),
            Action::Clean => return self.toggle(Kind::Clean),
            Action::Close(Kind::Settings) if self.app.state.mac() => {
                self.app.prefs=Default::default();
                self.stale(Kind::Island);
                return self.dismiss(Kind::Settings);
            }
            Action::Close(kind) => return self.dismiss(kind),
            Action::Toolbox => return self.toggle(Kind::Toolbox),
            Action::Tool(tab) => return self.open_tools(Some(tab)),
            Action::Clip(_) | Action::PinClip(_) | Action::ClipKind(_) | Action::ForgetClips => return self.clip_act(action),
            Action::Todo(_) | Action::TodoUp(_) | Action::TodoDrop(_) | Action::TodoClear | Action::TodoFile => return self.todo_act(action),
            Action::Set(setting) => {
                const MOST: usize = 40;
                let animated = self.animated() && self.surface(Kind::Settings).visible;
                let section = self.app.sidebar_index();
                let before=self.app.current_page();
                let mut from = before;
                // Only what the user has chosen can be taken back, not what follows from it or happens by itself.
                if let Some(back) = self.app.back_from(setting) {
                    from = match setting {
                        Setting::Edge(_) => Setting::Edge(self.app.state.edge()),
                        Setting::Along(_) => Setting::Along(self.app.state.along()),
                        _ => back.settings.first().copied().unwrap_or(from),
                    };
                    self.app.undo.push(back);
                    let many = self.app.undo.len().saturating_sub(MOST);
                    self.app.undo.drain(..many);
                }
                // An explicit choice of Bubbles restores its tiles even after choosing hover-only icons.
                if let Setting::Look(i) = setting && look::LOOKS[i].tiles == look::Tile::Bubble && self.app.state.no_tiles {
                    self.app.state.no_tiles = false;
                    self.app.state.no_hover = false;
                }
                if animated && !matches!(setting, Setting::Still) {
                    self.app.selection = Some((from, setting, 0.0));
                    self.app.sidebar.get_or_insert_with(|| Spring::resting(section));
                    self.start_moving();
                }
                let after = self.set(setting);
                if let Setting::Look(i) = setting && look::LOOKS[i].tiles == look::Tile::Bubble && self.app.state.no_tiles {
                    self.set(Setting::Behind(0)); // leaving the glass dock brought the old choice back
                }
                // The glass dock comes with the style only when the style is chosen by hand.
                if let Setting::Look(_) = setting && !self.app.state.liquid() {
                    self.app.state.bring_glass_dock();
                    if self.app.state.liquid() {
                        self.unsaved = true;
                        self.save();
                        self.redock();
                        self.draw();
                    }
                }
                if self.app.state.mac() && matches!(setting,Setting::Gallery(_)|Setting::Tab(_)|Setting::OwnReady(_)|Setting::Found(_)) {
                    self.app.prefs.visit(before,self.app.current_page());
                    self.stale(Kind::Settings);
                }
                if let Setting::Look(i) = setting && let Some(n) = pictures::paired(self.app.state.pair_wallpaper, look::LOOKS[i].name) {
                    return self.carry_out(Action::Classic(n));
                }
                return after;
            }
            Action::Yes => return self.answer(true),
            Action::No => return self.answer(false),
            Action::Other => {
                let question = self.question.take();
                self.close(Kind::Ask);
                return match question {
                    Some(Question::Note(window, _)) => After::Note(window, note::Then::Discard),
                    Some(Question::Update) => self.update.as_ref().map_or(After::Nothing, |new| After::Launch(new.page())),
                    _ => After::Nothing,
                };
            }
            Action::Quit => return After::Quit(false),
            Action::PowerMenu => self.app.search.power ^= true,
            Action::Power(power @ (Power::Lock | Power::Sleep)) => {
                self.close(Kind::Search);
                self.close(Kind::Mixer);
                return After::Power(power);
            }
            Action::Power(power) => {
                let (title, yes) = if power == Power::Off { (t("Stänga av datorn?"), t("Stäng av")) } else { (t("Starta om datorn?"), t("Starta om")) };
                return self.ask(title.into(), t("Spara det du håller på med först. Program med osparat arbete får fråga innan datorn stängs.").into(), yes, Some(Question::Power(power)));
            }
            Action::Icon(true) => return After::ChooseIcon(self.menu_program.clone()),
            Action::Icon(false) => self.set_icon(&self.menu_program.clone(), None),
            Action::HideProgram => {
                let place = self.app.items.iter().position(|i| i.launch == self.menu_program);
                return place.map_or(After::Nothing, |i| self.set(Setting::App(i)));
            }
            Action::CloseProgram => shell::quit(self.app.items.iter().filter(|i| i.launch == self.menu_program).flat_map(|i| i.windows.iter().copied()).collect()),
            Action::Half(left) => {
                let others = self.app.items.iter().enumerate().filter(|(_, item)| item.launch != self.menu_program && !item.windows.is_empty());
                let mut menu: Vec<_> = others.take(9).map(|(i, item)| ("\u{E745}", fill("Bredvid {}", &item.name), Action::Beside(Some(i), left))).collect();
                if menu.is_empty() {
                    return self.carry_out(Action::Beside(None, left));
                }
                menu.push((if left { "\u{E90C}" } else { "\u{E90D}" }, t("Inget bredvid").into(), Action::Beside(None, left)));
                self.app.menu = menu;
                self.stale(Kind::Menu);
                return self.open_panel(Kind::Menu, true);
            }
            Action::Beside(other, left) => {
                let first = |item: &view::Item| item.windows.first().copied();
                let own = self.app.items.iter().find(|i| i.launch == self.menu_program).and_then(first);
                let other = other.and_then(|i| self.app.items.get(i)).and_then(first);
                // The chosen one last, because it keeps the keyboard.
                shell::snap(other.map(|window| (window, !left)).into_iter().chain(own.map(|window| (window, left))).collect());
            }
            Action::Pin(true) => return self.check_and_pin(self.menu_program.clone()),
            Action::Pin(false) => {
                self.pin(&self.menu_program.clone(), false);
                return self.resume_search();
            }
            Action::Wifi | Action::Bluetooth => {
                if let Some(outside) = &mut self.app.outside {
                    let radio = if action == Action::Wifi { &mut outside.wifi } else { &mut outside.bluetooth };
                    let on = !radio.unwrap_or(false);
                    *radio = Some(on); // shown at once, and corrected if Windows refuses
                    self.ask_windows(if action == Action::Wifi { Job::Wifi(on) } else { Job::Bluetooth(on) });
                }
                self.stale(Kind::Mixer);
            }
            Action::Page(page) => {
                (self.app.page, self.app.joining, self.app.keyboard) = (page, None, None);
                self.app.nearby.message = "";
                self.nearby.lock().unwrap().message = "";
                if page == Some(Page::New) {
                    self.app.nearby.fresh = None; // what was there last time may be gone
                }
                self.look_around(true);
                self.stale(Kind::Mixer);
                self.arrange();
            }
            Action::Device(i) => {
                let Some(device) = self.app.nearby.devices.as_ref().and_then(|d| d.get(i)).cloned() else { return After::Nothing };
                let on = !device.connected;
                self.connect(device.name.clone(), net::Job::Connect(device, on));
                self.stale(Kind::Mixer);
            }
            Action::Pair(i) => {
                let Some(fresh) = self.app.nearby.fresh.as_ref().and_then(|f| f.get(i)).cloned() else { return After::Nothing };
                self.connect(fresh.name.clone(), net::Job::Pair(fresh));
                self.stale(Kind::Mixer);
            }
            Action::Forget(i) if self.app.page == Some(Page::Devices) => {
                let Some(device) = self.app.nearby.devices.as_ref().and_then(|d| d.get(i)).cloned() else { return After::Nothing };
                return self.ask(fill("Ta bort {}?", &device.name), t("Den måste parkopplas igen för att fungera med datorn.").into(), t("Ta bort"), Some(Question::Unpair(device)));
            }
            Action::Forget(i) => {
                let Some(network) = self.app.nearby.networks.as_ref().and_then(|n| n.get(i)).cloned() else { return After::Nothing };
                return self.ask(fill("Glömma {}?", &network.name), t("Datorn ansluter inte själv längre, och lösenordet behövs nästa gång.").into(), t("Glöm"), Some(Question::Forget(network)));
            }
            Action::Network(i) => {
                let Some(network) = self.app.nearby.networks.as_ref().and_then(|n| n.get(i)).cloned() else { return After::Nothing };
                if network.connected {
                    self.connect(network.name, net::Job::Leave);
                } else if network.profile.is_empty() && network.lock != net::Lock::Open {
                    (self.app.joining, self.app.keyboard) = (Some((network, String::new())), None);
                } else {
                    self.connect(network.name.clone(), net::Job::Join(network, String::new()));
                }
                self.stale(Kind::Mixer);
                self.arrange();
            }
            Action::Join(yes) => {
                if let Some((network, password)) = self.app.joining.take_if(|(network, password)| !yes || network.accepts(password))
                    && yes
                {
                    self.connect(network.name.clone(), net::Job::Join(network, password));
                }
                self.app.keyboard = None;
                self.stale(Kind::Mixer);
                self.arrange();
            }
            Action::More => {
                let page = if matches!(self.app.page, Some(Page::Devices | Page::New)) { "ms-settings:bluetooth" } else { "ms-settings:network" };
                self.close(Kind::Mixer);
                return After::Launch(page.into());
            }
            Action::AllowPlace => {
                self.close(Kind::Mixer);
                return After::Launch("ms-settings:privacy-location".into());
            }
            Action::AllowNotices => {
                self.close(Kind::Notices);
                return After::Launch("ms-settings:privacy-notifications".into());
            }
            Action::Notice(i) => {
                let target = self.app.outside.as_ref().and_then(|o| o.notices.get(i)).map(|n| n.target.clone()).unwrap_or_default();
                self.close(Kind::Notices);
                return After::Launch(target);
            }
            Action::Dismiss(_) | Action::DismissAll => {
                if let Some(outside) = &mut self.app.outside {
                    let gone = if let Action::Dismiss(i) = action { (i < outside.notices.len()).then(|| outside.notices.remove(i)).into_iter().collect() } else { std::mem::take(&mut outside.notices) };
                    self.ask_windows(Job::Dismiss(gone));
                }
                self.arrange();
            }
            Action::Installed => {
                self.close(Kind::Settings);
                return After::Launch("ms-settings:appsfeatures".into());
            }
            Action::Item(i) => {
                // The windows of the file manager come from Finder in the Mac style.
                let place = self.place_of(Kind::Dock, action).or_else(|| self.place_of(Kind::Dock, Action::Finder)).filter(|_| self.animated() && !self.full_screen);
                let Some(item) = self.app.items.get(i) else { return After::Nothing };
                // Once all is minimised Windows may leave the keyboard with a minimised window, which is then not in front for the user.
                let front = Some(unsafe { GetForegroundWindow() }).filter(|w| !unsafe { IsIconic(*w) }.as_bool()).unwrap_or_default();
                let after = match item.windows[..] {
                    [] => {
                        let (launch, name) = (item.launch.clone(), item.name.clone());
                        if !self.app.state.liquid() {
                            let lift = &mut self.app.items[i].lift;
                            // The hop goes up from where the icon is under the pointer, also one that does not grow there.
                            if self.app.state.play == view::NO_PLAY && self.app.pointer.is_some_and(|p| p.0 == Kind::Dock) {
                                lift.at = 1.0;
                            }
                            lift.speed += 17.0; // a hop
                        }
                        self.start_splash(place, &launch, name);
                        self.draw();
                        After::Launch(launch)
                    }
                    [only] if only == front => After::Minimise(only),
                    [.., last] if item.windows.contains(&front) => After::Show(last), // the next window of the same program
                    [first, ..] => After::Show(first),
                };
                let (style, pace) = (self.app.state.flight, self.app.state.pace);
                return match (after, place) {
                    (After::Minimise(window), Some(icon)) => After::Fly(window, icon, false, style, pace),
                    (After::Show(window), Some(icon)) if unsafe { IsIconic(window) }.as_bool() => After::Fly(window, icon, true, style, pace),
                    (after, _) => after,
                };
            }
            Action::PinWindow => {
                let window = self.app.items.iter().find(|i| i.launch == self.menu_program).and_then(|i| i.windows.first().copied());
                if let Some(window) = window.filter(|_| !cfg!(test)) {
                    return After::Pin(window, None);
                }
            }
            Action::Switch(i) => {
                self.switch_choose(i);
                return self.switch_pick();
            }
            Action::SwitchClose(i) => self.switch_close(i),
            Action::Window(i) => {
                let Some(window) = self.app.windows.get(i).map(|w| w.0) else { return After::Nothing };
                self.glance.done = self.glance.open.clone();
                self.end_glance();
                self.draw();
                return After::Show(window);
            }
            Action::CloseWindow(i) => {
                if let Some(window) = self.app.windows.get(i).filter(|_| !cfg!(test)) {
                    shell::close(window.0); // its picture goes when it has
                }
            }
            Action::Letter(line) => self.app.search.scroll = line.min(self.app.last_scroll()),
            Action::CloseFolder => self.open_folder(None),
            Action::MoveMenu(from) => return self.move_menu(from),
            Action::NameField => {}
            Action::NewFolder => {
                self.start_naming(None, vec![self.menu_program.clone()]);
                return self.resume_search();
            }
            Action::RenameFolder => {
                let id = self.menu_program.strip_prefix(view::FOLDER).map(String::from);
                self.start_naming(id, vec![]);
                return self.resume_search();
            }
            Action::RemoveFolder => {
                if let Some(id) = self.menu_program.strip_prefix(view::FOLDER).map(String::from) {
                    self.app.state.remove_folder(&id);
                    self.unsaved = true;
                    self.save();
                }
                return self.resume_search();
            }
            Action::MoveTo(i) => {
                if let Some(folder) = self.menu_folders.get(i).cloned() {
                    self.move_program(&self.menu_program.clone(), Some(&folder).map(String::as_str).filter(|f| !f.is_empty()));
                }
                return self.resume_search();
            }
            Action::Sheet => {}
            Action::Result(i) => {
                let Some((target, name)) = self.app.search.results.get(i).map(|r| (r.target.clone(), r.name.clone())) else { return After::Nothing };
                if let Some(id) = target.strip_prefix(view::FOLDER) {
                    self.open_folder(Some(id.into()));
                    return After::Nothing;
                }
                if let Some(answer) = target.strip_prefix(view::COPY).map(String::from) {
                    if !cfg!(test) {
                        shell::with_clips(move || _ = snip::copy_text(&answer)); // a test leaves what the user has copied alone
                    }
                    return self.dismiss(Kind::Search);
                }
                if let Some(what) = target.strip_prefix(commands::DO) {
                    return self.command(what);
                }
                // A pinned program that is open comes forward instead of starting again.
                let open = self.app.items.iter().find(|item| item.launch == target).and_then(|item| item.windows.first().copied());
                if open.is_none() && (target.contains(r":\") || target.starts_with("shell:")) {
                    self.start_splash(self.place_of(Kind::Search, action), &target, name.clone());
                }
                if !self.app.state.paused && !self.app.state.used.contains_key(&name.to_lowercase()) && target.starts_with("shell:") {
                    self.app.state.use_program(target.trim_start_matches(r"shell:AppsFolder\"), sys::seconds()); // some have another name in front than in Start
                    self.unsaved = true;
                }
                self.close(Kind::Search);
                self.draw();
                return open.map_or(After::Launch(target), After::Show);
            }
            Action::Boxed(b, i) => {
                let Some(path) = self.app.boxes.get(b).and_then(|files| files.get(i)).map(|file| file.target.clone()) else { return After::Nothing };
                self.app.pointer = None; // what opens comes over it, and Windows does not say that the pointer left
                self.stale(Kind::Box(b));
                self.draw();
                return After::Launch(path);
            }
            Action::DesktopFolder => return sys::desktop_folders()[0].clone().map_or(After::Nothing, After::Launch),
            Action::Often(i) => {
                let Some((target, name)) = self.app.often.get(i).map(|program| (program.target.clone(), program.name.clone())) else { return After::Nothing };
                // The dock can know the same program by its shortcut, its file or its name; an open one comes forward instead of starting again.
                let file = shell::shortcut_target(&target).unwrap_or_else(|| target.clone());
                let open = self.app.items.iter().find(|item| item.launch == target || item.program.eq_ignore_ascii_case(&file) || item.name.eq_ignore_ascii_case(&name)).and_then(|item| item.windows.first().copied());
                if open.is_none() {
                    self.start_splash(self.place_of(Kind::Often, action), &target, name);
                }
                self.app.pointer = None; // the program comes over it, and Windows does not say that the pointer left
                self.stale(Kind::Often);
                self.draw();
                return open.map_or(After::Launch(target), After::Show);
            }
            Action::Timer(minutes) => {
                let (work, minutes) = if minutes == view::POMODORO { (true, 25) } else { (false, minutes) };
                let total = Duration::from_secs(minutes as u64 * 60);
                self.app.timer = (minutes > 0).then(|| view::Timer { until: Instant::now() + total, total, work, pause: false });
                self.stale(Kind::Island);
                self.stale(Kind::Toolbox);
                self.draw();
            }
            Action::EndHog(i) => {
                if i < self.app.hogs.len() {
                    shell::end_program(&self.app.hogs.remove(i).ids);
                    self.stale(Kind::Hogs);
                    self.draw();
                }
            }
            Action::Bin => return After::Launch("shell:RecycleBinFolder".into()),
            Action::EmptyBin => {
                return After::EmptyBin(self.surfaces[0].window); // the next look at the bin shows what came of it
            }
            Action::Mute(i) => {
                let Some(program) = self.app.mixer.get(i).map(|m| m.sound.program.clone()) else { return After::Nothing };
                self.change_sound(&program, |sound| sound.muted ^= true);
            }
            Action::Speaker(i) => {
                let Some(speaker) = self.app.speakers.get(i) else { return After::Nothing };
                self.ask_sounds(Some(speaker.id.clone())); // the new one has a volume of its own
            }
            Action::Route(i) => {
                let Some(program) = self.app.mixer.get(i).map(|m| m.sound.program.clone()) else { return After::Nothing };
                self.app.routing = (self.app.routing.as_ref() != Some(&program)).then_some(program);
                // The list takes room from the rows, and the one that was pressed must stay in sight.
                let (first, shown) = self.app.channels_shown();
                if i >= first + shown {
                    self.app.mixer_scroll = i + 1 - shown;
                }
                self.stale(Kind::Mixer);
                self.arrange();
                self.draw();
            }
            Action::RouteTo(k) => {
                let speaker = k.checked_sub(1).and_then(|k| self.app.speakers.get(k)).cloned();
                if (k > 0) != speaker.is_some() {
                    return After::Nothing;
                }
                let Some(program) = self.app.routing.take() else { return After::Nothing };
                // Shown at once, and Windows is told on the side.
                if let Some(routes) = &mut self.app.routes {
                    routes.retain(|r| !r.program.eq_ignore_ascii_case(&program));
                    routes.extend(speaker.as_ref().map(|s| shell::Route { program: program.clone(), id: s.id.clone(), name: s.name.clone() }));
                }
                self.order_sound(SoundOrder::Route(program, speaker.map(|s| s.id)));
                self.stale(Kind::Mixer);
                self.arrange();
                self.draw();
            }
            Action::Level(_) | Action::Bright | Action::Slide(_) => {} // dragged, or changed with the arrow keys
            Action::Tick(i) => {
                let ticked = &mut self.app.clean.ticked;
                if !ticked.remove(&i) {
                    ticked.insert(i);
                }
                self.clean_touched();
            }
            Action::CleanTab(chosen) => (self.app.clean.tab, self.app.clean.scroll) = (chosen, 0),
            Action::Levels(level) => {
                let set = self.app.level_set(level);
                let ticked = &mut self.app.clean.ticked;
                *ticked = if *ticked == set { Default::default() } else { set };
                self.clean_touched();
            }
            Action::CleanNow => return self.confirm_clean(),
            Action::Back(i) => return self.put_back(i),
            Action::BackAll => return self.confirm_clean_back(),
            Action::OpenLink(i) => {
                let link = self.app.clean.rows.get(i).filter(|r| r.what == clean::What::Link);
                return link.map_or(After::Nothing, |r| After::Launch(logic::LINKS[r.order].3.into()));
            }
            // Over a game or a maximised window the other parts would take the keyboard from it.
            Action::BudsOff => {
                // The example on the page about what is new is no device, and only goes away.
                if let Some(device) = self.app.buds.as_ref().map(|b| b.device.clone()).filter(|d| d.container != Default::default()) {
                    self.connect(device.name.clone(), net::Job::Connect(device, false));
                }
                self.peek_away();
            }
            Action::PeekAway => self.peek_away(),
            Action::Peek => {
                let target = self.app.peek.take().and_then(|p| p.notice).map(|n| n.target).filter(|target| !target.is_empty());
                self.stale(Kind::Island);
                self.start_moving();
                let Some(target) = target else { return After::Nothing };
                if self.update.as_ref().is_some_and(|new| new.page() == target) {
                    return self.ask_renew();
                }
                if target == view::ALL_NOTICES {
                    return self.toggle(Kind::Notices);
                }
                if target == view::CLEAN_BACK {
                    return self.show_cleaner();
                }
                return self.app.open_window(&target).map_or(After::Launch(target), After::Show);
            }
            Action::Media(command) => {
                _ = self.media.send(Some(command));
                // Shown at once. The player tells within a moment if it went another way.
                if let Some(song) = &mut self.app.song {
                    let at = song.position().map_or(0.0, |p| p.0);
                    if let Some(time) = &mut song.time {
                        (time.at, time.seen) = (if let media::Command::Seek(to) = command { to } else { at }, Instant::now());
                    }
                    song.playing ^= command == media::Command::Toggle;
                }
                if matches!(command, media::Command::Seek(_)) {
                    self.sought = Some(Instant::now());
                }
                self.stale(Kind::Music);
                self.stale(Kind::Mixer);
                self.stale(Kind::Island);
                self.stale(Kind::Dock);
                self.draw();
            }
            Action::Days => {
                (self.days_wanted, self.shelf_wanted, self.app.player) = (!self.days_wanted, false, false);
                self.stale(Kind::Island);
                self.start_moving();
            }
            Action::CallMic => {
                if let Some(muted) = self.app.talk.as_ref().map(|t| t.muted) {
                    self.mic_switch(!muted, !muted);
                }
            }
            Action::Mic => self.mic_switch(!self.app.mic_off, false),
            Action::Awake(minutes) => self.keep_awake(minutes),
            Action::CallOpen => {
                let Some(call) = self.app.talk.as_ref().map(|t| t.call.clone()) else { return After::Nothing };
                // The window with the call itself, when a browser has more than one.
                let window = self.app.items.iter().filter(|i| view::same_program(&i.program, &call.program)).flat_map(|i| &i.windows).copied().find(|w| media::title_of(*w).contains(call.name.trim_start_matches("Google ")));
                return window.or_else(|| self.app.open_window(&call.program)).map_or(After::Launch(call.program), After::Show);
            }
            Action::Turn(by) => {
                self.app.turned = if by == 0 { 0 } else { (self.app.turned + by).clamp(-1200, 1200) };
                self.stale(Kind::Island);
                self.draw();
            }
            Action::Player => {
                self.app.player ^= true;
                self.update_glide();
                self.days_wanted = false;
                self.stale(Kind::Island);
                self.start_moving();
            }
            Action::Seek => {} // needs a place, see `pressed`
            Action::Source => {
                let flight = if self.animated() { Duration::from_secs_f32(shell::flight_time(shell::UNFOLDS[self.app.state.unfold], self.app.state.pace) + 0.2) } else { Duration::ZERO };
                if let Some(song) = &self.app.song {
                    return media::source_window(song, flight).map_or_else(|| After::Launch(format!(r"shell:AppsFolder\{}", song.source)), After::Show);
                }
            }
            Action::Shelf => self.open_shelf(),
            Action::ShelfItem(i) => {
                let Some(path) = self.app.shelf.get(i).map(|f| f.path.clone()) else { return After::Nothing };
                return After::Carry(self.surface(Kind::Island).window, vec![path]);
            }
            Action::ShelfAll => {
                let files = self.app.state.shelf.clone();
                return After::Carry(self.surface(Kind::Island).window, files);
            }
            Action::ShelfClear => {
                self.app.state.shelf.clear();
                self.unsaved = true;
                self.load_shelf();
            }
            Action::FocusToggle => {
                if focus.left.is_zero() {
                    focus.left = focus.length;
                }
                focus.end = if focus.end.is_some() { None } else { Some(Instant::now() + focus.left) };
                if self.app.control_open { self.stale(Kind::Mixer); }
            }
            Action::FocusStart(minutes) => {
                focus.length = Duration::from_secs(minutes * 60);
                (focus.left, focus.end) = (focus.length, Some(Instant::now() + focus.length));
            }
            Action::OpenNote => {
                let path = self.folder.join("note.txt");
                // Beside the note on the desktop, or where it was last.
                let (at, (_, h), side) = (self.surface(Kind::Note).at, self.pixels(Kind::Note), (view::SIDE * self.scale) as i32);
                let place = |name: &str| self.app.state.positions.get(name).copied();
                let corner = place(NOTE_CORNER).unwrap_or((at.0 + side - 10, at.1 + h - side));
                // With no note on the desktop and none opened before, the note picks its own place.
                let known = self.app.state.positions.contains_key(NOTE_CORNER) || self.surfaces.iter().any(|s| s.kind == Kind::Note && s.visible);
                return After::OpenNote(path, known.then_some((corner, place(NOTE_SIZE))));
            }
            Action::Trail => return self.app.trail_program().map_or(After::Nothing, After::JumpTo),
        }
        self.stale(Kind::Focus);
        self.stale(Kind::Clean);
        self.draw();
        After::Nothing
    }

    // ---------- keyboard ----------

    fn start_keyboard(&mut self) {
        self.app.keyboard = Some((Kind::Dock, 0));
        self.tuck();
        self.keyboard_moved();
    }

    fn keyboard_moved(&mut self) {
        // `show_parts` laid the widgets over the windows for the keyboard. They belong to the desktop.
        if self.app.keyboard.is_none() {
            let mut widgets: Vec<_> = self.surfaces.iter().filter(|s| s.shown && Kind::WIDGETS.contains(&s.kind) && !(s.kind == Kind::Buddy && self.app.state.perch)).collect();
            widgets.sort_by_key(|s| s.kind == Kind::Hills); // lowest of them
            for surface in widgets {
                _ = unsafe { SetWindowPos(surface.window, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
            }
            self.lay_friend();
        }
        self.all_stale();
        self.start_moving();
        self.draw();
    }

    fn focus_lost(&mut self, window: HWND, to: HWND) -> After {
        if let Some(kind) = self.kind_of(window).filter(|k| k.is_popup()) {
            let next = self.kind_of(to);
            if kind == Kind::Search && matches!(next, Some(Kind::Menu | Kind::Ask)) {
                return After::Nothing;
            }
            if self.surface(kind).visible && matches!(kind, Kind::Menu | Kind::Ask) && next.is_none() {
                self.close(Kind::Search);
            }
            // Windows may still be busy with a window that was just minimised, and takes the keyboard back. Nobody has clicked beside the panel then.
            let clicked = || [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|button| unsafe { GetAsyncKeyState(button.0 as i32) } < 0);
            if self.surface(kind).visible && self.kind_of(to).is_none() && self.popup_since.elapsed() < Duration::from_millis(300) && !clicked() {
                _ = unsafe { PostMessageW(Some(window), AGAIN, WPARAM(0), LPARAM(0)) };
                return After::Nothing;
            }
            self.close(kind);
        }
        if self.kind_of(to).is_none() && self.app.keyboard.take().is_some() {
            self.app.trail_bar = None;
            self.keyboard_moved();
        }
        After::Nothing
    }

    fn key(&mut self, window: HWND, key: VIRTUAL_KEY) -> After {
        self.finish_painting();
        if self.kind_of(window) == Some(Kind::Search) {
            let app = &mut self.app;
            let grid = app.is_grid();
            let open = app.search.open.is_some();
            // Nothing else moves while a name is typed.
            if app.search.naming.is_some() {
                match key {
                    VK_RETURN => self.name_folder(),
                    VK_ESCAPE => self.stop_naming(),
                    _ => {}
                }
                return After::Nothing;
            }
            match key {
                // What is carried is put back first.
                VK_ESCAPE if self.lift.is_some() => {
                    (self.lift, app.search.carried) = (None, None);
                    _ = unsafe { ReleaseCapture() };
                }
                VK_APPS => {
                    let (chosen, zoom) = (app.search.chosen, self.zoom(Kind::Search));
                    let at = self.surface(Kind::Search).hits.iter().find(|h| h.1 == Action::Result(chosen)).map(|(r, _)| (((r.left + r.right) / 2.0 * zoom) as i32, ((r.top + r.bottom) / 2.0 * zoom) as i32));
                    return at.map_or(After::Nothing, |at| self.open_menu(window, at));
                }
                // Out of an open folder first, and only then out of Start.
                VK_ESCAPE if open => {
                    self.open_folder(None);
                    return After::Nothing;
                }
                VK_UP if app.on_top() => {
                    self.open_folder(None);
                    return After::Nothing;
                }
                VK_DOWN => app.choose(1, 0),
                VK_UP => app.choose(-1, 0),
                VK_LEFT if grid => app.choose(0, -1),
                VK_RIGHT | VK_TAB if grid => app.choose(0, 1),
                VK_TAB => app.choose(1, 0),
                VK_RETURN if !app.search.results.is_empty() => {
                    let chosen = app.search.chosen;
                    return self.act(Action::Result(chosen));
                }
                VK_ESCAPE => {
                    return self.dismiss(Kind::Search);
                }
                _ => return After::Nothing,
            }
            self.stale(Kind::Search);
            self.draw();
            return After::Nothing;
        }
        if self.kind_of(window) == Some(Kind::Menu) && let Some(chosen) = self.app.strip.as_ref().map(|strip| strip.chosen) {
            match key {
                VK_LEFT | VK_UP => self.turn_strip(chosen - 1),
                VK_RIGHT | VK_DOWN | VK_TAB => self.turn_strip(chosen + 1),
                VK_RETURN | VK_SPACE => return self.keep_strip(),
                VK_ESCAPE => return self.dismiss(Kind::Menu),
                _ => {}
            }
            return After::Nothing;
        }
        if self.kind_of(window) == Some(Kind::Settings) && self.app.naming.is_some() {
            if matches!(key, VK_RETURN | VK_ESCAPE) {
                self.named();
                self.draw();
            }
            return After::Nothing;
        }
        if self.kind_of(window) == Some(Kind::Mixer) && self.app.joining.is_some() {
            match key {
                VK_ESCAPE => return self.act(Action::Join(false)),
                VK_TAB => {}
                _ if self.app.keyboard.is_some() => {}
                VK_RETURN => return self.act(Action::Join(true)),
                _ => return After::Nothing,
            }
        }
        if self.kind_of(window) == Some(Kind::Toolbox) {
            let down = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0 as i32) } < 0;
            if let Some(after) = self.tool_key(key, down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU)) {
                return after;
            }
        }
        let on_trail = matches!(self.app.keyboard, Some((Kind::Trail, _)));
        let action = self.app.keyboard.and_then(|(kind, i)| self.surface(kind).hits.get(i).map(|h| h.1));
        match key {
            VK_LEFT | VK_RIGHT if let Some(Action::Level(i)) = action => {
                let Some(program) = self.app.mixer.get(i).map(|m| m.sound.program.clone()) else { return After::Nothing };
                let step = if key == VK_LEFT { -0.05 } else { 0.05 };
                self.change_sound(&program, |sound| (sound.level, sound.muted) = ((sound.level + step).clamp(0.0, 1.0), false));
            }
            VK_LEFT | VK_RIGHT if let Some(Action::Slide(which)) = action => {
                let ((low, high), step) = (which.range(), if which == view::Slider::Volume { 1 } else { 5 });
                let value = which.value(&self.app.state);
                let after = self.act(Action::Set(which.setting(if key == VK_LEFT { value.saturating_sub(step).max(low) } else { (value + step).min(high) })));
                // Undo comes to life before it among the places to click, and the mark stays on the line.
                self.app.keyboard = self.surface(Kind::Settings).hits.iter().position(|h| h.1 == Action::Slide(which)).map(|i| (Kind::Settings, i));
                self.keyboard_moved();
                return after;
            }
            VK_LEFT | VK_RIGHT if action == Some(Action::Bright) => {
                let level = self.app.bright.unwrap_or(0.0) + if key == VK_LEFT { -0.05 } else { 0.05 };
                self.set_brightness(level.clamp(0.0, 1.0));
            }
            VK_LEFT | VK_RIGHT if on_trail => {
                let bar = self.app.trail_bar.unwrap_or(logic::BARS - 1);
                self.app.trail_bar = Some(if key == VK_LEFT { bar.saturating_sub(1) } else { (bar + 1).min(logic::BARS - 1) });
            }
            VK_PRIOR | VK_NEXT if self.surface(Kind::Clean).visible => {
                if self.app.scroll_clean(if key == VK_PRIOR { -10 } else { 10 }) {
                    self.stale(Kind::Clean);
                }
            }
            VK_PRIOR | VK_NEXT if self.surface(Kind::Mixer).visible => {
                if self.app.scroll_mixer(if key == VK_PRIOR { -3 } else { 3 }) {
                    self.stale(Kind::Mixer);
                }
            }
            VK_TAB | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN => {
                let back = key == VK_LEFT || key == VK_UP || key == VK_TAB && unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
                let stops: Vec<(Kind, usize)> = self.surfaces.iter().filter(|s| s.shown).flat_map(|s| (0..s.hits.len()).map(|i| (s.kind, i))).collect();
                let here = self.app.keyboard.and_then(|k| stops.iter().position(|s| *s == k));
                let next = match here {
                    Some(i) => (i + if back { stops.len() - 1 } else { 1 }) % stops.len().max(1),
                    None => stops.iter().position(|s| Some(s.0) == self.kind_of(window)).unwrap_or(0),
                };
                self.app.keyboard = stops.get(next).copied();
                self.app.trail_bar = None;
            }
            VK_RETURN | VK_SPACE => {
                return action.map_or(After::Nothing, |a| self.act(a));
            }
            VK_ESCAPE if let Some(kind) = self.kind_of(window).filter(|k| k.is_panel()) => return self.dismiss(kind),
            VK_ESCAPE => (self.app.keyboard, self.app.trail_bar) = (None, None),
            VK_APPS => {
                let Some((kind, i)) = self.app.keyboard else { return After::Nothing };
                let Some((area, _)) = self.surface(kind).hits.get(i).copied() else { return After::Nothing };
                let (window, zoom) = (self.surface(kind).window, self.zoom(kind));
                return self.open_menu(window, (((area.left + area.right) / 2.0 * zoom) as i32, ((area.top + area.bottom) / 2.0 * zoom) as i32));
            }
            _ => return After::Nothing,
        }
        self.keyboard_moved();
        After::Nothing
    }

    // ---------- movement ----------

    /// Moves everything one step. True while something is still on its way.
    fn step(&mut self, time: f32) -> bool {
        let time = time * logic::PACES[self.app.state.pace];
        let animated = self.animated();
        let go = |spring: &mut Spring, goal: f32, feel: logic::Feel| {
            if animated { spring.step(goal, feel, time) } else { std::mem::replace(spring, Spring::resting(goal)) != Spring::resting(goal) }
        };
        let mut moving = false;

        let app = &mut self.app;
        let at_island = app.talk.as_ref().is_some_and(|t| t.until > Instant::now()) || app.pointer.is_some_and(|p| p.0 == Kind::Island) || app.scrub.is_some() && app.player || app.keyboard.is_some_and(|k| k.0 == Kind::Island) || app.peek.as_ref().is_some_and(|p| p.until > Instant::now()) || app.dropping;
        app.player &= at_island && app.song.is_some();
        self.days_wanted &= at_island;
        self.shelf_wanted &= at_island && (app.dropping || !app.shelf.is_empty());
        let card = at_island && (app.peek.as_ref().is_some_and(|p| p.card) || app.talk.is_some() && app.peek.as_ref().is_none_or(|p| p.notice.is_none()));
        if self.shelf_wanted {
            app.shelf_open = true;
        } else if self.grow.at < 0.05 + if card { view::TOLD } else { 0.0 } || app.player || at_island && app.buds_shown().is_some() {
            app.shelf_open = false;
        }
        if self.days_wanted {
            (app.days, app.shelf_open) = (true, false);
        } else if self.grow.at < 0.05 + if card { view::TOLD } else { 0.0 } || app.player || self.shelf_wanted || at_island && app.buds_shown().is_some() {
            (app.days, app.turned) = (false, 0);
        }
        // The headphones card is as high as the player.
        if go(&mut self.grow, if app.player || self.shelf_wanted || self.days_wanted { 1.0 } else if card { if app.buds_shown().is_some() { 1.0 } else { view::TOLD } } else { 0.0 }, SOFT) {
            (app.grow, moving) = (self.grow.at.max(0.0), true);
            self.surfaces.iter_mut().filter(|s| s.kind == Kind::Island).for_each(|s| s.stale = true);
        }
        if !at_island && self.open.at < 0.02 {
            app.peek = None; // kept until now, so that the words stay while it closes
        }
        // Kept while its card shrinks away, see `island`.
        if app.peek.is_none() && app.grow <= 0.4 {
            app.buds = None;
        }
        // The headphones card moves by its own clock for a moment.
        if animated && app.buds.as_ref().is_some_and(|b| b.since.elapsed() < Duration::from_millis(1700)) && app.buds_shown().is_some() {
            moving = true;
            self.surfaces.iter_mut().filter(|s| s.kind == Kind::Island).for_each(|s| s.stale = true);
        }
        if go(&mut self.open, at_island as u8 as f32, SOFT) | go(&mut self.pill, app.closed_pill() / 100.0, SOFT) {
            (app.open, app.pill, moving) = (self.open.at.max(0.0), self.pill.at * 100.0, true);
            self.stale(Kind::Island);
        }

        // Icons swell like a wave around the pointer.
        let stands = self.app.stands();
        let pointer = self.app.pointer.filter(|p| p.0 == Kind::Dock && {
            let inside = if stands { p.1 - self.app.dock_left() } else { p.2 - self.app.dock_top() };
            (0.0..=self.app.look().depth()).contains(&inside)
        }).map(|p| if stands { p.2 } else { p.1 });
        let middles: Vec<(usize, f32)> = self.surface(Kind::Dock).hits.iter().filter_map(|h| if let Action::Item(i) = h.1 { Some((i, if stands { h.0.top + h.0.bottom } else { h.0.left + h.0.right } / 2.0)) } else { None }).collect();
        // Start and the search field share an action, but only the first hit is an icon.
        let play = self.app.state.play;
        let start = self.surface(Kind::Dock).hits.first().map(|h| h.0);
        let over_start = animated && start.is_some_and(|r| self.app.pointer.is_some_and(|(k, x, y)| k == Kind::Dock && contains(&r, x, y)));
        // The wide Start buttons stay as they are under the pointer, and with "nothing" chosen so does every icon: a lift that
        // nobody sees would still paint the whole dock for every step of it.
        let grows = play != view::NO_PLAY;
        let wide_start = self.app.start_width() > 60.0;
        if over_start && !self.over_start && !wide_start {
            view::kick(play, &mut self.app.start_play);
        }
        self.over_start = over_start;
        let mut lifted = go(&mut self.app.start_lift, (over_start && grows && !wide_start) as u8 as f32, LIVELY)
            | go(&mut self.app.start_play, 0.0, view::swing_feel(play));
        for (i, item) in self.app.items.iter_mut().enumerate() {
            let Some((_, middle)) = middles.iter().find(|m| m.0 == i) else { continue };
            // One that does not grow stays at 0, and comes down to 1 after a hop, which is where the hop is no longer seen.
            let goal = if grows { pointer.map_or(0.0, |x| logic::wave((x - middle) / view::STEP)) } else { item.lift.at.round().min(1.0) };
            if go(&mut item.lift, goal, LIVELY) {
                lifted = true;
            } else if !grows && goal > 0.0 {
                (item.lift, lifted) = (Spring::resting(0.0), true); // with the small, sharp picture again
            }
        }
        let over = pointer.and_then(|x| middles.iter().find(|m| (x - m.1).abs() <= view::STEP / 2.0).map(|m| m.0));
        if let Some(item) = over.filter(|_| over != self.over_item).and_then(|i| self.app.items.get_mut(i)) && animated {
            view::kick(play, &mut item.play);
        }
        self.over_item = over;
        for item in &mut self.app.items {
            lifted |= go(&mut item.play, 0.0, view::swing_feel(play));
        }
        if self.app.bounce_on() {
            lifted = true;
        }
        if self.app.row_moves() {
            if animated { _ = self.app.move_row(time) } else { _ = self.app.follow_row(false) }
            lifted = true;
            if self.drag.is_some_and(|d| d.0 == Kind::Dock) {
                // It is where the pointer holds it.
            } else if self.app.row_moves() {
                let left = self.dock_left(self.pixels(Kind::Dock).0);
                self.surface(Kind::Dock).at.0 = left;
            } else {
                self.arrange(); // what stands beside it finds its place when it lies still
            }
        }
        if self.app.mac_press.is_some() {
            moving |= self.app.advance_press(animated, time);
            self.stale(Kind::Mixer);
        }
        let section = self.app.sidebar_index();
        if let Some(spring) = &mut self.app.sidebar {
            if go(spring, section, QUICK) {
                self.stale(Kind::Settings);
                moving = true;
            } else {
                self.app.sidebar = None;
            }
        }
        if let Some((_, _, progress)) = &mut self.app.selection {
            *progress = if animated { (*progress + time / 0.19).min(1.0) } else { 1.0 };
            if *progress >= 1.0 {
                self.app.selection = None;
            } else {
                moving = true;
            }
            self.stale(Kind::Settings);
        }
        if self.app.list_open == view::MENU_UNFOLD && self.surface(Kind::Settings).shown {
            let before = self.app.preview.2;
            // The flight has its own pace already.
            self.app.preview.2 = (before + time / logic::PACES[self.app.state.pace]) % view::PREVIEW;
            let now = self.app.preview.2;
            moving = true;
            if self.app.unfolded(before) != self.app.unfolded(now) || now > view::PREVIEW - 0.3 || now < before {
                self.stale(Kind::Settings); // all of the settings are painted again, so not while the window lies still
            }
        // The little pictures of the looks of Alt+Tab take a step now and then.
        } else if self.app.list_open == view::MENU_ALT && self.surface(Kind::Settings).shown {
            let before = self.app.preview.2;
            self.app.preview.2 = (before + time) % view::PREVIEW;
            moving = true;
            // While they move and once when they have come to rest, as all of the settings are painted again.
            if view::alt_step(before) < 1.0 || self.app.preview.2 < before {
                self.stale(Kind::Settings);
            }
        // The moving icon in the settings: the pointer comes to it again and again.
        } else if self.app.list_open == view::MENU_TUCK && self.surface(Kind::Settings).shown {
            let preview = &mut self.app.preview;
            preview.2 = (preview.2 + time) % view::PREVIEW;
            let there = preview.2 < 1.2;
            moving = true;
            if go(&mut preview.0, there as u8 as f32, if there { SOFT } else { TUCKING }) {
                self.stale(Kind::Settings);
            }
        // Nothing moves in the picture of how the icons look.
        } else if matches!(self.app.list_open, view::MENU_TAP | view::MENU_PLAY) && self.surface(Kind::Settings).shown {
            let (preview, clicks) = (&mut self.app.preview, self.app.list_open == view::MENU_TAP);
            if preview.2 == 0.0 && !clicks {
                view::kick(play, &mut preview.1);
            }
            preview.2 += time;
            let changed = clicks || go(&mut preview.0, if preview.2 < 1.3 { 1.0 } else { 0.0 }, LIVELY) | go(&mut preview.1, 0.0, view::swing_feel(play));
            if preview.2 >= view::PREVIEW {
                preview.2 = 0.0;
            }
            moving = true;
            if changed {
                self.stale(Kind::Settings); // all of the settings are painted again, so not while the icon lies still
            }
        }
        if let Some(tap) = &mut self.app.tap {
            tap.t += time / 0.7;
            if tap.t >= 1.0 || !animated {
                self.app.tap = None;
            }
            lifted = true;
        }
        if lifted {
            moving = true;
            self.stale(Kind::Dock);
        }

        if self.app.ring.is_some() && !cfg!(test) {
            moving = true;
            self.aim_ring(pointer_now());
        }
        if let Some(strip) = &mut self.app.strip {
            const REST: Duration = Duration::from_millis(220); // not every one that is passed
            let (turned, waits) = (go(&mut strip.at, strip.chosen as f32, SOFT), strip.since.elapsed() < REST);
            let scene = (strip.chosen != strip.began).then(|| strip.scene(strip.chosen));
            if turned {
                self.stale(Kind::Menu);
            }
            moving |= turned || waits;
            if !waits && scene != self.previewed {
                self.preview(scene);
            }
        }

        for surface in self.g.turn(if self.animated() { time } else { 1.0 }) {
            self.surfaces[surface].stale = true;
            moving = true;
        }

        if let Some(start) = self.app.mac_boot {
            // Painting the whole screen takes a while, so the bar only moves in steps.
            let step = (start.elapsed().as_millis() / 50) as u32;
            if step != self.boot_step && start.elapsed() < view::BOOT {
                self.boot_step = step;
                self.stale(Kind::Splash);
            }
            if start.elapsed() >= view::BOOT {

                if self.surface(Kind::Splash).visible { self.close(Kind::Splash); }
            } else {
                moving = true;
            }
        }
        if self.app.splash.as_mut().is_some_and(|splash| go(&mut splash.t, 1.0, SOFT)) {
            moving = true;
            self.place_splash();
            self.stale(Kind::Splash);
        }

        let search = &mut self.app.search;
        let open = search.open.is_some();
        if open || search.closing.is_some() {
            let turned = go(&mut search.unfold, open as u8 as f32, if open { LIVELY } else { QUICK });
            if !open && search.unfold.at < 0.02 {
                search.closing = None;
            }
            if turned {
                moving = true;
                self.stale(Kind::Search);
            }
        }

        if let Some((_, pop)) = &mut self.app.search.pop {
            if go(pop, 0.0, LIVELY) {
                moving = true;
                self.stale(Kind::Search);
            } else {
                self.app.search.pop = None;
            }
        }

        if self.reborn.is_some_and(|at| at <= Instant::now()) {
            self.reborn = None;
            self.update_shown();
        }
        moving |= self.reborn.is_some();
        moving |= self.fly(time);
        let (mut gone, pops, tuck) = (vec![], self.pops, self.app.state.tuck);
        let (perch, mut dock_there) = (self.app.state.perch, false);
        for surface in self.surfaces.iter_mut().filter(|s| s.shown) {
            let feel = match surface.kind {
                Kind::Mixer if self.app.showing_controls() => view::controls_spring(surface.wanted),
                Kind::Dock if tuck != logic::GLIDE => if surface.wanted { SOFT } else { TUCKING },
                _ if !surface.wanted || surface.kind == Kind::Search => QUICK,
                Kind::Island if pops => LIVELY,
                Kind::Dock | Kind::Island => SOFT,
                _ => LIVELY,
            };
            // The friend in the dock is there only while the dock lies still in its place: gone as soon as it leaves, and back when it has arrived.
            // Turned off it is gone at once as well, for the dock has already taken its place away.
            if perch && surface.kind == Kind::Buddy && !(dock_there && surface.wanted) {
                surface.moved |= std::mem::replace(&mut surface.progress, Spring::resting(0.0)) != Spring::resting(0.0);
            } else if go(&mut surface.progress, surface.wanted as u8 as f32, feel) {
                (surface.moved, moving) = (true, true);
                surface.stale |= surface.kind != Kind::Search && surface.progress == Spring::resting(1.0); // sharp again
            }
            if surface.kind == Kind::Dock {
                dock_there = surface.wanted && surface.progress == Spring::resting(1.0); // the dock is the first
            }
            if surface.kind == Kind::Island && surface.wanted && surface.progress == Spring::resting(1.0) {
                self.pops = false;
            }
            if !surface.wanted && surface.progress.at < 0.02 {
                (surface.shown, surface.progress, surface.snapshot) = (false, Spring::default(), None);
                gone.push(surface.kind);
                _ = unsafe { ShowWindowAsync(surface.window, SW_HIDE) };
            }
        }
        gone.into_iter().for_each(|kind| self.forget(kind));
        self.fade_pictures();
        moving
    }

    fn start_moving(&mut self) {
        if !self.moving.swap(true, Ordering::AcqRel) {
            self.last_frame = Instant::now();
            self.gaps = Default::default();
            self.pacer.unpark();
        }
    }

    fn frame(&mut self) -> After {
        let gap = self.last_frame.elapsed();
        let time = gap.as_secs_f32().min(0.034);
        self.last_frame = Instant::now();
        self.gaps = (self.gaps.0 + 1, self.gaps.1 + (gap > Duration::from_millis(25)) as u32, self.gaps.2.max(gap));
        #[cfg(test)]
        std::thread::sleep(tests::SLOW.get());
        if !self.step(time) {
            self.moving.store(false, Ordering::Release);
        }
        self.draw();
        if !self.moving.load(Ordering::Acquire) {
            self.g.rest();
            let ((frames, late, worst), stood) = (self.gaps, STOOD.swap(0, Ordering::Relaxed));
            if late > 0 {
                // Pictures in all, those that came too late, the longest wait, and how much of it the desktop of Windows itself stood still.
                note_slow(format!("moved {frames} {late} {} {stood}", worst.as_millis()));
            }
            if self.late.is_some() {
                // What the user has done meanwhile goes first: Windows gives a timer only when nothing else waits.
                _ = unsafe { SetTimer(Some(self.surfaces[0].window), LATE, USER_TIMER_MINIMUM, None) };
            }
        }
        After::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop};

    thread_local! {
        pub static POINTER: Cell<Option<POINT>> = const { Cell::new(None) };
        pub static FRONT: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
        /// Whether the mouse button counts as held, instead of what the user's own does.
        /// What Alt+Tab is told: whether Alt is down and which windows there are.
        pub static ALT: Cell<bool> = const { Cell::new(false) };
        pub static LISTED: std::cell::RefCell<Vec<HWND>> = const { std::cell::RefCell::new(Vec::new()) };
        /// How much longer every frame takes.
        pub static SLOW: Cell<Duration> = const { Cell::new(Duration::ZERO) };
        /// What the clock of the messages says, see `message_time`.
        pub static CLOCK: Cell<u32> = const { Cell::new(0) };
        /// How many pictures of surfaces have been copied.
        pub static COPIES: Cell<u32> = const { Cell::new(0) };
    }

    /// Only what stays inside Glimt. The rest would change the computer, start programs or turn it off.
    fn harmless(action: Action) -> bool {
        match action {
            Action::Set(setting) => !matches!(setting, Setting::Mac | Setting::Change(_) | Setting::Wallpaper(_) | Setting::Picture(_) | Setting::StillPicture(_) | Setting::DropPicture(_) | Setting::AddPictures | Setting::Language(_) | Setting::Tiles | Setting::Taskbar | Setting::Theme | Setting::Tweak(_) | Setting::LockPicture(_) | Setting::OpenText | Setting::OwnLock | Setting::TryLock | Setting::RemoveGlimt | Setting::Update | Setting::Watch | Setting::DesktopIcons | Setting::WindowsKey | Setting::SnipKey | Setting::Start | Setting::Work | Setting::WhatsNew(4 | 5)),
            Action::Spotlight | Action::MacMenu(_) | Action::MacEditControls | Action::MacEdit(_) | Action::MacZoom | Action::MacMinimise | Action::MacHistory(_) | Action::Finder
            | Action::Search | Action::Item(_) | Action::Tray | Action::Notices | Action::Letter(_) | Action::Mixer | Action::Quick | Action::Toolbox | Action::Tool(_) | Action::Todo(_) | Action::TodoUp(_) | Action::TodoDrop(_) | Action::TodoClear | Action::TodoFile | Action::Close(_) | Action::Player | Action::Shelf | Action::FocusToggle | Action::FocusStart(_) | Action::PowerMenu | Action::Power(_) | Action::Settings | Action::SettingsAt(_) | Action::HideProgram | Action::No | Action::Other | Action::Trail | Action::Peek | Action::ShelfClear | Action::Result(_) | Action::Often(_) | Action::Join(false) | Action::Mute(_) | Action::Level(_) | Action::Bright | Action::Slide(_) | Action::Days | Action::Turn(_) | Action::Ring | Action::StripTo(_) | Action::CallMic | Action::Mic | Action::Awake(_) | Action::Route(_) | Action::RouteTo(_) | Action::PinWindow | Action::PinClip(_) | Action::Clip(_) | Action::ClipKind(_) | Action::ForgetClips | Action::CloseFolder | Action::Sheet | Action::MoveMenu(_) | Action::MoveTo(_) | Action::NameField | Action::NewFolder | Action::RenameFolder | Action::RemoveFolder => true,
            _ => false,
        }
    }

    #[test]
    fn the_tools_open_turn_and_close() {
        std::thread::spawn(|| {
            unsafe {
                let hidden = CreateDesktopW(w!("GlimtTools"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
                SetThreadDesktop(hidden).unwrap();
                OleInitialize(None).unwrap();
            }
            let folder = std::env::temp_dir().join(format!("glimt-verktyg-{}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("note.txt"), "Mjölk").unwrap();
            let mut g = build(State { plain_windows: true, no_work: true, ..State::new() }, folder.clone()).unwrap();
            let answered = |g: &mut Glimt| {
                g.disk_done();
                _ = g.tool_read();
            };
            g.close(Kind::Note);
            _ = g.act(Action::Toolbox);
            assert!(g.surface(Kind::Toolbox).visible && g.app.tools.tab == toolbox::Tab::Todo, "the first time");
            answered(&mut g);
            // Typed, added with Enter, and a second Enter ticks nothing.
            let window = g.surface(Kind::Toolbox).window;
            "Köp mjölk".chars().for_each(|letter| _ = g.typed(window, letter as u32));
            assert_eq!((g.app.tools.entry.as_str(), g.app.search.query.as_str()), ("Köp mjölk", ""));
            // What was copied goes to the same field, on one line, and is not kept.
            *shell::PASTED.lock().unwrap() = " och bröd\r\n".into();
            _ = g.typed(window, PASTE);
            assert_eq!((g.app.tools.entry.as_str(), shell::PASTED.lock().unwrap().as_str()), ("Köp mjölk och bröd", ""));
            g.app.tools.entry.truncate("Köp mjölk".len());
            _ = g.key(window, VK_RETURN);
            _ = g.key(window, VK_RETURN);
            _ = g.key(window, VK_DELETE);
            answered(&mut g);
            let file = || std::fs::read_to_string(folder.join("todo.txt")).unwrap();
            assert_eq!(file(), "[ ] Köp mjölk\n");
            _ = g.key(window, VK_DOWN);
            _ = g.key(window, VK_RETURN);
            answered(&mut g);
            assert_eq!(file(), "[x] Köp mjölk\n");
            _ = g.act(Action::TodoClear);
            answered(&mut g);
            assert_eq!(file(), "");
            "x".chars().for_each(|letter| _ = g.typed(window, letter as u32));
            _ = g.key(window, VK_ESCAPE);
            assert!(g.app.tools.entry.is_empty() && g.surface(Kind::Toolbox).visible, "the words go first");
            // A file that cannot be read is never written over.
            std::fs::write(folder.join("todo.txt"), [0xf6, 0x0a]).unwrap();
            _ = g.act(Action::Tool(toolbox::Tab::Todo));
            answered(&mut g);
            assert_eq!(g.app.tools.todo_file, toolbox::File::Broken);
            "nej".chars().for_each(|letter| _ = g.typed(window, letter as u32));
            _ = g.key(window, VK_RETURN);
            _ = g.act(Action::Todo(0));
            answered(&mut g);
            assert_eq!(std::fs::read(folder.join("todo.txt")).unwrap(), [0xf6, 0x0a]);
            // One that cannot be written is said so, and tried again.
            std::fs::remove_file(folder.join("todo.txt")).unwrap();
            _ = g.act(Action::Tool(toolbox::Tab::Todo));
            answered(&mut g);
            std::fs::create_dir(folder.join("todo.txt")).unwrap();
            g.app.tools.entry = "kvar".into();
            _ = g.key(window, VK_RETURN);
            answered(&mut g);
            assert!(g.app.tools.unsaved && g.app.tools.todo.len() == 1);
            std::fs::remove_dir(folder.join("todo.txt")).unwrap();
            g.save();
            answered(&mut g);
            assert!(!g.app.tools.unsaved && file() == "[ ] kvar\n");
            // With a slow disk an answer from before a change does not undo it, and nothing is read before what was written has been answered.
            _ = g.act(Action::Tool(toolbox::Tab::Todo));
            g.disk_done();
            let (go, hold) = std::sync::mpsc::channel::<()>();
            _ = g.disk.send(Box::new(move || _ = hold.recv()));
            _ = g.act(Action::Tool(toolbox::Tab::Todo));
            _ = g.tool_read();
            _ = g.act(Action::Todo(0));
            _ = g.act(Action::Tool(toolbox::Tab::Todo));
            assert!(g.app.tools.todo_file == toolbox::File::Ready && g.app.tools.writing == 1);
            _ = go.send(());
            answered(&mut g);
            assert_eq!((file().as_str(), g.app.tools.todo.clone(), g.app.tools.writing), ("[x] kvar\n", vec![(true, "kvar".into())], 0));
            // More lines than can be added here, written by hand: all of them are read, and all are written back.
            std::fs::write(folder.join("todo.txt"), (1..=200).map(|i| format!("Sak {i}\n")).collect::<String>()).unwrap();
            _ = g.act(Action::Tool(toolbox::Tab::Todo));
            answered(&mut g);
            _ = g.act(Action::Todo(0));
            answered(&mut g);
            assert!(file().lines().count() == 200 && file().contains("[x] Sak 1\n") && file().contains("[ ] Sak 200\n"));
            _ = g.act(Action::Tool(toolbox::Tab::Note));
            answered(&mut g);
            assert_eq!(g.app.note, "Mjölk", "read without a note on the desktop");
            assert!(matches!(g.act(Action::OpenNote), After::OpenNote(_, None)), "nothing to open beside");
            assert!(g.tool_key(VK_TAB, true, false, true).is_none() && g.app.tools.tab == toolbox::Tab::Note);
            assert!(g.tool_key(VK_TAB, true, false, false).is_some() && g.app.tools.tab == toolbox::Tab::System, "the next one");
            // The system is read while it is shown and at no other time.
            _ = g.act(Action::Tool(toolbox::Tab::System));
            let (done, wait) = std::sync::mpsc::channel();
            _ = g.files.send(Box::new(move || _ = done.send(())));
            _ = wait.recv();
            _ = g.tool_read();
            assert!(g.system_shown() && g.app.tools.memory.1 > 0 && !g.app.disks.is_empty() && g.load_wanted.load(Ordering::Acquire));
            _ = g.act(Action::Toolbox);
            assert!(!g.surface(Kind::Toolbox).visible);
            g.update_graphics();
            assert!(!g.load_wanted.load(Ordering::Acquire) || g.app.shows_load());
            _ = g.command("tools:note");
            assert!(g.surface(Kind::Toolbox).visible && g.app.tools.tab == toolbox::Tab::Note);
            _ = g.command("tools");
            assert!(g.surface(Kind::Toolbox).visible && g.app.tools.tab == toolbox::Tab::Note, "a command never closes it");
            // Closed, the page is remembered for the next start.
            _ = g.act(Action::Toolbox);
            assert!(toolbox::Tools::new(g.app.state.tool_tab).tab == toolbox::Tab::Note && toolbox::Tools::new(0).tab == toolbox::Tab::Todo && toolbox::Tools::new(99).tab == toolbox::Tab::Todo);
            _ = g.command("tools:note");
            _ = g.command("tools:todo");
            assert_eq!(g.app.tools.tab, toolbox::Tab::Todo);
            g.close(Kind::Toolbox);
            _ = std::fs::remove_dir_all(folder);
        }).join().unwrap();
    }

    /// The cleaner's way through Glimt, in a corner of the registry and on a desktop that nobody sees.
    #[test]
    fn nothing_is_cleaned_without_a_yes_and_everything_can_be_put_back() {
        std::thread::spawn(|| {
            unsafe {
                let hidden = CreateDesktopW(w!("GlimtClean"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
                SetThreadDesktop(hidden).unwrap();
                OleInitialize(None).unwrap();
            }
            let folder = std::env::temp_dir().join(format!("glimt-rensning-{}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            // A microphone that was off when Glimt ended shows as off from the first second.
            calls::Hush { noted: vec!["desk".into()], stays: true, ..Default::default() }.write(&folder).unwrap();
            let mut g = build(State { plain_windows: true, no_work: true, ..State::new() }, folder.clone()).unwrap();
            assert!(g.app.mic_off && g.app.has_mic && g.hush.stays);
            (g.hush, g.app.mic_off, g.app.has_mic) = Default::default();
            _ = std::fs::remove_file(calls::note_file(&folder));
            let root = g.clean_root.clone();
            assert!(root.starts_with(r"Software\GlimtTestClean\"), "never Windows itself");
            // A run that failed leaves its corner behind, and thread numbers come again.
            _ = unsafe { windows::Win32::System::Registry::RegDeleteTreeW(windows::Win32::System::Registry::HKEY_CURRENT_USER, &HSTRING::from(root.trim_end_matches('\\'))) };
            let order = |id: &str| logic::TWEAKS.iter().position(|t| t.id == id).unwrap();
            let adid = &logic::TWEAKS[order("adid")];
            let row = |what: clean::What, key: &str, order| clean::Row { group: 0, level: 0, order, what, key: key.into(), name: key.into(), detail: String::new(), done: false, ours: false, bytes: 0 };
            let news = logic::unwanted("Microsoft.BingNews").unwrap();
            let rows = vec![row(clean::What::Fix, "fix adid", order("adid")), row(clean::What::Start("Sak".into()), "start Sak", 0), row(clean::What::App("x".into()), "app Microsoft.BingNews", news)];

            g.app.clean = view::Clean { rows: rows.clone(), ticked: [0, 1, 2].into(), ..Default::default() };
            _ = g.act(Action::CleanNow);
            assert!(matches!(g.question, Some(Question::Clean(_))) && !settings::is_on(&root, adid) && g.app.state.cleaned.is_empty());
            _ = g.answer(false);
            assert!(!settings::is_on(&root, adid) && g.app.state.before.is_empty() && g.app.state.cleaned.is_empty());

            // A quiet look that ends while the question stands tells and forgets nothing, though it has rows that would do both.
            _ = g.act(Action::CleanNow);
            g.app.state.cleaned.insert("app Microsoft.BingWeather".into());
            g.app.state.before.insert("ads".into(), vec![None; logic::TWEAKS[order("ads")].values.len()]);
            g.app.peek = None;
            let weather = logic::unwanted("Microsoft.BingWeather").unwrap();
            let quiet = || clean::Report { rows: vec![row(clean::What::App("y".into()), "app Microsoft.BingWeather", weather), row(clean::What::Fix, "fix ads", order("ads"))], quiet: true, ..Default::default() };
            assert!(!g.surface(Kind::Clean).visible && !g.app.clean.busy, "only the question stands in the way");
            g.take_report(quiet());
            assert!(g.app.state.cleaned.contains("app Microsoft.BingWeather") && g.app.state.told.is_empty() && g.app.peek.is_none(), "not under a question");
            _ = g.answer(false);
            g.take_report(quiet());
            assert!(!g.app.state.cleaned.contains("app Microsoft.BingWeather") && g.app.state.told.contains("fix ads") && g.app.peek.is_some());
            (g.app.state.before, g.app.state.told, g.app.peek) = Default::default();
            _ = g.act(Action::CleanNow);
            _ = g.answer(true);
            assert!(settings::is_on(&root, adid) && !settings::is_on(&root, &logic::TWEAKS[order("ads")]));
            assert_eq!(g.app.state.before["adid"], [None]);
            assert!(g.app.state.cleaned.contains("start Sak") && g.app.state.cleaned.contains("app Microsoft.BingNews"));
            let saved = State::parse(&std::fs::read_to_string(folder.join("state.txt")).unwrap());
            assert_eq!((&saved.before, &saved.cleaned), (&g.app.state.before, &g.app.state.cleaned));

            // Cleaned a second time, after Windows changed it: the first value is kept.
            let set = |key: &str, name: &str, number: u32| unsafe { windows::Win32::System::Registry::RegSetKeyValueW(windows::Win32::System::Registry::HKEY_CURRENT_USER, &HSTRING::from(format!("{root}{key}")), &HSTRING::from(name), windows::Win32::System::Registry::REG_DWORD.0, Some(&number as *const u32 as *const _), 4).ok().unwrap() };
            let (key, name, _) = adid.values[0];
            set(key, name, 1);
            g.app.clean.busy = false;
            g.clean_rows(vec![rows[0].clone()]);
            assert!(settings::is_on(&root, adid));
            assert_eq!(g.app.state.before["adid"], [None]);

            // Hämta opens the Store, and the app is remembered until it is seen installed.
            let gone = clean::Row { done: true, ours: true, ..row(clean::What::Gone, "app Microsoft.BingNews", news) };
            let fix = clean::Row { done: true, ours: true, ..rows[0].clone() };
            g.app.clean = view::Clean { rows: vec![gone.clone(), fix], tab: logic::tab::DONE, ..Default::default() };
            assert!(matches!(g.act(Action::Back(0)), After::Launch(page) if page.ends_with("9WZDNCRFHVFW")));
            assert!(g.app.state.cleaned.contains("app Microsoft.BingNews"));
            // A quiet look while the Store still works, and one when the app is there: neither says anything.
            let mark = "get app Microsoft.BingNews";
            let sak = clean::Row { done: true, ours: true, ..rows[1].clone() };
            let look = |found: clean::Row| clean::Report { rows: vec![found, sak.clone()], quiet: true, ..Default::default() };
            g.app.peek = None;
            g.take_report(look(gone.clone()));
            assert!(g.app.state.told.contains(mark) && g.app.state.cleaned.contains("app Microsoft.BingNews"));
            g.take_report(look(rows[2].clone()));
            assert!(g.app.peek.is_none(), "it was asked for");
            assert!(!g.app.state.told.contains(mark) && !g.app.state.cleaned.contains("app Microsoft.BingNews") && g.app.state.cleaned.contains("start Sak"));
            // Removed once more by the cleaner, the mark is gone with that.
            g.app.state.told.insert(mark.into());
            let done = std::mem::take(&mut g.app.clean);
            g.clean_rows(vec![rows[2].clone()]);
            assert!(!g.app.state.told.contains(mark) && g.app.state.cleaned.contains("app Microsoft.BingNews"));
            g.app.clean = done;
            _ = g.act(Action::Back(1));
            assert!(!settings::is_on(&root, adid) && !g.app.state.before.contains_key("adid") && !g.app.clean.rows[1].done);

            // What comes back is told once.
            g.app.clean.busy = false;
            g.clean_rows(vec![rows[0].clone()]);
            g.app.clean.busy = false;
            g.app.peek = None;
            let back = || clean::Report { rows: vec![rows[0].clone(), sak.clone()], quiet: true, ..Default::default() };
            g.take_report(back());
            let told = |g: &Glimt| g.app.peek.as_ref().and_then(|p| p.notice.as_ref()).map(|n| n.target.clone());
            assert_eq!(told(&g).as_deref(), Some(view::CLEAN_BACK));
            g.app.peek = None;
            g.take_report(back());
            assert_eq!(told(&g), None);

            // Ångra allt puts everything back but the dark look, which has its own switch.
            g.app.state.before.insert("dark".into(), vec![None, None]);
            // The question counts what the list shows as put back, and names hibernation only while its file is missing.
            let fix = clean::Row { done: true, ours: true, ..rows[0].clone() };
            let sleep = |done| clean::Row { done, ours: true, ..row(clean::What::Sleep, "sleep", 0) };
            let asked = |g: &mut Glimt, listed: Vec<clean::Row>| {
                g.app.clean = view::Clean { rows: listed, tab: logic::tab::DONE, ..Default::default() };
                _ = g.act(Action::BackAll);
                let text = g.app.ask.as_ref().unwrap().text.clone();
                _ = g.answer(false);
                text
            };
            let one = t("1 inställning eller program som startar blir som förut. Appar hämtar du en i taget, de som går att hämta. Raderade filer kommer inte tillbaka.");
            let two = fill("{} inställningar och program som startar blir som de var. Appar hämtar du en i taget, de som går att hämta. Raderade filer kommer inte tillbaka.", 2);
            let admin = t("Windows frågar efter administratör för vilolägesfilen. Säger du nej görs allt annat ändå.");
            g.app.state.cleaned.insert("sleep".into());
            assert_eq!(asked(&mut g, vec![fix.clone(), gone.clone()]), one);
            assert_eq!(asked(&mut g, vec![fix.clone(), sak.clone(), sleep(false)]), two);
            assert_eq!(asked(&mut g, vec![fix.clone(), sleep(true)]), format!("{two}\n\n{admin}"));
            g.app.state.cleaned.remove("sleep");
            g.app.clean = view::Clean { rows: vec![fix, sak.clone()], tab: logic::tab::DONE, ..Default::default() };
            assert!(g.app.state.cleaned.contains("start Sak"));
            _ = g.act(Action::BackAll);
            _ = g.answer(true);
            assert!(!settings::is_on(&root, adid));
            assert_eq!(g.app.state.before.keys().collect::<Vec<_>>(), ["dark"]);
            assert!(!g.app.state.cleaned.contains("start Sak") && g.app.state.cleaned.contains("app Microsoft.BingNews"));

            // Offers: cleaned before Windows had the newer value, cleaned again after an update added it, and taken back.
            let offers = &logic::TWEAKS[order("offers")];
            let (key, newer, _) = offers.values[1];
            let first = settings::values(&root, offers).unwrap()[0];
            let fix = row(clean::What::Fix, "fix offers", order("offers"));
            g.app.clean.busy = false;
            g.clean_rows(vec![fix.clone()]);
            set(key, newer, 1);
            g.app.clean.busy = false;
            g.clean_rows(vec![fix.clone()]);
            assert!(settings::is_on(&root, offers));
            assert_eq!(g.app.state.before["offers"], [first, Some(1)]);
            g.app.clean = view::Clean { rows: vec![clean::Row { done: true, ours: true, ..fix }], tab: logic::tab::DONE, ..Default::default() };
            _ = g.act(Action::Back(0));
            assert_eq!(settings::values(&root, offers).unwrap(), [first, Some(1)]);
            assert!(!g.app.state.before.contains_key("offers") && !g.app.clean.rows[0].done, "not under Rensat");

            // What Windows refuses to put back is said, and so is a state that cannot be saved.
            g.app.state.before.insert("adid".into(), vec![Some(1)]);
            let taken = clean::Row { done: true, ours: true, ..rows[0].clone() };
            g.app.clean = view::Clean { rows: vec![taken.clone()], tab: logic::tab::DONE, ..Default::default() };
            g.clean_root = format!(r"{root}{}\", "x".repeat(300)); // no key can have such a name
            _ = g.act(Action::Back(0));
            g.clean_root = root.clone();
            assert_eq!(g.app.clean.message, fill("Windows vägrade: {}", "fix adid"));
            assert!(g.app.state.before.contains_key("adid"));
            std::fs::remove_file(folder.join("state.txt")).unwrap();
            std::fs::create_dir(folder.join("state.txt")).unwrap();
            let unsaved = fill("Glimt kan inte spara i {}.", folder.display());
            _ = g.act(Action::Back(0));
            assert_eq!(g.app.clean.message, unsaved);
            g.app.clean.message.clear();
            g.clean_rows(vec![rows[1].clone()]);
            assert!(g.app.clean.message == unsaved && !g.app.state.cleaned.contains("start Sak"));
            std::fs::remove_dir(folder.join("state.txt")).unwrap();

            // The wheel belongs to what is in front.
            (g.app.state.no_wheel, g.wheel_for, g.app.pointer) = (true, None, None); // never the volume here
            _ = g.toggle(Kind::Settings);
            // The page with the user's pictures, with more of them than there is room for.
            (g.app.tab, g.app.gallery, g.app.row, g.app.guide, g.app.news) = (view::page::WALLPAPER, 1, 0, None, None);
            g.app.pictures = (0..80).map(|i| (format!("bild {i}"), None)).collect();
            _ = g.wheel_turned(-120);
            assert_eq!(g.app.row, 1, "the page moves");
            _ = g.toggle(Kind::Clean);
            let many = vec![clean::Row { group: logic::tab::APPS, ..rows[2].clone() }; 20];
            g.app.clean = view::Clean { rows: many, ..Default::default() };
            _ = g.wheel_turned(-120);
            assert_eq!((g.app.clean.scroll, g.app.row), (2, 1), "the cleaner alone, not the settings behind it");
            let high = g.pixels(Kind::Clean).1;
            g.app.clean.message = "Windows sade nej. ".repeat(20);
            g.stale(Kind::Clean);
            g.draw();
            assert!(g.pixels(Kind::Clean).1 > high && g.grown[1] == g.pixels(Kind::Clean).1, "a long message makes it higher, and it gets a new place");
            FRONT.set(g.surface(Kind::Settings).window);
            _ = g.wheel_turned(120);
            assert_eq!((g.app.clean.scroll, g.app.row), (2, 0), "unless they were clicked");
            FRONT.set(HWND::default());
            g.app.row = 1;
            _ = g.ask("x".into(), "y".into(), "OK", None);
            _ = g.wheel_turned(-120);
            assert_eq!((g.app.clean.scroll, g.app.row), (2, 1), "nobody behind a question");
            g.close(Kind::Ask);
            _ = g.toggle(Kind::Search);
            g.app.search.query = "?".into();
            g.find();
            _ = g.wheel_turned(-120);
            assert!(g.app.search.scroll > 0, "Start and all its commands are in front");
            assert_eq!((g.app.clean.scroll, g.app.row), (2, 1), "and have the wheel alone");
            g.close(Kind::Search);
            _ = g.wheel_turned(120);
            assert_eq!((g.app.clean.scroll, g.app.row), (0, 1));

            _ = unsafe { windows::Win32::System::Registry::RegDeleteTreeW(windows::Win32::System::Registry::HKEY_CURRENT_USER, &HSTRING::from(root.trim_end_matches('\\'))) };
            // The key above the corners goes too, when no other run has one in it.
            _ = unsafe { windows::Win32::System::Registry::RegDeleteKeyW(windows::Win32::System::Registry::HKEY_CURRENT_USER, w!(r"Software\GlimtTestClean")) };
            _ = std::fs::remove_dir_all(folder);
        }).join().unwrap();
    }

    #[test]
    fn invisible_windows_are_not_games() {
        unsafe {
            let window = CreateWindowExW(WINDOW_EX_STYLE(0), w!("Static"), None, WS_POPUP, 0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN), None, None, None, None).unwrap();
            let full = sys::fills_screen(window);
            _ = DestroyWindow(window);
            assert!(!full);
        }
    }

    /// What lies behind a window in front rests, and nothing blinks over a game.
    fn what_is_covered_rests(g: &mut Glimt, game: HWND, small: HWND) {
        if !g.animated() {
            println!("Windows shows no movements, so nothing could rest");
            return;
        }
        assert!(sys::fills_screen(game));
        let kinds = [Kind::Buddy, Kind::Wave, Kind::Island, Kind::Music];
        let surfaces = kinds.map(|kind| {
            let s = g.surface(kind);
            let was = (s.visible, s.shown, s.at);
            (s.visible, s.shown, s.at) = (true, true, (100, 100));
            was
        });
        let was = (g.app.work, FRONT.get(), std::mem::replace(&mut g.full_screen, false), g.app.pointer.take(), g.app.poked.take(), std::mem::replace(&mut g.app.state.clock, 0));
        g.app.work.claude = 1;
        // The dance, the wave and the dots.
        let goes = |g: &mut Glimt| {
            g.waving = true;
            g.update_wave();
            g.update_dance();
            g.update_beat();
            (g.dancing, g.waving, g.beating)
        };
        FRONT.set(HWND::default());
        assert_eq!(goes(g), (true, true, true), "with nothing in front the desktop may well be seen");
        FRONT.set(game);
        assert_eq!(goes(g), (false, false, true));
        (g.surface(Kind::Buddy).at, g.surface(Kind::Wave).at) = ((g.screen.0 + 100, 100), (g.screen.0 + 100, 100));
        assert_eq!(goes(g), (true, true, true), "on another screen");
        (g.surface(Kind::Buddy).at, g.surface(Kind::Wave).at) = ((100, 100), (100, 100));
        g.full_screen = true;
        assert_eq!(goes(g), (false, false, false), "over a game");
        g.app.pointer = Some((Kind::Buddy, 10.0, 10.0));
        assert!(goes(g).0, "the pointer is on it");
        (g.app.pointer, g.full_screen) = (None, false);
        assert!(!goes(g).0);
        FRONT.set(small);
        g.windows_changed();
        assert!(g.dancing, "at once when the window has gone");
        unsafe {
            let large = CreateWindowExW(WINDOW_EX_STYLE(0), w!("Static"), None, WS_OVERLAPPEDWINDOW, 0, 0, 300, 200, None, None, None, None).unwrap();
            _ = ShowWindow(large, SW_SHOWMAXIMIZED);
            FRONT.set(large);
            assert!(g.hidden_behind());
            _ = ShowWindow(large, SW_SHOWMINNOACTIVE);
            assert!(!g.hidden_behind(), "minimised, though the keyboard is still there");
            FRONT.set(small);
            _ = DestroyWindow(large);
        }

        let had = (g.app.song.take(), g.app.player, g.app.status.saver);
        g.app.song = Some(media::Song { title: "a".into(), artist: String::new(), playing: true, cover: vec![], source: "x".into(), time: Some(media::Time { at: 5.0, seen: Instant::now(), length: 100.0 }) });
        // Saving battery there are no ripples, only the slow steps.
        (g.app.player, g.app.status.saver, g.surface(Kind::Music).at) = (false, true, (100, 100));
        FRONT.set(game);
        g.update_glide();
        assert_eq!(g.gliding, None);
        FRONT.set(HWND::default());
        g.update_glide();
        assert_eq!(g.gliding, Some(100));
        FRONT.set(game);
        g.app.player = true;
        g.update_glide();
        assert_eq!(g.gliding, Some(100), "the player in the island is over the window");

        (g.app.song, g.app.player, g.app.status.saver) = had;
        (g.app.work, g.full_screen, g.app.pointer, g.app.poked, g.app.state.clock) = (was.0, was.2, was.3, was.4, was.5);
        FRONT.set(was.1);
        for (kind, was) in kinds.into_iter().zip(surfaces) {
            let s = g.surface(kind);
            (s.visible, s.shown, s.at) = was;
        }
        g.waving = false;
        g.update_dance();
        g.update_beat();
        g.update_glide();
    }

    /// What is stretched while it opens is made without a picture in between, except for a dock that comes apart.
    fn a_snapshot_is_made_from_the_canvas(g: &mut Glimt) {
        for (kind, tuck) in [(Kind::Mixer, 0), (Kind::Dock, 1)] {
            let was = std::mem::replace(&mut g.app.state.tuck, tuck);
            let s = g.surface(kind);
            let had = (s.visible, s.shown, s.wanted, s.stale, s.progress, s.ends, s.snapshot.take());
            (s.visible, s.shown, s.wanted, s.stale, s.progress, s.ends) = (true, true, true, true, Spring::resting(0.5), (0.0, 0.0));
            COPIES.set(0);
            g.draw();
            assert_eq!(COPIES.get(), (kind == Kind::Dock) as u32, "{kind:?}");
            let s = g.surface(kind);
            assert!(s.snapshot.is_some(), "{kind:?}");
            assert_eq!(s.ends.1 > s.ends.0, tuck != logic::GLIDE && kind == Kind::Dock, "{kind:?} {:?}", s.ends);
            (s.visible, s.shown, s.wanted, s.stale, s.progress, s.ends, s.snapshot) = had;
            g.app.state.tuck = was;
        }
    }

    /// A second that was put off for a movement waits its turn after it, and runs once.
    fn a_late_second_waits(mut g: Glimt) -> Glimt {
        g.start_moving();
        g.late = Some(Instant::now());
        for _ in 0..1000 {
            g.frame();
            if !g.moving.load(Ordering::Acquire) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!g.moving.load(Ordering::Acquire) && g.late.is_some(), "not in the same message as the last picture");
        let window = g.surfaces[0].window;
        let tell = |mut g: Glimt, moving: bool, since: Instant| {
            g.moving.store(moving, Ordering::Release);
            g.late = Some(since);
            GLIMT.set(Some(g));
            on_message(window, WM_TIMER, WPARAM(LATE), LPARAM(0));
            let g = GLIMT.take().unwrap();
            let waits = g.late.is_some();
            (g, waits)
        };
        let now = Instant::now();
        let (g, waits) = tell(g, true, now);
        assert!(waits, "the user has already begun the next movement");
        let (g, waits) = tell(g, true, now - Duration::from_millis(700));
        assert!(!waits, "but it never waits for long");
        let (g, waits) = tell(g, false, now);
        assert!(!waits);
        g
    }

    #[test]
    fn a_dark_screen_is_two_quick_waits_in_a_row() {
        let mut before = false;
        let waits = [true, true, true, false, true, false, true, true];
        assert_eq!(waits.map(|quick| dark_screen(quick, &mut before)), [false, true, true, false, false, false, false, true]);
    }

    /// The friend in the dock is where the dock says, lies on it, goes and comes with it and is never dragged.
    fn the_friend_lives_in_the_dock(g: &mut Glimt) {
        let buddy = Kind::Buddy.name();
        let s = &g.app.state;
        let (had, work) = ((s.hide_dock, s.keep_dock, s.still, s.perch, s.hidden.clone(), s.locked.clone(), s.positions.clone(), s.place), g.app.work);
        let was = (g.full_screen, g.tucked, g.guarded, g.app.pointer.take(), g.app.poked.take(), g.surface(Kind::Dock).visible);
        (g.full_screen, g.tucked, g.app.work, g.app.work_done, g.surface(Kind::Dock).visible) = (false, false, Default::default(), None, true);
        (g.app.state.hide_dock, g.app.state.keep_dock, g.app.state.still) = (false, true, false);
        if !g.surface(Kind::Buddy).visible {
            g.toggle_widget(Kind::Buddy);
        }
        g.app.state.positions.remove(buddy);
        g.app.state.locked.remove(buddy);
        g.app.state.perch = false;
        let settle = |g: &mut Glimt| {
            let since = Instant::now();
            while g.step(0.03) {
                assert!(since.elapsed() < Duration::from_secs(10), "it never came to rest");
                g.draw();
            }
            g.draw();
        };
        let there = |g: &mut Glimt| {
            let ((x, y), zoom, dock) = (g.app.perch_at(), g.zoom(Kind::Dock), g.surface(Kind::Dock).at);
            let (window, under) = (g.surface(Kind::Buddy).window, g.surfaces[0].window);
            assert_eq!(g.surface(Kind::Buddy).at, (dock.0 + (x * zoom).round() as i32, dock.1 + (y * zoom).round() as i32), "where the dock says");
            let mut next = unsafe { GetWindow(window, GW_HWNDNEXT) }.unwrap_or_default();
            while !next.is_invalid() && next != under && unsafe { GetAncestor(next, GA_ROOTOWNER) } == under {
                next = unsafe { GetWindow(next, GW_HWNDNEXT) }.unwrap_or_default();
            }
            assert_eq!(next, under, "the dock lies right under it");
            let on_top = |window| unsafe { GetWindowLongW(window, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 != 0;
            assert_eq!((on_top(under), on_top(window)), (g.replaces_taskbar(), g.replaces_taskbar()), "and both on top of all in place of the taskbar");
        };
        _ = g.set(Setting::Friend(2));
        g.update_shown();
        settle(g);
        assert!(g.app.perched() && g.surface(Kind::Buddy).shown && g.surface(Kind::Buddy).wanted && g.surface(Kind::Buddy).snapshot.is_none());
        assert!(g.pixels(Kind::Buddy).0 < (100.0 * g.zoom(Kind::Dock)) as i32, "small");
        there(g);
        // Over the taskbar of Windows and in place of it, and after everything that lifts the dock or the parts.
        for guarded in [true, false] {
            g.guarded = guarded;
            g.arrange();
            g.draw();
            let on_top = unsafe { GetWindowLongW(g.surfaces[0].window, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 != 0;
            assert_eq!(on_top, g.replaces_taskbar(), "both ways are tried");
            there(g);
            g.keyboard_moved();
            there(g);
        }
        g.guarded = was.2;
        g.arrange();
        there(g);
        _ = unsafe { SetWindowPos(g.surfaces[0].window, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
        g.update_shown();
        there(g);
        // A click, a pull and a lock write nothing about where it is.
        let window = g.surface(Kind::Buddy).window;
        let at = g.surface(Kind::Buddy).at;
        let middle = (g.pixels(Kind::Buddy).0 / 2, g.pixels(Kind::Buddy).1 * 3 / 4);
        POINTER.set(Some(POINT { x: at.0 + middle.0, y: at.1 + middle.1 }));
        g.pressed(window, middle);
        g.pointer_moved(window, middle);
        g.released();
        _ = g.set(Setting::Lock(Kind::Buddy));
        (0..2).for_each(|_| _ = g.set(Setting::LockAll));
        assert!(!g.app.state.positions.contains_key(buddy) && g.surface(Kind::Buddy).at == at);
        g.app.state.locked.clear();
        g.app.pointer = None; // the press left it there
        if g.animated() {
            the_friend_is_thrown(g, &there);
        }
        POINTER.set(None);
        // Away with the dock, and back with it.
        for game in [false, true] {
            (g.full_screen, g.tucked) = (game, !game);
            g.update_shown();
            g.update_dance();
            assert!(!g.surface(Kind::Buddy).wanted && !g.dancing);
            settle(g);
            assert!(!g.surface(Kind::Buddy).shown);
            (g.full_screen, g.tucked) = (false, false);
            g.update_shown();
            // Not a frame of it before the dock has arrived.
            while g.step(0.016) {
                assert!(g.surfaces[0].progress == Spring::resting(1.0) || g.surface(Kind::Buddy).progress.at == 0.0, "it waits for the dock");
                g.draw();
            }
            g.draw();
            assert!(g.surface(Kind::Buddy).wanted && g.surface(Kind::Buddy).shown && g.surface(Kind::Buddy).progress == Spring::resting(1.0));
            there(g);
        }
        // And gone in the first frame in which the dock leaves.
        g.tucked = true;
        g.update_shown();
        g.step(0.016);
        assert!(!g.surface(Kind::Buddy).shown, "nothing of it is left where the dock was");
        g.tucked = false;
        g.update_shown();
        settle(g);
        // Nothing moves when nothing happens. While an AI works only the friend is painted again, and when it is done it sleeps.
        g.update_dance();
        assert!(!g.step(0.03));
        let friend = g.surface(Kind::Buddy);
        assert!(!friend.stale && !friend.moved && friend.progress == Spring::resting(1.0));
        assert!(!g.dancing);
        if g.animated() {
            g.app.work.claude = 1;
            g.update_dance();
            assert!(g.dancing);
            g.tucked = true;
            g.update_shown();
            g.update_dance();
            assert!(!g.dancing, "it rests while the dock is away");
            g.tucked = false;
            g.update_shown();
            g.app.work.claude = 0;
            g.update_dance();
        }
        settle(g);
        g.app.work_done = Some(("Claude", Instant::now() - Duration::from_secs(9)));
        g.held = true;
        g.surface(Kind::Buddy).stale = false;
        g.second_now();
        assert!(g.app.work_done.is_none() && g.surface(Kind::Buddy).stale, "or it would stay awake");
        g.held = false;
        g.draw();
        // To the desktop and back while it is shown: at once, in its new size.
        _ = g.set(Setting::Friend(1));
        let friend = g.surface(Kind::Buddy);
        assert!(friend.shown && friend.wanted && friend.snapshot.is_none());
        assert!(!g.app.state.perch && g.pixels(Kind::Buddy).0 > (200.0 * g.scale) as i32);
        _ = g.act(Action::Set(Setting::Friend(2)));
        settle(g);
        there(g);
        // Off goes the ordinary way, and nothing of it is left behind.
        let moves = g.animated();
        _ = g.act(Action::Set(Setting::Friend(0)));
        assert!(g.app.state.hidden.contains(buddy) && (!moves || g.surface(Kind::Buddy).shown && !g.surface(Kind::Buddy).wanted));
        g.step(0.016);
        assert!(!g.surface(Kind::Buddy).shown, "gone with its place in the dock, not left beside it");
        settle(g);
        assert!(!g.surface(Kind::Buddy).shown && !g.surface(Kind::Buddy).visible);
        // Undo gives back what was chosen, and the switch among the parts shows it where it last was.
        _ = g.act(Action::Set(Setting::Undo));
        settle(g);
        assert!(g.app.perched() && g.surface(Kind::Buddy).shown);
        there(g);
        (0..2).for_each(|_| _ = g.set(Setting::Part(Kind::Buddy)));
        settle(g);
        assert!(g.app.perched());
        there(g);
        _ = g.set(Setting::Friend(0));
        settle(g);
        let s = &mut g.app.state;
        (s.hide_dock, s.keep_dock, s.still, s.perch, s.hidden, s.locked, s.positions, s.place) = had;
        (g.app.work, g.full_screen, g.tucked, g.app.pointer, g.app.poked, g.surface(Kind::Dock).visible) = (work, was.0, was.1, was.3, was.4, was.5);
        let hidden = g.app.state.hidden.contains(buddy);
        g.surface(Kind::Buddy).visible = !hidden;
        g.update_shown();
        g.arrange();
        settle(g);
    }

    /// A click is no throw, what is thrown comes home, and nothing leaves it lying somewhere.
    fn the_friend_is_thrown(g: &mut Glimt, there: &impl Fn(&mut Glimt)) {
        let window = g.surface(Kind::Buddy).window;
        // Presses it, moves the hand that far in two steps and lets go so many milliseconds later.
        let drag = |g: &mut Glimt, (x, y): (i32, i32), wait: u32| {
            let (at, size) = (g.surface(Kind::Buddy).at, g.pixels(Kind::Buddy));
            let middle = (size.0 / 2, size.1 * 3 / 4);
            let hand = |part: i32| POINTER.set(Some(POINT { x: at.0 + middle.0 + x * part / 2, y: at.1 + middle.1 + y * part / 2 }));
            hand(0);
            g.pressed(window, middle);
            for part in 1..3 {
                CLOCK.set(CLOCK.get() + 20);
                hand(part);
                g.pointer_moved(window, middle);
            }
            CLOCK.set(CLOCK.get() + wait);
            g.released();
        };
        let lands = |g: &mut Glimt| {
            for _ in 0..600 {
                g.step(1.0 / 60.0);
                if matches!(g.toss, Some(Toss::Dizzy(_))) {
                    g.toss = Some(Toss::Dizzy(Instant::now() - DIZZY));
                    g.get_up();
                }
                assert!(!g.surface(Kind::Dock).stale, "the dock is never painted for it");
                g.draw();
                if g.toss.is_none() {
                    break;
                }
            }
            assert!(g.toss.is_none() && g.app.tossed.is_none() && g.drag.is_none());
        };
        let home = |g: &mut Glimt| {
            assert!(g.toss.is_none() && g.app.tossed.is_none() && g.drag.is_none());
            let at = g.perched_at();
            assert_eq!(g.surface(Kind::Buddy).at, at);
        };
        let settle = |g: &mut Glimt| {
            for _ in 0..600 {
                if !g.step(0.03) {
                    break;
                }
                g.draw();
            }
            g.draw();
        };
        // Pressed, nudged and let go it is a click, on every edge.
        let place = g.app.state.place;
        for edge in 0..4 {
            _ = g.set(Setting::Place(logic::place_at(edge, 1)));
            settle(g);
            let at = g.surface(Kind::Buddy).at;
            drag(g, (4, -4), 0);
            assert!(g.toss.is_none() && g.app.tossed.is_none() && g.surface(Kind::Buddy).at == at, "{edge}");
        }
        _ = g.set(Setting::Place(place));
        g.app.pointer = None;
        settle(g);
        // Thrown up and to the side, it lands and leaps home, and nothing goes on or is written.
        g.surface(Kind::Dock).stale = false;
        drag(g, (200, -200), 0);
        assert!(matches!(g.toss, Some(Toss::Air { speed, tumbles: true, .. }) if speed.0 > 0.0 && speed.1 < 0.0));
        assert!(g.out() && g.app.tossed.is_some());
        g.app.pointer = None;
        lands(g);
        home(g);
        assert!(!g.dancing, "its legs rest as soon as it is home");
        settle(g);
        there(g);
        assert!(!g.step(0.03) && !g.dancing && !g.app.state.positions.contains_key(Kind::Buddy.name()));
        // A hand that has stopped only drops it.
        drag(g, (200, -200), 200);
        assert!(matches!(g.toss, Some(Toss::Air { speed: (0.0, 0.0), tumbles: false, .. })));
        lands(g);
        // Put down gently inside a dock at the bottom, it stays on the glass and does not sink through it.
        _ = g.set(Setting::Place(logic::place_at(0, 1)));
        settle(g);
        let stood = g.perched_at().1;
        drag(g, (-60, 0), 200);
        for _ in 0..600 {
            g.step(1.0 / 60.0);
            assert!(g.surface(Kind::Buddy).at.1 <= stood + 1, "it sank through the glass");
            g.draw();
            if g.toss.is_none() {
                break;
            }
        }
        home(g);
        _ = g.set(Setting::Place(place));
        g.app.pointer = None;
        settle(g);
        // Caught in the air it is in the hand, and dropped from there.
        drag(g, (200, -200), 0);
        (0..5).for_each(|_| _ = g.step(1.0 / 60.0));
        g.draw();
        let middle = (g.pixels(Kind::Buddy).0 / 2, g.pixels(Kind::Buddy).1 * 3 / 4);
        g.pressed(window, middle);
        assert!(g.toss.is_none() && g.carries_friend());
        g.released();
        assert!(matches!(g.toss, Some(Toss::Air { speed: (0.0, 0.0), .. })));
        lands(g);
        // Movements switched off, or the dock gone, while it is in the air: home at once.
        drag(g, (200, -200), 0);
        g.step(1.0 / 60.0);
        _ = g.set(Setting::Still);
        home(g);
        _ = g.set(Setting::Still);
        settle(g);
        drag(g, (200, -200), 0);
        g.step(1.0 / 60.0);
        g.full_screen = true;
        g.update_shown();
        home(g);
        g.full_screen = false;
        g.update_shown();
        settle(g);
        there(g);
        // Locked, it cannot be picked up.
        _ = g.set(Setting::Lock(Kind::Buddy));
        drag(g, (200, -200), 0);
        assert!(g.toss.is_none() && !g.out());
        _ = g.set(Setting::Lock(Kind::Buddy));
        g.app.pointer = None;
        g.update_dance();
        settle(g);
    }

    fn a_widget_without_glass_is_only_moved(g: &mut Glimt) {
        let (kind, pointer) = (Kind::Music, POINTER.get());
        let window = g.surface(kind).window;
        let s = g.surface(kind);
        let had = (s.shown, s.stale, s.moved, s.glassy, s.at);
        for glassy in [false, true] {
            let s = g.surface(kind);
            (s.shown, s.stale, s.moved, s.glassy) = (false, false, false, glassy); // not shown, so that `draw` leaves it
            g.drag = Some((kind, 0, 0));
            POINTER.set(Some(POINT { x: 200, y: 200 }));
            _ = g.pointer_moved(window, (0, 0));
            let s = g.surface(kind);
            assert_eq!((s.at, s.moved, s.stale), ((200, 200), !glassy, glassy));
        }
        let s = g.surface(kind);
        (s.shown, s.stale, s.moved, s.glassy, s.at) = had;
        g.drag = None;
        POINTER.set(pointer);
    }

    /// Counts the pictures of the dock that sixty steps ask for.
    fn icons_that_do_not_grow_are_not_painted(g: &mut Glimt) {
        if !g.animated() {
            println!("Windows shows no movements, so nothing could be painted for them");
            return;
        }
        let was = (g.app.state.play, g.app.state.look, g.app.pointer.take(), std::mem::replace(&mut g.full_screen, false));
        let s = g.surface(Kind::Dock);
        let had = (s.visible, s.shown, s.wanted, s.progress);
        (s.visible, s.shown, s.wanted, s.progress) = (true, true, true, Spring::resting(1.0));
        (g.app.state.play, g.app.state.look) = (view::NO_PLAY, 0);
        g.stale(Kind::Dock);
        g.draw();
        let hits = g.surface(Kind::Dock).hits.clone();
        let middle = |r: draw::Rect| Some((Kind::Dock, (r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0));
        let (icon, item) = hits.iter().find_map(|h| if let Action::Item(i) = h.1 { Some((h.0, i)) } else { None }).expect("a program in the dock");
        let start = hits[0].0;
        let painted = |g: &mut Glimt| (0..60).filter(|_| {
            g.surface(Kind::Dock).stale = false;
            g.step(0.016);
            g.surface(Kind::Dock).stale
        }).count();
        painted(g); // what was on its way arrives
        for pointer in [middle(icon), middle(start), None] {
            g.app.pointer = pointer;
            assert_eq!(painted(g), 0, "{pointer:?}");
        }
        g.app.pointer = middle(icon);
        let windows = std::mem::take(&mut g.app.items[item].windows);
        assert!(matches!(g.act(Action::Item(item)), After::Launch(_)));
        assert!(painted(g) > 0, "the hop is still seen");
        painted(g);
        assert!(g.app.items[item].lift == Spring::resting(0.0), "and then the small, sharp picture");
        assert_eq!(painted(g), 0);
        g.app.items[item].windows = windows;
        g.app.splash = None;
        g.close(Kind::Splash);
        // An icon that grows is painted as before, but not the wide Start button, which does not.
        g.app.state.play = 0;
        assert!(painted(g) > 0);
        let wide = (0..look::LOOKS.len()).find(|&i| look::LOOKS[i].start_width() > 60.0).unwrap();
        for (look, play) in [(0, 1), (wide, view::NO_PLAY), (wide, 1)] {
            (g.app.state.look, g.app.state.play, g.app.pointer) = (look, play, None);
            painted(g);
            g.app.start_play = Spring::resting(0.0); // the swing before this one may take longer
            g.app.pointer = middle(start);
            g.step(0.016);
            assert_eq!(g.app.start_play != Spring::resting(0.0), look == 0, "the Start of look {look} swings with {play}");
            assert!(look == 0 || g.app.start_lift == Spring::resting(0.0));
        }
        (g.app.state.play, g.app.state.look, g.app.pointer, g.full_screen) = was;
        painted(g);
        let s = g.surface(Kind::Dock);
        (s.visible, s.shown, s.wanted, s.progress) = had;
        g.stale(Kind::Dock);
        g.draw();
    }

    /// Clicks, pulls, types and opens things in an order that nobody would think of, on a desktop that nobody sees.
    /// GLIMT_SEED repeats a run.
    /// Undo, "Tillbaka till mitt" and "Återställ sidan" give back what the user had, also in and out of the glass dock and the macOS layout.
    #[test]
    fn what_was_the_users_own_comes_back() {
        std::thread::spawn(|| {
            unsafe {
                let hidden = CreateDesktopW(w!("GlimtAngra"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
                SetThreadDesktop(hidden).unwrap();
                OleInitialize(None).unwrap();
            }
            let folder = std::env::temp_dir().join("glimt-angra");
            std::fs::create_dir_all(&folder).unwrap();
            let mut g = build(State { plain_windows: true, no_work: true, ..State::new() }, folder.clone()).unwrap();
            g.place_everything();
            fn press(g: &mut Glimt, settings: &[Setting]) {
                settings.iter().for_each(|&setting| _ = g.act(Action::Set(setting)));
            }
            let dock = |g: &Glimt| { let s = &g.app.state; (s.dock, s.wide, s.place, s.play, s.flight, s.icon_look, s.lights, s.no_hover, s.no_tiles) };
            let (liquid, other) = (look::named("Liquid Glass").unwrap(), look::named("Paper").unwrap());
            let christmas = logic::READY.iter().position(|ready| ready.0 == logic::CHRISTMAS).unwrap();
            press(&mut g, &[Setting::Look(other), Setting::Dock(85), Setting::Play(1)]);
            let own = dock(&g);
            // Out of the glass dock and back. It is saved at once.
            press(&mut g, &[Setting::Look(liquid)]);
            assert!(std::fs::read_to_string(folder.join("state.txt")).unwrap().contains("liquid_before "));
            let (glass, kept) = (dock(&g), g.app.state.liquid_before.clone());
            press(&mut g, &[Setting::Look(other)]);
            assert_eq!(dock(&g), own);
            press(&mut g, &[Setting::Undo]);
            assert!(g.app.state.liquid() && dock(&g) == glass && g.app.state.liquid_before == kept);
            // A theme from the glass dock, taken back.
            press(&mut g, &[Setting::Ready(christmas), Setting::Undo]);
            assert!(g.app.state.liquid() && g.app.state.liquid_before == kept);
            press(&mut g, &[Setting::Look(other)]);
            assert_eq!(dock(&g), own);
            // A theme in the macOS layout, and later one's own again.
            press(&mut g, &[Setting::Mac, Setting::Ready(christmas), Setting::Mac]);
            assert!(g.app.undo.is_empty() && dock(&g) == own);
            press(&mut g, &[Setting::Ready(logic::READY.len())]);
            assert_eq!((dock(&g), g.app.state.look), (own, other));
            // Nothing to reset in a glass dock that has just come.
            press(&mut g, &[Setting::Look(liquid)]);
            for tab in [view::page::DOCK, view::page::MOTION, view::page::ICONS] {
                g.set(Setting::Tab(tab));
                assert!(g.app.changed_on_page().is_empty(), "{tab}");
            }
        }).join().unwrap();
    }

    #[test]
    fn a_monkey_cannot_break_it() {
        let folder = std::env::temp_dir().join(format!("glimt-apa-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let seed = std::env::var("GLIMT_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or_else(|| SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs() as u32 | 1);
        let steps = std::env::var("GLIMT_STEPS").ok().and_then(|s| s.parse().ok()).unwrap_or(400);
        println!("seed {seed}");
        std::thread::spawn({
            let folder = folder.clone();
            move || monkey(folder, seed, steps)
        }).join().unwrap();
        _ = std::fs::remove_dir_all(folder);
    }

    // Exercise the real popup and the same client coordinates Windows gives
    // us mid-animation. This desktop is isolated from the user's session.
    fn glass_controls(g: &mut Glimt) {
        let saved = (g.app.state.still, g.app.bright, g.app.state.mac_tools, g.app.quick, g.app.pointer);
        let timer = (g.app.focus.left,g.app.focus.end);
        g.close(Kind::Mixer);
        g.app.state.mac_tools = 0;
        g.app.state.still = false;
        g.app.bright = Some(0.5);
        g.app.focus.end = None;
        g.carry_out(Action::Quick);
        let mixer = Kind::Mixer;
        let window = g.surface(mixer).window;
        assert!(g.app.control_open);
        let click = |g: &mut Glimt, action: Action, u:f32| {
            let r = g.surface(mixer).hits.iter().find(|h|h.1 == action).expect("control").0;
            let scale = g.zoom(mixer) * view::controls_scale(g.surface(mixer).progress.at);
            let xy = (((r.left+(r.right-r.left)*u)*scale).round() as i32, ((r.top+r.bottom)*0.5*scale).round() as i32);
            g.pressed(window,xy);
            _ = g.released();
        };
        g.step(0.035);
        g.draw();
        click(g,Action::Bright,0.36);
        assert!((g.app.bright.unwrap() - 0.36).abs() < 0.018);
        // Reverse the transition before it has settled.
        g.carry_out(Action::Quick);
        g.step(0.016);
        g.draw();
        g.carry_out(Action::Quick);
        for _ in 0..40 { g.step(0.025); }
        g.draw();
        assert_eq!(g.surface(mixer).progress,Spring::resting(1.));
        assert!(g.surface(mixer).snapshot.is_none());
        let before = g.surface(mixer).hits.clone();
        click(g,Action::FocusToggle,0.5);
        assert!(g.app.focus.end.is_some());
        g.step(0.016);
        g.draw();
        if g.animated() { assert!(g.app.mac_press.is_some_and(|p| p.2.at > 0.32)); }
        for _ in 0..40 { g.step(0.025); }
        g.draw();
        assert!(g.app.mac_press.is_none());
        assert_eq!(before, g.surface(mixer).hits);
        click(g,Action::FocusToggle,0.5);
        assert!(g.app.focus.end.is_none());
        click(g,Action::MacEdit(None),0.5);
        assert!(g.app.mac_edit);
        click(g,Action::MacEdit(Some(0)),0.5);
        click(g,Action::MacEdit(None),0.5);
        assert!(g.surface(mixer).hits.iter().any(|h| h.1 == Action::Page(Some(Page::Networks))));
        g.app.state.still = true;
        g.close(mixer);
        g.carry_out(Action::Quick);
        assert_eq!(g.surface(mixer).progress,Spring::resting(1.));
        click(g,Action::FocusToggle,0.5);
        assert!(g.app.mac_press.is_none());
        g.close(mixer);
        (g.app.state.still,g.app.bright,g.app.state.mac_tools,g.app.quick,g.app.pointer) = saved;
        (g.app.focus.left,g.app.focus.end) = timer;
        g.app.mac_edit = false;
        g.update_shown();
    }

    /// The place in the song is pulled, and only goes to the player when it is let go.
    fn pull_the_song(g: &mut Glimt) {
        let song = |title: &str, at: f32| media::Song { title: title.into(), artist: "B".into(), playing: false, cover: vec![], source: "x".into(), time: Some(media::Time { at, seen: Instant::now(), length: 200.0 }) };
        let kept = (std::mem::replace(&mut g.app.song, Some(song("A", 10.0))), g.song.lock().unwrap().take(), g.app.pointer);
        // Instead of the real player.
        let (sender, commands) = std::sync::mpsc::channel();
        let real = std::mem::replace(&mut g.media, sender);
        let (window, zoom) = (g.surface(Kind::Music).window, g.zoom(Kind::Music));
        let was = (g.surface(Kind::Music).visible, std::mem::take(&mut g.surface(Kind::Music).hits));
        g.surface(Kind::Music).visible = true;
        g.stale(Kind::Music);
        g.draw();
        let bar = g.surface(Kind::Music).hits.iter().find(|h| matches!(h.1, Action::Seek)).unwrap().0;
        let at = |part: f32| (((bar.left + (bar.right - bar.left) * part) * zoom).round() as i32, ((bar.top + bar.bottom) / 2.0 * zoom) as i32);
        let press = |g: &mut Glimt| _ = g.pressed(window, at(0.25));
        let now = |g: &Glimt| g.app.song.as_ref().unwrap().position().unwrap().0;

        press(g);
        assert!((g.app.scrub.unwrap() - 0.25).abs() < 0.01);
        _ = g.pointer_moved(window, at(0.5));
        _ = g.pointer_moved(window, at(0.75));
        assert!((g.app.scrub.unwrap() - 0.75).abs() < 0.01 && commands.try_recv().is_err(), "the player hears nothing yet");
        // A panel that closes in the middle of it does not let go of the bar.
        g.close(Kind::Mixer);
        assert!(g.sliding.is_some());
        _ = g.released();
        assert!(matches!(commands.try_recv(), Ok(Some(media::Command::Seek(to))) if (to - 150.0).abs() < 2.0) && commands.try_recv().is_err());
        assert!((now(g) - 150.0).abs() < 2.0 && g.app.scrub.is_none() && g.sliding.is_none());
        // The player has not moved yet when it tells where it is, and the bar stays.
        *g.song.lock().unwrap() = Some(song("A", 10.0));
        _ = g.song_changed();
        assert!((now(g) - 150.0).abs() < 2.0, "the bar jumped back");
        // What it says later is how it went.
        g.sought = Some(Instant::now() - media::SETTLES);
        _ = g.song_changed();
        assert!((now(g) - 10.0).abs() < 2.0);
        // Another song in the middle of it: the place meant the one before.
        press(g);
        *g.song.lock().unwrap() = Some(song("C", 0.0));
        _ = g.song_changed();
        assert!(g.app.scrub.is_none() && g.sliding.is_none());
        _ = g.released();
        assert!(commands.try_recv().is_err());

        (g.media, g.app.song, g.app.pointer, g.sought) = (real, kept.0, kept.2, None);
        *g.song.lock().unwrap() = kept.1;
        (g.surface(Kind::Music).visible, g.surface(Kind::Music).hits) = was;
        // Every widget with something to point at is drawn again at once.
        for kind in [Kind::Often, Kind::Hogs, Kind::Music, Kind::Box(0)] {
            let before = (g.surface(kind).shown, std::mem::replace(&mut g.surface(kind).hits, vec![(bar, Action::Player)]));
            (g.surface(kind).shown, g.surface(kind).stale, g.app.pointer) = (false, false, None); // not shown, so that `draw` leaves it
            g.point_at(Some((kind, 150.0, 10.0)));
            assert!(g.surface(kind).stale, "{kind:?} lights up first when something else draws it");
            (g.surface(kind).shown, g.surface(kind).hits, g.app.pointer) = (before.0, before.1, None);
        }
    }

    #[test]
    fn a_program_in_start_is_carried_to_a_folder() {
        std::thread::spawn(|| {
            unsafe {
                let hidden = CreateDesktopW(w!("GlimtFolders"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
                SetThreadDesktop(hidden).unwrap();
                OleInitialize(None).unwrap();
            }
            let folder = std::env::temp_dir().join(format!("glimt-mappar-{}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            let mut g = build(State { plain_windows: true, no_work: true, still: true, ..State::new() }, folder.clone()).unwrap();
            g.place_everything();
            use folders::Folder::*;
            let list = [("Comfy", None), ("Discord", Some(Web)), ("Excel", Some(Office)), ("Minecraft", Some(Games)), ("Opera", Some(Web)), ("PowerPoint", Some(Office)), ("Roblox", Some(Games)), ("Skype", Some(Web)), ("Steam", Some(Games)), ("Word", Some(Office))];
            *g.programs.lock().unwrap() = list.map(|(name, folder)| Program { name: name.into(), target: format!(r"shell:AppsFolder\{name}"), icon: None, folder, tool: false }).into();
            let open = |g: &mut Glimt| {
                g.app.search = Default::default();
                g.open(Kind::Search);
                g.search();
            };
            // The middle of what shows a program or a folder under this name, in the pixels of Start.
            let place = |g: &mut Glimt, name: &str| {
                g.finish_painting();
                let zoom = g.zoom(Kind::Search);
                let results = &g.app.search.results;
                let (area, _) = *g.surfaces.iter().find(|s| s.kind == Kind::Search).unwrap().hits.iter().find(|h| matches!(h.1, Action::Result(i) if results[i].name == name)).unwrap_or_else(|| panic!("{name} is not shown"));
                (((area.left + area.right) / 2.0 * zoom) as i32, ((area.top + area.bottom) / 2.0 * zoom) as i32)
            };
            let carry = |g: &mut Glimt, window: HWND, from: (i32, i32), to: (i32, i32)| {
                g.pressed(window, from);
                g.pointer_moved(window, (from.0 + 40, from.1));
                g.pointer_moved(window, to);
                g.released();
            };
            let own = |g: &Glimt| g.app.state.own.iter().map(|o| format!("{} {}", o.0, o.1)).collect::<Vec<_>>();
            let inside = |g: &Glimt, id: &str| g.app.search.folders.iter().find(|f| f.id == id).map_or(0, |f| f.members.len());
            open(&mut g);
            let window = g.surface(Kind::Search).window;
            assert_eq!(g.app.search.folders.len(), 3);

            // Let go at once, it starts.
            let at = place(&mut g, "Comfy");
            g.pressed(window, at);
            assert!(g.surface(Kind::Search).visible, "nothing before it is let go");
            assert!(matches!(g.released(), After::Launch(target) if target.ends_with("Comfy")) && !g.surface(Kind::Search).visible);
            open(&mut g);

            // Onto a folder.
            let (from, to) = (place(&mut g, "Comfy"), place(&mut g, folders::Folder::Games.name()));
            carry(&mut g, window, from, to);
            assert_eq!((own(&g), inside(&g, "games")), (vec!["games comfy".into()], 4));
            assert!(std::fs::read_to_string(folder.join("state.txt")).unwrap().contains("own games\tcomfy\tComfy\n"), "saved");
            assert!(g.surface(Kind::Search).visible);

            // Esc while carrying: nothing changes, and Start stays.
            let (from, to) = (place(&mut g, "Excel"), place(&mut g, folders::Folder::Web.name()));
            g.pressed(window, from);
            g.pointer_moved(window, to);
            assert!(g.app.search.carried.is_some());
            g.key(window, VK_ESCAPE);
            g.released();
            assert!(own(&g).len() == 1 && g.app.search.carried.is_none() && g.surface(Kind::Search).visible);

            // Esc closes an open folder and leaves Start.
            g.act(Action::Result(g.app.search.results.iter().position(|r| r.target == "glimt-folder:games").unwrap()));
            g.key(window, VK_ESCAPE);
            assert!(g.app.search.open.is_none() && g.app.search.closing.is_none() && g.surface(Kind::Search).visible);
            assert!(!g.surface(Kind::Search).hits.iter().any(|h| h.1 == Action::CloseFolder));

            // Out of the open folder: it closes on the way, and let go on no folder the program is out of it.
            g.act(Action::Result(g.app.search.results.iter().position(|r| r.target == "glimt-folder:games").unwrap()));
            assert_eq!(g.app.search.open.as_deref(), Some("games"));
            let from = place(&mut g, "Comfy");
            let beside = {
                let zoom = g.zoom(Kind::Search);
                let veil = g.surface(Kind::Search).hits.iter().find(|h| h.1 == Action::CloseFolder).unwrap().0;
                (((veil.left + 3.0) * zoom) as i32, ((veil.bottom - 3.0) * zoom) as i32)
            };
            // Beside Start it is let go of, and nothing changes.
            carry(&mut g, window, from, (beside.0, -200));
            assert_eq!((own(&g), inside(&g, "games"), g.app.search.open.clone()), (vec!["games comfy".into()], 4, None));
            g.act(Action::Result(g.app.search.results.iter().position(|r| r.target == "glimt-folder:games").unwrap()));
            let from = place(&mut g, "Comfy");
            carry(&mut g, window, from, beside);
            assert_eq!((own(&g), inside(&g, "games"), g.app.search.open.clone()), (vec!["none comfy".into()], 3, None));

            // The same from the menu, which the menu key opens as well.
            g.app.search.chosen = g.app.search.results.iter().position(|r| r.name == "Comfy").unwrap();
            g.app.choose(0, 0);
            g.stale(Kind::Search);
            g.draw();
            g.key(window, VK_APPS);
            assert!(g.surface(Kind::Menu).visible && g.app.menu.iter().any(|m| m.2 == Action::MoveMenu(0)), "{:?}", g.app.menu);
            g.act(Action::MoveMenu(0));
            let row = |g: &Glimt, text: &str| g.app.menu.iter().find(|m| m.1 == text).map(|m| m.2);
            let office = row(&g, folders::Folder::Office.name()).unwrap();
            assert!(row(&g, t("Låt den sortera sig själv")).is_some());
            g.act(office);
            assert_eq!((own(&g), inside(&g, "office"), g.surface(Kind::Menu).visible), (vec!["office comfy".into()], 4, false));
            let at = place(&mut g, "Comfy");
            g.open_menu(window, at);
            g.act(Action::MoveMenu(0));
            let sort = row(&g, t("Låt den sortera sig själv")).unwrap();
            g.act(sort);
            assert!(own(&g).is_empty());

            // The way back is there also for a program that an update has moved since, which Start knows by its name.
            g.app.state.own = vec![("office".into(), r"c:\old\comfy.exe".into(), "Comfy".into())];
            g.refind();
            let at = place(&mut g, "Comfy");
            g.open_menu(window, at);
            g.act(Action::MoveMenu(0));
            let sort = row(&g, t("Låt den sortera sig själv")).expect("the way back");
            g.act(sort);
            assert!(own(&g).is_empty());

            // One program on another makes a folder of the two, when it has a name. Typing names it and searches nothing.
            open(&mut g);
            let (from, to) = (place(&mut g, "Comfy"), place(&mut g, "Discord"));
            carry(&mut g, window, from, to);
            assert!(g.app.search.naming.is_some() && g.app.state.folders.is_empty());
            let write = |g: &mut Glimt, text: &str| text.chars().for_each(|c| _ = g.typed(window, c as u32));
            g.key(window, VK_RETURN);
            assert!(g.app.search.naming.as_ref().is_some_and(|n| n.bad), "an empty name is not taken");
            write(&mut g, "windowsx\u{8}");
            g.key(window, VK_RETURN);
            assert!(g.app.search.naming.as_ref().is_some_and(|n| n.bad && n.text == "windows") && g.app.search.query.is_empty(), "nor the name of another");
            g.key(window, VK_ESCAPE);
            assert!(g.app.search.naming.is_none() && g.app.state.folders.is_empty() && g.surface(Kind::Search).visible);
            let (from, to) = (place(&mut g, "Comfy"), place(&mut g, "Discord"));
            carry(&mut g, window, from, to);
            write(&mut g, "Mina saker");
            g.key(window, VK_RETURN);
            let ids = |g: &Glimt| g.app.search.folders.iter().map(|f| f.id.clone()).collect::<Vec<_>>();
            assert_eq!((inside(&g, "u1"), ids(&g).last().cloned()), (2, Some("u1".into())));
            assert!(std::fs::read_to_string(folder.join("state.txt")).unwrap().contains("folder u1\tMina saker\n"));
            // Its menu renames it, and a press elsewhere leaves the name as it was.
            let at = place(&mut g, "Mina saker");
            g.open_menu(window, at);
            g.act(Action::RenameFolder);
            assert!(g.app.search.naming.as_ref().is_some_and(|n| n.text == "Mina saker"));
            write(&mut g, "!");
            let at = place(&mut g, "Excel");
            g.pressed(window, at);
            assert!(matches!(g.released(), After::Nothing) && g.surface(Kind::Search).visible, "a click elsewhere starts nothing");
            assert!(g.app.search.naming.is_none() && g.app.state.folders[0].1 == "Mina saker");
            let at = place(&mut g, "Mina saker");
            g.open_menu(window, at);
            g.act(Action::RenameFolder);
            write(&mut g, " 2");
            g.key(window, VK_RETURN);
            assert_eq!(g.app.state.folders[0].1, "Mina saker 2");
            // The name of a folder that is shown is taken. One whose programs are gone is not shown, and its name means that folder again.
            let name = |g: &mut Glimt| {
                g.start_naming(None, vec![r"shell:AppsFolder\Excel".into()]);
                write(g, "mina SAKER 2");
                g.key(window, VK_RETURN);
            };
            name(&mut g);
            assert!(g.app.search.naming.as_ref().is_some_and(|n| n.bad) && inside(&g, "u1") == 2);
            g.key(window, VK_ESCAPE);
            let (gone, left) = std::mem::take(&mut *g.programs.lock().unwrap()).into_iter().partition(|p| ["Comfy", "Discord"].contains(&p.name.as_str()));
            *g.programs.lock().unwrap() = left;
            g.refind();
            assert!(!ids(&g).contains(&"u1".to_string()));
            name(&mut g);
            assert_eq!((inside(&g, "u1"), g.app.state.folders.len()), (1, 1));
            g.programs.lock().unwrap().extend::<Vec<_>>(gone);
            g.programs.lock().unwrap().sort_by(|a, b| a.name.cmp(&b.name));
            g.move_program(r"shell:AppsFolder\Excel", None);
            assert_eq!(inside(&g, "u1"), 2);
            // A program moved out of the open folder leaves it open with the other, and the last one takes the folder with it.
            g.act(Action::Result(g.app.search.results.iter().position(|r| r.target == "glimt-folder:u1").unwrap()));
            let at = place(&mut g, "Comfy");
            g.open_menu(window, at);
            g.act(Action::MoveMenu(0));
            let web = row(&g, folders::Folder::Web.name()).unwrap();
            g.act(web);
            assert_eq!((inside(&g, "u1"), g.app.search.open.as_deref()), (1, Some("u1")));
            assert_eq!(g.app.search.results[g.app.search.chosen].name, "Discord");
            g.open_folder(None);
            let at = place(&mut g, "Mina saker 2");
            g.open_menu(window, at);
            g.act(Action::RemoveFolder);
            assert!(g.app.state.folders.is_empty() && !ids(&g).contains(&"u1".to_string()));
            assert_eq!(own(&g), ["web comfy"]);

            // A pinned program that the list does not know by that address cannot be carried: it starts at the press, as before.
            g.app.state.pins = Some(vec![r"C:\Windows\notepad.exe".into()]);
            g.app.load_pins(&g.g, 1.0);
            open(&mut g);
            let pinned = g.app.search.results[0].name.clone();
            let at = place(&mut g, &pinned);
            assert!(matches!(g.pressed(window, at), After::Launch(_)) && g.lift.is_none());

            // With the list alone a press starts the program at once.
            g.app.state.start_list = true;
            open(&mut g);
            let at = place(&mut g, "Comfy");
            assert!(matches!(g.pressed(window, at), After::Launch(_)));
            _ = std::fs::remove_dir_all(folder);
        }).join().unwrap();
    }

    /// What every surface costs to paint, in thousandths of a second. A screen of 180 Hz leaves 5.5 of them.
    #[test]
    #[ignore = "only measures"]
    fn what_a_picture_costs() {
        std::thread::spawn(|| {
            unsafe {
                let hidden = CreateDesktopW(w!("GlimtTimes"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
                SetThreadDesktop(hidden).unwrap();
                OleInitialize(None).unwrap();
            }
            let folder = std::env::temp_dir().join("glimt-tid");
            std::fs::create_dir_all(&folder).unwrap();
            let mut g = build(State { plain_windows: true, no_work: true, ..State::new() }, folder).unwrap();
            g.place_everything();
            // What happens every second or when the user switches window. The most is what is felt.
            fn often<R>(name: &str, mut run: impl FnMut() -> R) {
                let mut times: Vec<f32> = (0..60).map(|_| { let at = Instant::now(); _ = run(); std::thread::sleep(Duration::from_millis(5)); at.elapsed().as_secs_f32() * 1000.0 - 5.0 }).collect();
                times.sort_by(f32::total_cmp);
                println!("{name}: {:.2} ms, at most {:.2} ms", times[30], times[59]);
            }
            often("sleeping", || ());
            often("app_windows", shell::app_windows);
            often("status", || shell::status(None, false));
            often("status with the network", || shell::status(None, true));
            often("program_in_use", sys::program_in_use);
            often("wallpaper running", wallpaper::running);
            often("sounds", shell::sounds);
            often("guarded", shell::guarded);
            often("desktop files", sys::desktop_files);
            often("watch log", || std::fs::metadata(watch::log()));
            often("ram", sys::ram);
            let mut cpu = sys::Cpu::default();
            often("cpu", || cpu.read());
            let graphics = sys::Graphics::new();
            often("graphics", || graphics.as_ref().map(|g| g.read()));
            often("icon", || sys::icon(r"C:\Windows\explorer.exe", 256));
            often("desktop list", shell::desktop_list);
            often("display name", || sys::display_name(r"C:\Windows\explorer.exe"));
            // What opening the settings reads, with eight large pictures of the user's own.
            let own = g.folder.join("bakgrunder");
            std::fs::create_dir_all(&own).unwrap();
            (0..8).for_each(|i| std::fs::write(own.join(format!("{i}.jpg")), wallpaper::STILL_SHEET).unwrap());
            often("the sheet of stills", || g.app.load_stills(&g.g));
            often("the 52 pictures", || { g.app.scenes.clear(); g.app.load_scenes(&g.g); });
            let pictures: Vec<_> = wallpaper::PICTURES.iter().filter_map(|data| g.g.picture_from_bytes(data, 376, 212).ok()).collect();
            let sheet = g.g.picture_from_bytes(wallpaper::STILL_SHEET, wallpaper::SHEET_SIZE.0, wallpaper::SHEET_SIZE.1).unwrap();
            let stills: Vec<_> = (0..wallpaper::stills().len()).map(|i| sheet.part((i % wallpaper::SHEET) as u32 * 240, (i / wallpaper::SHEET) as u32 * 135, 240, 135)).collect();
            often("the colours of them all", || pictures.iter().chain(&stills).map(|p| wallpaper::hues(&p.pixels)[0]).sum::<f32>());
            often("the user's own pictures", || g.load_pictures());
            often("the changes to Windows", || logic::TWEAKS.iter().filter(|tweak| settings::is_on(settings::REAL, tweak)).count());
            often("the lock screen, the sizes of texts and the start", || (settings::own_lock(&g.folder), settings::opens_text(), settings::starts()));
            often("read_tweaks as the settings open", || { g.forget(Kind::Settings); g.read_tweaks(); });
            g.forget(Kind::Settings);
            // What a game has beside it: ten looks at its size and one round of everything else each second.
            let game = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("Static"), None, WS_POPUP | WS_VISIBLE, 0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN), None, None, None, None).unwrap() };
            FRONT.set(game);
            g.app.state.game_load = true;
            g.windows_changed();
            assert!(g.full_screen);
            often("a look at the size of a game", || g.look_for_full_screen());
            often("a second of a game", || { g.second_now(); g.draw(); });
            FRONT.set(HWND::default());
            _ = unsafe { DestroyWindow(game) };
            g.windows_changed();
            if std::env::var("GLIMT_DELAR").is_ok() {
                for look in [0, look::named("Bubbles").unwrap()] {
                    _ = g.set(Setting::Look(look));
                    let (size, zoom, window) = (g.pixels(Kind::Settings), g.zoom(Kind::Settings), g.surface(Kind::Settings).window);
                    let (w, h) = (size.0 as f32 / zoom, size.1 as f32 / zoom);
                    let measure = |name: &str, run: &mut dyn FnMut()| {
                        run();
                        let began = Instant::now();
                        (0..30).for_each(|_| run());
                        println!("{name}: {:.2} ms", began.elapsed().as_secs_f32() * 1000.0 / 30.0);
                    };
                    measure("empty canvas", &mut || _ = g.g.canvas(size.0, size.1, zoom, |_| {}, |_, _| Ok(())));
                    measure("to the window", &mut || _ = g.g.show(window, (0, 0), size, zoom, 1.0, |_| {}));
                    measure("to the window, cleared", &mut || _ = g.g.show_clear(window, (0, 0), size, zoom, 1.0, |_| vec![]));
                    measure("the card", &mut || _ = g.g.canvas(size.0, size.1, zoom, |gfx| _ = g.app.card(gfx, Kind::Settings), |_, _| Ok(())));
                    measure("everything", &mut || _ = g.g.canvas(size.0, size.1, zoom, |gfx| _ = g.app.paint(gfx, Kind::Settings), |_, _| Ok(())));
                    measure("everything to the window, cleared", &mut || _ = g.g.show_clear(window, (0, 0), size, zoom, 1.0, |gfx| g.app.paint(gfx, Kind::Settings).iter().map(|h| h.0).collect()));
                    let picture = g.g.canvas(size.0, size.1, zoom, |gfx| _ = g.app.paint(gfx, Kind::Settings), |_, pixels| Ok(Picture { width: size.0 as u32, height: size.1 as u32, pixels: pixels.to_vec() })).unwrap();
                    let snapshot = g.g.bitmap(&picture).unwrap();
                    measure("stretched while it opens", &mut || _ = g.g.show(window, (0, 0), size, zoom, 0.5, |gfx| gfx.picture(&snapshot, rect(0.3, 0.3, w * 0.9, h * 0.9), 0.0, 1.0)));
                    measure("only moved and faded", &mut || _ = Gfx::fade(window, (0, 0), 0.5));
                }
                return;
            }
            for picker in 1..view::PICKERS.len() {
                g.app.state.picker = picker;
                _ = g.open_ring(POINT::default());
                g.app.strip.as_mut().unwrap().at.at += 0.4;
                let (size, zoom, window) = (g.pixels(Kind::Menu), g.zoom(Kind::Menu), g.surface(Kind::Menu).window);
                let began = Instant::now();
                (0..40).for_each(|_| _ = g.g.show_clear(window, (0, 0), size, zoom, 1.0, |gfx| g.app.paint(gfx, Kind::Menu).iter().map(|h| h.0).collect()));
                println!("{:12} {}x{}: {:.2} ms", view::PICKERS[picker], size.0, size.1, began.elapsed().as_secs_f32() * 1000.0 / 40.0);
                g.close(Kind::Menu);
            }
            for look in [0, look::named("Liquid Glass").unwrap(), look::named("Bubbles").unwrap(), look::named("Soft").unwrap()] {
                _ = g.set(Setting::Look(look));
                g.g.bends = g.app.look().bends();
                g.g.set_wallpaper(None);
                let began = Instant::now();
                g.g.load_wallpaper(&sys::wallpaper_path());
                println!("the wallpaper for the glass: {:.1} ms", began.elapsed().as_secs_f32() * 1000.0);
                (g.app.song, g.app.player) = (Some(media::Song { title: "En låt".into(), artist: "Någon".into(), playing: true, cover: vec![], source: "x".into(), time: Some(media::Time { at: 10.0, seen: Instant::now(), length: 200.0 }) }), false);
                for (kind, open) in [(Kind::Dock, false), (Kind::Island, false), (Kind::Island, true), (Kind::Search, false), (Kind::Mixer, false), (Kind::Settings, false), (Kind::Music, false), (Kind::Month, false), (Kind::Clock, false)] {
                    (g.app.player, g.app.grow, g.app.open) = (open, open as u8 as f32, open as u8 as f32);
                    let (size, zoom, window) = (g.pixels(kind), g.zoom(kind), g.surface(kind).window);
                    let (mut paint, mut all) = (0.0, 0.0);
                    const TIMES: usize = 40;
                    for _ in 0..TIMES {
                        let began = Instant::now();
                        _ = g.g.show_clear(window, (0, 0), size, zoom, 1.0, |gfx| {
                            let at = Instant::now();
                            let hits = g.app.paint(gfx, kind);
                            paint += at.elapsed().as_secs_f32();
                            hits.iter().map(|h| h.0).collect()
                        });
                        all += began.elapsed().as_secs_f32();
                    }
                    println!("{:12} {kind:?}{} {}x{}: {:.2} ms, {:.2} of them painting calls", look::LOOKS[look].name, if open { " open" } else { "" }, size.0, size.1, all * 1000.0 / TIMES as f32, paint * 1000.0 / TIMES as f32);
                }
            }
        }).join().unwrap();
    }

    /// What a second costs while an AI works: the friend's twenty pictures and what happens once a second, on a desktop that nobody sees.
    #[test]
    #[ignore = "only measures"]
    fn what_a_second_costs() {
        std::thread::spawn(|| {
            unsafe {
                let hidden = CreateDesktopW(w!("GlimtSecond"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
                SetThreadDesktop(hidden).unwrap();
                OleInitialize(None).unwrap();
            }
            let folder = std::env::temp_dir().join("glimt-sekund");
            std::fs::create_dir_all(&folder).unwrap();
            let mut g = build(State { plain_windows: true, no_work: true, ..State::new() }, folder).unwrap();
            g.place_everything();
            g.patience = Duration::from_secs(60); // nothing is put off to a timer that never comes here
            g.app.state.hidden.remove(Kind::Buddy.name());
            (g.surface(Kind::Buddy).visible, g.app.work.claude) = (true, 1);
            g.update_shown();
            (0..200).for_each(|_| _ = g.step(0.03));
            g.moving.store(false, Ordering::Release);
            g.update_dance();
            g.update_beat();
            g.second_now();
            g.draw();
            println!("moves: {}, the friend dances: {}, shown: {:?}", g.animated(), g.dancing, g.surfaces.iter().filter(|s| s.shown).map(|s| s.kind).collect::<Vec<_>>());
            // One step of its dance alone, on the desktop and in the dock.
            for place in [1, 2, 1, 2] {
                _ = g.set(Setting::Friend(place));
                (0..200).for_each(|_| _ = g.step(0.03));
                g.moving.store(false, Ordering::Release);
                g.draw();
                let mut ticks = vec![];
                for _ in 0..300 {
                    g.app.dance = g.app.dance.wrapping_add(1);
                    g.stale(Kind::Buddy);
                    let began = Instant::now();
                    g.draw();
                    ticks.push(began.elapsed().as_secs_f32() * 1000.0);
                }
                ticks.sort_by(f32::total_cmp);
                println!("a step of the dance, place {place}, {:?} pixels: {:.3} ms, at most {:.3} ms", g.pixels(Kind::Buddy), ticks[150], ticks[299]);
            }
            g.app.work.claude = 0;
            g.update_dance();
            (0..200).for_each(|_| _ = g.step(0.03));
            g.moving.store(false, Ordering::Release);
            g.draw();
            let made = g.g.made.get();
            g.second_now();
            let (moves, stale) = (g.step(0.03), g.surface(Kind::Buddy).stale);
            println!("asleep in the dock: dances {}, moves {moves}, friend stale {stale}, canvases made {}", g.dancing, g.g.made.get() - made);
            _ = g.set(Setting::Friend(1));
            g.app.work.claude = 1;
            g.update_dance();
            let mut times = vec![];
            let before = g.g.made.get();
            let mut moved = 0;
            for _ in 0..30 {
                // What the second before has set in motion comes to rest, outside the measuring.
                (0..200).for_each(|_| _ = g.step(0.03));
                g.moving.store(false, Ordering::Release);
                let began = Instant::now();
                for _ in 0..20 {
                    g.app.dance = g.app.dance.wrapping_add(1);
                    g.stale(Kind::Buddy);
                    g.draw();
                }
                g.second_now();
                g.draw();
                moved += g.moving.load(Ordering::Acquire) as usize;
                times.push(began.elapsed().as_secs_f32() * 1000.0);
            }
            times.sort_by(f32::total_cmp);
            println!("a second with the friend at work: {:.1} ms, at most {:.1} ms, {:.1} canvases made, something moved after {moved} of them", times[15], times[29], (g.g.made.get() - before) as f32 / 30.0);
        }).join().unwrap();
    }

    /// The welcome goes from the first step to the last and closes, and nothing is fetched before a yes.
    fn welcome_and_update(g: &mut Glimt) {
        _ = g.act(Action::SettingsAt(None));
        for step in 0..view::GUIDE {
            _ = g.set(Setting::Guide(step));
            g.draw();
            assert!(g.app.guide == Some(step) && g.place_of(Kind::Settings, Action::Set(Setting::Guide(step + 1))).is_some());
        }
        _ = g.set(Setting::Guide(view::GUIDE));
        assert!(g.app.guide.is_none() && !g.surface(Kind::Settings).visible);
        the_page_about_what_is_new(g);
        assert!(matches!(g.set(Setting::Update), After::Nothing) && g.question.is_none(), "there is nothing newer");
        let answer = format!(r#"{{"tag_name":"v99.0.0","assets":[{{"name":"Glimt.exe","digest":"sha256:{}"}}]}}"#, "0".repeat(64));
        (g.update, g.app.newer) = (update::Release::read(&answer), Some(("99.0.0".into(), false)));
        _ = g.set(Setting::Update);
        assert!(matches!(g.question, Some(Question::Update)) && g.app.newer.as_ref().is_some_and(|n| n.0 == "99.0.0" && !n.1));
        assert!(matches!(g.act(Action::Other), After::Launch(page) if page.ends_with("/tag/v99.0.0")));
        // By itself only when the user has chosen it, when nothing is disturbed, and once.
        g.close(Kind::Ask);
        g.question = None;
        assert!(!g.may_renew_itself(), "off from the start");
        _ = g.set(Setting::AutoUpdate);
        assert!(g.may_renew_itself());
        g.app.awake = Some((None, String::new()));
        assert!(!g.may_renew_itself(), "a new start would let the computer sleep");
        g.app.awake = None;
        g.full_screen = true;
        assert!(!g.may_renew_itself(), "not in a game");
        (g.full_screen, g.renews_itself) = (false, true);
        assert!(!g.may_renew_itself() && matches!(g.renewed(false), After::Nothing), "one that fails opens no page and is not tried again");
        g.renews_itself = false;
        assert!(matches!(g.renewed(false), After::Launch(_)));
        g.update = update::Release::read(r#"{"tag_name":"v99.0.0"}"#);
        assert!(!g.may_renew_itself(), "nothing to check it against");
        _ = g.set(Setting::AutoUpdate);
        (g.app.newer, g.update) = (None, None);
    }

    /// The page about what is new opens by itself when nothing is in the way, once, and what it tries can be taken back.
    fn the_page_about_what_is_new(g: &mut Glimt) {
        let began = std::mem::replace(&mut g.began, Instant::now());
        g.app.state.news = true;
        g.news_due();
        assert!(g.app.state.news, "not before Glimt knows what is in front");
        (g.began, g.full_screen) = (Instant::now() - Duration::from_secs(10), true);
        g.news_due();
        assert!(g.app.state.news && g.app.news.is_none(), "not over a game");
        g.full_screen = false;
        _ = g.act(Action::SettingsAt(None));
        _ = g.set(Setting::Guide(0));
        g.news_due();
        assert!(g.app.state.news && g.app.news.is_none() && g.app.guide == Some(0), "not on top of the welcome");
        _ = g.act(Action::Close(Kind::Settings));
        g.forget(Kind::Settings); // at once, as when they have faded out
        assert!(!matches!(g.second_now(), After::Focus(_)), "it leaves the keyboard where it is");
        g.draw();
        let there = |g: &mut Glimt| g.place_of(Kind::Settings, Action::Set(Setting::WhatsNew(0))).is_some();
        assert!(!g.app.state.news && g.app.news.is_some() && there(g));
        assert!(g.app.scenes.is_empty() && g.app.stills.is_empty(), "no wallpapers are loaded for a page that shows none");
        g.saved();
        assert!(!std::fs::read_to_string(g.folder.join("state.txt")).unwrap().lines().any(|line| line == "news"), "written down at once");
        let hides = |g: &mut Glimt| {
            let kept = (g.guarded, g.app.state.hide_dock, g.app.state.keep_dock);
            (g.guarded, g.app.state.hide_dock, g.app.state.keep_dock, g.tucked) = (true, true, false, true);
            g.tuck();
            let hidden = g.tucked;
            (g.guarded, g.app.state.hide_dock, g.app.state.keep_dock) = kept;
            g.tuck();
            hidden
        };
        assert!(!hides(g), "the dock stands there as long as the page does, because its buttons change it");
        // But not for a page that was left behind another program.
        let (page, mut area) = (g.surface(Kind::Settings).window, RECT::default());
        unsafe { GetWindowRect(page, &mut area) }.unwrap();
        let program = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("Static"), w!("Monkey"), WS_POPUP | WS_VISIBLE, area.left, area.top, 400, 300, None, None, None, None).unwrap() };
        let others = std::mem::replace(&mut g.others, vec![program]); // whatever else comes up on this computer meanwhile
        for (over, seen) in [(program, false), (page, true)] {
            _ = unsafe { SetWindowPos(over, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
            assert!(g.news_seen() == seen && hides(g) != (seen || g.out()));
        }
        g.others = others;
        _ = unsafe { DestroyWindow(program) };

        let worn = (g.app.state.look, g.app.state.liquid(), g.app.state.clock, g.app.state.wallpaper.clone(), g.app.state.dock);
        let press = |g: &mut Glimt, setting: Setting| _ = g.act(Action::Set(setting));
        press(g, Setting::Look(look::named("Liquid Glass").unwrap()));
        assert!(g.app.state.liquid() && there(g), "the glass dock comes with the style, and the page stays");
        press(g, Setting::WhatsNew(2));
        assert!(!g.app.state.liquid() && g.app.state.has_liquid_look());
        press(g, Setting::Undo);
        assert!(g.app.state.liquid());
        press(g, Setting::Undo);
        // One step takes back both the clock and the wallpaper under it.
        press(g, Setting::WhatsNew(4));
        assert!(g.app.state.clock == logic::CLOCKS && g.app.state.wallpaper == "Hajen" && g.app.undo.len() > 0);
        press(g, Setting::Undo);
        assert_eq!((g.app.state.look, g.app.state.liquid(), g.app.state.clock, g.app.state.wallpaper.clone(), g.app.state.dock), worn);
        // The clock can also be put back when there is nothing left to undo, as after the Mac style.
        press(g, Setting::WhatsNew(4));
        g.app.undo.clear();
        assert!(g.place_of(Kind::Settings, Action::Set(Setting::WhatsNew(4))).is_none());
        press(g, Setting::WhatsNew(5));
        assert!(g.place_of(Kind::Settings, Action::Set(Setting::WhatsNew(4))).is_some());
        assert_eq!((g.app.state.look, g.app.state.liquid(), g.app.state.clock, g.app.state.wallpaper.clone(), g.app.state.dock), worn, "the wallpaper too");
        g.app.undo.clear();
        // In the Mac style the way back from the glass is to the style of one's own.
        g.app.state.switch_mac();
        press(g, Setting::WhatsNew(1));
        assert_eq!(g.app.news.map(|news| news.0), Some(worn.0));
        g.app.state.switch_mac();
        g.app.peek = None;
        press(g, Setting::WhatsNew(3));
        assert!(g.app.peek.as_ref().is_some_and(|peek| peek.battery.is_some()) && g.app.buds_shown().is_some(), "the real card");
        // A month that nobody wants any longer gives way to it at once, though the island is as high as before.
        (g.app.days, g.grow.at) = (true, 1.0);
        g.step(0.001);
        assert!(!g.app.days);
        // Once its time is up the month closes as itself.
        let held = (g.app.pointer.take(), g.app.talk.take(), g.app.keyboard.take());
        g.app.peek.as_mut().unwrap().until = Instant::now();
        (g.app.days, g.grow.at, g.open.at) = (true, 1.0, 1.0);
        g.step(0.001);
        assert!(g.app.days);
        g.app.days = false;
        (g.app.pointer, g.app.talk, g.app.keyboard) = held;
        press(g, Setting::WhatsNew(3));
        _ = g.volume_heard(40);
        assert!(g.app.buds_shown().is_some(), "it stays for the volume that a headset brings with it");
        let loud = |g: &Glimt| g.app.buds_shown().is_none() && g.app.peek.as_ref().is_some_and(|p| p.notice.as_ref().is_some_and(|n| n.app == t("Ljud")));
        g.app.buds.as_mut().unwrap().since -= Duration::from_secs(3);
        _ = g.volume_heard(41);
        assert!(loud(g), "and goes when somebody turns it on the headset");
        press(g, Setting::WhatsNew(3));
        _ = g.volume_key(VK_VOLUME_UP.0);
        assert!(loud(g), "or here");
        press(g, Setting::WhatsNew(3));
        _ = g.act(Action::BudsOff);
        assert!(g.app.peek.is_none() && g.app.connecting.is_empty(), "there is nothing to disconnect");
        press(g, Setting::WhatsNew(0));
        assert!(g.app.news.is_none() && !g.surface(Kind::Settings).visible && (hides(g) || g.out()));
        g.news_due();
        assert!(g.app.news.is_none(), "never twice");
        // It is also found by hand, in the settings.
        _ = g.act(Action::SettingsAt(Some(view::page::GENERAL)));
        g.draw();
        press(g, Setting::WhatsNew(1));
        assert!(g.app.news.is_some() && there(g));
        _ = g.act(Action::SettingsAt(Some(view::page::PARTS)));
        g.draw();
        assert!(g.app.news.is_none() && g.app.tab == view::page::PARTS && !g.app.scenes.is_empty() && !there(g), "the settings come when they are asked for");
        g.close(Kind::Settings);
        assert!(g.app.news.is_none());
        g.began = began;
    }

    /// Saves a desktop, changes everything in it, and gets all of it back.
    fn saved_desktops(g: &mut Glimt) {
        let settings = g.surface(Kind::Settings).window;
        let set = |g: &mut Glimt, all: &[Setting]| all.iter().for_each(|s| _ = g.set(*s));
        set(g, &[Setting::Wallpaper(10), Setting::Colour(3), Setting::Look(5), Setting::Clock(2), Setting::Place(1), Setting::Part(Kind::Note)]);
        g.app.state.positions.insert(Kind::Clock.name().into(), (700, 90));
        let saved = g.app.worn();
        set(g, &[Setting::SavePreset]);
        "T\te \nkl\r 8".chars().for_each(|c| _ = g.typed(settings, c as u32));
        g.key(settings, VK_RETURN);
        assert_eq!(g.app.state.presets, [("Te kl 8".to_string(), saved.clone())]);
        assert!(g.app.naming.is_none());
        set(g, &[Setting::Wallpaper(0), Setting::Colour(1), Setting::Glass(2), Setting::Look(8), Setting::Clock(5), Setting::Place(4), Setting::Dock(133), Setting::Shape(1), Setting::Field, Setting::IconLook(2), Setting::DockSong, Setting::Play(3), Setting::Part(Kind::Note), Setting::Part(Kind::Month), Setting::Part(Kind::Island)]);
        let changed = g.app.worn();
        assert!(changed != saved);
        set(g, &[Setting::Preset(0)]);
        assert_eq!(g.app.worn(), saved);
        // The way back is the look that was not saved, also after a ready-made one and a change.
        set(g, &[Setting::Ready(2), Setting::Ready(logic::READY.len())]);
        assert_eq!(g.app.worn(), changed);
        // A new desktop restores its layout. Legacy desktops leave the newer options untouched.
        let legacy = saved.split('\t').filter(|line| !line.starts_with("bar ")).collect::<Vec<_>>().join("\t");
        let kept = |g: &Glimt| (g.app.state.full_dock, g.app.state.keep_dock, g.app.state.no_tiles, g.app.state.wide);
        let original = kept(g);
        set(g, &[Setting::FullDock, Setting::Aside(1), Setting::Behind(3), Setting::Wide(1)]);
        let mine = kept(g);
        g.wear(&legacy);
        assert_eq!(kept(g), mine);
        set(g, &[Setting::Corners(0), Setting::StyleAll, Setting::Tap(2), Setting::Bin, Setting::Size(Kind::Month, true)]);
        assert_ne!(g.app.worn(), saved);
        assert_eq!(g.app.state.presets[0].1, saved);
        set(g, &[Setting::Preset(0)]);
        assert_eq!(kept(g), original);
        assert_eq!(g.app.worn(), saved);
        // The switch for live wallpapers brings back the same one.
        set(g, &[Setting::Wallpaper(7), Setting::Wallpaper(0)]);
        assert_eq!(g.app.last_scene, 7);
        // Every clock keeps the same middle.
        set(g, &[Setting::Clock(1)]);
        let middle = |g: &Glimt| g.app.state.positions[Kind::Clock.name()].0 + g.pixels(Kind::Clock).0 / 2;
        let before = middle(g);
        for clock in (2..=logic::CLOCKS).chain([0, 1]) {
            set(g, &[Setting::Clock(clock)]);
            assert!((middle(g) - before).abs() <= 2, "clock {clock}");
        }
        // A name that was rubbed out, and one that is removed after a question.
        set(g, &[Setting::NamePreset(0)]);
        g.typed(settings, 8);
        g.key(settings, VK_ESCAPE);
        assert!(!g.app.state.presets[0].0.is_empty());
        set(g, &[Setting::DropPreset(0)]);
        g.answer(true);
        assert!(g.app.state.presets.is_empty());
        // Wearing a desktop never touches the modes, not even one that claims to have some.
        let mine = vec![logic::Mode { name: "Mitt".into(), volume: None, programs: vec![] }];
        g.app.state.modes = mine.clone();
        g.wear(&format!("{saved}\tmode Annat"));
        assert_eq!(g.app.state.modes, mine);
        g.app.state.modes.clear();
    }

    /// Glimt's Alt+Tab with made-up windows: opening, stepping, letting go and every way to give up.
    fn alt_tab(g: &mut Glimt) {
        use switch::Step::*;
        let w = |i: usize| HWND(i as _);
        let step = |g: &mut Glimt, step: switch::Step| _ = g.switch_key(step as usize, unsafe { GetTickCount() });
        let was = (g.app.state.alt_tab, std::mem::replace(&mut g.full_screen, false), FRONT.get(), POINTER.get());
        LISTED.set(vec![w(101), w(102), w(103)]);
        (g.app.state.alt_tab, _) = (false, FRONT.set(w(101)));
        ALT.set(true);
        step(g, Next);
        assert!(g.switching.is_none(), "off");
        g.app.state.alt_tab = true;

        // A quick one goes to the window before, and shows nothing.
        step(g, Next);
        ALT.set(false);
        assert!(matches!(g.switch_tick(), After::Switch(window) if window == w(102)));
        assert!(g.switching.is_none() && !g.surface(Kind::Switch).visible);

        // Held, it shows after a moment.
        ALT.set(true);
        let open = |g: &mut Glimt, first: switch::Step| {
            step(g, first);
            g.switching.as_mut().unwrap().since -= Duration::from_millis(100);
            assert!(matches!(g.switch_tick(), After::Nothing));
            assert!(g.surface(Kind::Switch).visible && g.switching.as_ref().unwrap().shown);
        };
        open(g, Next);
        let chosen = |g: &Glimt| g.switching.as_ref().unwrap().chosen;
        assert!(chosen(g) == 1 && g.app.switch.cards.len() == 3 && g.app.switch.chosen == 1);
        for (key, after) in [(Next, 2), (Next, 0), (Back, 2), (Left, 1), (Right, 2), (Up, 2)] {
            step(g, key);
            assert_eq!((chosen(g), g.app.switch.chosen), (after, after), "{key:?}");
        }
        step(g, Cancel);
        ALT.set(false);
        assert!(g.switching.is_none() && !g.surface(Kind::Switch).visible && matches!(g.switch_tick(), After::Nothing));

        // Shift+Tab begins at the other end, and a click chooses.
        ALT.set(true);
        open(g, Back);
        assert_eq!(chosen(g), 2);
        assert!(matches!(g.act(Action::Switch(0)), After::Switch(window) if window == w(101)));
        assert!(g.switching.is_none());

        // The pointer marks nothing until it moves.
        POINTER.set(Some(POINT { x: 5, y: 5 }));
        open(g, Next);
        let window = g.surface(Kind::Switch).window;
        let zoom = g.zoom(Kind::Switch);
        let third = g.surface(Kind::Switch).hits.iter().find(|h| h.1 == Action::Switch(2)).unwrap().0;
        let at = (((third.left + third.right) / 2.0 * zoom) as i32, ((third.top + third.bottom) / 2.0 * zoom) as i32);
        _ = g.pointer_moved(window, at);
        assert_eq!(chosen(g), 1, "the panel came under the pointer");
        POINTER.set(Some(POINT { x: 6, y: 5 }));
        _ = g.pointer_moved(window, at);
        assert_eq!(chosen(g), 2);

        // Windows that close leave the panel, and the last one takes it with it.
        g.switch_remove(0);
        assert!(chosen(g) == 1 && g.app.switch.cards.len() == 2);
        g.switch_remove(1);
        g.switch_remove(0);
        assert!(g.switching.is_none() && !g.surface(Kind::Switch).visible);

        // Whatever goes wrong cancels, also when Alt reads as let go: nothing is pulled forward.
        open(g, Next);
        FRONT.set(w(200));
        ALT.set(false);
        assert!(matches!(g.switch_tick(), After::Nothing) && g.switching.is_none(), "another window came in front");
        FRONT.set(w(101));
        ALT.set(true);
        open(g, Next);
        FRONT.set(HWND::default());
        assert!(matches!(g.switch_tick(), After::Nothing) && g.switching.is_some(), "nothing in front for a moment");
        ALT.set(false);
        assert!(matches!(g.switch_tick(), After::Nothing) && g.switching.is_none(), "the lock screen");
        FRONT.set(w(101));
        ALT.set(true);
        open(g, Next);
        g.full_screen = true;
        assert!(matches!(g.switch_tick(), After::Nothing) && g.switching.is_none(), "a game");
        g.full_screen = false;
        open(g, Next);
        g.switching.as_mut().unwrap().used -= Duration::from_secs(61);
        assert!(matches!(g.switch_tick(), After::Nothing) && g.switching.is_none(), "left alone");
        open(g, Next);
        g.close(Kind::Switch);
        assert!(g.switching.is_none(), "closed from outside");
        open(g, Next);
        _ = g.set(Setting::AltTab);
        assert!(g.switching.is_none() && !g.app.state.alt_tab, "switched off");
        g.app.state.alt_tab = true;
        _ = g.switch_key(Next as usize, unsafe { GetTickCount() }.wrapping_sub(1000));
        assert!(g.switching.is_some(), "slow, but Windows got nothing: the press counts");
        g.switch_end();
        let now = unsafe { GetTickCount() };
        switch::LET_GO.store(now.wrapping_sub(100), Ordering::Relaxed);
        _ = g.switch_key(Next as usize, now.wrapping_sub(1000));
        assert!(g.switching.is_none(), "Windows has had an Alt+Tab since");
        switch::LET_GO.store(0, Ordering::Relaxed);
        _ = g.switch_key(Next as usize, now.wrapping_sub(2000));
        assert!(g.switching.is_none(), "far too old");

        stage_in_the_session(g);
        // The command in Start turns it, and the island says so.
        _ = g.command("altab");
        assert!(!g.app.state.alt_tab && g.app.peek.as_ref().and_then(|p| p.notice.as_ref()).is_some_and(|n| n.title == switch::state_line(false)));
        g.app.peek = None;
        (g.app.state.alt_tab, g.full_screen) = (was.0, was.1);
        FRONT.set(was.2);
        POINTER.set(was.3);
        ALT.set(false);
    }

    /// The same with the windows on the stage, which no test shows: only what is asked of it is looked at.
    fn stage_in_the_session(g: &mut Glimt) {
        use switch::Step::*;
        let w = |i: usize| HWND(i as _);
        let step = |g: &mut Glimt, step: switch::Step| _ = g.switch_key(step as usize, unsafe { GetTickCount() });
        stage::PRETEND.set(true);
        (g.app.state.alt_tab, g.app.state.alt_look) = (true, stage::ORBIT);
        LISTED.set(vec![w(101), w(102), w(103)]);
        FRONT.set(w(101));
        POINTER.set(Some(POINT { x: 5, y: 5 }));
        ALT.set(true);
        // A quick one shows nothing and asks for nothing.
        step(g, Next);
        ALT.set(false);
        assert!(matches!(g.switch_tick(), After::Switch(window) if window == w(102)));
        assert_eq!(stage::wish().phase, stage::Phase::Idle);
        // To try a look turns Alt+Tab on, and Undo takes back both.
        g.app.state.alt_tab = false;
        _ = g.act(Action::Set(Setting::AltLook(stage::FAN)));
        assert!(g.app.state.alt_tab && g.app.state.alt_look == stage::FAN);
        _ = g.act(Action::Set(Setting::Undo));
        assert!(!g.app.state.alt_tab && g.app.state.alt_look == stage::ORBIT);
        g.app.state.alt_tab = true;

        ALT.set(true);
        let asked = |g: &mut Glimt| {
            step(g, Next);
            assert!(g.switching.as_ref().unwrap().look == stage::ORBIT && stage::wish().phase == stage::Phase::Warm && stage::wish().guests.len() == 3);
            g.switching.as_mut().unwrap().since -= Duration::from_millis(100);
            assert!(matches!(g.switch_tick(), After::Nothing));
            assert!(stage::wish().phase == stage::Phase::Shown && !g.surface(Kind::Switch).visible, "nothing until there is a frame");
        };
        let open = |g: &mut Glimt| {
            asked(g);
            _ = g.stage_news(stage::READY, stage::wish().turn.wrapping_sub(1));
            assert!(!g.switching.as_ref().unwrap().shown, "news of an old turn");
            _ = g.stage_news(stage::READY, stage::wish().turn);
            assert!(g.switching.as_ref().unwrap().shown && g.surface(Kind::Switch).visible);
        };
        let chosen = |g: &Glimt| g.switching.as_ref().unwrap().chosen;
        // The panel of the time before may fade out while this one waits for its first frame. Let go before that, no title is kept.
        asked(g);
        g.surface(Kind::Switch).shown = false; // it has faded out now
        g.forget(Kind::Switch);
        assert_eq!(g.app.switch.cards.len(), 3);
        g.switch_end();
        assert!(g.switching.is_none() && g.app.switch.cards.is_empty());
        open(g);
        assert!(chosen(g) == 1 && g.app.switch.look == stage::ORBIT && g.app.switch.cards.len() == 3);
        step(g, Next);
        step(g, Next);
        assert!(chosen(g) == 0 && stage::wish().chosen == 0 && stage::wish().goal == 3.0, "two more steps move the goal by two");
        step(g, Up);
        assert!(chosen(g) == 2 && stage::wish().goal == 2.0, "up is back");
        // The pointer lights a card without choosing it, and a click chooses.
        let spot = |i: usize| {
            (0..1080).step_by(8).flat_map(|y| (0..1920).step_by(8).map(move |x| (x, y))).find(|p| stage::pointed_at(*p) == Some(i)).unwrap()
        };
        POINTER.set(Some(POINT { x: 6, y: 5 }));
        let window = g.stage;
        _ = g.pointer_moved(window, spot(0));
        assert!(chosen(g) == 2 && stage::wish().pointed == Some(0));
        assert!(matches!(g.stage_click(spot(1), false), After::Switch(window) if window == w(102)));
        assert!(g.switching.is_none() && stage::wish().phase == stage::Phase::Ending && stage::wish().top == 1);
        // Beside the cards cancels, and the one in front lands on top.
        open(g);
        assert!(matches!(g.stage_click((2, 2), false), After::Nothing));
        assert!(g.switching.is_none() && stage::wish().phase == stage::Phase::Ending && stage::wish().top == 0 && stage::wish().target == 0);
        // A window that closes leaves the stage, and the goal moves with the chosen one.
        open(g);
        g.switch_remove(0);
        let wish = stage::wish();
        assert!(chosen(g) == 0 && g.app.switch.cards.len() == 2 && wish.guests.iter().map(|g| g.window).eq([102, 103]) && wish.chosen == 0 && wish.goal.rem_euclid(2.0) == 0.0, "{}", wish.goal);
        g.switch_remove(0);
        g.switch_remove(0);
        assert!(g.switching.is_none() && !g.surface(Kind::Switch).visible);
        // No first frame in time: the grid, as ever.
        asked(g);
        g.switching.as_mut().unwrap().asked = Some(Instant::now() - Duration::from_millis(200));
        assert!(matches!(g.switch_tick(), After::Nothing));
        assert!(g.surface(Kind::Switch).visible && g.switching.as_ref().unwrap().look == 0 && g.app.switch.look == 0 && g.app.switch.grid.count == 3);
        assert_eq!(stage::wish().phase, stage::Phase::Idle);
        g.switch_end();
        // The stage fails while it shows: the grid.
        open(g);
        _ = g.stage_news(stage::FAILED, stage::wish().turn);
        assert!(g.switching.as_ref().unwrap().look == 0 && g.switching.as_ref().unwrap().shown && g.app.switch.look == 0 && g.app.switch.grid.count == 3);
        g.switch_end();
        open(g);
        _ = g.set(Setting::AltLook(0));
        assert!(g.switching.is_none() && g.app.state.alt_look == 0);
        // The command turns both on.
        g.app.state.alt_tab = false;
        _ = g.command("altlook:3");
        assert!(g.app.state.alt_tab && g.app.state.alt_look == stage::CASCADE);
        g.app.peek = None;
        g.app.state.alt_look = 0;
        stage::PRETEND.set(false);
        stage::set(|w| *w = Default::default());
        ALT.set(false);
    }

    /// Commands and modes, written in Start and chosen with Enter or a click.
    fn commands_and_modes(g: &mut Glimt, window: HWND) {
        let run = |g: &mut Glimt, query: &str, target: &str| {
            g.open(Kind::Search);
            g.app.search.query = query.into();
            g.find();
            let i = g.app.search.results.iter().position(|r| r.target == target).unwrap_or_else(|| panic!("{query}: no {target}"));
            g.act(Action::Result(i))
        };
        let kept = (g.app.timer.take(), g.app.status.volume, g.app.peek.take(), g.app.state.night);
        let items: Vec<Vec<HWND>> = g.app.items.iter().map(|item| item.windows.clone()).collect();
        for (i, item) in g.app.items.iter_mut().enumerate() {
            item.windows = if i < 2 { vec![window] } else { vec![] };
        }
        // The star pins a copied text, and turning the history off forgets that one too.
        let text = |text: &str| shell::Clip::Text(text.into());
        let had = (g.app.state.clips, std::mem::replace(&mut g.app.clips, vec![text("x"), text("y")]));
        g.app.state.clips = true;
        _ = g.command("tools:copied");
        _ = g.act(Action::PinClip(1));
        assert!(g.app.pinned_clips == ["y"] && g.app.clips_shown() == [toolbox::Listed::Text(true, "y"), toolbox::Listed::Text(false, "x")]);
        _ = g.act(Action::PinClip(0));
        assert!(g.app.pinned_clips.is_empty() && g.app.clips[0] == text("y"), "kept with the others again");
        // Typed words search, the arrows choose, and Enter copies and closes.
        let window = g.surface(Kind::Toolbox).window;
        let start = g.app.search.query.clone();
        _ = g.typed(window, 'x' as u32);
        assert_eq!((g.app.clips_shown(), &g.app.search.query), (vec![toolbox::Listed::Text(false, "x")], &start), "not into Start");
        _ = g.key(window, VK_RETURN);
        assert!(g.surface(Kind::Toolbox).visible, "no row is chosen yet");
        _ = g.key(window, VK_DOWN);
        _ = g.key(window, VK_RETURN);
        assert!(!g.surface(Kind::Toolbox).visible);
        _ = g.command("tools:copied");
        assert!(g.app.tools.find.is_empty());
        _ = g.act(Action::PinClip(0));
        _ = g.act(Action::ForgetClips);
        assert_eq!(g.app.clips_shown(), [toolbox::Listed::Text(true, "y")], "what is pinned stays");
        _ = g.set(Setting::Clips);
        assert!(!g.app.state.clips && g.app.clips.is_empty() && g.app.pinned_clips.is_empty());
        g.close(Kind::Toolbox);
        (g.app.state.clips, g.app.clips) = had;
        assert!(matches!(run(g, "lock", "do:lock"), After::Power(Power::Lock)));
        _ = run(g, "restart", "do:restart");
        assert!(g.surface(Kind::Ask).visible && !g.surface(Kind::Search).visible, "it asks first");
        _ = g.answer(false);
        _ = run(g, "volume 40", "do:volume:40");
        assert!(g.app.status.volume == Some(40) && !g.surface(Kind::Search).visible);
        _ = run(g, "save mode jobb", "do:save:jobb");
        let mode = g.app.state.modes[0].clone();
        assert_eq!((mode.name.as_str(), mode.volume, mode.programs.len()), ("jobb", Some(40), 2));
        _ = run(g, "mute", "do:mute");
        assert_eq!(g.app.status.volume, Some(0));
        assert!(!matches!(run(g, "jobb", "do:mode:jobb"), After::LaunchAll(_)), "what is open is not opened again");
        assert_eq!(g.app.status.volume, Some(40));
        g.app.items.iter_mut().for_each(|item| item.windows.clear());
        assert!(matches!(run(g, "läge jobb", "do:mode:jobb"), After::LaunchAll(programs) if programs == mode.programs));
        _ = run(g, "timer 10", "do:timer:10");
        assert_eq!(g.app.timer.as_ref().map(|t| t.total), Some(Duration::from_secs(600)));
        _ = run(g, "timer stop", "do:timer:0");
        assert!(g.app.timer.is_none());
        _ = run(g, "night light", "do:night");
        assert_ne!(g.app.state.night, kept.3);
        _ = run(g, "nattljus", "do:night");
        // A look from Start can be taken back like one from the settings, and leaves none of their pictures in memory.
        _ = g.set(Setting::Wallpaper(3));
        let (worn, undo) = (g.app.worn(), std::mem::take(&mut g.app.undo));
        _ = run(g, "surprise me", "do:surprise");
        assert!(g.app.undo.len() == 1 && g.app.worn() != worn && g.app.pictures.is_empty() && g.app.stills.is_empty());
        _ = g.set(Setting::Undo);
        assert_eq!(g.app.worn(), worn);
        g.app.undo = undo;
        // A word to be finished stays in Start, and a right click on a command gives no menu to pin it with.
        _ = run(g, "?", "do:type:volume 40");
        assert!(g.surface(Kind::Search).visible && g.app.search.query == "volume 40" && g.app.search.results[0].target == "do:volume:40");
        let row = g.place_of(Kind::Search, Action::Result(0)).unwrap();
        let (search, at) = (g.surface(Kind::Search).window, g.surface(Kind::Search).at);
        _ = g.open_menu(search, (row.left - at.0 + 5, row.top - at.1 + 5));
        assert!(!g.surface(Kind::Menu).visible);
        _ = run(g, "delete mode jobb", "do:drop:jobb");
        assert!(g.app.state.modes.is_empty());
        g.close(Kind::Search);
        for (item, windows) in g.app.items.iter_mut().zip(items) {
            item.windows = windows;
        }
        (g.app.timer, g.app.status.volume, g.app.peek, g.app.state.night) = kept;
        g.stale(Kind::Island);
        g.draw();
    }

    /// The wheel moves a mark between the windows of a program that show, and the marked one comes forward.
    fn wheel_between_windows(g: &mut Glimt, item: usize, open: HWND, other: HWND) {
        let program = g.app.items[item].launch.clone();
        let show = |g: &mut Glimt| {
            let over = |g: &mut Glimt| g.surface(Kind::Dock).hits = vec![(draw::rect(0.0, 0.0, 50.0, 30.0), Action::Item(item))];
            over(g);
            g.app.pointer = Some((Kind::Dock, 10.0, 10.0));
            g.start_glance(program.clone());
            over(g); // drawn again meanwhile
        };
        g.app.items[item].windows = vec![open, other];
        let kept = (g.app.status.volume, std::mem::replace(&mut g.app.state.no_wheel, true));
        g.wheel_for = None;
        show(g);
        _ = g.wheel_turned(-120);
        assert_eq!(g.app.marked, Some(other), "the one after that in front");
        _ = g.wheel_turned(-120);
        assert_eq!(g.app.marked, Some(open), "it goes round");
        _ = g.wheel_turned(120);
        assert!(matches!(g.take_mark(), After::Show(window) if window == other));
        assert!(g.glance.open.is_none() && g.app.marked.is_none() && g.app.status.volume == kept.0);
        // Leaving shows it as well.
        g.glance.done = None;
        show(g);
        _ = g.wheel_turned(-120);
        g.app.pointer = None;
        assert!(matches!(g.glance_step(), After::Nothing), "there is time to come to the pictures");
        g.glance.left = Some(Instant::now() - Duration::from_millis(300));
        assert!(matches!(g.glance_step(), After::Show(window) if window == other));
        // With one window the wheel is the volume's again.
        g.glance.done = None;
        g.app.items[item].windows = vec![open];
        show(g);
        (g.app.state.no_wheel, g.wheel_for, g.app.status.volume) = (false, None, Some(7));
        _ = g.wheel_turned(-120);
        assert!(g.app.marked.is_none() && g.app.status.volume != Some(7));
        // Until it has rested it stays the volume's, although the windows of another program show now.
        g.end_glance();
        g.glance.done = None;
        g.app.items[item].windows = vec![open, other];
        show(g);
        g.app.status.volume = Some(7);
        _ = g.wheel_turned(-120);
        assert!(g.app.marked.is_none() && g.app.status.volume != Some(7));
        // And the other way around: the volume is left alone while the wheel still goes after a window has come forward.
        g.end_glance();
        g.glance.done = None;
        show(g);
        (g.wheel_for, g.app.status.volume) = (None, Some(7));
        _ = g.wheel_turned(-120);
        assert!(g.app.marked == Some(other) && matches!(g.take_mark(), After::Show(_)));
        g.app.pointer = Some((Kind::Dock, 10.0, 10.0));
        _ = g.wheel_turned(-120);
        assert!(g.app.marked.is_none() && g.app.status.volume == Some(7));
        g.wheel_for = None;
        g.end_glance();
        g.glance.done = None;
        (g.app.status.volume, g.app.state.no_wheel) = kept;
        g.app.peek = None;
    }

    /// What the threads for the status and the sound have heard is shown, but never over what the user has just done.
    fn answers_from_threads(g: &mut Glimt) {
        let kept = (g.app.status, g.volume_set.take(), std::mem::take(&mut g.app.mixer), g.app.peek.take());
        let heard = |volume| Some(shell::Status { volume: Some(volume), online: true, battery: None, saver: false });

        *g.heard_status.lock().unwrap() = heard(30);
        g.take_status();
        assert!(g.app.status.volume == Some(30) && g.app.status.online);
        // What the user has set wins for two seconds, for five while nothing else has been heard, and while a line is held.
        g.show_volume(70);
        g.take_status();
        assert_eq!(g.app.status.volume, Some(70));
        let ago = |seconds| Instant::now().checked_sub(Duration::from_secs(seconds)).unwrap();
        g.volume_set = Some((ago(3), Some(30)));
        g.take_status();
        assert_eq!(g.app.status.volume, Some(70), "heard before it was set");
        g.volume_set = Some((ago(3), Some(20)));
        g.sliding = Some((String::new(), rect(0.0, 0.0, 1.0, 1.0)));
        g.take_status();
        assert_eq!(g.app.status.volume, Some(70));
        g.sliding = None;
        g.take_status();
        assert_eq!(g.app.status.volume, Some(30));
        g.show_volume(70);
        g.volume_set = Some((ago(6), Some(30)));
        g.take_status();
        assert_eq!(g.app.status.volume, Some(30), "Windows did not do it");

        // A headset is told about like a key, but not over a line that is being pulled.
        g.app.peek = None;
        _ = g.volume_heard(47);
        assert!(g.app.status.volume == Some(47) && g.app.peek.as_ref().and_then(|p| p.notice.as_ref()).is_some_and(|n| n.title.contains("47")));
        g.sliding = Some((String::new(), rect(0.0, 0.0, 1.0, 1.0)));
        _ = g.volume_heard(12);
        g.sliding = None;
        assert_eq!(g.app.status.volume, Some(47));

        // Orders that wait are put together.
        let sound = |program: &str, level| shell::Sound { program: program.into(), level, muted: false };
        let mut waiting = vec![];
        for order in [SoundOrder::Turn(0.02), SoundOrder::Turn(0.02), SoundOrder::Set(sound("a", 0.1)), SoundOrder::Set(sound("b", 0.2)), SoundOrder::Set(sound("a", 0.3)), SoundOrder::Mute(None), SoundOrder::Mute(None), SoundOrder::Turn(-0.02)] {
            add_order(&mut waiting, order);
        }
        assert_eq!(waiting, [SoundOrder::Turn(0.04), SoundOrder::Set(sound("b", 0.2)), SoundOrder::Set(sound("a", 0.3)), SoundOrder::Mute(None), SoundOrder::Mute(None), SoundOrder::Turn(-0.02)]);

        // An answer to a turn is not shown over a line that was pulled after it.
        let mut orders = SoundOrders { waiting: vec![SoundOrder::Turn(0.02), SoundOrder::Set(sound("a", 0.1))], ..Default::default() };
        assert!(orders.next() == Some(SoundOrder::Turn(0.02)) && orders.busy);
        orders.volume = Some(52);
        assert_eq!(orders.answer(), Some(52));
        orders.waiting.push(SoundOrder::Set(sound(shell::MASTER, 0.2)));
        assert_eq!(orders.answer(), None, "it waits");
        assert!(orders.next().is_some() && orders.volume == Some(52), "the line of a program says nothing about the whole");
        assert!(orders.next().is_some_and(|order| order.pulls()) && orders.answer().is_none(), "it has been taken");
        assert!(orders.next().is_none() && !orders.busy);

        // The line of the loudspeaker is shown at once, here and in the dock, and Windows is told later.
        g.sound_orders.lock().unwrap().waiting.clear();
        g.app.set_sounds(&g.g, g.scale, vec![sound(shell::MASTER, 0.5)]);
        g.asking_sounds = Some((Instant::now(), false));
        g.change_sound(shell::MASTER, |s| s.level = 0.9);
        assert!(g.app.status.volume == Some(90) && g.app.mixer[0].sound.level == 0.9 && g.volume_set.is_some());
        assert_eq!(g.sound_orders.lock().unwrap().waiting, [SoundOrder::Set(sound(shell::MASTER, 0.9))]);
        assert!(g.telling_sounds(), "so nothing is asked now");
        // An answer that was asked for before that is thrown away, as is one while an order waits or a line is held.
        let answer = |g: &mut Glimt, level| {
            *g.heard_sounds.lock().unwrap() = Some((vec![sound(shell::MASTER, level)], vec![], None));
            g.take_sounds();
            g.app.mixer[0].sound.level
        };
        assert_eq!(answer(g, 0.1), 0.9, "asked before the line was moved");
        assert_eq!(answer(g, 0.2), 0.9, "Windows has not been told yet");
        g.sound_orders.lock().unwrap().waiting.clear();
        g.sliding = Some((String::new(), rect(0.0, 0.0, 1.0, 1.0)));
        assert_eq!(answer(g, 0.3), 0.9, "the line is held");
        g.sliding = None;
        assert_eq!(answer(g, 0.4), 0.4);

        // A program is given a loudspeaker, which shows at once, and the computer's again. Only the last choice waits for Windows.
        g.app.set_sounds(&g.g, g.scale, vec![sound(shell::MASTER, 0.5), sound(r"C:\x\a.exe", 0.5)]);
        g.app.speakers = ["one", "two"].map(|id| shell::Speaker { name: id.into(), id: id.into(), used: id == "one" }).into();
        g.app.routes = Some(vec![]);
        _ = g.act(Action::Route(1));
        _ = g.act(Action::RouteTo(2));
        assert!(g.app.routing.is_none() && g.app.routes.as_ref().is_some_and(|r| r.len() == 1 && r[0].id == "two"));
        _ = g.act(Action::Route(1));
        _ = g.act(Action::RouteTo(0));
        assert_eq!(g.app.routes, Some(vec![]));
        assert_eq!(g.sound_orders.lock().unwrap().waiting, [SoundOrder::Route(r"C:\x\a.exe".into(), None)]);

        *g.heard_status.lock().unwrap() = None;
        (g.app.status, g.volume_set, g.app.mixer, g.app.peek) = kept;
    }

    /// What Windows was asked for every time is asked for once, and a notification that only got older moves nothing.
    fn asked_once(g: &mut Glimt) {
        let kept = (g.app.outside.take(), g.app.peek.take(), std::mem::take(&mut g.app.icon_cache), g.launched.take(), std::mem::take(&mut g.others));
        // What has been asked for is what is shown, here an icon for a program that does not exist.
        let own = g.app.icon(&g.g, r"C:\Windows\explorer.exe", 46.0);
        assert!(own.is_some());
        let size = (46.0 * g.scale).round() as u32;
        g.app.icon_cache.insert(("made up".into(), size, false), own.clone().into());
        let mut notice = settings::Notice::own("Discord", "Hej".into());
        notice.target = "made up".into();
        let full = std::mem::replace(&mut g.full_screen, false);
        g.peek(Some(notice));
        assert!(g.app.peek.as_ref().is_some_and(|p| p.icon.get() == Some(own.as_ref())));
        g.full_screen = full;
        // Nobody waits for one, and all who have asked get it when it has come.
        let come = |g: &mut Glimt, path: &str, size: f32| {
            let before = g.app.cached_icon(&g.g, path, size, false);
            g.app.icon_cache.remove(&(sys::icon_source(path), size as u32, false)); // as another look does, while it is on its way
            let (icon, same) = (g.app.cached_icon(&g.g, path, size, false), g.app.cached_icon(&g.g, path, size, false));
            assert!(before.get().is_none() && icon.get().is_none(), "it is on its way");
            let since = Instant::now();
            while icon.get().is_none() && since.elapsed() < Duration::from_secs(20) {
                std::thread::sleep(Duration::from_millis(2));
                g.take_late();
            }
            assert!(icon.get() == same.get() && before.get().is_some());
            icon.get().unwrap().is_some()
        };
        // No more than 200 are kept, none that was not found, and none after another look or size.
        for i in 0..199 {
            g.app.icon_cache.insert((i.to_string(), 1, false), own.clone().into());
        }
        g.app.icon_cache.remove(&("0".into(), 1, false));
        assert!(!come(g, "also made up", 1.0) && g.app.icon_cache.len() == 199);
        g.app.icon_cache.insert(("0".into(), 1, false), own.clone().into());
        assert!(come(g, r"C:\Windows\explorer.exe", 16.0) && g.app.icon_cache.len() == 1);
        g.load_icons();
        assert!(g.app.icon_cache.is_empty());
        assert!(sys::known_name(r"C:\made up.exe").is_none() && Some(sys::name_of(r"C:\made up.exe")) == sys::known_name(r"C:\made up.exe"));

        // A program that starts is told apart from the windows of the last listing.
        let windows = std::mem::take(&mut g.app.items[0].windows);
        g.others = vec![HWND(12345 as _)];
        assert!(matches!(g.act(Action::Item(0)), After::Launch(_)));
        assert!(g.launched.as_ref().is_some_and(|l| l.2 == HashSet::from([12345])));
        g.app.items[0].windows = windows;
        g.close(Kind::Splash);

        // Only older: nothing but the notifications' own panel is made again.
        let report = |age: &str| settings::Report { allowed: true, notices: vec![settings::Notice::made_up("Discord", "Hej", "", age)], ..Default::default() };
        let take = |g: &mut Glimt, report: settings::Report| {
            *g.outside.lock().unwrap() = report;
            g.surfaces.iter_mut().for_each(|s| s.stale = false);
            _ = g.outside_done();
        };
        take(g, report("1 min"));
        let shown = g.surface(Kind::Notices).visible;
        g.surface(Kind::Notices).visible = false;
        take(g, report("2 min"));
        assert!(g.app.outside.as_ref() == Some(&report("2 min")) && g.surface(Kind::Notices).stale);
        assert!(g.surfaces.iter().all(|s| s.kind == Kind::Notices || !s.stale));
        g.surface(Kind::Notices).visible = shown;

        // The thread for the load: one only, however quickly the load goes and comes.
        let was = (g.app.game, g.app.state.game_load);
        (g.app.game, g.app.state.game_load) = (true, true);
        g.update_graphics();
        let first = g.graphics.as_ref().map(|t| t.thread().id());
        g.app.game = false;
        g.update_graphics();
        g.app.game = true;
        g.update_graphics();
        if sys::Graphics::new().is_some() {
            assert_eq!(g.graphics.as_ref().map(|t| t.thread().id()), first);
        }
        g.app.game = false;
        g.update_graphics();
        let began = Instant::now();
        while g.graphics.as_ref().is_some_and(|t| !t.is_finished()) && began.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(g.graphics.as_ref().is_some_and(|t| t.is_finished()), "it goes on although nobody wants it");
        (g.app.game, g.app.state.game_load) = was;

        // The marking is hidden when it is over.
        _ = unsafe { ShowWindow(g.marking, SW_SHOWNA) };
        g.mark();
        assert!(!unsafe { IsWindowVisible(g.marking) }.as_bool());

        // The colours of the wallpapers are worked out once, their pictures again each time the settings open.
        g.app.load_scenes(&g.g);
        g.app.load_stills(&g.g);
        let real = (g.app.scene_hues[0][0], g.app.still_hues[0][0]);
        (g.app.scene_hues[0][0], g.app.still_hues[0][0]) = (-1.0, -1.0);
        g.forget(Kind::Settings);
        g.app.load_scenes(&g.g);
        g.app.load_stills(&g.g);
        assert!(g.app.scenes.len() == wallpaper::PICTURES.len() && g.app.stills.len() == wallpaper::stills().len());
        assert_eq!((g.app.scene_hues[0][0], g.app.still_hues[0][0]), (-1.0, -1.0));
        (g.app.scene_hues[0][0], g.app.still_hues[0][0]) = real;
        g.forget(Kind::Settings);

        (g.app.outside, g.app.peek, g.app.icon_cache, g.launched, g.others) = kept;
    }

    /// The size of the dock follows the pointer, and all of it is one step to take back.
    fn lines_are_dragged(g: &mut Glimt) {
        let closed = !g.surface(Kind::Settings).visible;
        if closed {
            _ = g.act(Action::SettingsAt(None));
        }
        let settings = g.surface(Kind::Settings).window;
        for (page, which, before) in [(view::page::DOCK, view::Slider::Dock, 100), (view::page::DOCK, view::Slider::Long, 0), (view::page::SCREEN, view::Slider::Panels, 100), (view::page::SOUND, view::Slider::Volume, 6)] {
            if which == view::Slider::Long && g.app.state.liquid() {
                continue; // that dock is as short as it can be
            }
            g.set(Setting::Tab(page));
            g.set(which.setting(before));
            let line = g.surface(Kind::Settings).hits.iter().find(|h| h.1 == Action::Slide(which)).expect("a line to drag").0;
            let (zoom, steps) = (g.zoom(Kind::Settings), g.app.undo.len());
            let at = |part: f32| (((line.left + (line.right - line.left) * part) * zoom) as i32, ((line.top + line.bottom) / 2.0 * zoom) as i32);
            g.pressed(settings, at(0.5));
            let (mut seen, mut slowest) = (std::collections::BTreeSet::new(), Duration::ZERO);
            let all = Instant::now();
            for i in 0..=40 {
                let began = Instant::now();
                g.pointer_moved(settings, at(0.3 + 0.012 * i as f32));
                slowest = slowest.max(began.elapsed());
                seen.insert(g.app.pulling.unwrap().1);
                assert!(!g.reload, "new icons wait until it is let go");
            }
            println!("{which:?}, macOS {}: {} values, a step took {:?} and the slowest {slowest:?}", g.app.state.mac(), seen.len(), all.elapsed() / 41);
            let last = g.app.pulling.unwrap().1;
            assert!(seen.len() >= if which == view::Slider::Volume { 5 } else { 10 });
            _ = g.released();
            assert!(g.app.pulling.is_none() && which.value(&g.app.state) == last && last != before && g.app.undo.len() == steps + 1, "{which:?} {last}");
            if which == view::Slider::Dock {
                assert_eq!(g.zoom(Kind::Dock), g.scale * last as f32 / 100.0 * if g.app.state.liquid() { 1.24 } else { 1.0 });
            }
            _ = g.act(Action::Set(Setting::Undo));
            assert_eq!(which.value(&g.app.state), before);
            // Esc while it is held gives it up.
            g.pressed(settings, at(0.5));
            g.pointer_moved(settings, at(0.8));
            _ = g.key(settings, VK_ESCAPE);
            assert!(!g.surface(Kind::Settings).visible && g.app.pulling.is_none() && g.sliding.is_none() && which.value(&g.app.state) == before && g.app.undo.len() == steps, "{which:?}");
            _ = g.act(Action::SettingsAt(None));
        }
        if closed {
            g.close(Kind::Settings);
        }
    }

    /// Every page, clock, style and widget, the wheel everywhere, and wallpapers that change by themselves.
    fn everything_once(g: &mut Glimt) {
        _ = g.act(Action::SettingsAt(None));
        assert!(g.app.scenes.len() == wallpaper::SCENES.len() && g.app.stills.len() == wallpaper::stills().len());
        for tab in 0..view::page::COUNT {
            for gallery in 0..2 {
                g.app.gallery = gallery;
                g.set(Setting::Tab(tab));
                g.app.pointer = None;
                for turn in [120, -1200, 120, 12_000, -120] {
                    g.wheel_turned(turn);
                    g.stale(Kind::Settings);
                    g.draw();
                }
                for down in [true, true, true, false, false] {
                    g.set(Setting::Scroll(down));
                }
            }
        }
        g.set(Setting::Tab(view::page::MOTION));
        g.set(Setting::Menu(view::MENU_PLAY));
        for play in (0..logic::PLAYS).chain([0]) {
            g.set(Setting::Play(play));
            for _ in 0..30 {
                g.step(0.03);
                g.draw();
            }
            for item in &mut g.app.items {
                view::kick(play, &mut item.play);
            }
            g.stale(Kind::Dock);
            g.draw();
        }
        g.set(Setting::Menu(view::MENU_PLAY));
        assert_eq!(g.app.list_open, 0);
        // The other lists with a small picture, each on its page, with the picture moving.
        for (tab, menu) in [(view::page::ICONS, view::MENU_ICONS), (view::page::MOTION, view::MENU_TAP), (view::page::ISLAND, view::MENU_UNFOLD), (view::page::MOTION, view::MENU_TUCK)] {
            g.set(Setting::Tab(tab));
            g.set(Setting::Menu(menu));
            assert!(g.app.list_open == menu && g.app.small_dock.is_some() == (menu == view::MENU_TUCK));
            for _ in 0..40 {
                g.step(0.06);
                g.draw();
            }
        }
        for look in (0..logic::ICON_LOOKS).rev() {
            g.set(Setting::IconLook(look));
            assert_eq!(g.app.state.icon_look, look);
            g.draw();
        }
        // Every shape of the dock and every way for it to show, at each side of the screen. From edge to edge it lies down.
        g.set(Setting::Tab(view::page::DOCK));
        for edge in [1, 2, 3, 0] {
            for shape in [1, 2, 0] {
                (g.set(Setting::Edge(edge)), g.set(Setting::Aside((edge + shape) % 3)), g.set(Setting::Wide(shape)));
                assert!(shape == 0 || g.app.wide());
            }
        }
        (0..4).rev().for_each(|what| _ = g.set(Setting::Behind(what)));
        let prior = g.app.state.look;
        g.set(Setting::Behind(3));
        g.act(Action::Set(Setting::Look(look::named("Bubbles").unwrap())));
        assert!(g.app.look().tiles == look::Tile::Bubble);
        g.act(Action::Set(Setting::Undo));
        assert_eq!((g.app.state.look, g.app.state.behind()), (prior, 3));
        g.set(Setting::Behind(0));
        // Whatever is tried out can be taken back, one step at a time or a page at once.
        g.app.undo.clear();
        let look = |g: &Glimt| { let s = &g.app.state; (s.wide, s.keep_dock, s.hide_dock, s.place, s.look, s.colour, s.no_field, s.behind(), s.play, s.corners, g.app.worn()) };
        g.set(Setting::Edge(2));
        (g.set(Setting::Aside(2)), g.set(Setting::Corners(1)), g.set(Setting::Colour(0)), g.set(Setting::Look(0)), g.set(Setting::Play(0)));
        let before = look(g);
        for setting in [Setting::Wide(1), Setting::Aside(0), Setting::Look(6), Setting::Colour(2), Setting::Colour(2), Setting::Field, Setting::Behind(3), Setting::Play(3), Setting::Corners(0), Setting::Part(Kind::Moon), Setting::Surprise, Setting::Wallpaper(4), Setting::Tab(view::page::ICONS)] {
            _ = g.act(Action::Set(setting));
        }
        assert_eq!(g.app.undo.len(), 11, "the same colour twice and looking around are nothing to take back");
        assert!(look(g) != before && !g.app.changed_on_page().is_empty());
        _ = g.act(Action::Set(Setting::ResetPage));
        assert!(g.app.changed_on_page().is_empty() && g.app.undo.len() == 12);
        (0..20).for_each(|_| _ = g.act(Action::Set(Setting::Undo)));
        assert_eq!(look(g), before);
        g.set(Setting::Edge(0));
        // A dock from edge to edge cannot be pulled away, whatever is pressed in it.
        g.set(Setting::Wide(1));
        let (window, at) = (g.surface(Kind::Dock).window, g.surface(Kind::Dock).at);
        let (x, zoom) = (g.pixels(Kind::Dock).0 / 2, g.zoom(Kind::Dock));
        g.pressed(window, (x, ((view::DOCK_TOP + 20.0) * zoom) as i32));
        g.pointer_moved(window, (x + 300, 0));
        g.released();
        assert!(g.surface(Kind::Dock).at == at && g.surface(Kind::Dock).wanted);
        g.set(Setting::Wide(0));
        // A dock pulled out to the whole edge leaves two dots of air at each end of the screen, wherever it lies along it.
        let place = g.app.state.place;
        g.set(Setting::Long(100));
        for along in 0..3 {
            g.set(Setting::Along(along));
            let (at, wide, zoom) = (g.surface(Kind::Dock).at.0 as f32, g.pixels(Kind::Dock).0 as f32, g.zoom(Kind::Dock));
            let area = sys::work_area();
            let (left, end) = if g.replaces_taskbar() { (0, g.screen.0) } else { (area.left, area.right) };
            let (before, after) = (at + view::SIDE * zoom - left as f32, end as f32 - (at + wide - view::SIDE * zoom));
            assert!((before - 2.0 * zoom).abs() <= 2.0 && (after - 2.0 * zoom).abs() <= 2.0, "{along}: {before} {after}");
        }
        // It is taken anywhere along the edge, so where it is let go says only which edge.
        g.set(Setting::Along(1));
        for (away, edge) in [(20, 0), (150, 0), (g.screen.1 - 5, 1)] {
            let (window, at, zoom) = (g.surface(Kind::Dock).window, g.surface(Kind::Dock).at, g.zoom(Kind::Dock));
            let (x, y) = (((view::SIDE + 40.0) * zoom) as i32, ((view::DOCK_TOP + 20.0) * zoom) as i32);
            assert!(g.hit(Kind::Dock, x as f32 / zoom, y as f32 / zoom).is_none(), "there is only glass here");
            POINTER.set(Some(POINT { x: at.0 + x, y: at.1 + y }));
            _ = g.pressed(window, (x, y));
            let to = POINT { x: 400, y: g.screen.1 - away };
            POINTER.set(Some(to));
            _ = g.pointer_moved(window, (to.x - at.0, to.y - at.1));
            _ = g.released();
            assert_eq!((g.app.state.edge(), g.app.state.along()), (edge, 1), "{away}");
        }
        POINTER.set(None);
        g.set(Setting::Place(place));
        // With the keys the length is one stop, and the arrows pull its knob.
        let visible = g.surface(Kind::Settings).visible;
        g.set(Setting::Long(40));
        g.open(Kind::Settings);
        g.set(Setting::Tab(view::page::DOCK));
        g.stale(Kind::Settings);
        g.draw();
        g.finish_painting();
        let window = g.surface(Kind::Settings).window;
        let stop = |g: &mut Glimt| g.surface(Kind::Settings).hits.iter().position(|h| h.1 == Action::Slide(view::Slider::Long)).map(|i| (Kind::Settings, i));
        g.app.keyboard = stop(g);
        _ = g.key(window, VK_RIGHT);
        g.finish_painting();
        let there = stop(g);
        assert!(g.app.state.long == 45 && there.is_some() && g.app.keyboard == there);
        g.app.keyboard = None;
        if !visible {
            g.close(Kind::Settings);
        }
        (g.set(Setting::Long(0)), g.set(Setting::Place(place)));
        g.set(Setting::Tab(view::page::COLOUR));
        for (night, strength) in [(1, 2), (2, 0), (0, 1)] {
            g.set(Setting::Night(night));
            g.set(Setting::NightStrength(strength));
            g.draw();
        }
        for (pace, size, corners) in [(0, 80, 0), (2, 120, 2), (1, 100, 1)] {
            g.set(Setting::Pace(pace));
            g.set(Setting::Panels(size));
            g.set(Setting::Corners(corners));
            g.draw();
        }
        lines_are_dragged(g);
        g.set(Setting::Tab(view::page::GENERAL));
        for code in " dock".chars().map(|c| c as u32).chain([8, 8, 8, 8, 'x' as u32, 127]) {
            g.find_typed(code);
            g.draw();
        }
        assert!(g.app.finding.is_empty() && g.app.tab == view::page::GENERAL && g.app.seen_rows.borrow().len() > 40);
        // What is found opens its page, and the row is marked there until another page is opened.
        "scroll".chars().for_each(|c| _ = g.find_typed(c as u32));
        let (page, name, _) = g.app.found_settings()[0].clone();
        assert_eq!(page, Setting::Tab(view::page::SOUND));
        _ = g.act(Action::Set(Setting::Found(0)));
        assert!(g.app.tab == view::page::SOUND && g.app.sought == name && g.app.finding.is_empty());
        g.set(Setting::Tab(view::page::GENERAL));
        assert!(g.app.sought.is_empty());
        // A game in full screen keeps the dock and its bar when that is chosen, with a style of loose tiles too.
        let (before, look) = ((g.app.state.full_dock, g.app.state.keep_dock), g.app.state.look);
        (g.app.state.full_dock, g.app.state.keep_dock, g.app.state.look) = (true, true, look::LOOKS.iter().position(|l| l.parts != look::Parts::Whole).unwrap());
        (g.full_screen, g.own_front) = (true, false);
        g.update_shown();
        let tucked = g.tucked;
        let dock = g.surface(Kind::Dock);
        assert!(dock.wanted, "the dock stays over a game: visible {} tucked {tucked}", dock.visible);
        g.full_screen = false;
        ((g.app.state.full_dock, g.app.state.keep_dock), g.app.state.look) = (before, look);
        g.update_shown();
        g.set(Setting::MatchStyle);
        g.set(Setting::Wallpaper(8));
        assert!(g.app.state.colour > 0, "the colour follows the wallpaper");
        // A ready desktop keeps its own colour and dock style all the same.
        g.set(Setting::Ready(1));
        assert!(g.app.state.ready() == Some(1) && g.app.state.manners() == logic::READY[1].2);
        // The lamps come with Christmas and leave with it.
        let christmas = logic::READY.iter().position(|r| r.0 == logic::CHRISTMAS).unwrap();
        g.set(Setting::Ready(christmas));
        assert!(g.app.state.lights && g.app.state.ready() == Some(christmas));
        g.set(Setting::Ready(1));
        assert!(!g.app.state.lights);
        g.set(Setting::MatchStyle);
        g.set(Setting::Wallpaper(3));
        g.set(Setting::Tab(view::page::WALLPAPER));
        g.set(Setting::Gallery(0));
        g.set(Setting::Adjust);
        for (part, value) in [(0, 2), (1, 0), (2, 5), (3, 1), (4, 1), (0, 1), (1, 1), (2, 0), (3, 0), (4, 0)] {
            g.set(Setting::SceneLook(part, value));
            g.draw();
        }
        assert!(g.app.state.scene_looks.is_empty(), "back to plain, nothing kept");
        g.set(Setting::Adjust);
        for _ in 0..2 {
            g.set(Setting::StyleAll);
            g.set(Setting::Look(5));
            g.draw();
        }
        g.set(Setting::Look(0));
        for kind in Kind::WIDGETS.into_iter().filter(|kind| *kind != Kind::Clock).chain(Kind::WIDGETS).filter(|kind| *kind != Kind::Clock) {
            g.set(Setting::Part(kind));
            g.draw();
        }
        for kind in Kind::ASKED_FOR {
            g.set(Setting::Part(kind));
        }
        assert!(!g.app.disks.is_empty());
        for clock in 0..=logic::CLOCKS {
            g.set(Setting::Clock(clock));
            g.draw();
        }
        for look in 0..look::LOOKS.len() {
            g.set(Setting::Look(look));
            g.stale(Kind::Dock);
            g.draw();
        }
        let before = g.app.worn();
        for _ in 0..30 {
            g.set(Setting::Surprise);
            assert!(logic::pieces(&g.app.state.outfit()).is_some_and(|p| p[0] > 0 && p[4] > 0));
        }
        g.set(Setting::Preset(99));
        g.app.state.mine = before.clone();
        g.set(Setting::Ready(logic::READY.len()));
        assert_eq!(g.app.worn(), before);
        g.set(Setting::Change(1));
        g.set(Setting::Wallpaper(1));
        let seen: std::collections::BTreeSet<String> = (0..200).map(|_| { g.change_by_itself(); g.app.state.wallpaper.clone() }).collect();
        assert!(seen.len() > 5, "{seen:?}");
        g.set(Setting::Change(0));
        g.app.pointer = Some((Kind::Island, 100.0, 10.0));
        (0..40).for_each(|i| _ = g.wheel_turned(if i < 20 { 240 } else { -360 }));
        g.app.status.volume = None;
        g.set(Setting::Wheel);
        g.wheel_turned(240);
        assert!(g.app.status.volume.is_none(), "the wheel was switched off");
        g.set(Setting::Wheel);
        let peek = g.app.peek.take();
        for (key, volume) in [(VK_VOLUME_UP, 52), (VK_VOLUME_DOWN, 48), (VK_VOLUME_MUTE, 0)] {
            g.volume_key(key.0);
            assert!(g.app.status.volume == Some(volume) && g.app.peek.as_ref().is_some_and(|p| p.notice.as_ref().is_some_and(|n| n.app == t("Ljud"))));
        }
        g.app.peek = peek;
        (0..40).for_each(|_| _ = g.set(Setting::City(1)));
        (0..30).for_each(|i| _ = g.set(Setting::Countdown(i % 4)));
        for action in [Action::Timer(5), Action::Timer(view::POMODORO), Action::Timer(0), Action::EndHog(3), Action::EmptyBin] {
            _ = g.act(action);
        }
        g.app.timer = Some(view::Timer { until: Instant::now(), total: Duration::from_secs(1500), work: true, pause: false });
        g.surface(Kind::Toolbox).stale = false;
        g.tick_timer();
        assert!(g.surface(Kind::Toolbox).stale, "the Timer page shows that the time is out");
        assert!(g.app.timer.as_ref().is_some_and(|t| t.pause) && g.app.peek.as_ref().is_some_and(|p| p.notice.is_some()), "a pause follows the work");
        g.app.timer = None;
        // A notice from a program that is open behind the others: its window unfolds out of the island.
        let (scale, open) = (g.scale, HWND(77 as _));
        g.app.set_windows(&g.g, scale, &[(open, r"C:\Apps\Discord.exe".into())], HWND::default());
        g.app.peek.as_mut().unwrap().notice.as_mut().unwrap().target = r"shell:AppsFolder\com.squirrel.Discord.Discord".into();
        g.surface(Kind::Island).shown = true;
        g.surface(Kind::Island).hits = vec![(draw::rect(0.0, 0.0, 50.0, 30.0), Action::Peek)];
        g.app.pointer = Some((Kind::Island, 10.0, 10.0));
        let notice = g.app.peek.as_ref().unwrap().notice.clone();
        let unfolds = g.animated() && !g.full_screen;
        match g.act(Action::Peek) {
            After::Unfold(window, pill, ..) => assert!(unfolds && window == open && pill.right > pill.left && pill.bottom > pill.top),
            After::Show(window) => assert!(!unfolds && window == open),
            _ => panic!("the notice opens nothing"),
        }
        // Nothing opens the island during a game, and afterwards it tells how much came.
        let was_full = std::mem::replace(&mut g.full_screen, true);
        let told = |g: &Glimt| g.app.peek.as_ref().and_then(|p| p.notice.as_ref()).map(|n| (n.text.clone(), n.target.clone()));
        let made = |app: &str| settings::Notice::made_up(app, "Hej", "", settings::NOW);
        let empty = settings::Report { allowed: true, ..Default::default() };
        (g.app.peek, g.before_game, g.app.outside) = (None, Some(empty.clone()), Some(empty.clone()));
        *g.outside.lock().unwrap() = settings::Report { notices: vec![made("Discord"), made("Mail"), made("Discord")], ..empty.clone() };
        _ = g.outside_done();
        assert!(g.quiet() && g.app.peek.is_none() && g.before_game.is_some(), "it waits");
        g.full_screen = false;
        _ = g.outside_done();
        assert_eq!(told(g), Some(("Discord, Mail".into(), view::ALL_NOTICES.into())));
        (g.app.peek, g.before_game) = (None, Some(empty.clone()));
        *g.outside.lock().unwrap() = settings::Report { notices: vec![made("Mail")], ..empty.clone() };
        _ = g.outside_done();
        assert!(told(g) == Some((String::new(), "x".into())) && g.before_game.is_none(), "one alone is shown as it is");
        (g.full_screen, g.app.peek, g.app.outside) = (was_full, None, None);
        // The pointer rests on the same program in the dock: its windows show, one is chosen, and they do not come back at once.
        let item = g.app.items.iter().position(|item| item.windows.contains(&open)).unwrap();
        let program = g.app.items[item].launch.clone();
        (g.app.menu.clear(), Kind::ALL.into_iter().filter(|k| k.is_popup()).for_each(|k| g.close(k)));
        let was_full = std::mem::replace(&mut g.full_screen, false);
        (g.holding, g.drag) = (None, None);
        g.surface(Kind::Dock).shown = true;
        g.surface(Kind::Dock).hits = vec![(draw::rect(0.0, 0.0, 50.0, 30.0), Action::Item(item))];
        g.app.pointer = Some((Kind::Dock, 10.0, 10.0));
        _ = g.glance_step();
        assert!(g.glance.open.is_none() && g.glance.waits.is_some(), "not at once");
        g.glance.waits = Some((program.clone(), Instant::now() - Duration::from_millis(500)));
        _ = g.glance_step();
        assert!(g.glance.open.as_ref() == Some(&program) && g.surface(Kind::Windows).visible && g.app.windows.len() == 1);
        g.surface(Kind::Windows).hits = vec![(draw::rect(0.0, 0.0, 50.0, 30.0), Action::Window(0))];
        g.app.pointer = Some((Kind::Windows, 10.0, 10.0));
        _ = g.glance_step();
        assert!(g.glance.open.is_some(), "it stays while the pointer is there");
        assert!(matches!(g.act(Action::Window(0)), After::Show(window) if window == open));
        assert!(g.glance.open.is_none() && !g.surface(Kind::Windows).visible && !g.app.glancing);
        g.surface(Kind::Dock).hits = vec![(draw::rect(0.0, 0.0, 50.0, 30.0), Action::Item(item))];
        g.app.pointer = Some((Kind::Dock, 10.0, 10.0));
        _ = g.glance_step();
        assert!(g.glance.waits.is_none(), "used, so it waits until the pointer has been elsewhere");
        g.glance.done = None;
        let other = g.surface(Kind::Clock).window;
        let windows = g.app.items[item].windows.clone();
        wheel_between_windows(g, item, open, other);
        g.app.items[item].windows = windows;
        g.full_screen = was_full;
        g.app.pointer = Some((Kind::Island, 10.0, 10.0));
        _ = g.glance_step();
        // With the keyboard the widgets come over the windows, and they go back to the desktop when it is done.
        let widget = g.surface(Kind::Clock).window;
        let program = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("Static"), w!("Monkey"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 100, 100, 500, 400, None, None, None, None).unwrap() };
        let shown = std::mem::replace(&mut g.surface(Kind::Clock).shown, true);
        let over = |window: HWND, other: HWND| std::iter::successors(unsafe { GetWindow(window, GW_HWNDNEXT) }.ok(), |w| unsafe { GetWindow(*w, GW_HWNDNEXT) }.ok()).any(|w| w == other);
        _ = unsafe { SetWindowPos(widget, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
        g.start_keyboard();
        assert!(over(widget, program), "they can be reached");
        _ = g.key(g.surfaces[0].window, VK_ESCAPE);
        assert!(over(program, widget), "a widget stayed on top of a window");
        g.surface(Kind::Clock).shown = shown;
        _ = unsafe { DestroyWindow(program) };
        // The calendar comes out of the clock in the island and goes back when the pointer leaves.
        let was_full = std::mem::replace(&mut g.full_screen, false);
        (g.app.peek, g.app.player, g.shelf_wanted) = (None, false, false);
        let rest = |g: &mut Glimt| (0..400).for_each(|_| _ = g.step(0.01));
        g.app.pointer = Some((Kind::Island, 10.0, 10.0));
        _ = g.act(Action::Days);
        rest(g);
        assert!(g.app.days && g.app.grow == 1.0);
        _ = g.act(Action::Turn(-13));
        assert_eq!(g.app.turned, -13);
        _ = g.act(Action::Shelf);
        rest(g);
        assert!(!g.app.days && g.app.turned == 0, "it gives way to the shelf, and begins at today the next time");
        _ = g.act(Action::Days);
        rest(g);
        g.app.pointer = None;
        rest(g);
        assert!(!g.app.days && !g.days_wanted && g.app.grow == 0.0, "closed");
        // The wave of the song's bar has a timer only while there is something to move.
        if g.animated() {
            let had = (g.app.song.take(), g.app.player, g.app.status.saver);
            let song = |playing| Some(media::Song { title: "a".into(), artist: String::new(), playing, cover: vec![], source: "x".into(), time: Some(media::Time { at: 5.0, seen: Instant::now(), length: 100.0 }) });
            (g.app.song, g.app.player, g.app.status.saver) = (song(true), true, false);
            g.update_glide();
            assert_eq!(g.gliding, Some(RIPPLE));
            (0..20).for_each(|_| _ = g.glide());
            assert_eq!(g.app.swell, 1.0);
            g.app.song = song(false);
            g.update_glide();
            assert_eq!(g.gliding, Some(RIPPLE), "on its way down");
            (0..8).for_each(|_| _ = g.glide());
            assert!(g.app.swell == 0.0 && g.gliding.is_none(), "no timer when paused");
            (g.app.song, g.app.status.saver) = (song(true), true);
            g.update_glide();
            assert!(g.gliding == Some(100) && g.app.swell == 0.0, "straight while Windows saves battery");
            (g.app.song, g.app.player, g.app.status.saver) = had;
            g.update_glide();
        }
        // A call comes to the island by itself, can be silenced there, and tells how long it was.
        let was = (std::mem::replace(&mut g.full_screen, false), g.app.peek.take(), std::mem::take(&mut g.app.state.no_news), g.app.pointer.take(), g.app.player, g.days_wanted, g.shelf_wanted);
        (g.app.player, g.days_wanted, g.shelf_wanted) = (false, false, false);
        let discord = (r"C:\nowhere\Discord.exe".to_string(), "mic".to_string());
        g.calls.now = Some(calls::Call { program: discord.0.clone(), name: "Discord".into(), since: Instant::now(), device: "mic".into() });
        *g.heard.lock().unwrap() = Some(calls::Heard { listens: vec![discord], muted: vec![("mic".into(), false)], ..Default::default() });
        g.look_for_calls();
        assert!(g.app.talk.as_ref().is_some_and(|t| t.call.name == "Discord" && !t.muted) && g.app.talks());
        _ = g.act(Action::CallMic);
        g.look_for_calls();
        assert!(g.app.talk.as_ref().is_some_and(|t| t.muted) && g.app.mic_off && g.hush.noted == ["mic"] && !g.hush.stays, "a look from before the press says nothing");
        g.app.talk.as_mut().unwrap().until = Instant::now();
        rest(g);
        assert!(g.app.open == 0.0 && g.app.grow == 0.0 && g.app.talk.is_some(), "small again, with the call in it");
        *g.heard.lock().unwrap() = Some(Default::default());
        g.look_for_calls();
        assert!(g.app.talk.is_some(), "it may only be a moment");
        (g.calls.now, g.calls) = (None, Default::default());
        g.look_for_calls();
        assert!(g.app.talk.is_none() && g.hush.noted.is_empty() && !g.app.mic_off, "the microphone is on again");
        assert_eq!(std::mem::take(&mut g.hush).wake, ["mic"], "it was away when the call ended");
        // Off by hand: every microphone, noted in a file first, and it stays without any call.
        let (orders, ordered) = std::sync::mpsc::channel();
        g.mic_orders = orders;
        let note = calls::note_file(&g.folder);
        let look = |g: &mut Glimt, muted: &[(&str, bool)], refused: &[&str]| {
            let muted = muted.iter().map(|m| (m.0.to_string(), m.1)).collect();
            *g.heard.lock().unwrap() = Some(calls::Heard { muted, usual: vec!["desk".into()], told: g.mic_told, refused: refused.iter().map(|r| r.to_string()).collect(), ..Default::default() });
            g.look_for_calls();
        };
        let order = |ids: &[&str], muted| (ids.iter().map(|id| id.to_string()).collect::<Vec<_>>(), muted);
        look(g, &[("desk", false), ("cam", false)], &[]);
        assert!(g.app.has_mic && !g.app.mic_off);
        _ = g.act(Action::Mic);
        assert!(g.app.mic_off && g.hush.stays && ordered.try_recv() == Ok(order(&["desk", "cam"], true)));
        assert_eq!(std::fs::read_to_string(&note).unwrap(), "desk\ncam\nkvar");
        look(g, &[("desk", true), ("cam", true), ("head", false)], &[]);
        assert!(g.app.mic_off && ordered.try_recv() == Ok(order(&["head"], true)), "one that is connected while off is turned off too");
        look(g, &[("desk", false), ("cam", true), ("head", true)], &[]);
        assert!(!g.app.mic_off && g.hush.noted.is_empty() && !note.exists() && ordered.try_recv() == Ok(order(&["cam", "head"], false)), "turned on somewhere else: all go on");
        // One that will not is still heard: that is said, and the others are not left off.
        look(g, &[("desk", false), ("cam", false)], &[]);
        _ = g.act(Action::Mic);
        g.app.peek = None;
        look(g, &[("desk", true), ("cam", false)], &["cam"]);
        assert!(!g.app.mic_off && g.hush.noted.is_empty() && !note.exists() && g.app.peek.take().is_some());
        assert!(ordered.try_iter().eq([order(&["desk", "cam"], true), order(&["desk"], false)]));
        // One that is connected later and will not is asked again every second, and nothing says that all is off until it obeys.
        look(g, &[("desk", false)], &[]);
        _ = g.act(Action::Mic);
        look(g, &[("desk", true)], &[]);
        look(g, &[("desk", true), ("head", false)], &[]);
        assert!(g.app.mic_off, "it is told at once");
        for _ in 0..2 {
            look(g, &[("desk", true), ("head", false)], &["head"]);
            assert!(!g.app.mic_off && g.hush.noted == ["desk", "head"]);
        }
        look(g, &[("desk", true), ("head", true)], &[]);
        assert!(g.app.mic_off && ordered.try_iter().map(|o| o.0.join(" ")).eq(["desk", "head", "head", "head"]));
        // An update leaves them off, any other end turns them on.
        g.leave_mic(true);
        assert!(note.exists());
        g.leave_mic(false);
        assert!(!note.exists() && g.hush.noted.is_empty());
        look(g, &[("desk", false)], &[]);
        _ = g.act(Action::Mic);
        look(g, &[("desk", false)], &["desk"]);
        assert!(!g.app.mic_off && !note.exists() && g.app.peek.take().is_some(), "none would, and that is said");
        _ = ordered.try_iter().count();
        _ = g.act(Action::Mic);
        _ = g.act(Action::Mic);
        assert!(ordered.try_iter().map(|o| o.1).eq([true, false]) && !g.app.mic_off && !note.exists());
        // A second "off" keeps what the first one noted, and makes one for a call stay.
        let hear = |g: &mut Glimt, muted: &[(&str, bool)]| {
            g.heard.lock().unwrap().as_mut().unwrap().muted = muted.iter().map(|m| (m.0.to_string(), m.1)).collect();
        };
        hear(g, &[("desk", false), ("cam", true)]);
        g.mic_switch(true, true);
        hear(g, &[("desk", true), ("cam", false)]);
        g.mic_switch(true, false);
        assert!(g.hush.stays && g.hush.noted == ["desk", "cam"] && ordered.try_iter().count() == 2);
        // The headset is away when "on" is pressed: it is turned on when it is back, and no new "off" is needed for that.
        look(g, &[("desk", true), ("cam", true), ("head", false)], &[]);
        look(g, &[("desk", true), ("cam", true)], &[]);
        _ = ordered.try_iter().count();
        _ = g.act(Action::Mic);
        assert!(ordered.try_recv() == Ok(order(&["desk", "cam"], false)) && g.hush.noted.is_empty() && g.hush.wake == ["head"] && note.exists());
        look(g, &[("desk", false), ("cam", false), ("head", true)], &[]);
        assert!(ordered.try_recv() == Ok(order(&["head"], false)) && !g.app.mic_off);
        look(g, &[("desk", false), ("cam", false), ("head", false)], &[]);
        assert!(g.hush.wake.is_empty() && !note.exists() && ordered.try_recv().is_err());
        // The end of a call turns on nothing else when its own is away, and says nothing about a microphone that is gone.
        look(g, &[("desk", true), ("head", false)], &[]);
        g.mic_switch(true, true);
        _ = ordered.try_iter().count();
        g.app.peek = None;
        look(g, &[("desk", true)], &[]);
        look(g, &[("desk", true)], &[]);
        assert!(ordered.try_recv().is_err() && g.hush.noted.is_empty() && g.hush.wake == ["head"] && g.app.mic_off);
        look(g, &[], &[]);
        assert!(!g.app.mic_off && g.app.peek.is_none());
        g.leave_mic(false);
        assert!(!note.exists());
        // By hand, with its own away and the other one off in Windows: a press still gives the usual one.
        look(g, &[("desk", true), ("head", false)], &[]);
        g.mic_switch(true, false);
        look(g, &[("desk", true)], &[]);
        _ = ordered.try_iter().count();
        _ = g.act(Action::Mic);
        assert!(ordered.try_recv() == Ok(order(&["desk"], false)) && g.hush.wake == ["head"] && !g.app.mic_off);
        g.leave_mic(false);
        *g.heard.lock().unwrap() = None;
        g.app.has_mic = false;
        // Kept awake for an hour, until the time is up, until the computer has slept, or until told otherwise.
        _ = g.act(Action::Awake(Some(60)));
        let until = g.app.awake.as_ref().and_then(|a| a.0).unwrap();
        g.app.peek = None;
        g.tick_awake(g.awake_seen + 1);
        assert!(g.app.awake.is_some() && g.app.peek.is_none());
        // A Glimt that is started in its place goes on with it, and with the timer.
        let timer = g.app.timer.replace(view::Timer { until: Instant::now() + Duration::from_secs(90), total: Duration::from_secs(1500), work: true, pause: false });
        let carried = g.carried(until - 61);
        assert!(carried[0] == "--awake=2" && g.carried(until + 5)[0] == "--awake=1" && carried.len() == 2, "{carried:?}");
        (g.app.awake, g.app.timer) = (None, None);
        g.take_over(&["glimt.exe".into(), "--timer=1,2".into(), "--awake=x".into()]);
        assert!(g.app.awake.is_none() && g.app.timer.is_none());
        g.take_over(&carried);
        assert!(g.app.awake.as_ref().is_some_and(|a| a.0 == Some(g.awake_seen + 120)) && g.app.timer.as_ref().is_some_and(|t| t.work && t.total.as_secs() == 1500 && t.until > Instant::now() + Duration::from_secs(80)));
        g.app.timer = timer;
        let until = g.awake_seen + 120;
        g.awake_seen = until - 1;
        g.tick_awake(until);
        assert!(g.app.awake.is_none() && g.app.peek.take().is_some());
        _ = g.act(Action::Awake(Some(0)));
        g.app.peek = None;
        g.tick_awake(g.awake_seen + 25);
        assert!(g.app.awake == Some((None, String::new())), "no end of its own");
        g.tick_awake(g.awake_seen + 3600);
        assert!(g.app.awake.is_none() && g.app.peek.is_none(), "the computer slept: nothing is said");
        _ = g.act(Action::Awake(Some(0)));
        _ = g.act(Action::Awake(None));
        g.app.peek = None;
        assert!(g.app.awake.is_none());
        // Another program on the microphone gets a dot, not in a full-screen game and not when news are off.
        let recorder = |g: &mut Glimt, since: u64| {
            let heard = calls::Heard { listens: vec![(r"C:\nowhere\rec.exe".into(), "mic".into())], ..Default::default() };
            g.recorders = Default::default();
            g.recorders.step(&heard, Instant::now() - Duration::from_secs(since + 2), "", r"C:\Windows", &|_| "Rec".into());
            *g.heard.lock().unwrap() = Some(heard);
            g.look_for_calls();
        };
        let narrow = g.app.closed_pill();
        recorder(g, 0);
        assert!(g.app.mic == Some(("Rec".into(), true)) && g.app.closed_pill() == narrow + 112.0 && g.app.talk.is_none());
        recorder(g, 9);
        assert!(g.app.mic == Some(("Rec".into(), false)) && g.app.closed_pill() == narrow + 16.0);
        g.full_screen = true;
        recorder(g, 9);
        assert!(g.app.mic.is_none());
        (g.full_screen, g.app.state.no_news) = (false, true);
        recorder(g, 9);
        assert!(g.app.mic.is_none());
        g.recorders = Default::default();
        *g.heard.lock().unwrap() = None;
        (g.full_screen, g.app.peek, g.app.state.no_news, g.app.pointer, g.app.player, g.days_wanted, g.shelf_wanted) = was;
        // The ring lights up what the pointer is turned to, also outside of it.
        g.close(Kind::Settings);
        g.app.state.picker = 0;
        _ = g.open_ring(POINT { x: g.screen.0 / 2, y: g.screen.1 / 2 });
        let (at, (w, h)) = (g.surface(Kind::Menu).at, g.pixels(Kind::Menu));
        let (x, y) = (at.0 + w / 2, at.1 + h / 2);
        g.surface(Kind::Menu).progress = Spring::resting(1.0);
        g.draw();
        for (place, slice) in [(POINT { x, y: y - h / 3 }, 0), (POINT { x: x + w / 12, y: y + h / 3 }, 3), (POINT { x, y: y - 3 * h }, 0)] {
            g.surface(Kind::Menu).hits.clear(); // only painting it again fills them
            g.aim_ring(place);
            assert!(g.app.ring_pointed() == Some(slice) && !g.surface(Kind::Menu).hits.is_empty());
        }
        // Also when the pointer is over another part of Glimt.
        let dock = g.surface(Kind::Dock).window;
        _ = g.pointer_moved(dock, (5, 5));
        assert!(g.app.pointer.is_some_and(|p| p.0 == Kind::Menu) && g.app.ring_pointed().is_some());
        g.close(Kind::Menu);
        assert!(g.app.ring.is_none() && g.app.pointer.is_none());
        // The row of wallpapers shows them without choosing, and goes back.
        g.app.state.picker = 1;
        let saved = g.app.state.wallpaper.clone();
        _ = g.open_ring(POINT::default());
        let window = g.surface(Kind::Menu).window;
        assert!(g.app.strip.is_some() && g.surface(Kind::Menu).visible);
        _ = g.pick_ring();
        assert!(g.app.strip.is_some(), "a short click leaves it open");
        _ = g.wheel_turned(-240);
        _ = g.key(window, VK_LEFT);
        let strip = g.app.strip.as_mut().unwrap();
        assert_eq!(strip.chosen, strip.began + 1);
        strip.since = Instant::now() - Duration::from_secs(1);
        let shown = strip.scene(strip.chosen);
        rest(g);
        assert!(g.previewed == Some(shown) && g.app.state.wallpaper == saved && g.app.strip.as_ref().unwrap().at.at == g.app.strip.as_ref().unwrap().chosen as f32);
        _ = g.key(window, VK_ESCAPE);
        assert!(g.previewed.is_none() && g.app.strip.is_none() && g.app.state.wallpaper == saved && !g.surface(Kind::Menu).visible);
        // The other ways to turn through them work the same, each in a size of its own.
        for picker in 2..view::PICKERS.len() {
            g.app.state.picker = picker;
            _ = g.open_ring(POINT::default());
            let window = g.surface(Kind::Menu).window;
            _ = g.wheel_turned(-120);
            rest(g);
            let strip = g.app.strip.as_ref().unwrap();
            assert!(strip.chosen == strip.began + 1 && g.surface(Kind::Menu).hits.first().is_some_and(|h| h.1 == Action::StripKeep), "{}", view::PICKERS[picker]);
            _ = g.key(window, VK_ESCAPE);
            assert!(g.app.strip.is_none() && g.app.state.wallpaper == saved);
        }
        g.app.state.picker = 0;
        // With no patience at all the widgets wait, but not the one the user points at, and a click has them painted first.
        rest(g);
        g.draw();
        g.all_stale();
        g.patience = Duration::ZERO;
        let waiting = |g: &Glimt| g.surfaces.iter().filter(|s| s.shown && s.stale).count();
        let all = waiting(g);
        let last = g.surfaces.iter().rev().find(|s| s.shown && s.kind != Kind::Hills && Kind::WIDGETS.contains(&s.kind)).unwrap().kind;
        let pointer = g.app.pointer.replace((last, 1.0, 1.0));
        g.draw();
        assert!(waiting(g) < all && waiting(g) > 0 && !g.surface(last).stale, "{all} parts, {} wait", waiting(g));
        assert!(g.surfaces.iter().all(|s| !s.shown || !s.stale || Kind::WIDGETS.contains(&s.kind)));
        _ = g.hit(last, 1.0, 1.0);
        assert!(waiting(g) == 0 && !g.unpainted && g.patience == Duration::ZERO);
        (g.patience, g.app.pointer) = (Duration::MAX, pointer);
        // An open panel covers the place of a name in the dock, which then is not shown.
        g.close(Kind::Settings);
        g.close(Kind::Splash); // of a program started a moment ago, which a quick run finds still there
        g.draw();
        assert!(g.app.over_dock.is_empty(), "{:?}", g.app.over_dock);
        _ = g.act(Action::SettingsAt(None));
        g.draw();
        let (dock, panel) = (g.dock_area(), g.surface(Kind::Settings).at);
        assert!(g.app.over_dock.len() == 1 && (g.app.over_dock[0].top < 0.0) == (panel.1 < dock.top));
        g.close(Kind::Settings);
        // The dock hides in every way, also when it changes its mind halfway.
        let (edge, tuck) = (g.app.state.place, g.app.state.tuck);
        for (way, place) in (0..logic::TUCKS).flat_map(|way| [0, 3].map(|place| (way, place))) {
            (g.app.state.place, g.app.state.tuck, g.tucked) = (place, way, false);
            g.arrange();
            g.update_shown();
            rest(g);
            g.draw();
            let count = g.surface(Kind::Dock).hits.len();
            assert!(g.surface(Kind::Dock).progress.at == 1.0 && count > 0);
            let turn = |g: &mut Glimt, tucked: bool, steps: usize| {
                g.tucked = tucked;
                g.update_shown();
                for _ in 0..steps {
                    g.step(0.01);
                    g.draw();
                }
            };
            if g.animated() {
                turn(g, true, 8);
                assert!(g.surface(Kind::Dock).shown && (way == logic::GLIDE || g.surface(Kind::Dock).hits.is_empty() && g.surface(Kind::Dock).snapshot.is_some()));
                turn(g, false, 200);
                assert!(g.surface(Kind::Dock).progress.at == 1.0 && g.surface(Kind::Dock).hits.len() == count && g.surface(Kind::Dock).snapshot.is_none(), "way {way} came back");
            }
            turn(g, true, 200);
            assert!(!g.surface(Kind::Dock).shown);
        }
        (g.app.state.place, g.app.state.tuck, g.tucked) = (edge, tuck, false);
        g.arrange();
        g.update_shown();
        // The bar for the screen is pulled, and moved with the keys.
        g.close(Kind::Mixer);
        (g.app.bright, g.app.page) = (Some(0.5), None);
        _ = g.act(Action::Quick);
        assert!(g.surface(Kind::Mixer).visible);
        g.sliding = Some((SCREEN.into(), draw::rect(10.0, 0.0, 100.0, 40.0)));
        g.slide(35.0);
        assert_eq!(g.app.bright, Some(0.25));
        g.sliding = None;
        (g.surface(Kind::Mixer).hits, g.app.keyboard) = (vec![(draw::rect(10.0, 0.0, 100.0, 40.0), Action::Bright)], Some((Kind::Mixer, 0)));
        let window = g.surface(Kind::Mixer).window;
        _ = g.key(window, VK_RIGHT);
        assert!((g.app.bright.unwrap() - 0.3).abs() < 0.001);
        g.app.keyboard = None;
        _ = g.act(Action::Power(Power::Lock));
        assert!(!g.surface(Kind::Mixer).visible, "out of the way");
        pull_the_song(g);
        (g.full_screen, g.app.bright) = (was_full, None);
        // A program leaves the dock and comes back: the window keeps its middle all the way, and stops where it would have been placed at once.
        let (was_full, place, wide) = (std::mem::replace(&mut g.full_screen, false), g.app.state.place, g.app.state.wide);
        let dock = g.surface(Kind::Dock);
        let was = (dock.visible, dock.shown, dock.wanted);
        let moves = g.animated();
        (g.app.pointer, g.app.state.place, g.app.state.wide) = (None, 0, 0);
        g.app.state.hidden.remove(Kind::Dock.name());
        (g.surface(Kind::Dock).visible, g.surface(Kind::Dock).shown, g.surface(Kind::Dock).wanted) = (true, true, true);
        for _ in 0..2 {
            g.app.follow_row(false);
            g.arrange();
            let before = g.pixels(Kind::Dock).0;
            _ = g.set(Setting::App(0));
            assert_eq!(g.app.row_moves(), moves, "only with animations");
            let middle = |g: &mut Glimt| 2 * g.surface(Kind::Dock).at.0 + g.pixels(Kind::Dock).0;
            let (still, mut frames) = (middle(g), 0);
            while g.app.row_moves() {
                g.step(0.01);
                g.draw();
                frames += 1;
                assert!((middle(g) - still).abs() <= 2 && frames < 300, "{frames}");
            }
            let (at, after) = (g.surface(Kind::Dock).at, g.pixels(Kind::Dock).0);
            g.arrange();
            assert!(g.surface(Kind::Dock).at == at && after != before && (frames > 10 || !moves));
        }
        (g.full_screen, g.app.state.place, g.app.state.wide) = (was_full, place, wide);
        (g.surface(Kind::Dock).visible, g.surface(Kind::Dock).shown, g.surface(Kind::Dock).wanted) = was;
        g.arrange();
        // The island becomes the window, and a new one comes out when that is done.
        if unfolds {
            let way = shell::UNFOLDS.iter().position(|style| *style == shell::BECOME).unwrap();
            _ = g.set(Setting::Unfold(way));
            g.app.peek = Some(Peek { until: Instant::now() + Duration::from_secs(9), notice, icon: None.into(), battery: None, card: false });
            g.surface(Kind::Island).hits = vec![(draw::rect(0.0, 0.0, 50.0, 30.0), Action::Peek)];
            assert!(matches!(g.act(Action::Peek), After::Unfold(_, _, _, shell::BECOME, _)));
            assert!(!g.surface(Kind::Island).wanted && g.reborn.is_some() && g.pops);
            let since = Instant::now();
            while (g.reborn.is_some() || g.pops) && since.elapsed() < Duration::from_secs(5) {
                g.step(0.01);
                g.draw();
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(g.surface(Kind::Island).wanted && g.surface(Kind::Island).shown && !g.pops, "a new island comes");
            _ = g.set(Setting::Unfold(0));
        }
        (0..2).for_each(|_| _ = g.set(Setting::Bin));
        assert!(!g.app.state.no_bin);
        for kind in [Kind::Moon, Kind::Countdown, Kind::Buddy, Kind::Clock] {
            (0..6).for_each(|_| _ = g.set(Setting::Size(kind, true)));
            _ = g.set(Setting::Size(kind, false));
            (0..3).for_each(|_| _ = g.set(Setting::WidgetLook(kind)));
        }
        assert!(g.app.state.sizes.values().all(|s| *s == 2) && g.app.state.widget_looks.values().all(|l| *l == 3) && (1..=12).contains(&g.app.state.countdown.0));
        assert_eq!(g.app.state.cities, [0, 9, 2, 3]);
        assert!(logic::State::parse(&g.app.state.to_text()).cities == [0, 9, 2, 3] && !logic::State::parse(&g.app.state.to_text()).no_wheel);
        g.app.pointer = None;
        g.close(Kind::Settings);
        g.forget(Kind::Settings);
        assert!(g.app.scenes.is_empty() && g.app.stills.is_empty());
        _ = g.toggle(Kind::Settings);
        assert!(!g.app.scenes.is_empty());
        g.draw();
    }

    /// The moving icon in the settings never rests, and its frames may be slower than the screen. The user must be heard all the same.
    /// A timer stands in for clicks and keys, because Windows lets all of them wait for posted messages.
    fn slow_frames_let_the_user_through(mut g: Glimt) -> Glimt {
        if !g.surface(Kind::Settings).visible {
            _ = g.act(Action::SettingsAt(None));
        }
        g.set(Setting::Tab(view::page::MOTION));
        g.set(Setting::Menu(view::MENU_PLAY));
        assert!(g.app.list_open == view::MENU_PLAY && g.surface(Kind::Settings).visible);
        // Icons still coming from the Start menu come before the timer, so they are let in first.
        let waited = Instant::now();
        while g.loading.load(Ordering::Acquire) && waited.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(20));
        }
        GLIMT.set(Some(g));
        unsafe {
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, WM_APP, WM_APP + 100, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
        SLOW.set(Duration::from_millis(50));
        let (mut frames, mut heard) = (0, 0);
        unsafe {
            let timer = SetTimer(None, 0, 10, None);
            let (began, mut message) = (Instant::now(), MSG::default());
            while began.elapsed() < Duration::from_secs(2) && GetMessageW(&mut message, None, 0, 0).as_bool() {
                frames += (message.message == FRAME) as usize;
                heard += (message.message == WM_TIMER && message.hwnd.is_invalid()) as usize;
                DispatchMessageW(&message);
            }
            _ = KillTimer(None, timer);
        }
        SLOW.set(Duration::ZERO);
        println!("{frames} slow frames, heard {heard} times");
        // How many there are depends on what else the computer does, but the user gets a turn between them.
        assert!(frames > 0 && 3 * heard >= frames, "{frames} slow frames and the user was heard {heard} times");
        GLIMT.take().unwrap()
    }

    fn monkey(folder: PathBuf, mut seed: u32, steps: usize) {
        unsafe {
            let hidden = CreateDesktopW(w!("GlimtTest"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
            SetThreadDesktop(hidden).unwrap();
            OleInitialize(None).unwrap();
        }
        let mut dice = move |sides: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as usize % sides
        };
        // Glimt takes the place of the taskbar as for a user, which tests may: they never touch the real one, see `shell::fill_screen`.
        let mut g = build(State { plain_windows: true, no_work: true, ..State::new() }, folder).unwrap();
        g.guarded = true;
        if seed.is_multiple_of(2) {
            g.patience = Duration::ZERO; // the widgets always wait
        }
        // A read begun before the slider moved can arrive after the write has finished.
        let old = g.app.bright;
        g.read_brightness();
        let reply = LPARAM((g.bright_request << 1) | 1);
        g.set_brightness(0.75);
        let window = g.surfaces[0].window;
        GLIMT.set(Some(g));
        on_message(window, BRIGHT_DONE, WPARAM(0.25f32.to_bits() as usize), reply);
        g = GLIMT.take().unwrap();
        assert_eq!(g.app.bright, Some(0.75));
        g.app.bright = old;

        // A live wallpaper's last reply must not replace the still that took its place.
        assert!(g.behind.is_none());
        let stale = g.surface(Kind::Settings).stale;
        g.surface(Kind::Settings).stale = false;
        *g.captured.lock().unwrap() = Some(None);
        GLIMT.set(Some(g));
        on_message(window, CAPTURED, WPARAM(0), LPARAM(0));
        g = GLIMT.take().unwrap();
        assert!(!g.surface(Kind::Settings).stale);
        g.surface(Kind::Settings).stale = stale;
        // Stand-ins for a game over the whole screen and an ordinary window, for what has the keyboard.
        let (game, small) = unsafe {
            let screen = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let make = |style, at: (i32, i32, i32, i32)| CreateWindowExW(WINDOW_EX_STYLE(0), w!("Static"), w!("Monkey"), style | WS_VISIBLE, at.0, at.1, at.2, at.3, None, None, None, None).unwrap();
            (make(WS_POPUP, (0, 0, screen.0, screen.1)), make(WS_OVERLAPPEDWINDOW, (100, 100, 500, 400)))
        };
        assert!(sys::fills_screen(game) && !sys::fills_screen(small));
        let film = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("Static"), None, WS_POPUP | WS_VISIBLE, 100, 100, 500, 400, None, None, None, None).unwrap() };
        assert!(sys::fills_its_screen(game) && !sys::fills_its_screen(film) && sys::fills(film, RECT { left: 100, top: 100, right: 600, bottom: 500 }), "one on another screen");
        _ = unsafe { DestroyWindow(film) };
        let hidden = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("Static"), None, WS_POPUP | WS_VISIBLE, 0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN), None, None, None, None).unwrap() };
        _ = unsafe { windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(hidden, windows::Win32::Graphics::Dwm::DWMWA_CLOAK, &windows::core::BOOL(1) as *const _ as *const std::ffi::c_void, 4) };
        assert!(!sys::fills_screen(hidden), "a hidden window over the whole screen, such as the touch keyboard of Windows, is no game");
        _ = unsafe { DestroyWindow(hidden) };
        let overlay = unsafe { CreateWindowExW(WS_EX_TRANSPARENT | WS_EX_LAYERED, w!("Static"), None, WS_POPUP | WS_VISIBLE, 0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN), None, None, None, None).unwrap() };
        assert!(!sys::fills_screen(overlay), "what clicks go through is no game");
        _ = unsafe { DestroyWindow(overlay) };
        // With nothing in front the game stays while it is there, and the desktop comes back when it has ended.
        let ended = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("Static"), None, WS_POPUP | WS_VISIBLE, 0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN), None, None, None, None).unwrap() };
        FRONT.set(ended);
        g.windows_changed();
        FRONT.set(HWND::default());
        g.windows_changed();
        assert!(g.full_screen);
        _ = unsafe { DestroyWindow(ended) };
        g.windows_changed();
        assert!(!g.full_screen, "game mode is stuck after the game");
        // A video in full screen: the same window all the time, so nothing new comes in front.
        let bounds = |full: bool| unsafe {
            let (wide, high) = if full { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) } else { (640, 360) };
            _ = SetWindowPos(small, None, 0, 0, wide, high, SWP_NOACTIVATE | SWP_NOZORDER);
            SetWindowLongW(small, GWL_STYLE, (WS_VISIBLE | if full { WS_POPUP } else { WS_OVERLAPPEDWINDOW }).0 as i32);
            assert!(IsWindowVisible(small).as_bool());
        };
        FRONT.set(small);
        g.windows_changed();
        bounds(true);
        g.front_moved(small);
        assert!(g.full_screen, "the dock stays over the video until the next second");
        bounds(false);
        g.look_for_full_screen();
        assert!(!g.full_screen, "the dock is late to come back");
        FRONT.set(HWND::default());
        g.windows_changed();
        g.place_everything();
        let windows_start = g.app.state.windows_start;
        let read = Some(Instant::now());
        (g.app.finding, g.last_scan) = ("dock".into(), read);
        g.set(Setting::Mac);
        g.draw();
        assert!(g.app.state.mac());
        assert!(g.app.finding.is_empty() && g.last_scan != read, "what was found belongs to the other style");
        assert!(g.place_of(Kind::Island, Action::Quick).is_some());
        let previous = g.app.current_page();
        g.carry_out(Action::Set(Setting::Tab(view::page::COLOUR)));
        g.carry_out(Action::Set(Setting::Tab(view::page::ISLAND)));
        g.carry_out(Action::MacHistory(false));
        assert_eq!(g.app.tab, view::page::COLOUR);
        g.carry_out(Action::MacHistory(true));
        assert_eq!(g.app.tab, view::page::ISLAND);
        let visible = g.app.state.mac_status;
        g.set(Setting::MacStatus(0));
        assert_eq!(g.app.state.mac_status, visible ^ 1);
        g.set(Setting::MacStatus(0));
        g.carry_out(Action::MacZoom);
        assert!(g.app.prefs.zoomed);
        g.carry_out(Action::MacZoom);
        assert!(!g.app.prefs.zoomed);
        lines_are_dragged(&mut g);
        g.set(previous);
        if g.app.mac_boot.is_some() {
            g.app.mac_boot = Some(Instant::now() - Duration::from_secs(2));
            for _ in 0..40 { g.step(0.03); }
            assert!(!g.surface(Kind::Splash).visible);
        }
        // The keys open an empty Spotlight and close it again, also when all apps are open instead.
        g.search_key();
        assert!(g.surface(Kind::Search).visible && g.app.search.spotlight && g.app.search.results.is_empty());
        g.search_key();
        assert!(!g.surface(Kind::Search).visible);
        g.carry_out(Action::Search);
        assert!(g.surface(Kind::Search).visible && !g.app.search.spotlight);
        g.search_key();
        assert!(!g.surface(Kind::Search).visible);
        glass_controls(&mut g);
        g.set(Setting::Mac);
        assert_eq!(g.app.state.windows_start, windows_start);
        g.search_key();
        assert!(g.surface(Kind::Search).visible && !g.app.search.spotlight, "the other styles have Start");
        g.search_key();
        // Reverse Start in flight. Its buttons must still work without a stretched snapshot.
        for _ in 0..4 {
            // Simulate a fresh scan for each reopen, regardless of how long the previous frame took.
            let scan = Instant::now();
            g.last_scan = Some(scan);
            g.toggle(Kind::Search);
            assert_eq!(g.last_scan, Some(scan));
            g.step(0.03);
            g.draw();
            assert!(g.surface(Kind::Search).snapshot.is_none());
            assert!(g.place_of(Kind::Search, Action::Settings).is_some());
            g.toggle(Kind::Search);
            g.step(0.016);
            g.draw();
            assert!(g.surface(Kind::Search).snapshot.is_none());
        }
        // A right click and Escape leave both the search and its text in place.
        g.app.search.query = "explorer".into();
        g.app.search.results.push(view::Found { name: "Explorer".into(), target: r"C:\Windows\explorer.exe".into(), icon: None, symbol: "" });
        g.open(Kind::Search);
        let search = g.surface(Kind::Search).window;
        let row = g.place_of(Kind::Search, Action::Result(0)).unwrap();
        let at = g.surface(Kind::Search).at;
        g.open_menu(search, (row.left - at.0 + 5, row.top - at.1 + 5));
        let menu = g.surface(Kind::Menu).window;
        g.focus_lost(search, menu);
        assert!(g.app.searching && g.surface(Kind::Menu).visible);
        assert!(matches!(g.dismiss(Kind::Menu), After::Focus(window) if window == search));
        assert!(g.app.searching && g.app.search.query == "explorer");
        g.close(Kind::Search);
        // An app pulled onto the next one takes its place, also after a restart. Let go at once, it is a click.
        let pins = [r"C:\Windows\explorer.exe", r"C:\Windows\regedit.exe", r"C:\Windows\notepad.exe"].map(String::from);
        g.app.state.pins = Some(pins.to_vec());
        let zoom = g.zoom(Kind::Dock);
        g.app.load_pins(&g.g, zoom);
        g.stale(Kind::Dock);
        g.draw();
        let dock = g.surface(Kind::Dock);
        let middles: Vec<(i32, i32)> = dock.hits.iter().filter(|h| matches!(h.1, Action::Item(_))).map(|h| (((h.0.left + h.0.right) / 2.0 * zoom) as i32, ((h.0.top + h.0.bottom) / 2.0 * zoom) as i32)).collect();
        let window = dock.window;
        assert!(middles.len() >= 3, "{middles:?}");
        g.pressed(window, middles[0]);
        g.pointer_moved(window, (middles[1].0 + 4, middles[1].1));
        assert!(matches!(g.released(), After::Nothing));
        assert_eq!(g.app.state.pins.as_deref(), Some(&[pins[1].clone(), pins[0].clone(), pins[2].clone()][..]));
        g.pressed(window, middles[2]);
        g.pointer_moved(window, (middles[2].0 + 2, middles[2].1));
        assert!(!matches!(g.released(), After::Nothing), "a click starts the app");
        g.draw();
        saved_desktops(&mut g);
        commands_and_modes(&mut g, small);
        what_is_covered_rests(&mut g, game, small);
        the_friend_lives_in_the_dock(&mut g);
        g = a_late_second_waits(g);
        a_snapshot_is_made_from_the_canvas(&mut g);
        a_widget_without_glass_is_only_moved(&mut g);
        icons_that_do_not_grow_are_not_painted(&mut g);
        alt_tab(&mut g);
        welcome_and_update(&mut g);
        answers_from_threads(&mut g);
        asked_once(&mut g);
        everything_once(&mut g);
        let mut latest: Vec<String> = vec![];
        let mut pressed: std::collections::BTreeMap<String, usize> = Default::default();
        for step in 0..steps {
            if step == steps / 2 {
                g.set(Setting::Mac); // the second half is in the other layout
            }
            let kind = {
                // Mostly what is open, because that is where there is something to press.
                let open: Vec<Kind> = g.surfaces.iter().filter(|s| s.shown).map(|s| s.kind).collect();
                if open.is_empty() || dice(12) == 0 { Kind::ALL[dice(Kind::ALL.len())] } else { open[dice(open.len())] }
            };
            let window = g.surface(kind).window;
            let (wide, high) = g.pixels(kind);
            let zoom = g.zoom(kind);
            // On a button, or anywhere, also outside.
            let hits = g.surface(kind).hits.len();
            let at = if hits > 0 && dice(4) > 0 {
                let area = g.surface(kind).hits[dice(hits)].0;
                (((area.left + area.right) / 2.0 * zoom) as i32, ((area.top + area.bottom) / 2.0 * zoom) as i32)
            } else {
                (dice(wide as usize + 80) as i32 - 40, dice(high as usize + 80) as i32 - 40)
            };
            let corner = g.surface(kind).at;
            POINTER.set(Some(POINT { x: corner.0 + at.0, y: corner.1 + at.1 }));
            let what = dice(17);
            latest.push(format!("{step}: {what} {kind:?} {at:?}"));
            let after = match what {
                0..=5 => {
                    let action = g.hit(kind, at.0 as f32 / zoom, at.1 as f32 / zoom).map(|h| h.1);
                    latest.push(format!("    {action:?}"));
                    let name = format!("{action:?}");
                    *pressed.entry(name.split(['(', ' ']).take(3).collect::<Vec<_>>().join("(")).or_insert(0) += 1;
                    if action.is_none_or(harmless) {
                        let after = g.pressed(window, at);
                        // Held, pulled over the screen, and let go now or much later.
                        for _ in 0..dice(4) {
                            POINTER.set(Some(POINT { x: dice(4000) as i32 - 700, y: dice(2600) as i32 - 500 }));
                            g.pointer_moved(window, (dice(900) as i32, dice(700) as i32));
                        }
                        if dice(5) > 0 {
                            g.released();
                        }
                        after
                    } else {
                        After::Nothing
                    }
                }
                6 => g.released(),
                7 => g.open_menu(window, at),
                8 => g.pointer_moved(window, at),
                9 => g.pointer_left(),
                10 => {
                    let key = [VK_TAB, VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN, VK_ESCAPE, VK_APPS, VK_BACK][dice(8)];
                    g.key(window, key)
                }
                11 => g.typed(window, [8, 13, 27, 32, 97, 0xE5, 0x1F600][dice(5) + 2] as u32),
                12 => g.wheel_turned(if dice(2) == 0 { 120 } else { -360 }),
                13 => match dice(10) {
                    // What Windows does unasked: Start over a game, the window switcher, a new screen, Glimt's own window in front.
                    6 => {
                        g.own_front ^= true;
                        g.update_shown();
                        After::Nothing
                    }
                    7 => {
                        g.rearrange = true;
                        g.second()
                    }
                    8 => {
                        (g.full_screen, g.own_front) = (true, false);
                        g.toggle(Kind::Search)
                    }
                    9 => {
                        // A game, an ordinary window, nothing, or one of Glimt's own.
                        let own = g.surfaces[dice(g.surfaces.len())].window;
                        let front = dice(4);
                        latest.push(format!("    front {front}"));
                        FRONT.set([HWND::default(), game, small, own][front]);
                        g.windows_changed();
                        After::Nothing
                    }
                    0 => {
                        g.full_screen ^= true;
                        g.last_front = HWND::default();
                        g.update_shown();
                        g.tuck();
                        g.draw();
                        After::Nothing
                    }
                    1 => {
                        g.start_keyboard();
                        After::Nothing
                    }
                    2 => g.open_desktop_menu(),
                    3 => {
                        g.place_everything();
                        After::Nothing
                    }
                    4 => g.toggle([Kind::Search, Kind::Settings, Kind::Mixer, Kind::Notices, Kind::Toolbox][dice(5)]),
                    _ => g.song_changed(),
                },
                // The computer changes by itself, sometimes before Glimt has had the time to draw it.
                15 => {
                    let many = dice(6);
                    let sounds = (0..many).map(|i| shell::Sound { program: format!(r"C:\nowhere\{i}.exe"), level: dice(100) as f32 / 100.0, muted: dice(2) == 0 }).collect();
                    g.app.set_sounds(&g.g, g.scale, sounds);
                    let notices = (0..dice(9)).map(|i| settings::Notice::made_up("App", &format!("{i}"), "Text", "nu")).collect();
                    g.app.outside = Some(settings::Report { wifi: Some(true), bluetooth: None, allowed: true, notices });
                    if dice(2) == 0 {
                        g.stale(Kind::Mixer);
                        g.stale(Kind::Notices);
                        g.arrange();
                        g.draw();
                    }
                    After::Nothing
                }
                16 => {
                    let song = || media::Song { title: "Låt".into(), artist: "Artist".into(), playing: true, cover: vec![], source: "Ingen".into(), time: Some(media::Time { at: 3.0, seen: Instant::now(), length: 90.0 }) };
                    *g.song.lock().unwrap() = (dice(3) > 0).then(song);
                    g.app.state.shelf = (0..dice(4)).map(|i| [r"C:\Windows\win.ini", r"C:\Windows", r"C:\nowhere.txt", r"C:\Windows\explorer.exe"][i].to_string()).collect();
                    g.load_shelf();
                    g.song_changed()
                }
                _ => g.focus_lost(window, HWND::default()),
            };
            if let After::Focus(opened) = after {
                assert!(g.kind_of(opened).is_some(), "{latest:#?}");
            }
            for _ in 0..dice(5) {
                g.step(0.03);
                g.draw();
            }
            // What must be true whatever has been pressed.
            latest.drain(..latest.len().saturating_sub(30));
            let popups: Vec<Kind> = g.surfaces.iter().filter(|s| s.visible && s.kind.is_popup()).map(|s| s.kind).collect();
            assert!(popups.len() <= 1 || matches!(popups.as_slice(), [Kind::Search, Kind::Menu | Kind::Ask]), "open together: {popups:?} {latest:#?}");
            for s in &g.surfaces {
                let (wide, high) = g.app.size(s.kind);
                assert!(wide > 0.0 && high > 0.0 && wide < 6000.0 && high < 4000.0, "{:?} {wide}x{high} {latest:#?}", s.kind);
                assert!(s.visible || !s.kind.is_panel() || s.hits.is_empty(), "{:?} is closed but can be pressed {latest:#?}", s.kind);
            }
            assert_eq!(State::parse(&g.app.state.to_text()).to_text(), g.app.state.to_text(), "{latest:#?}");
            // The dock is there whenever it should be, also after a game, a switch of window or a click on its empty part.
            let (searching, tucked, game, kept, own) = (g.surface(Kind::Search).visible, g.tucked, g.full_screen, g.app.state.full_dock, g.own_front);
            let dock = g.surface(Kind::Dock);
            let should = dock.visible && !tucked && (!game || kept || own || searching);
            assert_eq!(dock.wanted, should, "the dock is wanted {} but should be {should}: shown {} tucked {tucked} game {game} kept {kept} own {own} searching {searching} {latest:#?}", dock.wanted, dock.visible);
        }
        if g.app.state.mac() {
            g.set(Setting::Mac);
        }
        // Everything let go and at rest: what is open can be reached.
        g.released();
        g.full_screen = false;
        g.arrange();
        let screen = sys::work_area();
        for s in g.surfaces.iter().filter(|s| s.visible && !matches!(s.kind, Kind::Splash)) {
            let (wide, high) = g.pixels(s.kind);
            assert!(s.at.0 + wide / 2 > screen.left && s.at.0 + wide / 2 < screen.right && s.at.1 + high / 2 > screen.top - 50 && s.at.1 + high / 2 < screen.bottom + 50, "{:?} is outside: {:?}", s.kind, s.at);
        }
        println!("{} different buttons: {pressed:?}", pressed.len());
        println!("{} in the dock, {} sounds, {} results", g.app.items.len(), g.app.mixer.len(), g.app.search.results.len());
        let g = slow_frames_let_the_user_through(g);
        g.surfaces.iter().map(|s| s.window).chain([game, small]).for_each(|window| _ = unsafe { DestroyWindow(window) });
    }
}
