//! What every part of Glimt shows and where it can be clicked.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, SYSTEMTIME};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

use crate::folders::{self, Folder};

use crate::snip;
use crate::toolbox;
use crate::ai::Work;
use crate::clean::{self, Row, What};
use crate::draw::*;
#[path = "buds.rs"]
pub mod buds;
#[path = "festive.rs"]
mod festive;
#[path = "mac.rs"]
mod mac;
#[path = "mac_controls.rs"]
mod mac_controls;
#[path = "mac_icons.rs"]
mod mac_icons;
#[path = "mac_settings.rs"]
mod mac_settings;
pub use mac::{dock_menu, mac_menu, part_menu};
pub use mac_controls::{controls_max_height, controls_motion, controls_spring, controls_scale};

use crate::logic::*;
use crate::lang::{self, LANGUAGES, fill, t};
use crate::look::{self, LOOKS, Look, Parts, Places, Shape, Tile};
use crate::media::{Command, Song};
use crate::net::{Battery, Lock, Nearby, Network};
use crate::settings::{Notice, Power, Report};
use crate::shell::{self, MASTER, Route, SYSTEM_SOUNDS, Sound, Speaker, Status};
use crate::sys;
use crate::wallpaper::{self, Motif, SCENES, STILLS};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Dock,
    Island,
    Computer,
    Month,
    Focus,
    Note,
    Trail,
    Clock,
    Music,
    Graph,
    Disks,
    World,
    Year,
    Often,
    Frame,
    Buddy,
    Countdown,
    Moon,
    Screen,
    Hogs,
    Wave,
    /// A box on the desktop with some of the files that lie there, by kind: see `logic::box_of`.
    Box(usize),
    Search,
    Clean,
    Mixer,
    Notices,
    Tray,
    Settings,
    Menu,
    Ask,
    Splash,
    /// The open windows of the program in the dock that the pointer rests on.
    Windows,
    /// All open windows, while Glimt's own Alt+Tab is held.
    Switch,
    /// Soft hills along the lower edge of the screen that move with the sound. `hills` paints them.
    Hills,
    /// The small tools, see `toolbox`.
    Toolbox,
}

impl Kind {
    pub const ALL: [Kind; 38] = [Kind::Dock, Kind::Island, Kind::Computer, Kind::Month, Kind::Focus, Kind::Note, Kind::Trail, Kind::Clock, Kind::Music, Kind::Graph, Kind::Disks, Kind::World, Kind::Year, Kind::Often, Kind::Frame, Kind::Buddy, Kind::Countdown, Kind::Moon, Kind::Screen, Kind::Hogs, Kind::Wave, Kind::Hills, Kind::Box(0), Kind::Box(1), Kind::Box(2), Kind::Box(3), Kind::Search, Kind::Clean, Kind::Mixer, Kind::Notices, Kind::Tray, Kind::Toolbox, Kind::Settings, Kind::Menu, Kind::Ask, Kind::Splash, Kind::Windows, Kind::Switch];
    /// Opened when needed, never at the start.
    pub fn is_panel(self) -> bool {
        self.is_popup() || matches!(self, Kind::Clean | Kind::Settings | Kind::Splash | Kind::Windows | Kind::Switch)
    }

    /// Closes by itself when the user goes on with something else.
    pub fn is_popup(self) -> bool {
        matches!(self, Kind::Search | Kind::Mixer | Kind::Notices | Kind::Tray | Kind::Toolbox | Kind::Menu | Kind::Ask)
    }

    pub const WIDGETS: [Kind; 24] = [Kind::Computer, Kind::Month, Kind::Focus, Kind::Note, Kind::Trail, Kind::Clock, Kind::Music, Kind::Graph, Kind::Disks, Kind::World, Kind::Year, Kind::Often, Kind::Frame, Kind::Buddy, Kind::Countdown, Kind::Moon, Kind::Screen, Kind::Hogs, Kind::Wave, Kind::Hills, Kind::Box(0), Kind::Box(1), Kind::Box(2), Kind::Box(3)];
    /// Those that can be on the lock screen: they say nothing about the user and change once a minute at most.
    pub const ON_LOCK: [Kind; 5] = [Kind::Month, Kind::World, Kind::Countdown, Kind::Moon, Kind::Year];
    /// The widgets that came later. They stay away until somebody asks for them, also when an older Glimt has saved the desktop.
    pub const ASKED_FOR: [Kind; 18] = [Kind::Music, Kind::Graph, Kind::Disks, Kind::World, Kind::Year, Kind::Often, Kind::Frame, Kind::Buddy, Kind::Countdown, Kind::Moon, Kind::Screen, Kind::Hogs, Kind::Wave, Kind::Hills, Kind::Box(0), Kind::Box(1), Kind::Box(2), Kind::Box(3)];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Dock => "Docka",
            Kind::Island => "Ö",
            Kind::Computer => "Dator",
            Kind::Toolbox => "Verktyg",
            Kind::Month => "Kalender",
            Kind::Focus => "Fokus",
            Kind::Note => "Anteckning",
            Kind::Trail => "Ljusspåret",
            Kind::Clock => "Klocka",
            Kind::Music => "Musik",
            Kind::Graph => "Belastning",
            Kind::Disks => "Lagring",
            Kind::World => "Världsklocka",
            Kind::Year => "Året",
            Kind::Often => "Mest använda",
            Kind::Frame => "Fotoram",
            Kind::Buddy => "AI-kompis",
            Kind::Countdown => "Nedräkning",
            Kind::Moon => "Månen",
            Kind::Screen => "Skärmtid",
            Kind::Hogs => "Toppappar",
            Kind::Wave => "Ljudvåg",
            Kind::Hills => "Ljudkullar",
            Kind::Box(0) => "Låda: Appar",
            Kind::Box(1) => "Låda: Mappar",
            Kind::Box(2) => "Låda: Filer",
            Kind::Box(_) => "Låda: Bilder",
            Kind::Search => "Sök",
            Kind::Clean => "Rensa Windows",
            Kind::Mixer => "Ljud",
            Kind::Notices => "Aviseringar",
            Kind::Tray => "Program i bakgrunden",
            Kind::Settings => "Inställningar",
            Kind::Menu => "Meny",
            Kind::Ask => "Fråga",
            Kind::Splash => "Öppnar",
            Kind::Windows => "Fönster",
            Kind::Switch => "Byt fönster",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    MacMenu(usize),
    /// A key for the program in front, with 1 for Ctrl, 2 for Shift and 4 for Alt, as its own menus would do.
    MacKeys(u16, u8),
    /// Its window: 0 closes it, 1 minimises it and 2 fills the screen or not.
    MacWindow(u8),
    /// Where the program of the menu lies.
    Reveal,
    /// Nothing at all, for the thin line between two groups in a menu.
    Line,
    MacEdit(Option<u8>),
    MacEditControls,
    MacRecord,
    Spotlight,
    MacOpen(&'static str),
    /// The windows of the file manager, or a first one.
    Finder,
    MacWifi,
    MacBluetooth,
    MacZoom,
    MacMinimise,
    MacHistory(bool),
    Classic(usize),
    /// Opens the ring of wallpapers where the menu was, and picks from it.
    Ring,
    RingPick,
    /// Goes to a place in the row of wallpapers, see `Strip`.
    StripTo(i32),
    /// Keeps the one in the middle of it.
    StripKeep,
    Search,
    Item(usize),
    /// One of the windows in `App::windows`, and the button that closes it.
    Window(usize),
    CloseWindow(usize),
    /// The same two in the panel of Alt+Tab.
    Switch(usize),
    SwitchClose(usize),
    Tray,
    TrayIcon(usize),
    Notices,
    Installed,
    Result(usize),
    /// The open folder of Start: a click beside it closes it, a click on its sheet does nothing.
    CloseFolder,
    Sheet,
    /// The menu of folders that a program can be moved to, from this place among them, and a choice in it: a place in `menu_folders`.
    MoveMenu(usize),
    MoveTo(usize),
    /// The field where a folder is being named.
    NameField,
    NewFolder,
    RenameFolder,
    RemoveFolder,
    /// One of the programs in `App::often`.
    Often(usize),
    /// A file in one of the boxes on the desktop: the box and the file.
    Boxed(usize, usize),
    /// The desktop folder, for the files that do not fit in a box.
    DesktopFolder,
    /// Starts a timer of so many minutes in the island, `POMODORO` for work and a pause, 0 stops it.
    Timer(u16),
    /// Closes one of `App::hogs`.
    EndHog(usize),
    Bin,
    EmptyBin,
    /// Scrolls all the programs in Start to this line, where a letter begins.
    Letter(usize),
    Mixer,
    Quick,
    /// The panel of the small tools, and one of its tabs.
    Toolbox,
    Tool(toolbox::Tab),
    /// A task, by its place in the list: ticked, moved up or taken away. Then all that are done, and the file itself.
    Todo(usize),
    TodoUp(usize),
    TodoDrop(usize),
    TodoClear,
    TodoFile,
    Mute(usize),
    Level(usize),
    Wifi,
    Bluetooth,
    /// The bar for the brightness of the screen.
    Bright,
    /// One of the lines in the settings that are dragged. It needs a place, as those for sound do.
    Slide(Slider),
    /// The next keyboard language, or with false the language settings of Windows.
    Keyboard(bool),
    /// None goes back to the sound.
    Page(Option<Page>),
    Device(usize),
    Network(usize),
    Pair(usize),
    /// The device or the network in that place.
    Forget(usize),
    /// Use the password that has been written, or not.
    Join(bool),
    /// The settings of Windows for the page.
    More,
    AllowPlace,
    Notice(usize),
    Dismiss(usize),
    DismissAll,
    /// The notification in the island.
    Peek,
    AllowNotices,
    /// A row of the cleaner.
    Tick(usize),
    CleanTab(u8),
    /// Ticks everything up to this level, or unticks it.
    Levels(u8),
    CleanNow,
    Back(usize),
    BackAll,
    OpenLink(usize),
    Close(Kind),
    /// Lets the sound come out there.
    Speaker(usize),
    /// Opens or closes the list of loudspeakers for the program on this row of the sound panel.
    Route(usize),
    /// Gives that program the loudspeaker of this number in the list, 0 the computer's own.
    RouteTo(usize),
    Media(Command),
    /// Opens the player in the island, or closes it.
    Player,
    /// Opens the calendar in the island, or closes it.
    Days,
    /// Turns the microphone of the call off or on.
    CallMic,
    /// Turns every microphone off or on.
    Mic,
    /// Keeps the computer awake: None lets it rest, 0 goes on until told otherwise, any other number is so many minutes.
    Awake(Option<u16>),
    /// Shows the program of the call.
    CallOpen,
    /// Turns the calendar so many months, 0 back to today.
    Turn(i32),
    /// The line that shows how far the song has come.
    Seek,
    /// The program or tab that plays.
    Source,
    /// Shows the files in the island, or hides them.
    Shelf,
    ShelfItem(usize),
    ShelfAll,
    ShelfClear,
    FocusToggle,
    FocusStart(u64),
    OpenNote,
    Trail,
    Power(Power),
    /// Shows the choices for turning off the computer, or hides them.
    PowerMenu,
    Settings,
    /// The settings from the menu of the desktop, on one of the pages.
    SettingsAt(Option<usize>),
    /// What Windows has about the screen.
    Screen,
    /// The page of Windows with Do not disturb.
    /// The notification in the island goes away without being opened.
    PeekAway,
    /// The headphones that have just been connected are told to leave.
    BudsOff,
    /// Glimt's own snip, with this tool lit.
    Snip(snip::Tool),
    /// The menu that Windows itself has for the desktop.
    WindowsMenu,
    Clean,
    Quit,
    /// The program that the menu was opened for.
    CloseProgram,
    /// Puts the program of the menu on the left or the right half of the screen.
    Half(bool),
    /// The same, with the program at this place in the dock on the other half.
    Beside(Option<usize>, bool),
    HideProgram,
    /// Keeps a small live picture of the window of the program in the menu on top.
    PinWindow,
    /// The rows of what has been copied, by their place among those shown: copied again, or its star, which pins a text or takes the pin away.
    Clip(usize),
    PinClip(usize),
    ClipKind(u8),
    ForgetClips,
    Pin(bool),
    /// Choose an own icon, or take back the old one.
    Icon(bool),
    Yes,
    No,
    /// The third answer, such as to throw the changes away.
    Other,
    Set(Setting),
}

/// The rows of the quick settings.
#[derive(Clone, Copy, PartialEq)]
enum Quick {
    Radios,
    Song,
    Sound,
    Bright,
    Tools,
    Switches,
    /// What the glass dock has no tile of its own for.
    More,
    Power,
}

/// What the quick panel shows instead of the sound.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Devices,
    /// What can be paired.
    New,
    Networks,
}

/// The call that the user is in, see `calls`.
pub struct Talk {
    pub call: crate::calls::Call,
    pub icon: Icon,
    pub muted: bool,
    /// How loud the user or the others are, 0 to 1.
    pub level: f32,
    /// The island shows it by itself until then.
    pub until: Instant,
}

/// The island opens by itself for a moment.
pub struct Peek {
    /// None for a new song.
    pub notice: Option<Notice>,
    pub icon: Icon,
    pub until: Instant,
    /// Of something that was just connected, in percent.
    pub battery: Option<Battery>,
    /// The island grows into a card around it, for what an app has to say.
    pub card: bool,
}

/// What can be changed in the settings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Setting {
    /// 0 for folders in Start, 1 for only the list from A to Z.
    StartView(usize),
    Tab(usize),
    /// What the page about wallpapers shows: 0 for those that Glimt has and 1 for the user's own.
    Gallery(usize),
    /// Which kind of wallpapers to look through, a place in `wallpaper::KINDS`.
    Kinds(usize),
    /// A dot in `wallpaper::COLOURS`: only those wallpapers, or all again.
    Hue(usize),
    /// One of the pictures in `wallpaper::stills`.
    StillPicture(usize),
    /// How often the wallpaper changes by itself, see `State::change`.
    Change(usize),
    /// A page up or down where a page of the settings is longer than its window.
    Scroll(bool),
    /// A desktop that nobody has thought of.
    Surprise,
    /// The volume follows the wheel over the dock and the island.
    Wheel,
    /// The next city at this place of the world clock.
    City(usize),
    /// 0 and 1 move the month of the countdown back and forth, 2 and 3 its day.
    Countdown(usize),
    /// The next size of a widget.
    /// A widget one size larger, or with false smaller.
    Size(Kind, bool),
    /// The next look for a widget's card.
    WidgetLook(Kind),
    Bin,
    /// Opens or closes one of the lists that show what they do in a small picture, see `MENU_ICONS` and those after it.
    Menu(usize),
    Pace(usize),
    /// Only the icon, the icon and its name, or a tile, while a program starts.
    Opening(usize),
    Flight(usize),
    /// How windows come out of the island, a place in `shell::UNFOLDS`.
    Unfold(usize),
    /// How the dock hides, see `logic::tuck_pieces`.
    Tuck(usize),
    /// How a wallpaper is chosen on the desktop.
    Picker(usize),
    Tap(usize),
    Wide(usize),
    /// How far the floating dock is pulled out, see `State::long`.
    Long(usize),
    /// Windows that are let go in motion glide on, see `State::throw`.
    Throw,
    /// Turns the Discord watch on or off, which Windows asks an administrator about.
    Watch,
    Night(usize),
    NightStrength(usize),
    /// In hundredths, as for the dock.
    Panels(usize),
    Corners(usize),
    StyleAll,
    /// The colour and the dock follow the live wallpaper.
    MatchStyle,
    MacStatus(u8),
    PairWallpaper,
    Mac,
    /// Takes the latest change back, see `App::undo`.
    Undo,
    /// Everything on the open page becomes as it is for someone new.
    ResetPage,
    /// Empties the search field of the settings.
    Find,
    /// Opens the page of one of those that were found.
    Found(usize),
    /// Opens or closes the speed, light and colour of the live wallpaper.
    Adjust,
    /// One of those three, and its new value.
    SceneLook(usize, usize),
    /// 0 for the earlier wallpaper, then the user's own pictures.
    Picture(usize),
    DropPicture(usize),
    AddPictures,
    /// Whether the dock shows the program at this place.
    App(usize),
    Colour(usize),
    Glass(usize),
    /// Its size in hundredths of the usual one.
    Dock(usize),
    /// 0 for none.
    Wallpaper(usize),
    Still,
    Field,
    /// Behind what the pointer is at: 0 for a circle, 1 for a square, 2 for nothing.
    Shape(usize),
    Look(usize),
    FullDock,
    Sound,
    Play(usize),
    Clock(usize),
    /// A ready-made desktop, or past the last one for what the user had before.
    Ready(usize),
    /// 1 for the desktops that the user has saved, 0 for the ready-made ones.
    OwnReady(usize),
    Preset(usize),
    SavePreset,
    NamePreset(usize),
    DropPreset(usize),
    SharePreset(usize),
    OpenPreset,
    /// How the icons look, a place in `ICON_LOOKS`.
    IconLook(usize),
    DockSong,
    /// A string of lamps along the dock.
    Lights,
    /// A Santa hat on the island and snow on the dock, in December.
    Festive,
    GameLoad,
    /// See `State::ads`.
    Ads(usize),
    /// Opens it. There is nothing to remember.
    SpotifyWeb,
    /// The glass shows the windows behind it, and not only the wallpaper.
    Through,
    /// The pointers of macOS.
    Pointer,
    /// Glimt updates by itself.
    AutoUpdate,
    /// Puts the newer Glimt in the place of this one, after a question.
    Update,
    /// A step of the welcome. One after the last closes it.
    Guide(usize),
    /// The page about what is new, see news.rs: 0 closes it, 1 opens it, 2 puts the glass dock on or away, 3 shows an example of
    /// connected headphones, 4 puts on the clock with depth and 5 takes it off.
    WhatsNew(u8),
    Tiles,
    Language(usize),
    Part(Kind),
    GameIsland,
    /// The windows of a program show over the dock.
    Glance,
    News,
    /// The boxes of Windows for notifications.
    Boxes,
    /// Notifications wait while something covers the screen.
    Quiet,
    /// What has been copied can be found in Start.
    Clips,
    /// A widget on the lock screen.
    LockPart(Kind),
    Work,
    PauseTrail,
    ClearTrail,
    Taskbar,
    Theme,
    Tweak(usize),
    LockPicture(bool),
    /// The dock moves aside for windows.
    /// 0 hides the dock, 1 lets it move aside and 2 keeps it.
    Aside(usize),
    /// Where the dock is, see `State::place`.
    Place(usize),
    /// The side of the screen, and the place along it.
    Edge(usize),
    Along(usize),
    /// What is behind the icons, see `State::behind`.
    Behind(usize),
    /// A part of the desktop that stays where it is, or can be moved again.
    Lock(Kind),
    LockAll,
    /// Where the AI friend is, see `App::friend`.
    Friend(usize),
    Volume(usize),
    Effects,
    Mouse,
    OpenText,
    OwnLock,
    TryLock,
    RemoveGlimt,
    Apps,
    DesktopIcons,
    WindowsKey,
    /// Print Screen opens Glimt's snip.
    SnipKey,
    /// Glimt's own Alt+Tab.
    AltTab,
    /// How the windows stand in Glimt's Alt+Tab, see `stage::NAMES`.
    AltLook(usize),
    Start,
}

pub type Hits = Vec<(Rect, Action)>;

/// What a program is called until its real name has come.
fn file_name(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

/// Work for the thread that asks Windows for names and icons.
pub type LoadIcon = Box<dyn FnOnce(&Gfx) + Send>;

/// Where a picture belongs that comes a moment after it was asked for, see `App::later`.
#[derive(Clone, Copy)]
pub enum Late {
    Boxed,
    Shelf,
    Small,
    Often,
    Photo,
    /// In `icon_cache`: how large, and whether it is one of the dock's.
    Cached(u32, bool),
}

/// An icon that may still be on its way. All who have it get it at the same time.
#[derive(Clone, Default)]
pub struct Icon(std::rc::Rc<std::cell::OnceCell<Option<ID2D1Bitmap>>>);

impl From<Option<ID2D1Bitmap>> for Icon {
    fn from(icon: Option<ID2D1Bitmap>) -> Self {
        Icon(std::rc::Rc::new(icon.into()))
    }
}

impl Icon {
    /// None while it is on its way, and Some(None) when there is none, so that no symbol is seen for a blink before the icon.
    pub fn get(&self) -> Option<Option<&ID2D1Bitmap>> {
        self.0.get().map(|icon| icon.as_ref())
    }
}
type LoadedIcon = (String, Option<Picture>, Option<Picture>);

/// One program in the dock.
pub struct Item {
    // Removing the item or rebuilding the dock also discards its pending reply.
    pending: Option<std::sync::mpsc::Receiver<LoadedIcon>>,
    /// What to open when it is not running: a shortcut or a program.
    pub launch: String,
    pub program: String,
    pub name: String,
    pub icon: Option<ID2D1Bitmap>,
    /// For the Start panel and for growing under the pointer.
    pub big: Option<ID2D1Bitmap>,
    pub pinned: bool,
    /// Its open windows, frontmost first.
    pub windows: Vec<HWND>,
    /// 0 at rest, 1 lifted by the pointer.
    pub lift: Spring,
    /// Bounces or swings around 0 when the pointer has come.
    pub play: Spring,
    /// How high it is in the air while its program starts.
    pub hop: f32,
}

impl Item {
    /// Whether this is a pin from Start that 0.11.1 knew by its address, with a second icon for the open program.
    pub fn from_start(&self) -> bool {
        self.launch.strip_prefix(r"shell:AppsFolder\").is_some_and(|id| !id.contains('\\'))
    }

    /// Whether the user has hidden it. Each of those two icons could be hidden alone, and the dock shows what was shown then.
    pub fn hidden(&self, away: &BTreeSet<String>) -> bool {
        let own = away.contains(&self.program);
        if self.from_start() { away.contains(&self.launch) && (own || self.windows.is_empty()) } else { own }
    }
}

/// A program that has just left the dock, see `App::follow_row`.
pub struct Ghost {
    program: String,
    icon: Option<ID2D1Bitmap>,
    /// How many of the programs that are still there it stood after.
    after: usize,
    /// From 0 to 1 while it goes up in a puff.
    t: f32,
    /// How much of its place is left.
    room: Spring,
}

/// One of the small icons that programs keep beside the clock.
pub struct Small {
    pub key: (usize, u32),
    pub tip: String,
    pub picture: Option<ID2D1Bitmap>,
}

/// A file on the shelf in the island. Only its address is kept, the file stays where it is.
pub struct Shelved {
    pub path: String,
    pub name: String,
    pub picture: Option<ID2D1Bitmap>,
}

/// One program in the Start menu of Windows.
pub struct Program {
    pub name: String,
    pub target: String,
    pub icon: Option<Picture>,
    /// The folder of Start that it sorts itself into, if any.
    pub folder: Option<Folder>,
    /// It belongs to Windows or to another app, so it is only found by its name, see `apps::Kind`.
    pub tool: bool,
}

pub struct Found {
    pub name: String,
    pub target: String,
    pub icon: Option<ID2D1Bitmap>,
    /// Shown instead of an icon.
    pub symbol: &'static str,
}

/// A folder in Start: its programs are places in the results, the most used first.
pub struct Shown {
    pub id: String,
    pub name: String,
    pub members: Vec<usize>,
}

pub struct Naming {
    pub text: String,
    /// The folder that gets another name, or None for a new one with these programs in it.
    pub of: Option<String>,
    pub programs: Vec<String>,
    /// Enter was pressed on a name that is not taken.
    pub bad: bool,
}

/// One line under the pinned programs in Start: folders or programs beside each other, or a heading.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Line {
    /// The letter that begins here.
    pub letter: Option<char>,
    /// Programs beside each other: the first of them in the results, and how many.
    pub first: usize,
    pub count: usize,
    pub high: f32,
    /// A heading and the hint beside it, on a line with nothing to choose.
    pub head: Option<(&'static str, &'static str)>,
}

#[derive(Default)]
pub struct Search {
    pub spotlight: bool,
    pub query: String,
    /// With nothing typed: the pinned programs first and then all of them, as a grid.
    pub results: Vec<Found>,
    pub chosen: usize,
    pub pins: usize,
    /// First visible line of all the programs.
    pub scroll: usize,
    /// The choices for turning off the computer are shown.
    pub power: bool,
    /// All the programs, from A to Z, below the folders if there are any.
    pub lines: Vec<Line>,
    /// The folders that are shown. Their tiles are results after the pinned ones, in the same order.
    pub folders: Vec<Shown>,
    /// The id of the folder that is open over Start, and the first of its rows that is shown.
    pub open: Option<String>,
    pub inner: usize,
    /// The folder that is on its way back into its tile, and how far the sheet is out.
    pub closing: Option<String>,
    pub unfold: Spring,
    /// The name of a folder that is being typed, in the field that otherwise searches.
    pub naming: Option<Naming>,
    /// The address of a program that is being carried to a folder.
    pub carried: Option<String>,
    /// The folder that something was just dropped on, and how much its square is still swollen.
    pub pop: Option<(String, Spring)>,
}

/// A question that has to be answered before anything happens.
pub struct Ask {
    pub title: String,
    pub text: String,
    /// What the yes button says. Empty while there is nothing to agree to.
    pub yes: &'static str,
    /// A third button, or empty.
    pub other: &'static str,
}

/// A program that read Discord's login, see `watch`.
#[derive(Clone, Debug, PartialEq)]
pub struct Reader {
    pub program: String,
    /// The latest read, in UTC as Windows notes it: 2026-12-17T18:30:00.1234567Z.
    pub time: String,
    pub count: usize,
    pub discord: bool,
}

impl Reader {
    pub fn name(&self) -> String {
        self.program.rsplit('\\').next().unwrap_or(&self.program).to_string()
    }

    /// The latest read in the time of this computer, as 17/12 19:30.
    pub fn when(&self) -> String {
        let number = |at: usize, length: usize| self.time.get(at..at + length).and_then(|n| n.parse::<u16>().ok()).unwrap_or(0);
        let utc = SYSTEMTIME { wYear: number(0, 4), wMonth: number(5, 2), wDay: number(8, 2), wHour: number(11, 2), wMinute: number(14, 2), ..Default::default() };
        let mut here = utc;
        _ = unsafe { windows::Win32::System::Time::SystemTimeToTzSpecificLocalTime(None, &utc, &mut here) };
        format!("{}/{} {:02}:{:02}", here.wDay, here.wMonth, here.wHour, here.wMinute)
    }
}

/// A click in the dock, for the effect in `State::tap`.
#[derive(Clone, Copy)]
pub struct Tap {
    pub x: f32,
    pub y: f32,
    pub item: Option<usize>,
    /// From 0 at the click to 1 when it is over.
    pub t: f32,
}

/// What a click in the dock leaves behind it, at `x`, `y` from `t` 0 at the click to 1 when it is gone. `ink` is the colour of the words in the dock.
fn tap_effect(g: &Gfx, tap: usize, x: f32, y: f32, t: f32, ink: &dyn Fn(f32) -> Color, light: Color) {
    let (fade, circle) = (1.0 - t, |r: f32| rect(x - r, y - r, 2.0 * r, 2.0 * r));
    match tap {
        1 => {
            let r = 16.0 + 26.0 * t.sqrt(); // a drop of glass that spreads from under the icon, in the ink of the style so that it shows on light docks too
            g.fill(circle(r), r, ink(0.2 * fade));
            g.outline(circle(r), r, ink(0.6 * fade), 1.5);
        }
        2 => {
            g.glow(x, y, 30.0 + 24.0 * t, Color { a: fade, ..light });
            g.glow(x, y, 12.0, white(0.55 * fade)); // the hot middle
        }
        4 => {
            for ring in [0.0, 0.2] {
                let r = (t - ring).max(0.0) * 130.0;
                if r > 0.0 {
                    g.outline(circle(r), r, Color { a: 0.6 * fade, ..light }, 2.0);
                }
            }
        }
        _ => {}
    }
}

/// The tile that shows that a program is on its way.
/// The target of a notice about many notifications: the list of them.
pub const ALL_NOTICES: &str = "glimt:notices";
/// The same for what the cleaner says has come back.
pub const CLEAN_BACK: &str = "glimt:clean";
/// What the address of a result in Start begins with when a click copies the rest.
pub const COPY: &str = "copy:";
/// What the address of a folder's tile in Start begins with; the rest is its id.
pub const FOLDER: &str = "glimt-folder:";
/// Where the user put a program, as `(folder, key, name)`: found by its key, and after an update that moved it by its name, if it is `alone` in having
/// that. `keys` are those of all the listed programs.
pub fn put_by_user<'a>(own: &'a [(String, String, String)], key: &str, name: &str, alone: bool, keys: &[String]) -> Option<&'a (String, String, String)> {
    let name = name.to_lowercase();
    own.iter().find(|own| own.1 == key).or_else(|| own.iter().rev().find(|own| alone && own.2.to_lowercase() == name && !keys.contains(&own.1)))
}

/// The folders of Start for these programs, which come in the order of their names. Their members are places in `programs`. None at all when there
/// would be little to see: then Start is the list alone.
fn shelves(state: &State, programs: &[&Program]) -> Vec<Shown> {
    let keys: Vec<String> = programs.iter().map(|p| folders::key(&p.target)).collect();
    let mut named: HashMap<String, usize> = HashMap::new();
    programs.iter().for_each(|p| *named.entry(p.name.to_lowercase()).or_default() += 1);
    let put = |i: usize| put_by_user(&state.own, &keys[i], &programs[i].name, named[&programs[i].name.to_lowercase()] == 1, &keys);
    // How many the user took out of each folder.
    let mut taken: HashMap<&str, usize> = HashMap::new();
    let mut own_work = false;
    let mut placed: HashMap<&str, (Vec<usize>, bool)> = HashMap::new();
    for (i, program) in programs.iter().enumerate() {
        let (id, own) = match put(i) {
            Some(own) => {
                own_work = true;
                if let Some(from) = program.folder.filter(|from| from.id() != own.0) {
                    *taken.entry(from.id()).or_default() += 1;
                }
                (own.0.as_str(), true)
            }
            None => (program.folder.map_or(NO_FOLDER, Folder::id), false),
        };
        let folder = placed.entry(id).or_default();
        folder.0.push(i);
        folder.1 |= own;
    }
    let times: Vec<u32> = programs.iter().enumerate().map(|(i, p)| times_used(state, &p.name, &keys[i])).collect();
    let (mut shown, mut sorted) = (vec![], 0);
    for folder in Folder::ALL {
        let Some((mut members, own)) = placed.remove(folder.id()) else { continue };
        // Three make a folder worth having, but what the user put somewhere shows where it was put, and taking one out leaves the rest their folder.
        if members.len() + taken.get(folder.id()).copied().unwrap_or(0) < 3 && !own {
            continue;
        }
        members.sort_by_key(|i| std::cmp::Reverse(times[*i]));
        sorted += (members.len() >= 3 && folder != Folder::Windows) as usize;
        shown.push(Shown { id: folder.id().into(), name: folder.name().into(), members });
    }
    // Those of the user's own stand before Windows, in the order they were made, from one program.
    let mut before = shown.len() - shown.last().is_some_and(|f| f.id == Folder::Windows.id()) as usize;
    for (id, name) in &state.folders {
        let Some((mut members, _)) = placed.remove(id.as_str()) else { continue };
        members.sort_by_key(|i| std::cmp::Reverse(times[*i]));
        own_work = true; // also one that has only just been made
        shown.insert(before, Shown { id: id.clone(), name: name.clone(), members });
        before += 1;
    }
    if sorted < 2 && !own_work {
        shown.clear();
    }
    shown
}

/// How many times a program has been in front or started from Start.
fn times_used(state: &State, name: &str, key: &str) -> u32 {
    let name = name.to_lowercase();
    let other = if name == key { None } else { state.used.get(key) };
    state.used.get(&name).into_iter().chain(other).map(|u| u.1).sum()
}

const WINDOWS_SETTINGS: &str = "ms-settings:";

/// Pages in the settings of Windows that Start finds: the name, other words for it with | between them, and the address.
const WINDOWS_PAGES: [(&str, &str, &str); 18] = [
    ("Bluetooth och enheter", "bluetooth|devices|headphones|hörlurar|printer|skrivare", "bluetooth"),
    ("Nätverk och internet", "network|internet|wifi|wi-fi|ethernet|vpn", "network"),
    ("Bildskärm", "display|screen|skärm|monitor|resolution|upplösning|hz", "display"),
    ("Ljudinställningar", "sound|audio|ljud|speakers|högtalare|microphone|mikrofon", "sound"),
    ("Windows aviseringar", "notifications|aviseringar|focus", "notifications"),
    ("Ström och batteri", "power|battery|batteri|sleep|viloläge", "powersleep"),
    ("Lagringsutrymme", "storage|lagring|disk|space", "storagesense"),
    ("Installerade appar", "installed|apps|uninstall|avinstallera|program", "appsfeatures"),
    ("Standardappar", "default|apps|browser|webbläsare", "defaultapps"),
    ("Appar som startar med datorn", "startup|apps|autostart", "startupapps"),
    ("Windows Update", "update|uppdatering|uppdatera", "windowsupdate"),
    ("Datum och tid", "date|time|datum|tid|klocka|clock", "dateandtime"),
    ("Språk och tangentbord", "language|keyboard|språk|tangentbord|region", "regionlanguage"),
    ("Mus och pekplatta", "mouse|touchpad|mus|pekplatta", "mousetouchpad"),
    ("Integritet och säkerhet", "privacy|security|camera|kamera|location|plats", "privacy"),
    ("Hjälpmedel", "accessibility|tillgänglighet", "easeofaccess"),
    ("Delad skärm och multikörning", "multitasking|snap|split|screen|dela|skärm", "multitasking"),
    ("Om datorn", "about|pc|specs|info", "about"),
];

/// What Start finds of the settings of Windows: the settings themselves, and at most two pages in them. The names and the addresses.
fn windows_settings(query: &str) -> Vec<(String, String)> {
    let query = query.trim().to_lowercase();
    if query.chars().count() < 3 {
        return vec![];
    }
    const WORDS: [&str; 5] = ["Inställningar", "Settings", "Einstellungen", "Ajustes", "Configuración"];
    let starts = |name: String| name.to_lowercase().starts_with(&query);
    let mut found = vec![];
    if WORDS.iter().any(|word| starts(word.to_string()) || starts(format!("Windows {word}")) || starts(format!("Windows-{word}")) || query.chars().count() > 5 && slips(word, &query).is_some()) {
        found.push((t("Windows inställningar").to_string(), WINDOWS_SETTINGS.to_string()));
    }
    // "bluetooth settings" means the same as "bluetooth".
    let rest = query.split_whitespace().filter(|word| *word != "windows" && !WORDS.iter().any(|own| own.to_lowercase() == *word)).collect::<Vec<_>>().join(" ");
    if rest.chars().count() >= 3 {
        let pages = |fits: &dyn Fn(&str) -> Option<usize>| WINDOWS_PAGES.iter().enumerate().filter_map(|(i, (name, words, _))| Some(([t(name), name].into_iter().chain(words.split('|')).filter_map(fits).min()?, i))).collect::<Vec<_>>();
        let mut pages = Some(pages(&|text| rank(text, &rest).filter(|r| *r < 2))).filter(|p| !p.is_empty()).unwrap_or_else(|| if found.is_empty() { pages(&|text| slips(text, &rest)) } else { vec![] });
        pages.sort();
        found.extend(pages.into_iter().take(2).map(|(_, i)| (format!("{} · {}", t(WINDOWS_PAGES[i].0), t("Windows inställningar")), format!("{WINDOWS_SETTINGS}{}", WINDOWS_PAGES[i].2))));
    }
    found
}

/// The size of the picture of a window over the dock.
pub const PICTURE: (f32, f32) = (220.0, 128.0);
/// The same around the pictures as between them and the edge of the panel, and room for the name above.
const PICTURE_EDGE: f32 = 12.0;
const PICTURE_NAME: f32 = 34.0;
pub const PICTURE_GAP: f32 = 10.0;
/// More windows of one program than this are left to the program.
pub const PICTURES: usize = 6;

/// How wide the picture of a window with this shape is. All of them are as high.
pub fn picture_wide((wide, high): (i32, i32)) -> f32 {
    (PICTURE.1 * wide as f32 / high.max(1) as f32).clamp(116.0, 248.0).round()
}

/// How long the loading screen of the macOS layout shows.
pub const BOOT: Duration = Duration::from_millis(1700);

pub struct Splash {
    pub icon: Icon,
    pub name: String,
    /// Where it starts, in pixels on the screen.
    pub from: (f32, f32),
    /// 0 at the start, 1 in the middle of the screen.
    pub t: Spring,
    pub since: Instant,
    /// The window in use when it began.
    pub front: HWND,
}

/// One row in the mixer.
pub struct Channel {
    pub sound: Sound,
    pub name: String,
    pub icon: Icon,
}

/// The panel for removing preinstalled apps.
#[derive(Default)]
pub struct Clean {
    pub rows: Vec<Row>,
    /// Places in `rows`, which change only when a look ends.
    pub ticked: BTreeSet<usize>,
    pub tab: u8,
    pub scroll: usize,
    /// The names of what the island said had come back.
    pub back: Vec<String>,
    pub message: String,
    /// Looking or working.
    pub busy: bool,
    /// Windows is asking for an administrator.
    pub asking: bool,
}

pub struct FocusTimer {
    pub length: Duration,
    pub left: Duration,
    /// Set while running.
    pub end: Option<Instant>,
}

/// A countdown in the island.
pub struct Timer {
    pub until: Instant,
    pub total: Duration,
    /// Work of a pomodoro, which a pause follows.
    pub work: bool,
    /// The pause of a pomodoro.
    pub pause: bool,
}

pub const POMODORO: u16 = 999;
/// Bars in the sound wave.
pub const WAVE: usize = 40;
pub const WAVE_STEP: u32 = 40;

pub struct App {
    pub state: State,
    /// The latest window in front of another program, or the desktop. The menus of macOS are about it while one of them is open.
    pub last: HWND,
    /// Which of the lists with a small picture is open, 0 for none. See `Setting::Menu`.
    pub list_open: usize,
    /// The moving icon in that list: how much it is lifted, how much it swings, and seconds since it started.
    pub preview: (Spring, Spring, f32),
    /// A small dock in the chosen style, for the ways to hide, and how many pixels it has to a unit.
    pub small_dock: Option<(ID2D1Bitmap, f32)>,
    /// The open part of the advanced settings.
    /// The speed, light and colour of the live wallpaper are shown instead of the wallpapers.
    pub adjusting: bool,
    /// What is written in the search field of the settings.
    pub finding: String,
    /// The rows that the pages of the settings have shown, for the search: page, name and detail.
    pub seen_rows: std::cell::RefCell<Vec<(Setting, String, String)>>,
    /// The row that a search led to. It is marked until another page is opened.
    pub sought: String,
    /// What is dragged in the settings: its value now, and the one before.
    pub pulling: Option<(Slider, usize, usize)>,
    pub now: SYSTEMTIME,
    pub items: Vec<Item>,
    pub icon_loader: Option<std::sync::mpsc::Sender<(bool, LoadIcon)>>,
    /// The way back for what `later` has asked for: the file and its picture.
    late: (std::sync::mpsc::Sender<(Late, String, Option<Picture>)>, std::sync::mpsc::Receiver<(Late, String, Option<Picture>)>),
    /// The window the user is working in.
    pub front: HWND,
    pub status: Status,
    /// Width of the screen.
    pub room: f32,
    pub desktop_size: (f32, f32),
    pub mac_boot: Option<std::time::Instant>,
    pub search: Search,
    pub clean: Clean,
    pub mixer: Vec<Channel>,
    /// Where the sound can come out.
    pub speakers: Vec<Speaker>,
    /// The programs with a loudspeaker of their own. None where Windows has no such choice.
    pub routes: Option<Vec<Route>>,
    /// The program that is being given a loudspeaker.
    pub routing: Option<String>,
    /// How high the sound panel may be where it stands, and how many rows of programs are above the first one that shows.
    pub mixer_room: f32,
    pub mixer_scroll: usize,
    /// Radios and notifications. None until Windows has answered.
    pub outside: Option<Report>,
    /// The keyboard languages of Windows, see `sys::keyboard_layouts`, and the one in use.
    pub layouts: Vec<(isize, String, String)>,
    pub layout: isize,
    pub page: Option<Page>,
    pub nearby: Nearby,
    /// The device or network that Windows is working with. Empty for none.
    pub connecting: String,
    /// The network that waits for its password, and what has been written.
    pub joining: Option<(Network, String)>,
    /// Symbol, text and action of each row.
    pub menu: Vec<(&'static str, String, Action)>,
    /// The ring of wallpapers that the menu shows instead, when it is open.
    pub ring: Option<Ring>,
    /// The same for the row of them.
    pub strip: Option<Strip>,
    pub ask: Option<Ask>,
    pub splash: Option<Splash>,
    /// What `Kind::Windows` shows, with the names of the windows.
    pub windows: Vec<(HWND, String)>,
    /// How wide the picture of each of them is. `PICTURE` for one that is not known.
    pub windows_wide: Vec<f32>,
    /// It is open, so the dock does not write the name of the program in the same place.
    pub glancing: bool,
    /// The window in the previews that the wheel has stopped at.
    pub marked: Option<HWND>,
    /// The panels that are open, measured like the dock. They lie above it.
    pub over_dock: Vec<Rect>,
    pub tap: Option<Tap>,
    pub switch: crate::switch::Shown,
    /// The programs in the dock as they were last, with their icons. None before the first time.
    stood: Option<Vec<(String, Option<ID2D1Bitmap>)>>,
    /// Those that are on their way in, and how much of their place they have.
    rooms: Vec<(String, Spring)>,
    ghosts: Vec<Ghost>,
    /// The app in the dock that is being pulled to another place.
    pub carried: Option<usize>,
    pub tab: usize,
    /// Selection moving between sections, and between two choices on the same page.
    pub prefs: mac_settings::Navigation,
    pub sidebar: Option<Spring>,
    pub selection: Option<(Setting, Setting, f32)>,
    /// What the user has changed in the settings since Glimt started, the latest last.
    pub undo: Vec<Back>,
    pub tweaks: [bool; TWEAKS.len()],
    pub lock_note: &'static str,
    /// There is an earlier lock screen picture to go back to.
    pub lock_back: bool,
    pub own_lock: bool,
    /// The texts that were copied last, newest first. Only here, never in the settings file.
    pub clips: Vec<shell::Clip>,
    /// Those that are pinned: first in the list, and only forgotten with the history itself.
    pub pinned_clips: Vec<String>,
    pub opens_text: bool,
    /// The dock lies on a bar of its own instead of on glass.
    pub starts: bool,
    /// Small pictures of the wallpapers, while the settings have been used.
    pub classics: Vec<Option<ID2D1Bitmap>>,
    pub scenes: Vec<ID2D1Bitmap>,
    /// The user's own pictures: the name, and how it looks if it can be read.
    pub pictures: Vec<(String, Option<ID2D1Bitmap>)>,
    /// The earlier wallpaper, while there is a way back to it.
    pub picture_before: Option<Option<ID2D1Bitmap>>,
    /// The one that Windows shows.
    pub picture_now: Option<usize>,
    /// See `Setting::Gallery`.
    pub gallery: usize,
    /// See `Setting::Kinds`.
    pub kinds: usize,
    /// The one of `wallpaper::COLOURS` that the wallpapers are chosen by, while the settings are open.
    pub colour: Option<usize>,
    /// What `wallpaper::hues` says about `scenes` and `stills`.
    pub scene_hues: Vec<[f32; wallpaper::COLOURS.len()]>,
    pub still_hues: Vec<[f32; wallpaper::COLOURS.len()]>,
    /// Small pictures of the stills, and the one that Windows shows.
    pub stills: Vec<ID2D1Bitmap>,
    pub still_now: Option<usize>,
    pub own_ready: bool,
    /// The saved desktop whose name is being written, and whether the first letter replaces all of it.
    pub naming: Option<(usize, bool)>,
    /// Which step of the welcome the settings show instead.
    pub guide: Option<usize>,
    /// The page about what is new shows instead: the style, the clock and the wallpaper, as `Setting::Wallpaper` has it, from when it opened.
    pub news: Option<(usize, usize, usize)>,
    /// The pictures on that page, read when it is first drawn.
    pub(crate) news_pictures: [std::cell::OnceCell<Option<ID2D1Bitmap>>; 2],
    /// The version of a newer Glimt, and whether it is being fetched.
    pub newer: Option<(String, bool)>,
    /// What the switch for live wallpapers turns on again.
    // shortcut: forgotten when Glimt ends, save it in the state when somebody misses it
    pub last_scene: usize,
    /// How many rows the page in the settings has been pulled up.
    pub row: usize,
    pub picture_note: String,
    /// Another wallpaper program is running.
    pub other_wallpaper: bool,
    /// The last window in use that belongs to a program in the dock.
    pub used: HWND,
    pub talk: Option<Talk>,
    /// A program that uses the microphone and is no call, and whether its name is still shown beside the dot.
    pub mic: Option<(String, bool)>,
    /// Every microphone is turned off, and whether there is one at all.
    pub mic_off: bool,
    pub has_mic: bool,
    /// Kept awake: until this second of `sys::seconds`, if it ends by itself, and that time as the clock shows it.
    pub awake: Option<(Option<u64>, String)>,
    pub work: Work,
    pub work_since: Option<Instant>,
    /// Shows for a moment that the work is done.
    pub work_done: Option<(&'static str, Instant)>,
    /// Steps of the dance of `Kind::Buddy`, one every `DANCE_STEP`.
    pub dance: u32,
    pub timer: Option<Timer>,
    /// The programs that take the most, while their widget is shown.
    pub hogs: Vec<shell::Hog>,
    /// How loud it has played lately, the newest last.
    pub wave: VecDeque<f32>,
    pub bin_full: bool,
    /// Pictures of the user's own for the icons at the ends of the macOS dock.
    pub own_icons: mac_icons::Own,
    /// A window reaches in under the dock.
    pub covered: bool,
    /// Small icons of the programs in the screen time and the top apps, by file.
    pub small_icons: HashMap<String, Option<ID2D1Bitmap>>,
    /// Icons asked for one at a time, by where they are, size and whether they have the look of the dock, see `cached_icon`.
    pub icon_cache: HashMap<(String, u32, bool), Icon>,
    /// Those of them that are on their way, also when the cache has been emptied since.
    icons_awaited: Vec<((String, u32, bool), Icon)>,
    /// The Discord watch is on, and is being turned on or off while Windows asks.
    pub watch_on: bool,
    pub watch_busy: bool,
    /// The programs that read Discord's login, strangers first.
    pub readers: Vec<Reader>,
    /// When the friend was clicked.
    pub poked: Option<Instant>,
    /// The friend of the dock is out of it: in the hand, in the air or lying where it fell.
    pub tossed: Option<Tossed>,
    /// Moves the dots.
    pub beat: usize,
    /// Claude and Codex.
    pub work_icons: [Icon; 2],
    /// Width of the closed island right now.
    pub pill: f32,
    /// 0 = closed island, 1 = fully open.
    pub open: f32,
    pub peek: Option<Peek>,
    /// The thing that was just connected or disconnected, for its drawing and its card.
    pub buds: Option<buds::Card>,
    /// The island is open all the way, with everything about the song.
    pub player: bool,
    /// 0 = as high as always, 1 = the whole player.
    pub grow: f32,
    /// Start is open, and what is typed goes there.
    pub searching: bool,
    pub start_lift: Spring,
    /// The program that is being started, by what opens it, and since when. See `Item::hop`.
    pub bounce: Option<(String, Instant)>,
    pub start_play: Spring,
    /// The panel beside the clock has the radio switches instead of the sound.
    pub control_open: bool,
    pub mac_edit: bool,
    pub mac_press: Option<(f32, f32, Spring)>,
    pub quick: bool,
    /// The brightness of the screen, if the computer may change it.
    pub bright: Option<f32>,
    /// The island shows the calendar, turned so many months from today.
    pub days: bool,
    pub turned: i32,
    pub tray: Vec<Small>,
    /// The mark where the next letter comes is lit.
    pub caret: bool,
    pub tools: toolbox::Tools,
    pub song: Option<Song>,
    /// Where in the song the pointer holds the bar, from 0 to 1.
    pub scrub: Option<f32>,
    /// How high the wave of the bar stands, from 0 when it is straight, and how far it has moved, in radians.
    pub swell: f32,
    pub ripple: f32,
    pub cover: Option<ID2D1Bitmap>,
    /// The colour that stands out most in the cover.
    pub cover_color: Option<Color>,
    /// The files on the shelf in the island, with pictures.
    pub shelf: Vec<Shelved>,
    /// The island shows the shelf.
    pub shelf_open: bool,
    /// Files are being held over the island.
    pub dropping: bool,
    /// Something covers the screen.
    pub game: bool,
    /// How busy the graphics card is, in percent.
    pub gpu: f32,
    pub focus: FocusTimer,
    pub cpu: f32,
    pub ram: f32,
    pub note: String,
    pub trail_bar: Option<usize>,
    /// How busy the processor and the memory have been, a pair for every second.
    pub loads: VecDeque<(f32, f32)>,
    pub disks: Vec<(char, f32, u64)>,
    /// The programs that have been in front the most.
    pub often: Vec<Found>,
    /// The files in each box on the desktop: the name, the path and the icon.
    pub boxes: [Vec<Found>; BOXES],
    /// Whether the desktop has been read, so that an empty box is one.
    pub desktop_read: bool,
    /// Icons of Start made ready for the graphics card once, by what they open.
    pub bitmaps: HashMap<String, ID2D1Bitmap>,
    pub photo: Option<ID2D1Bitmap>,
    /// The file it is.
    pub photo_of: String,
    /// The pointer, in the coordinates of the part it is over.
    pub pointer: Option<(Kind, f32, f32)>,
    /// The button that the keyboard has reached.
    pub keyboard: Option<(Kind, usize)>,
    looks: HashMap<String, (String, Color)>,
    pending_looks: Option<std::sync::mpsc::Receiver<Vec<(String, (String, Color))>>>,
}

/// Space around the glass for its shadow.
pub const SIDE: f32 = 24.0;
pub const TOP: f32 = 12.0;
const CARD: f32 = 200.0;
/// How many boxes there are on the desktop, how many files each shows, and how they are laid out.
pub const BOXES: usize = 4;
pub const BOXED: usize = 12;
const BOX_COLUMNS: usize = 4;
const BOX_ROW: f32 = 66.0;
const BOX_WIDTH: f32 = 300.0;
/// The frame with a photo, and how many disks there is room for.
const FRAME: (f32, f32) = (280.0, 168.0);
const DISKS: usize = 5;
/// Seconds in the graph, and programs among the most used.
pub const LOADS: usize = 60;
pub const OFTEN: usize = 8;
/// Every clock on the desktop. The first is no clock at all.
const CLOCK_SIZES: [(f32, f32); CLOCKS + 1] = [(600.0, 152.0), (600.0, 152.0), (230.0, 270.0), (420.0, 176.0), (430.0, 158.0), (230.0, 252.0), (230.0, 252.0), (250.0, 250.0), (380.0, 212.0), (640.0, 70.0), (460.0, 190.0), (520.0, 128.0), (340.0, 206.0), (720.0, 250.0), (420.0, 190.0), (420.0, 96.0), (560.0, 190.0), (250.0, 270.0), (220.0, 250.0), (520.0, 214.0), (250.0, 270.0), (600.0, 152.0)];
const CLOCK_NAMES: [&str; CLOCKS + 1] = ["Ingen", "Dag", "Staplad", "Smal", "Prickar", "Blomma", "Ring", "Klassisk", "Flipp", "Rad", "Neon", "Dagslinje", "Binär", "Jätte", "Segment", "Kapsel", "Kontur", "Visare", "Kalenderblad", "Affisch", "Julkrans", "Djup"];
/// The clock with a line that moves to what plays.
pub const SOUND_CLOCK: usize = 19;
/// Room above the dock for the name of the program under the pointer.
pub const DOCK_TOP: f32 = 38.0;
/// Between a dock that floats and the edge of the screen.
const AIR: f32 = 8.0;
/// The time and the date in a dock from edge to edge, while the island is hidden.
const TIME: f32 = 74.0;
pub const STEP: f32 = 40.0;
const ICON: f32 = 26.0;
/// Under the pointer.
const LIFTED: f32 = 33.0;
/// The same when the icons rise like in macOS.
const RISEN: f32 = 40.0;
const FIELD: f32 = 150.0;
/// The song in the dock, without its two buttons.
const SONG: f32 = 154.0;
/// What the load of the computer needs in the island.
const LOAD: f32 = 194.0;
/// The shelf beside the island.
const SHELF: f32 = 38.0;
const ROW: f32 = 44.0;
/// The most results that show at once in Start, the list of commands scrolls.
const ROWS: usize = 12;
const SEARCH: f32 = 720.0;
/// The pinned programs beside each other, and all the programs from A to Z.
pub const COLUMNS: usize = 7;
const LIST_COLUMNS: usize = 3;
/// How many lines of that list show at once, and their height.
const LINES: usize = 9;
const LINE_HIGH: f32 = 42.0;
const TILE: f32 = 82.0;
/// A heading that scrolls with the lines, and the letters at the side.
const HEAD: f32 = 26.0;
const INDEX: f32 = 22.0;
/// The rows of an open folder that show at once, the rest are scrolled to.
const FOLDER_ROWS: usize = 4;
pub const BIG: f32 = 40.0;
const NOTICE: f32 = 64.0;
// shortcut: the six newest notifications, the rest appear as those are cleared
const NOTICES: usize = 6;
const MENU: f32 = 236.0;
/// One slice for each kind of wallpaper, without All.
pub const RING: usize = wallpaper::KINDS.len() - 1;
const RING_SIZE: f32 = 500.0;

/// The ring of wallpapers on the desktop, like the weapon wheel of a game. Which wallpaper of its kind each slice shows.
pub struct Ring {
    pub shown: [usize; RING],
}

const STRIP: (f32, f32) = (920.0, 190.0);
/// The ways to change the wallpaper on the desktop. All but the first are a `Strip`.
pub const PICKERS: [&str; 5] = ["Hjul", "Bildrad", "Kortlek", "Glaskulor", "Tunnel"];
pub const DEPTH: usize = 4;

/// How much room a `Strip` needs when it is shown in this way.
fn stage(picker: usize) -> (f32, f32) {
    match picker {
        2 => (1060.0, 372.0),
        3 => (1060.0, 300.0),
        DEPTH => (720.0, 510.0),
        _ => STRIP,
    }
}

/// All the live wallpapers in a row that begins again when it ends. The desktop shows the one in the middle at once.
pub struct Strip {
    pub order: Vec<usize>,
    /// Where it was when it opened, and where it is going.
    pub began: i32,
    pub chosen: i32,
    pub at: Spring,
    /// When it was last turned.
    pub since: Instant,
    /// The wallpapers in balls of glass that have been seen.
    orbs: std::cell::RefCell<HashMap<usize, Option<ID2D1Bitmap>>>,
}

impl Strip {
    pub fn new(now: Option<usize>) -> Strip {
        let order = ring_order();
        let began = now.and_then(|scene| order.iter().position(|s| *s == scene)).unwrap_or(0) as i32;
        Strip { order, began, chosen: began, at: Spring::resting(began as f32), since: Instant::now(), orbs: Default::default() }
    }

    pub fn scene(&self, place: i32) -> usize {
        self.order[place.rem_euclid(self.order.len() as i32) as usize]
    }
}

fn ring_order() -> Vec<usize> {
    (0..RING).flat_map(ring_scenes).collect()
}

/// The live wallpapers of one slice.
pub fn ring_scenes(slice: usize) -> Vec<usize> {
    wallpaper::motifs(slice + 1).into_iter().filter_map(|m| if let Motif::Live(scene) = m { Some(scene) } else { None }).collect()
}

/// The slice in this direction from the middle: the first at the top, and on clockwise. None near the middle.
pub fn ring_slice(dx: f32, dy: f32) -> Option<usize> {
    if dx.hypot(dy) < 70.0 {
        return None;
    }
    let turn = (dx.atan2(-dy).to_degrees() + 360.0 + 180.0 / RING as f32) % 360.0;
    Some((turn / (360.0 / RING as f32)) as usize % RING)
}
fn lamp(g: &Gfx, x: f32, y: f32, radius: f32, color: Rgb) {
    g.glow(x, y, radius * 3.6, tone(color, 0.42));
    g.fill(rect(x - radius, y - radius, 2.0 * radius, 2.0 * radius), radius, tone(color, 1.0));
    g.fill(rect(x - radius * 0.5, y - radius * 0.6, radius * 0.7, radius * 0.7), radius * 0.35, white(0.75));
}

/// A cord with lamps along the side of `r` that looks at the screen. `edge` as in `State::edge`.
/// Counted from the middle, so that the lamps stay where they are while the dock grows. Nothing of it reaches outside `r`, where it would catch clicks.
fn string_of_lamps(g: &Gfx, r: Rect, radius: f32, edge: usize) {
    let (x, y) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
    let (x, y, turn, long) = match edge {
        0 => (x, r.top, 0.0, r.right - r.left),
        1 => (x, r.bottom, 180.0, r.right - r.left),
        2 => (r.right, y, 90.0, r.bottom - r.top),
        _ => (r.left, y, 270.0, r.bottom - r.top),
    };
    let bows = ((long / 2.0 - (radius * 0.5).max(6.0)) / BOW).max(0.0) as usize;
    g.tilted(turn, x, y, || g.lamps(x, y, bows));
}

const LINE: f32 = 36.0;
const ASK: f32 = 440.0;
const LONG_ASK: f32 = 660.0;
const SETTINGS: (f32, f32) = (900.0, 700.0);
/// The steps of the welcome.
pub const GUIDE: usize = 5;
/// The pages of the settings.
pub mod page {
    pub const READY: usize = 0;
    pub const COLOUR: usize = 1;
    pub const WALLPAPER: usize = 2;
    pub const SOUND: usize = 3;
    pub const DOCK: usize = 4;
    pub const LOOK: usize = 5;
    pub const ICONS: usize = 6;
    pub const ISLAND: usize = 7;
    pub const PARTS: usize = 8;
    pub const GENERAL: usize = 9;
    pub const WINDOWS: usize = 10;
    pub const CLOCK: usize = 11;
    /// Everything that moves.
    pub const MOTION: usize = 12;
    /// What most people never have to change.
    pub const ADVANCED: usize = 13;
    /// How another wallpaper is chosen on the desktop, and when it changes by itself.
    pub const CHANGE: usize = 14;
    /// Who reads Discord's login, see `watch`. It opens from ADVANCED.
    pub const DISCORD: usize = 15;
    /// What lies on the desktop, and the mouse there.
    pub const DESKTOP: usize = 16;
    pub const NOTICES: usize = 17;
    pub const SCREEN: usize = 18;
    pub const LOCK: usize = 19;
    #[cfg(test)]
    pub const COUNT: usize = 20;
}

/// A part of the settings as it stands in the list, in every layout.
struct Part {
    symbol: &'static str,
    /// Behind the symbol in the macOS layout.
    colour: u32,
    name: &'static str,
    /// There is some room above it in the macOS layout.
    gap: bool,
    /// The wallpapers and the themes show several kinds of things on one page, so the second number tells which.
    pages: &'static [(usize, usize, &'static str)],
}

const fn part(symbol: &'static str, colour: u32, name: &'static str, gap: bool, pages: &'static [(usize, usize, &'static str)]) -> Part {
    Part { symbol, colour, name, gap, pages }
}

const PARTS: [Part; 14] = [
    part("\u{E713}", 0x85878d, "Allmänt", true, &[(page::GENERAL, 0, "Allmänt")]),
    part("\u{E790}", 0x5c69db, "Utseende", false, &[(page::COLOUR, 0, "Utseende")]),
    part("\u{E7B5}", 0x875adf, "Teman", false, &[(page::READY, 0, "Färdiga teman"), (page::READY, 1, "Mina skrivbord")]),
    part("\u{E91B}", 0x098fe1, "Skrivbordsbild", false, &[(page::WALLPAPER, 0, "Bläddra"), (page::WALLPAPER, 1, "Egna bilder"), (page::WALLPAPER, 2, "Bilder från Windows"), (page::CHANGE, 0, "Byta bild")]),
    part("\u{E75B}", 0x448cea, "Docka", true, &[(page::DOCK, 0, "Storlek och plats"), (page::LOOK, 0, "Stil"), (page::ICONS, 0, "Ikoner")]),
    part("\u{E8A1}", 0x787981, "Ön", false, &[(page::ISLAND, 0, "Ön")]),
    part("\u{ECA5}", 0x398ef8, "Widgetar och skrivbord", false, &[(page::PARTS, 0, "Widgetar"), (page::CLOCK, 0, "Klocka"), (page::DESKTOP, 0, "Skrivbordet")]),
    part("\u{EA8F}", 0xfb404b, "Aviseringar", false, &[(page::NOTICES, 0, "Aviseringar")]),
    part("\u{E7C4}", 0x2fa86a, "Animationer", true, &[(page::MOTION, 0, "Animationer")]),
    part("\u{E767}", 0xf45767, "Ljud", false, &[(page::SOUND, 0, "Ljud")]),
    part("\u{E7F4}", 0x168afa, "Skärm och pekare", false, &[(page::SCREEN, 0, "Skärm och pekare")]),
    part("\u{E72E}", 0x4c505c, "Låsskärm", false, &[(page::LOCK, 0, "Låsskärm")]),
    part(PANES, 0x1f7fd4, "Windows", true, &[(page::WINDOWS, 0, "Windows")]),
    part("\u{E9E9}", 0x797b83, "Avancerat", false, &[(page::ADVANCED, 0, "Avancerat"), (page::DISCORD, 0, "Discord-vakt")]),
];

/// The other words that people look for a setting by, in all languages, by the name of its row.
const ALSO: [(&str, &str); 48] = [
    ("Det här är nytt", "what's new|news|changes|updated|nyheter|ändrat|neuigkeiten|änderungen|novedades|cambios"),
    ("Glas", "genomskinlig|frostat|glass|transparent|transparency|frosted|blur|see-through|durchsichtig|cristal|transparencia"),
    ("Färg", "accentfärg|accent color|farbe|acento"),
    ("Fler färger", "accentfärg|accent color|farbe|acento"),
    ("Mörkt i Utforskaren och Windows", "mörkt läge|ljust tema|dark mode|light theme|dunkel|dunkelmodus|oscuro|claro"),
    ("Hörn", "rundade|fyrkantiga|rounded|square|radius|ecken|esquinas"),
    ("Samma tema på alla fönster", "ram|titelrad|title bar|border|rahmen"),
    ("Panelernas storlek", "större|mindre|skala|zoom|text|ui|scale|scaling|bigger|smaller|größer|tamaño|escala"),
    ("Dockans storlek", "större|mindre|skala|ikonstorlek|icon size|bigger|smaller|scale|taskbar|aktivitetsfält|größer|tamaño|escala"),
    ("Sida av skärmen", "plats|position|flytta|left|right|top|bottom|move|side|taskbar|seite|lado"),
    ("Läge längs kanten", "plats|position|centrera|center|align|left|right|mitte|centro"),
    ("Syns också i helskärm", "spel|game|fullscreen|vollbild|juego"),
    ("Visa i dockan", "sökfält|papperskorg|musik|appar|search|trash|recycle bin|music|papierkorb|papelera"),
    ("Välj appar", "dölj|hide|show|apps|verstecken|ocultar"),
    ("Ikonernas utseende", "ikoner|3d|skugga|icon|style|shadow|symbole|iconos"),
    ("Bakom ikonerna", "rutor|cirkel|markering|tile|circle|highlight|background"),
    ("Ljusslinga", "jul|lampor|christmas lights|lamps|weihnachten|navidad"),
    ("Julpynt i december", "jul|tomte|snö|santa|snow|christmas|weihnachten|navidad"),
    ("Se fönstren i dockan", "förhandsvisning|miniatyr|preview|thumbnail|hover|vorschau|vista previa"),
    ("Animationer", "rörelser|effekter|motion|effects|reduce|bewegung|movimiento"),
    ("Animationernas fart", "hastighet|snabbare|långsam|speed|fast|slow|geschwindigkeit|velocidad"),
    ("Fönster till och från dockan", "minimera|genie|minimize|minimieren|minimizar|effect"),
    ("När du pekar på en ikon", "förstora|magnification|hover|zoom|bounce|vergrößern|ampliar"),
    ("När du klickar i dockan", "klick|effekt|click effect|tap|klicken|clic"),
    ("När dockan göms", "dölj|automatiskt|auto hide|ausblenden|ocultar"),
    ("När en app öppnas", "starta|start|launch|splash|öffnen|abrir"),
    ("Nattljus", "blått ljus|varm|ögon|night shift|blue light|warm|eyes|nachtmodus|luz nocturna"),
    ("Upplösning och ljusstyrka", "skärm|hz|resolution|brightness|display|monitor|bildschirm|pantalla|brillo"),
    ("Muspekare i Mac-stil", "markör|mus|cursor|mouse|pointer|zeiger|ratón"),
    ("Glimts mus på skrivbordet", "högerklick|markera|right click|select|desktop|rechtsklick"),
    ("Ikoner på skrivbordet", "filer|dölj|papperskorgen|desktop icons|files|hide|symbole|iconos"),
    ("Lås alla delars plats", "flytta|widget|lock|move|position|sperren|bloquear"),
    ("Byt av sig själv", "bildspel|automatiskt|slideshow|automatic|timer|rotate|diashow|automático"),
    ("Byta bakgrund på skrivbordet", "hjul|mittenklick|wheel|middle click|wallpaper"),
    ("Starta Glimt med datorn", "autostart|uppstart|startup|boot|login|inicio"),
    ("Windows-knappen öppnar Spotlight", "tangent|start key|keyboard shortcut|taste|tecla"),
    ("Windows-knappen öppnar Glimts Start", "tangent|start key|keyboard shortcut|taste|tecla"),
    ("Ta bort Glimt", "avinstallera|uninstall|remove|deinstallieren|desinstalar"),
    ("Avsluta Glimt", "stäng av|stoppa|quit|exit|close|beenden|salir"),
    ("Ljudutgång", "högtalare|hörlurar|speaker|headphones|output|volume|lautsprecher|altavoz"),
    ("Volym med mushjulet", "rulla|scroll wheel|volume|lautstärke|volumen"),
    ("Reklam i Spotify", "annonser|ads|mute|skip|werbung|anuncios"),
    ("Bara Glimts notiser", "aviseringar|rutor|toast|popup|banner|notifications|benachrichtigungen"),
    ("Ordna fönster automatiskt", "dela skärm|sida vid sida|tiling|snap|split|anordnen|mosaico"),
    ("Glimts Alt+Tab", "byt fönster|växla|switch windows|switcher|task view|wechseln|umschalten|cambiar"),
    ("Se fönstren bakom glaset", "genomskinlig|minne|transparent|blur|memory|speicher|memoria"),
    ("Urklippshistorik", "kopiera|klistra in|copy|paste|clipboard|kopieren|portapapeles"),
    ("Vakta Discords inloggning", "säkerhet|lösenord|token|security|password|sicherheit|seguridad"),
];

/// Drags over a line to one of many values, see `Action::Slide`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Slider {
    Dock,
    Panels,
    Volume,
    Long,
}

impl Slider {
    pub fn range(self) -> (usize, usize) {
        match self {
            Slider::Dock => crate::logic::DOCK_RANGE,
            Slider::Panels => crate::logic::PANEL_RANGE,
            Slider::Volume => (0, 10),
            Slider::Long => (0, 100),
        }
    }

    pub fn setting(self, value: usize) -> Setting {
        match self {
            Slider::Dock => Setting::Dock(value),
            Slider::Panels => Setting::Panels(value),
            Slider::Volume => Setting::Volume(value),
            Slider::Long => Setting::Long(value),
        }
    }

    pub fn value(self, state: &State) -> usize {
        match self {
            Slider::Dock => state.dock,
            Slider::Panels => state.panels,
            Slider::Volume => state.volume,
            Slider::Long => state.long,
        }
    }

    /// A size in percent, where 100 is the usual one.
    fn sized(self) -> bool {
        matches!(self, Slider::Dock | Slider::Panels)
    }

    /// The value at a part of the way from the left end. The usual size is easy to hit.
    pub fn at(self, part: f32) -> usize {
        let (low, high) = self.range();
        let value = low + (part.clamp(0.0, 1.0) * (high - low) as f32).round() as usize;
        if self.sized() && value.abs_diff(100) <= 2 { 100 } else { value }
    }
}

/// What a page or a part is called. The island is the menu bar in the macOS layout.
fn page_title(name: &'static str, mac: bool) -> &'static str {
    t(if mac && name == "Ön" { "Menyrad" } else { name })
}

/// What opens a page in one of those parts.
pub fn opens((page, which, _): (usize, usize, &str)) -> Setting {
    match page {
        page::READY => Setting::OwnReady(which),
        page::WALLPAPER => Setting::Gallery(which),
        _ => Setting::Tab(page),
    }
}

/// Every page there is.
pub fn all_pages() -> impl Iterator<Item = Setting> {
    PARTS.iter().flat_map(|part| part.pages).map(|page| opens(*page))
}

#[cfg(test)]
pub fn page_words() -> impl Iterator<Item = &'static str> {
    PARTS.iter().flat_map(|part| part.pages.iter().map(|p| p.2).chain([part.name])).chain(ALSO.iter().map(|a| a.0))
}

/// Takes one change in the settings back: these settings, and then the whole look as it was if more than that had changed.
pub struct Back {
    pub settings: Vec<Setting>,
    pub worn: Option<String>,
}

/// The ways an icon can move, by their number in `State::play`, and the order in the list, with nothing last.
/// What a click in the dock does, see `State::tap`. The ideas come from bottom bars that feel different only by how they answer a tap.
pub const TAP_NAMES: [&str; crate::logic::TAPS] = ["Inget", "Glas", "Neon", "Studs", "Våg", "Ljus", "Svävar"];
/// A light that follows the pointer over the dock and flares at a click.
pub const SPOT: usize = 5;

/// The loudspeaker in the dock, with more waves the louder it is.
pub fn speaker_symbol(volume: Option<u8>) -> &'static str {
    match volume {
        None | Some(0) => "\u{E74F}",
        Some(1..=33) => "\u{E993}",
        Some(34..=66) => "\u{E994}",
        Some(_) => "\u{E995}",
    }
}

/// How the icons in the dock can look, see `State::icon_look`.
pub const ICON_LOOKS: [&str; crate::logic::ICON_LOOKS] = ["Vanliga", "3D", "Glansiga", "Kalla", "Mjuka", "Med skugga"];
/// The lists on the page about icons.
pub const MENU_ICONS: usize = 1;
pub const MENU_TAP: usize = 2;
pub const MENU_PLAY: usize = 3;
/// And those on the pages about the island and about movement.
pub const MENU_UNFOLD: usize = 4;
pub const MENU_TUCK: usize = 5;
pub const MENU_ALT: usize = 6;
/// The animation that is none.
pub const NO_PLAY: usize = 4;
/// Seconds between the steps in the pictures of the looks of Alt+Tab.
const ALT_TURN: f32 = 0.73;

/// How far such a step has come: it takes a third of the time, and then they lie still.
pub fn alt_step(seconds: f32) -> f32 {
    ((seconds / ALT_TURN).fract() / 0.35).min(1.0)
}
pub const PLAY_NAMES: [&str; PLAYS] = ["Växer", "Studsar", "Gungar", "Mac", "Inget", "Pulserar", "Skakar", "Snurrar", "Gelé"];
const TUCK_NAMES: [&str; TUCKS] = ["Fälls ihop", "Våg", "Sugs in", "Hoppar", "Smulas", "Glider", "Tona"];

/// The names of `shell::UNFOLDS`.
const UNFOLD_NAMES: [&str; crate::shell::UNFOLDS.len()] = ["Vecklas ut", "Blir sidan", "Droppe", "Rullgardin", "Zooma", "Tona"];
/// How long the small pictures of movements in the settings take, in seconds, before they begin again.
pub const PREVIEW: f32 = 2.2;
pub const SMALL_DOCK: (f32, f32) = (230.0, 80.0);
const PLAY_ORDER: [usize; PLAYS] = [0, 1, 2, 3, 5, 6, 7, 8, NO_PLAY];
/// The height of that list.
const PICKER: f32 = 134.0;
/// The kinds of glass to choose between, with their names below.
const GLASS_CARD: f32 = 128.0;

/// How an icon of the dock lies: its size along the dock and away from it, how far it is lifted from its place and moved along the dock, and how far it is turned around a point this part of its height from the top.
#[derive(Debug, PartialEq)]
pub struct Pose {
    pub wide: f32,
    pub high: f32,
    pub away: f32,
    pub along: f32,
    pub turn: f32,
    pub pivot: f32,
}

/// The pose for the animation `play`, see `State::play`, when the pointer is `lift` near (above 1 it hops) and `swing` is how far it swings.
pub fn pose(play: usize, round: bool, lift: f32, swing: f32) -> Pose {
    let largest = if play == 3 { RISEN } else if play == 4 { ICON } else if round { 29.0 } else { LIFTED };
    let wide = ICON + (largest - ICON) * lift.clamp(0.0, 1.0);
    let away = if round { (ICON - wide) / 2.0 } else if play == 4 { 0.0 } else { 2.0 * lift } + 26.0 * (lift - 1.0).max(0.0);
    let pose = Pose { wide, high: wide, away, along: 0.0, turn: 0.0, pivot: 0.5 };
    match play {
        1 => Pose { away: away + 11.0 * swing.abs(), ..pose },
        2 => Pose { turn: swing * 16.0, pivot: 0.2, ..pose },
        5 => Pose { wide: wide + 9.0 * swing.abs(), high: wide + 9.0 * swing.abs(), away: away - 4.5 * swing.abs(), ..pose },
        6 => Pose { along: 7.0 * swing, ..pose },
        7 => Pose { turn: swing * 360.0, ..pose },
        8 => Pose { wide: wide + 10.0 * swing, high: wide - 10.0 * swing, ..pose },
        _ => pose,
    }
}

/// Whether `own` is only what starts `program`: that of Discord, whose program lies in a folder for each version, or a launcher beside it.
fn starts_other(own: &str, program: &str) -> bool {
    let (own, program) = (own.to_lowercase(), program.to_lowercase());
    let (Some((folder, file)), Some((other, name))) = (own.rsplit_once('\\'), program.rsplit_once('\\')) else { return false };
    if file == "update.exe" || file == name {
        return other.strip_prefix(folder).is_some_and(|rest| rest.starts_with(r"\app-") && !rest[1..].contains('\\'));
    }
    folder == other && ["-launcher.exe", "_launcher.exe"].iter().any(|end| file.strip_suffix(end).is_some_and(|stem| name.strip_suffix(".exe") == Some(stem)))
}

/// Whether a window of `program` belongs to the item for `own`. An app from the Store is started by its name in Windows, and runs from its folder in WindowsApps, whose name begins with the same.
pub fn same_program(own: &str, program: &str) -> bool {
    if own.eq_ignore_ascii_case(program) || starts_other(own, program) {
        return true;
    }
    let Some(family) = own.strip_prefix(r"shell:AppsFolder\").and_then(|id| id.split_once('!')).map(|f| f.0.to_lowercase()) else { return false };
    let Some((name, publisher)) = family.rsplit_once('_') else { return false };
    let program = program.to_lowercase();
    program.contains(&format!(r"\windowsapps\{name}_")) && program.contains(&format!("__{publisher}\\"))
}

/// How far an icon that is pointed at reaches out of the dock.
pub fn rises(play: usize) -> f32 {
    let pose = pose(play, false, 1.0, 0.0);
    (pose.high + pose.away - ICON - 5.0).max(0.0) // there is that much room for it in the dock
}

/// Starts the swing of an icon that the pointer has just come to.
pub fn kick(play: usize, swing: &mut Spring) {
    match play {
        7 => *swing = Spring::resting(1.0), // turns once, back to where it was
        1 | 2 | 5 | 6 | 8 => swing.speed = 14.0,
        _ => {}
    }
}

/// How the swing settles: a turn once and calmly, the others for a while.
pub fn swing_feel(play: usize) -> Feel {
    if play == 7 { SOFT } else { LOOSE }
}

/// Columns of small icons, and room for each.
const TRAY: usize = 5;
const SMALL: f32 = 40.0;
/// The size that the programs make these icons for, as in the taskbar of Windows.
pub const TRAY_ICON: f32 = 16.0;
/// Room beside a standing dock for the name of what the pointer is at.
pub const NAME: f32 = 220.0;
const SETTING: f32 = 52.0;
const GAP: f32 = 5.0;
/// The widgets as the settings show them, with their symbols.
const GROUPS: [(&str, &[(Kind, &str)]); 4] = [
    ("Tid", &[(Kind::Month, "\u{E787}"), (Kind::World, "\u{E774}"), (Kind::Countdown, "\u{E916}"), (Kind::Focus, "\u{E823}"), (Kind::Year, "\u{E163}"), (Kind::Moon, "\u{E708}")]),
    ("Datorn", &[(Kind::Computer, "\u{E7F4}"), (Kind::Graph, "\u{E9D9}"), (Kind::Disks, "\u{EDA2}"), (Kind::Hogs, "\u{EC4A}"), (Kind::Screen, "\u{E917}"), (Kind::Trail, "\u{E81C}")]),
    ("Annat", &[(Kind::Music, "\u{E8D6}"), (Kind::Wave, "\u{F61F}"), (Kind::Frame, "\u{E91B}"), (Kind::Note, "\u{E70B}"), (Kind::Often, "\u{E734}"), (Kind::Buddy, "\u{E99A}"), (Kind::Hills, "\u{E9D2}")]),
    ("Skrivbordets filer", &[(Kind::Box(0), "\u{E71D}"), (Kind::Box(1), "\u{E8B7}"), (Kind::Box(2), "\u{E8A5}"), (Kind::Box(3), "\u{EB9F}")]),
];
const BUDDY: (f32, f32) = (280.0, 220.0);
pub const DANCE_STEP: u32 = 60;
/// How large the friend is in the dock, against the widget on the desktop.
pub const PERCH: f32 = 3.0 / 14.0;
/// The height at the top of the widget where only the words are, which the friend in the dock does without.
const STAGE: f32 = 30.0;
/// Where its feet stand in the dock, under the middle of the glass.
const FEET: f32 = 11.0;
/// Pixels as in an old game: a crab for Claude, and for Codex a cloud with a prompt for a mouth.
const CRAB: [&str; 7] = ["..#######..", "..#e###e#..", "###########", ".#########.", "..#######..", "..#.#.#.#..", "..#.#.#.#.."];
const CLOUD: [&str; 10] = ["....###.###....", "..###########..", ".#############.", ".###e#####e###.", "###############", "####k##########", "#####k#mmm#####", "####k##########", "...##.....##...", "...##.....##..."];
/// Small, normal and large.
/// By the number that is saved. The first three were there before, so the two new ones come after them.
pub const WIDGET_SIZES: [f32; 5] = [0.8, 1.0, 1.25, 1.5, 0.65];
/// The saved numbers from the smallest size to the largest.
pub const SIZE_LADDER: [usize; 5] = [4, 0, 1, 2, 3];
/// How a widget's card looks, by the number that is saved.
pub const WIDGET_LOOKS: [&str; 4] = ["Stilens", "Glas", "Mörk", "Utan ruta"];
pub const SIZE_NAMES: [&str; 5] = ["Liten", "Normal", "Stor", "Störst", "Minst"];
/// Seconds that a click wakes the friend.
pub const POKE: f32 = 1.2;

/// How the friend that is out of the dock is drawn.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tossed {
    /// Upside down, as it is every other moment while it tumbles.
    pub over: bool,
    /// On its back after a hard fall.
    pub dizzy: bool,
}
/// How many of the user's own pictures there are beside and below each other in the settings.
const PICTURES_WIDE: usize = 6;
const PICTURE_ROWS: usize = 8;
/// The dock styles beside each other in the settings, one row for each kind.
const LOOKS_WIDE: usize = 4;
pub const SPLASH: f32 = 150.0;
pub const TINTS: [f32; 3] = [0.72, 1.0, 1.28];
const CLEAN: f32 = 760.0;
const MIXER: f32 = 360.0;
const CHANNEL: f32 = 52.0;
/// How many places for sound that fit, and how high each is.
const SPEAKERS: usize = 5;
const SPEAKER: f32 = 36.0;
const NEAR: f32 = 48.0;
// shortcut: the connected, remembered and strongest ones, add scrolling if someone needs the rest
const NEARBY: usize = 6;
// shortcut: the first eight programs with sound, add scrolling if more play at once
const CHANNELS: usize = 9;
/// As many as fit on a small screen.
// shortcut: two columns show 24 apps and the rest appear as those are removed, add scrolling if someone has more
const CLEAN_ROWS: usize = 10;
/// Width of the clock and of the open island with a song or a notification.
/// What a call takes of the closed island, before and after the clock.
const TALK: (f32, f32) = (72.0, 32.0);
const TALKING: u32 = 0x30d158;
const MUTED: u32 = 0xff6b5e;
/// The orange of the dot that phones show for a microphone in use.
const MIC: u32 = 0xff9f0a;
const ISLAND: (f32, f32) = (96.0, 460.0);
const PLAYER: f32 = 158.0;
/// How far the island grows around a notification, of the way to the player.
pub const TOLD: f32 = 0.5;
const BAR: f32 = 4.0;

/// In capitals so that `capitalised` can write them the way they are needed.
const WEEKDAYS: [&str; 7] = ["SÖNDAG", "MÅNDAG", "TISDAG", "ONSDAG", "TORSDAG", "FREDAG", "LÖRDAG"];
const MONTHS: [&str; 12] = ["JANUARI", "FEBRUARI", "MARS", "APRIL", "MAJ", "JUNI", "JULI", "AUGUSTI", "SEPTEMBER", "OKTOBER", "NOVEMBER", "DECEMBER"];

impl App {
    pub fn new(state: State, now: SYSTEMTIME) -> Self {
        let length = Duration::from_secs(25 * 60);
        App {
            tools: toolbox::Tools::new(state.tool_tab),
            state,
            now,
            items: vec![],
            icon_loader: None,
            late: std::sync::mpsc::channel(),
            front: HWND::default(),
            last: HWND::default(),
            status: Status::default(),
            room: 1600.0,
            search: Search::default(),
            clean: Clean::default(),
            mixer: vec![],
            speakers: vec![],
            routes: None,
            routing: None,
            mixer_room: f32::MAX,
            mixer_scroll: 0,
            outside: None,
            layouts: vec![],
            layout: 0,
            page: None,
            nearby: Default::default(),
            connecting: String::new(),
            joining: None,
            menu: vec![], ring: None, strip: None,
            ask: None,
            splash: None,
            windows: vec![], windows_wide: vec![],
            glancing: false,
            marked: None,
            over_dock: vec![],
            tap: None,
            stood: None,
            rooms: vec![],
            ghosts: vec![],
            carried: None,
            tab: page::DOCK,
            desktop_size: (1440.0, 900.0),
            mac_boot: None,
            prefs: Default::default(),
            sidebar: None,
            selection: None,
            undo: vec![],
            tweaks: Default::default(),
            lock_note: "",
            lock_back: false,
            own_lock: false,
            clips: vec![],
            pinned_clips: vec![],
            opens_text: false,
            starts: false,
            classics: vec![],
            scenes: vec![],
            pictures: vec![],
            picture_before: None,
            picture_now: None,
            gallery: 0,
            kinds: 0,
            colour: None,
            scene_hues: vec![],
            still_hues: vec![],
            stills: vec![],
            still_now: None,
            own_ready: false,
            naming: None,
            guide: None,
            news: None,
            news_pictures: Default::default(),
            newer: None,
            last_scene: 1,
            row: 0,
            list_open: 0,
            small_dock: None,
            preview: (Spring::default(), Spring::default(), 0.0),
            adjusting: false,
            finding: String::new(),
            seen_rows: Default::default(),
            sought: String::new(),
            pulling: None,
            picture_note: String::new(),
            other_wallpaper: false,
            used: HWND::default(),
            talk: None,
            mic: None,
            mic_off: false,
            has_mic: false,
            awake: None,
            work: Work::default(),
            dance: 0,
            timer: None,
            hogs: vec![],
            wave: VecDeque::new(),
            bin_full: false,
            own_icons: Default::default(),
            covered: false,
            small_icons: HashMap::new(),
            icon_cache: HashMap::new(),
            icons_awaited: vec![],
            watch_on: false,
            watch_busy: false,
            readers: vec![],
            poked: None,
            tossed: None,
            work_since: None,
            work_done: None,
            beat: 0,
            work_icons: [None.into(), None.into()],
            pill: ISLAND.0,
            open: 0.0,
            peek: None,
            buds: None,
            player: false,
            grow: 0.0,
            searching: false,
            start_lift: Spring::default(),
            bounce: None,
            start_play: Spring::default(),
            control_open: false,
            mac_edit: false,
            mac_press: None,
            quick: false,
            bright: None,
            days: false,
            turned: 0,
            tray: vec![],
            caret: true,
            song: None,
            scrub: None,
            swell: 0.0,
            ripple: 0.0,
            cover: None,
            cover_color: None,
            shelf: vec![],
            shelf_open: false,
            dropping: false,
            game: false,
            gpu: 0.0,
            focus: FocusTimer { length, left: length, end: None },
            cpu: 0.0,
            ram: 0.0,
            note: String::new(),
            trail_bar: None,
            loads: VecDeque::new(),
            disks: vec![],
            often: vec![],
            boxes: Default::default(),
            desktop_read: false,
            bitmaps: HashMap::new(),
            photo: None,
            photo_of: String::new(),
            switch: Default::default(),
            pointer: None,
            keyboard: None,
            looks: HashMap::new(),
            pending_looks: None,
        }
    }

    /// The icon the dock shows, in the look of `State::icon_look`.
    pub fn dock_icon(&self, g: &Gfx, path: &str, size: f32) -> Option<ID2D1Bitmap> {
        let picture = Self::icon_picture(g, path, size, self.state.icons.get(path), &Default::default())?;
        self.dock_bitmap(g, &picture)
    }

    fn dock_bitmap(&self, g: &Gfx, picture: &Picture) -> Option<ID2D1Bitmap> {
        // In the glass dock every icon fills its place as much as the others do.
        let fitted = self.state.liquid().then(|| g.fitted(Picture { pixels: picture.pixels.clone(), ..*picture }));
        let picture = fitted.as_ref().unwrap_or(picture);
        let styled = if self.state.icon_look > 0 { g.styled(picture, self.state.icon_look).ok() } else { None };
        g.bitmap(styled.as_ref().unwrap_or(picture)).ok()
    }

    /// Windows takes its time with an icon, and the same ones are asked for again for every notification, call and program that starts.
    pub fn cached_icon(&mut self, g: &Gfx, path: &str, size: f32, dock: bool) -> Icon {
        // A Store app has another icon once its name is known.
        let key = (sys::icon_source(path), size as u32, dock);
        if let Some(known) = self.icon_cache.get(&key) {
            return known.clone();
        }
        if self.icon_cache.len() >= 200 {
            self.icon_cache.clear();
        }
        let (icon, source, path, own) = (Icon::default(), key.0.clone(), path.to_string(), self.state.icons.get(path).cloned());
        self.icon_cache.insert(key.clone(), icon.clone());
        self.icons_awaited.push((key, icon.clone()));
        self.later(g, Late::Cached(size as u32, dock), move |g| (source, Self::icon_picture(g, &path, size, own.as_ref(), &Default::default())));
        if self.icon_loader.is_none() {
            self.take_late(g); // it has come already
        }
        icon
    }

    pub fn icon(&self, g: &Gfx, path: &str, size: f32) -> Option<ID2D1Bitmap> {
        g.bitmap(&Self::icon_picture(g, path, size, self.state.icons.get(path), &Default::default())?).ok()
    }

    /// Lets the thread of the icons make a picture: one file can take Windows half a second, and a busy disk longer. `make` also gives back which file it is.
    /// Icons go before the small pictures of files there. `take_late` puts it in its place.
    pub fn later(&self, g: &Gfx, place: Late, make: impl FnOnce(&Gfx) -> (String, Option<Picture>) + Send + 'static) {
        let send = self.late.0.clone();
        let job: LoadIcon = Box::new(move |g| {
            let (file, picture) = make(g);
            _ = send.send((place, file, picture));
        });
        match &self.icon_loader {
            Some(loader) => _ = loader.send((!matches!(place, Late::Cached(..)), job)),
            None => job(g),
        }
    }

    /// As `icon`, but see `later`.
    pub fn late_icon(&self, g: &Gfx, place: Late, path: &str, size: f32) {
        let (path, own) = (path.to_string(), self.state.icons.get(path).cloned());
        self.later(g, place, move |g| {
            let picture = Self::icon_picture(g, &path, size, own.as_ref(), &Default::default());
            (path, picture)
        });
    }

    /// Puts the pictures that have come in their places. Returns the parts that look different.
    pub fn take_late(&mut self, g: &Gfx) -> Vec<Kind> {
        let (mut changed, mut again) = (vec![], vec![]);
        while let Ok((place, file, picture)) = self.late.1.try_recv() {
            if let Late::Cached(size, dock) = place {
                let picture = picture.and_then(|p| if dock { self.dock_bitmap(g, &p) } else { g.bitmap(&p).ok() });
                let key = (file, size, dock);
                self.icons_awaited.retain(|(about, icon)| {
                    let this = *about == key;
                    if this {
                        _ = icon.0.set(picture.clone());
                    }
                    !this
                });
                if picture.is_none() {
                    self.icon_cache.remove(&key); // looked for again the next time
                }
                changed.extend([Kind::Island, Kind::Buddy, Kind::Splash, Kind::Mixer]);
                continue;
            }
            let made = picture.as_ref().map(|p| g.bitmap(p));
            if matches!((place, &made), (Late::Small | Late::Boxed | Late::Shelf, Some(Err(_)))) {
                again.push((place, file, picture)); // no memory for it just now, and these are asked for only once
                continue;
            }
            let Some(picture) = made.and_then(Result::ok) else {
                // The symbol stays where it is. Only a frame loses the picture that has gone.
                if matches!(place, Late::Photo) && file != self.photo_of {
                    (self.photo_of, self.photo) = (file, None);
                    changed.push(Kind::Frame);
                }
                continue;
            };
            match place {
                Late::Photo => {
                    (self.photo_of, self.photo) = (file, Some(picture));
                    changed.push(Kind::Frame);
                }
                Late::Boxed => for (b, files) in self.boxes.iter_mut().enumerate() {
                    if let Some(found) = files.iter_mut().find(|f| f.target == file) {
                        found.icon = Some(picture.clone());
                        changed.push(Kind::Box(b));
                    }
                },
                Late::Shelf => if let Some(found) = self.shelf.iter_mut().find(|f| f.path == file) {
                    found.picture = Some(picture);
                    changed.push(Kind::Island);
                },
                Late::Often => if let Some(found) = self.often.iter_mut().find(|f| f.target == file) {
                    found.icon = Some(picture);
                    changed.push(Kind::Often);
                },
                Late::Small => {
                    self.small_icons.insert(file, Some(picture));
                    changed.extend([Kind::Hogs, Kind::Screen]);
                }
                Late::Cached(..) => {}
            }
        }
        again.into_iter().for_each(|late| _ = self.late.0.send(late));
        changed
    }

    fn icon_picture(g: &Gfx, path: &str, size: f32, own: Option<&String>, source: &std::cell::OnceCell<Option<Picture>>) -> Option<Picture> {
        if let Some(own) = own.filter(|own| std::path::Path::new(own).exists()) {
            let picture = [".png", ".jpg", ".jpeg", ".bmp", ".gif", ".webp"].iter().any(|end| own.to_lowercase().ends_with(end));
            let loaded = if picture { g.picture_from_file(own, size as u32, size as u32) } else { sys::icon(own, size as i32) };
            if let Ok(picture) = loaded {
                return Some(picture);
            }
        }
        // The large picture made smaller is sharper than what the shell makes of an odd size such as 31.
        source.get_or_init(|| sys::icon(path, 256).ok()).as_ref()
            .and_then(|p| g.resized(p, size as u32, size as u32).ok()).or_else(|| sys::icon(path, 48).ok())
    }

    /// Moves the icon that bounces. False once it lies still again.
    pub fn bounce_on(&mut self) -> bool {
        const HOP: f32 = 0.64;
        const HIGH: f32 = 25.0;
        let Some((launch, since)) = &self.bounce else { return false };
        let seconds = since.elapsed().as_secs_f32();
        let Some(item) = self.items.iter_mut().find(|i| i.launch == *launch) else {
            self.bounce = None;
            return true;
        };
        let part = (seconds / HOP).fract();
        // It never stops in the air: the hop that it is in when the window comes is the last one. After a while it gives up.
        let landed = item.hop > 0.0 && (part * 2.0 - 1.0).abs() > 0.93 || seconds > 12.0;
        if (!item.windows.is_empty() || seconds > 10.0) && landed {
            item.hop = 0.0;
            self.bounce = None;
        } else {
            item.hop = HIGH * 4.0 * part * (1.0 - part);
        }
        true
    }

    /// Puts the pinned programs in the dock. The running ones are added by `set_windows`.
    /// Gives back those that were there. `keep_icons` shows their icons until the new ones have come.
    pub fn load_pins(&mut self, g: &Gfx, scale: f32) -> Vec<Item> {
        let before = std::mem::take(&mut self.items);
        for pin in self.state.pins.iter_mut().flatten() {
            *pin = sys::newest(pin).unwrap_or(std::mem::take(pin));
        }
        let pins = self.state.pins.clone().unwrap_or_else(sys::pinned_apps);
        // The first time there is nothing to show while they are fetched.
        self.items = pins.into_iter().map(|path| {
            let known = before.iter().find(|old| old.launch == path).map(|old| old.program.clone());
            self.item(g, scale, path, true, known, !before.is_empty())
        }).collect();
        before
    }

    fn item(&self, g: &Gfx, scale: f32, launch: String, pinned: bool, known: Option<String>, later: bool) -> Item {
        let shortcut = launch.to_lowercase().ends_with(".lnk");
        // The shortcut to File Explorer points to a place instead of a program.
        let program = if let Some(known) = known { known } else if let Some(target) = sys::start_target(&launch) { target } else if shortcut { shell::shortcut_target(&launch).filter(|t| t.contains(':') && !t.starts_with(':')).unwrap_or_else(|| crate::trust::windows_folder() + r"\explorer.exe") } else { crate::trust::start_file(&launch).unwrap_or_else(|| launch.clone()) };
        let size = |n: f32| (n * scale).round();
        let (small, large) = (size(ICON), size(if matches!(self.state.play, 3 | 5 | 8) { RISEN } else { LIFTED }));
        let name = std::path::Path::new(&launch).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let mut item = Item { pending: None, icon: None, big: None, launch, program, name, pinned, windows: vec![], lift: Spring::default(), play: Spring::default(), hop: 0.0 };
        if later && let Some(loader) = &self.icon_loader {
            let (path, name) = (item.launch.clone(), shortcut.then(|| item.name.clone()));
            let own = self.state.icons.get(&path).cloned();
            let (send, receive) = std::sync::mpsc::channel();
            if loader.send((false, Box::new(move |g| {
                let source = std::cell::OnceCell::new();
                let picture = |size| Self::icon_picture(g, &path, size, own.as_ref(), &source);
                _ = send.send((name.unwrap_or_else(|| sys::display_name(&path)), picture(small), picture(large)));
            }))).is_ok() {
                item.pending = Some(receive);
                return item;
            }
        }
        if !shortcut {
            item.name = sys::display_name(&item.launch);
        }
        item.icon = self.dock_icon(g, &item.launch, small);
        item.big = self.dock_icon(g, &item.launch, large);
        item
    }

    /// Those that wait for their icon show the one they had, so that nothing blinks when the dock is made again.
    pub fn keep_icons(&mut self, before: Vec<Item>) {
        for item in self.items.iter_mut().filter(|i| i.pending.is_some()) {
            if let Some(old) = before.iter().find(|old| old.launch == item.launch) {
                (item.name, item.icon, item.big) = (old.name.clone(), old.icon.clone(), old.big.clone());
            }
        }
    }

    /// Puts in the icons that have come. One that there is no memory for just now is tried again the next time. Returns true if any has come.
    pub fn finish_icons(&mut self, g: &Gfx) -> bool {
        let mut changed = false;
        for i in 0..self.items.len() {
            if let Some(reply) = &self.items[i].pending && let Ok((name, small, large)) = reply.try_recv() {
                self.items[i].name.clone_from(&name);
                // When Windows had none to give, the one it had is better than an empty sheet.
                let [icon, big] = [&small, &large].map(|picture| picture.as_ref().map(|p| self.dock_bitmap(g, p)));
                let refused = matches!(icon, Some(None)) || matches!(big, Some(None));
                if let Some(Some(icon)) = icon {
                    self.items[i].icon = Some(icon);
                }
                if let Some(Some(big)) = big {
                    self.items[i].big = Some(big);
                }
                self.items[i].pending = refused.then(|| {
                    let (send, reply) = std::sync::mpsc::channel();
                    _ = send.send((name, small, large));
                    reply
                });
                changed |= !refused;
            }
        }
        changed
    }

    /// A window of the program that Windows calls `target`, if it has one.
    pub fn open_window(&self, target: &str) -> Option<HWND> {
        let name = target.strip_prefix(r"shell:AppsFolder\");
        let open = || self.items.iter().filter(|i| !i.windows.is_empty());
        // The program itself before one that only has its name in the target.
        let item = open().find(|i| i.launch == target || same_program(target, &i.program)).or_else(|| open().find(|i| name.is_some_and(|name| crate::media::plays(name, &i.program))))?;
        item.windows.first().copied()
    }

    /// Returns true if the dock looks different.
    pub fn set_windows(&mut self, g: &Gfx, scale: f32, windows: &[(HWND, String)], front: HWND) -> bool {
        let mut changed = std::mem::replace(&mut self.front, front) != front;
        for (_, program) in windows {
            if !self.items.iter().any(|i| same_program(&i.program, program)) {
                let item = self.item(g, scale, program.clone(), false, None, true);
                self.items.push(item);
            }
        }
        for item in &mut self.items {
            let open: Vec<HWND> = windows.iter().filter(|(_, p)| same_program(&item.program, p)).map(|w| w.0).collect();
            changed |= open.len() != item.windows.len();
            item.windows = open;
        }
        self.items.retain(|i| i.pinned || !i.windows.is_empty());
        if self.items.iter().any(|i| i.windows.contains(&front)) {
            self.used = front;
        }
        changed
    }

    /// How many programs fit between the search field and the status symbols.
    // shortcut: programs that do not fit are left out, add an overflow list if docks get that full
    fn shown_items(&self) -> Vec<usize> {
        if self.state.no_apps {
            return vec![];
        }
        let others = self.fixed_width();
        (0..self.items.len()).filter(|&i| !self.items[i].hidden(&self.state.away)
            && !(self.state.mac() && mac::explorer(&self.items[i]))).take(((self.room - others) / STEP).max(1.0) as usize).collect()
    }

    /// Notices which programs have come to the dock or left it since the last time, so that they grow or go up in a puff.
    /// Returns true if any has.
    pub fn follow_row(&mut self, animated: bool) -> bool {
        let now: Vec<(String, Option<ID2D1Bitmap>)> = self.shown_items().into_iter().map(|i| (self.items[i].program.clone(), self.items[i].big.clone())).collect();
        if !animated {
            (self.rooms, self.ghosts) = (vec![], vec![]);
        }
        let Some(before) = self.stood.replace(now) else { return false };
        let now = self.stood.as_ref().unwrap();
        let has = |row: &[(String, Option<ID2D1Bitmap>)], program: &str| row.iter().any(|p| p.0 == program);
        if before.iter().all(|p| has(now, &p.0)) && now.iter().all(|p| has(&before, &p.0)) {
            return before.len() != now.len();
        }
        if !animated {
            return true;
        }
        for (program, _) in now.iter().filter(|p| !has(&before, &p.0)) {
            // One that comes back before it has gone takes the place it has left.
            let ghost = self.ghosts.iter().position(|ghost| ghost.program == *program).map(|i| self.ghosts.remove(i));
            self.rooms.push((program.clone(), ghost.map_or(Spring::default(), |ghost| ghost.room)));
        }
        let place = |program: &str| now.iter().position(|p| p.0 == program).map(|i| i + 1);
        for ghost in &mut self.ghosts {
            ghost.after = before[..ghost.after.min(before.len())].iter().rev().find_map(|p| place(&p.0)).unwrap_or(0);
        }
        let mut after = 0;
        for (program, icon) in before {
            if let Some(place) = place(&program) {
                after = place;
                continue;
            }
            let room = self.rooms.iter().position(|r| r.0 == program).map_or(Spring::resting(1.0), |i| self.rooms.remove(i).1);
            self.ghosts.push(Ghost { program, icon, after, t: 0.0, room });
        }
        true
    }

    /// Lets the row in the dock close or open by `time` seconds. True while it moves.
    pub fn move_row(&mut self, time: f32) -> bool {
        if !self.row_moves() {
            return false;
        }
        self.rooms.retain_mut(|(_, room)| room.step(1.0, crate::logic::SOFT, time));
        self.ghosts.retain_mut(|ghost| {
            ghost.t = (ghost.t + time / 0.45).min(1.0);
            // The others wait until the puff is seen.
            let closing = ghost.t > 0.3 && ghost.room.step(0.0, crate::logic::SOFT, time);
            closing || ghost.t < 1.0
        });
        true
    }

    pub fn row_moves(&self) -> bool {
        !self.rooms.is_empty() || !self.ghosts.is_empty()
    }

    /// How much of a place a program in the dock has: 1, or less on its way in.
    fn room_of(&self, program: &str) -> f32 {
        self.rooms.iter().find(|r| r.0 == program).map_or(1.0, |r| r.1.at.max(0.0))
    }

    /// The length of all the programs in the dock.
    fn row_width(&self) -> f32 {
        let here: f32 = self.shown_items().into_iter().map(|i| self.room_of(&self.items[i].program)).sum();
        (here + self.ghosts.iter().map(|ghost| ghost.room.at.max(0.0)).sum::<f32>()) * STEP
    }

    pub fn find(&mut self, g: &Gfx, programs: &[Program]) {
        let query = self.search.query.trim().to_string();
        let fitted = self.state.mac();
        let cache = &mut self.bitmaps;
        let mut found = |p: &Program| {
            let icon = cache.get(&p.target).cloned().or_else(|| {
                let icon = p.icon.as_ref()?;
                let bitmap = if fitted { g.bitmap(&g.fitted(Picture { pixels: icon.pixels.clone(), ..*icon })) } else { g.bitmap(icon) }.ok()?;
                cache.insert(p.target.clone(), bitmap.clone());
                Some(bitmap)
            });
            Found { name: p.name.clone(), target: p.target.clone(), icon, symbol: "\u{E7C3}" }
        };
        let state = &self.state;
        let search = &mut self.search;
        search.chosen = 0;
        search.folders.clear();
        if query.is_empty() && search.spotlight {
            search.results.clear();
            search.lines.clear();
            search.pins = 0;
            search.scroll = 0;
            return;
        }
        if query.is_empty() {
            if search.lines.is_empty() {
                search.scroll = 0; // it was the results that had been scrolled
            }
            let mac = self.state.mac();
            search.results = self.items.iter().filter(|i| i.pinned && !(mac && mac::explorer(i))).take(if mac { COLUMNS } else { 2 * COLUMNS }).map(|i| Found { name: i.name.clone(), target: i.launch.clone(), icon: i.big.clone(), symbol: "\u{E7C3}" }).collect();
            search.pins = search.results.len();
            // From A to Z, and every letter begins on a line of its own.
            let mut order: Vec<((u32, char), &Program)> = programs.iter().filter(|p| !p.tool).map(|p| (letter_of(&p.name), p)).collect();
            order.sort_by_key(|o| o.0.0); // they come in order by name already
            search.lines.clear();
            // The tools have no place in a list with folders, only in those, and among the results they come after the whole list.
            let tools: Vec<&Program> = programs.iter().filter(|p| p.tool).collect();
            let folders = if state.shelved() { shelves(state, &order.iter().map(|o| o.1).chain(tools.iter().copied()).collect::<Vec<_>>()) } else { vec![] };
            if folders.is_empty() && !mac {
                // Without their folder the tools of Windows are in the list like all the others, but no manuals and nothing that removes a program.
                order = programs.iter().filter(|p| !p.tool || p.folder == Some(Folder::Windows)).map(|p| (letter_of(&p.name), p)).collect();
                order.sort_by_key(|o| o.0.0);
            }
            let line = |letter, first, count, high| Line { letter, first, count, high, head: None };
            let head = |title, hint| Line { letter: None, first: 0, count: 0, high: HEAD, head: Some((title, hint)) };
            if !folders.is_empty() {
                search.lines.push(head(t("Mappar"), t("Dra en app till en mapp. Högerklicka för mer")));
                // Eight, which is every built-in one, stand in one row: a second one would cost two lines of the list.
                let across = if folders.len() == COLUMNS + 1 { COLUMNS + 1 } else { COLUMNS };
                for (n, beside) in folders.chunks(across).enumerate() {
                    search.lines.push(line(None, search.pins + n * across, beside.len(), TILE));
                }
                search.lines.push(head(t("Alla program"), t("Högerklicka på en app för att lägga den i dockan")));
                search.results.extend(folders.iter().map(|f| Found { name: f.name.clone(), target: format!("{FOLDER}{}", f.id), icon: None, symbol: "\u{E8B7}" }));
            }
            // Where the list of all begins, which the places of the folders' programs count from.
            let listed = search.results.len();
            search.folders = folders.into_iter().map(|f| Shown { members: f.members.iter().map(|i| listed + i).collect(), ..f }).collect();
            // As large icons in the Mac style, and otherwise as a list.
            for together in order.chunk_by(|a, b| a.0 == b.0) {
                for (n, beside) in together.chunks(if mac { COLUMNS } else { LIST_COLUMNS }).enumerate() {
                    search.lines.push(line((n == 0).then_some(together[0].0.1), search.results.len(), beside.len(), if mac { mac::APP_HIGH } else { LINE_HIGH }));
                    search.results.extend(beside.iter().map(|o| found(o.1)));
                }
            }
            if !search.folders.is_empty() {
                search.results.extend(tools.into_iter().map(&mut found));
            }
            if search.open.as_ref().is_some_and(|open| !search.folders.iter().any(|f| f.id == *open)) {
                search.open = None;
            }
            return;
        }
        (search.pins, search.scroll, search.open) = (0, 0, None);
        search.lines.clear();
        let settings = windows_settings(&query);
        // The settings of Windows are among the programs as well, under a name that "windows settings" does not match.
        let own = |p: &Program| p.target.contains("immersivecontrolpanel");
        let mut ranked: Vec<_> = programs.iter().enumerate().filter(|(_, p)| settings.is_empty() || !own(p)).filter_map(|(i, p)| {
            let rank = rank(&p.name, &query)?;
            // Tools come after the apps, and in Spotlight only when somebody begins to write their name.
            (!p.tool || !self.state.mac() || rank < 2 && query.chars().count() > 2).then_some((2 * rank + p.tool as usize, p.name.len(), i))
        }).collect();
        if ranked.is_empty() && settings.iter().all(|s| s.1 != WINDOWS_SETTINGS) {
            ranked = programs.iter().enumerate().filter_map(|(i, p)| Some((slips(&p.name, &query)?, p.name.len(), i))).collect(); // misspelt
        }
        ranked.sort();
        search.results = ranked.into_iter().take(6 - settings.len()).map(|(_, _, i)| found(&programs[i])).collect();
        for (name, target) in settings {
            let whole = target == WINDOWS_SETTINGS;
            let mut result = programs.iter().find(|p| whole && own(p)).map(&mut found).unwrap_or(Found { name: String::new(), target, icon: None, symbol: "\u{E713}" });
            result.name = name;
            // Someone who has only written "win" can mean any program.
            let at = if whole && !"windows".starts_with(&query.to_lowercase()) { 0 } else { search.results.len() };
            search.results.insert(at, result);
        }
        // A date or a telephone number looks like a sum too, so the rest is there as well.
        if let Some(answer) = sum(&query).map(plain_number) {
            search.results.truncate(5);
            search.results.insert(0, Found { name: format!("{answer} · {}", t("Klicka för att kopiera")), target: format!("{COPY}{answer}"), icon: None, symbol: "\u{E8EF}" });
        }
        // A command whose whole word is written comes after the programs with a word that begins with it: "hell" means Helldivers and "light" means
        // Lightroom, but "lock" is not the Clock. With a number or a name, and for a mode, only a program with just that name goes before it.
        let open = crate::commands::savable(&self.items).len();
        let known = crate::commands::Known { language: self.state.language, modes: &self.state.modes, desktops: &self.state.presets, open };
        let typed = query.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        let mut at = search.results.iter().position(|r| r.name.to_lowercase() == typed).map_or(0, |i| i + 1);
        let mut after = search.results.iter().take_while(|r| rank(&r.name, &typed).is_some_and(|rank| rank < 2)).count().max(at);
        let mut begun = vec![];
        for hit in crate::commands::find(&query, &known) {
            let result = Found { name: hit.name, target: hit.target, icon: None, symbol: hit.symbol };
            if !hit.first {
                begun.push(result);
                continue;
            }
            if hit.gives_way {
                search.results.insert(after, result);
            } else {
                search.results.insert(at, result);
                at += 1;
            }
            after += 1;
        }
        if !self.state.mac() {
            let address = encoded(&query);
            search.results.push(Found { name: fill("Sök efter filer: {}", &query), target: format!("search-ms:query={address}"), icon: None, symbol: "\u{E8B7}" });
            search.results.push(Found { name: fill("Sök på webben: {}", &query), target: format!("https://www.google.com/search?q={address}"), icon: None, symbol: "\u{E774}" });
        }
        // Words only begun come after all of this, so that Enter never does something that was not written.
        search.results.extend(begun);
    }

    /// The programs that have been in front the most. What already has an icon keeps it.
    pub fn look_up_often(&mut self, g: &Gfx, size: f32, programs: &[Program]) {
        let mut order: Vec<_> = programs.iter().map(|p| (times_used(&self.state, &p.name, &folders::key(&p.target)), p)).filter(|p| p.0 > 0).collect();
        order.sort_by_key(|p| std::cmp::Reverse(p.0));
        let mut before = std::mem::take(&mut self.often);
        self.often = order.into_iter().take(OFTEN).map(|(_, p)| {
            let icon = before.iter_mut().find(|old| old.target == p.target).and_then(|old| old.icon.take());
            if icon.is_none() {
                self.late_icon(g, Late::Often, &p.target, size);
            }
            Found { name: p.name.clone(), target: p.target.clone(), icon, symbol: "\u{E7C3}" }
        }).collect();
    }

    pub fn is_grid(&self) -> bool {
        self.search.query.trim().is_empty()
    }

    /// The rows of programs in Start: the first in each, how many there are and how many there is room for.
    fn stops(&self) -> Vec<(usize, usize, usize)> {
        let pins = self.search.pins;
        let pinned = (0..pins).step_by(COLUMNS).map(|i| (i, (pins - i).min(COLUMNS), COLUMNS));
        pinned.chain(self.search.lines.iter().filter(|line| line.count > 0).map(|line| (line.first, line.count, if line.high == LINE_HIGH { LIST_COLUMNS } else { line.count.max(COLUMNS) }))).collect()
    }

    /// The programs of the open folder.
    pub fn inside(&self) -> Option<&[usize]> {
        let open = self.search.open.as_ref()?;
        self.folder(open).map(|f| &f.members[..])
    }

    fn folder(&self, id: &str) -> Option<&Shown> {
        self.search.folders.iter().find(|f| f.id == id)
    }

    /// Opens a folder with its first program chosen, or closes the one that is open with its tile chosen.
    pub fn open_folder(&mut self, id: Option<String>) {
        match id {
            Some(id) => {
                (self.search.open, self.search.inner, self.search.closing, self.search.unfold) = (Some(id), 0, None, Spring::resting(1.0));
                if let Some(first) = self.inside().and_then(|members| members.first().copied()) {
                    self.search.chosen = first;
                }
            }
            None => {
                if let Some(id) = self.search.open.take()
                    && let Some(n) = self.search.folders.iter().position(|f| f.id == id)
                {
                    self.search.chosen = self.search.pins + n;
                    self.search.closing = Some(id);
                }
            }
        }
    }

    /// Whether the choice is on the first row of the open folder.
    pub fn on_top(&self) -> bool {
        self.inside().is_some_and(|members| members.iter().take(COLUMNS).any(|i| *i == self.search.chosen))
    }

    /// Returns true if the rows of the open folder moved.
    pub fn scroll_folder(&mut self, rows: isize) -> bool {
        let most = self.inside().map_or(0, |members| members.len().div_ceil(COLUMNS).saturating_sub(FOLDER_ROWS));
        let inner = self.search.inner.saturating_add_signed(rows).min(most);
        std::mem::replace(&mut self.search.inner, inner) != inner
    }

    /// The room under the pinned programs that the lines scroll in. With folders the heading scrolls with them.
    fn list_high(&self) -> f32 {
        if self.state.mac() {
            return mac::APP_LINES as f32 * mac::APP_HIGH;
        }
        LINES as f32 * LINE_HIGH + if self.search.folders.is_empty() { 0.0 } else { HEAD }
    }

    /// The first line that can be at the top while line `through` still fits under it.
    fn highest(&self, through: usize) -> usize {
        let (mut from, mut high) = (through + 1, 0.0);
        while from > 0 && high + self.search.lines[from - 1].high <= self.list_high() {
            (from, high) = (from - 1, high + self.search.lines[from - 1].high);
        }
        from.min(through)
    }

    /// Moves the choice by rows or by single places, and scrolls to it.
    pub fn choose(&mut self, rows: isize, places: isize) {
        // What only the folders have stands after the last line, and is not reached from the list.
        let count = self.search.lines.iter().rev().find(|line| line.count > 0).map_or(self.search.results.len(), |line| line.first + line.count);
        let here = self.search.chosen;
        if let Some(members) = self.inside() {
            let at = members.iter().position(|i| *i == here).unwrap_or(0);
            let last = members.len().saturating_sub(1);
            // Down into a shorter last row ends on its last program.
            let to = match rows {
                0 => at.saturating_add_signed(places).min(last),
                _ if (at / COLUMNS).saturating_add_signed(rows) > last / COLUMNS => at,
                _ => at.saturating_add_signed(rows * COLUMNS as isize).min(last),
            };
            if let Some(chosen) = members.get(to).copied() {
                self.search.chosen = chosen;
                self.search.inner = self.search.inner.clamp((to / COLUMNS + 1).saturating_sub(FOLDER_ROWS), to / COLUMNS);
            }
            return;
        }
        self.search.chosen = if rows != 0 && self.is_grid() {
            let stops = self.stops();
            let Some(row) = stops.iter().position(|(first, count, _)| (*first..first + count).contains(&here)) else { return };
            let along = (here - stops[row].0) as f32 / stops[row].2 as f32;
            let (first, count, room) = stops[row.saturating_add_signed(rows).min(stops.len() - 1)];
            first + ((along * room as f32) as usize).min(count - 1)
        } else {
            here.saturating_add_signed(rows + places).min(count.saturating_sub(1))
        };
        let chosen = self.search.chosen;
        if let Some(line) = self.search.lines.iter().position(|line| (line.first..line.first + line.count).contains(&chosen)) {
            // A heading comes into view with the line under it.
            let upper = if line > 0 && self.search.lines[line - 1].head.is_some() { line - 1 } else { line };
            self.search.scroll = self.search.scroll.clamp(self.highest(line).min(upper), upper);
        } else if !self.is_grid() {
            self.search.scroll = self.search.scroll.clamp((chosen + 1).saturating_sub(ROWS), chosen);
        }
    }

    /// The line that all the programs begin with when they have been scrolled to their end.
    pub fn last_scroll(&self) -> usize {
        if self.is_grid() { self.search.lines.len().checked_sub(1).map_or(0, |last| self.highest(last)) } else { self.search.results.len().saturating_sub(ROWS) }
    }

    /// Returns true if it moved.
    pub fn scroll(&mut self, lines: isize) -> bool {
        let scroll = self.search.scroll.saturating_add_signed(lines).min(self.last_scroll());
        std::mem::replace(&mut self.search.scroll, scroll) != scroll
    }

    /// The look of the desktop right now, see `State::worn`.
    pub fn worn(&self) -> String {
        self.state.worn(self.picture_worn().as_deref())
    }

    /// See `State::worn_here`.
    pub fn worn_here(&self) -> String {
        self.state.worn_here(self.picture_worn().as_deref())
    }

    fn picture_worn(&self) -> Option<String> {
        // No file can have a name with such a sign in it.
        let still = self.still_now.and_then(|i| wallpaper::stills().get(i).copied()).map(|(family, number)| format!(":{family}-{number}"));
        still.or_else(|| self.picture_now.and_then(|i| self.pictures.get(i)).map(|p| p.0.clone()))
    }

    /// The still that a saved desktop has written down, see `worn`.
    pub fn still_named(name: &str) -> Option<usize> {
        let name = name.strip_prefix(':')?;
        wallpaper::stills().iter().position(|(family, number)| format!("{family}-{number}") == name)
    }

    /// How many rows the page has that is open in the settings, and how many there is room for.
    fn rows(&self) -> (usize, usize) {
        match (self.tab, self.gallery) {
            (page::WALLPAPER, 0) => {
                let (wide, room) = self.motifs_wide();
                (self.motifs_shown().len().div_ceil(wide), room)
            }
            (page::WALLPAPER, 1) => ((self.pictures.len() + self.picture_before.is_some() as usize).div_ceil(PICTURES_WIDE), PICTURE_ROWS),
            _ => (0, 0),
        }
    }

    // ---------- wallpapers by colour ----------

    /// The small pictures of the live wallpapers and of the stills, with their colours, unless they are here already.
    pub fn load_scenes(&mut self, g: &Gfx) {
        if self.scenes.is_empty() {
            // The pictures never change, so their colours are only worked out the first time.
            let kept = std::mem::take(&mut self.scene_hues);
            let known = kept.len() == wallpaper::PICTURES.len();
            (self.scenes, self.scene_hues) = wallpaper::PICTURES.iter().enumerate().filter_map(|(i, data)| { let picture = g.picture_from_bytes(data, 376, 212).ok()?; Some((g.bitmap(&picture).ok()?, if known { kept[i] } else { wallpaper::hues(&picture.pixels) })) }).unzip();
        }
    }

    pub fn load_stills(&mut self, g: &Gfx) {
        let Ok(sheet) = g.picture_from_bytes(wallpaper::STILL_SHEET, wallpaper::SHEET_SIZE.0, wallpaper::SHEET_SIZE.1) else { return };
        let kept = std::mem::take(&mut self.still_hues);
        let known = kept.len() == wallpaper::stills().len();
        (self.stills, self.still_hues) = (0..wallpaper::stills().len()).filter_map(|i| { let picture = sheet.part((i % wallpaper::SHEET) as u32 * 240, (i / wallpaper::SHEET) as u32 * 135, 240, 135); Some((g.bitmap(&picture).ok()?, if known { kept[i] } else { wallpaper::hues(&picture.pixels) })) }).unzip();
    }

    /// The pictures of a wallpaper: one for a live one, one for each colour of a family.
    fn hues_of(&self, motif: Motif) -> Vec<(usize, [f32; wallpaper::COLOURS.len()])> {
        match motif {
            Motif::Live(scene) => self.scene_hues.get(scene).map(|h| (scene, *h)).into_iter().collect(),
            Motif::Still(family) => wallpaper::stills().iter().enumerate().filter(|(_, still)| still.0 == family).filter_map(|(i, _)| Some((i, *self.still_hues.get(i)?))).collect(),
        }
    }

    /// The wallpapers on the page: of the chosen kind, and of the chosen colour if there is one. The nearest few rather than none.
    fn motifs_shown(&self) -> Vec<Motif> {
        let mut all = wallpaper::motifs(self.kinds);
        let Some(colour) = self.colour else { return all };
        let is = |motif: Motif| self.hues_of(motif).iter().any(|(_, h)| wallpaper::main_hue(h) == colour);
        if all.iter().any(|motif| is(*motif)) {
            all.retain(|motif| is(*motif));
        } else {
            let much = |motif: Motif| self.hues_of(motif).iter().map(|(_, h)| h[colour]).fold(0.0, f32::max);
            all.sort_by(|a, b| much(*b).total_cmp(&much(*a)));
            all.truncate(6);
        }
        all
    }

    /// The still on a family's card: with a colour chosen, one that has it.
    fn card_still(&self, family: usize) -> usize {
        let used = self.still_of(family);
        let Some(colour) = self.colour else { return used };
        let all = self.hues_of(Motif::Still(family));
        let is = |h: &[f32; wallpaper::COLOURS.len()]| wallpaper::main_hue(h) == colour;
        let found = all.iter().find(|(i, h)| *i == used && is(h)).or_else(|| all.iter().find(|(_, h)| is(h)));
        found.or_else(|| all.iter().max_by(|a, b| a.1[colour].total_cmp(&b.1[colour]))).map_or(used, |(i, _)| *i)
    }

    /// Opens a page where what is chosen can be seen.
    pub fn show_chosen(&mut self) {
        let (chosen, wide) = match (self.tab, self.gallery) {
            (page::WALLPAPER, 0) => (self.motif_now().and_then(|now| self.motifs_shown().iter().position(|motif| *motif == now)), self.motifs_wide().0),
            (page::WALLPAPER, 1) => (self.picture_now.map(|i| i + self.picture_before.is_some() as usize), PICTURES_WIDE),
            _ => (None, 1),
        };
        self.row = (chosen.unwrap_or(0) / wide).saturating_sub(2);
        self.scroll_page(0);
    }

    /// How many wallpapers stand beside and below each other: all of them small, or a few of them larger.
    fn motifs_wide(&self) -> (usize, usize) {
        if self.state.mac() { (4, 3) } else if self.motifs_shown().len() > 30 { (9, 8) } else { (6, 5) }
    }

    /// The wallpaper that is on, if it is one of those that Glimt has.
    fn motif_now(&self) -> Option<Motif> {
        let scene = SCENES.iter().position(|name| *name == self.state.wallpaper);
        scene.map(Motif::Live).or(self.still_now.and_then(|i| wallpaper::stills().get(i).copied()).map(|(family, _)| Motif::Still(family)))
    }

    /// How a wallpaper looks. A family of stills shows the colours that are on, or its first.
    fn motif_picture(&self, motif: Motif) -> Option<&ID2D1Bitmap> {
        match motif {
            Motif::Live(scene) => self.scenes.get(scene),
            Motif::Still(family) => self.stills.get(self.still_of(family)),
        }
    }

    /// The place in `wallpaper::stills` of a family in the colours that are on, or in its first.
    fn still_of(&self, family: usize) -> usize {
        let all = wallpaper::stills();
        self.still_now.filter(|i| all.get(*i).is_some_and(|still| still.0 == family)).or(all.iter().position(|still| *still == (family, 0))).unwrap_or(0)
    }

    /// The same for the pages in the settings.
    pub fn scroll_page(&mut self, by: isize) -> bool {
        let (rows, room) = self.rows();
        let row = self.row.saturating_add_signed(by).min(rows.saturating_sub(room));
        std::mem::replace(&mut self.row, row) != row
    }

    /// Returns true if the mixer looks different.
    pub fn set_sounds(&mut self, g: &Gfx, scale: f32, sounds: Vec<Sound>) -> bool {
        if sounds.len() == self.mixer.len() && sounds.iter().all(|s| self.mixer.iter().any(|c| c.sound == *s)) {
            return false;
        }
        let mut old = std::mem::take(&mut self.mixer);
        let mut mixer: Vec<Channel> = sounds
            .into_iter()
            .map(|sound| match old.iter().position(|c| c.sound.program == sound.program) {
                Some(i) => Channel { sound, ..old.swap_remove(i) },
                None => {
                    let (name, icon) = match sound.program.as_str() {
                        MASTER => (t("Allt ljud").into(), None.into()),
                        SYSTEM_SOUNDS => (t("Systemljud").into(), None.into()),
                        path => (sys::name_of(path), self.cached_icon(g, path, (24.0 * scale).round(), false)),
                    };
                    Channel { sound, name, icon }
                }
            })
            .collect();
        self.routing.take_if(|program| !mixer.iter().any(|c| c.sound.program == *program));
        // The loudspeaker first, Windows' own sounds last and the programs by name between them.
        mixer.sort_by_key(|c| (c.sound.program != MASTER, c.sound.program == SYSTEM_SOUNDS, c.name.to_lowercase()));
        self.mixer = mixer;
        true
    }

    pub fn set_song(&mut self, g: &Gfx, song: Option<Song>) {
        let picture = song.as_ref().filter(|s| !s.cover.is_empty()).and_then(|s| g.picture_from_bytes(&s.cover, 192, 192).ok());
        self.cover_color = picture.as_ref().map(|p| main_color(&p.pixels));
        self.cover = picture.and_then(|p| g.bitmap(&p).ok());
        self.song = song;
    }

    pub fn size(&self, kind: Kind) -> (f32, f32) {
        let card = |height: f32| (CARD + 2.0 * SIDE, TOP + height + SIDE);
        match kind {
            Kind::Dock if self.stands() => (self.look().depth() + NAME, self.room),
            Kind::Dock if self.wide() => (self.room + 2.0 * SIDE, DOCK_TOP + self.look().depth()),
            Kind::Dock => (self.dock_width() + 2.0 * SIDE, DOCK_TOP + self.look().depth() + AIR),
            Kind::Search if self.search.spotlight && self.is_grid() => (SEARCH + 2.0 * SIDE, TOP + 68.0 + SIDE),
            Kind::Search if self.is_grid() && self.state.mac() => (SEARCH + 2.0 * SIDE, TOP + self.mac_apps_high() + SIDE),
            Kind::Search if self.is_grid() => (SEARCH + 2.0 * SIDE, TOP + 80.0 + self.pin_area() + 28.0 + LINES as f32 * LINE_HIGH + SIDE),
            Kind::Search => (SEARCH + 2.0 * SIDE, TOP + 72.0 + self.search.results.len().clamp(1, if self.is_grid() { usize::MAX } else { ROWS }) as f32 * ROW + SIDE),
            Kind::Clean => (CLEAN + 2.0 * SIDE, TOP + 610.0 + self.clean_more() + SIDE),
            Kind::Mixer if self.page.is_some() => (MIXER + 2.0 * SIDE, TOP + 122.0 + self.near_rows() as f32 * NEAR + SIDE),
            Kind::Mixer if self.quick && self.state.mac() => (mac_controls::WIDTH + 2. * SIDE, TOP + self.controls_height() + SIDE),
            Kind::Mixer if self.quick => (MIXER + 2.0 * SIDE, TOP + 54.0 + self.quick_rows().iter().map(|row| row.1 + 10.0).sum::<f32>() + SIDE),
            Kind::Mixer => (MIXER + 2.0 * SIDE, TOP + 56.0 + self.channels_shown().1.max(1) as f32 * CHANNEL + self.speakers_high() + SIDE),
            Kind::Tray => (TRAY as f32 * SMALL + 36.0 + 2.0 * SIDE, TOP + 54.0 + self.tray.len().div_ceil(TRAY).max(1) as f32 * SMALL + SIDE),
            Kind::Toolbox => (toolbox::SIZE.0 + 2.0 * SIDE, TOP + toolbox::SIZE.1 + SIDE),
            Kind::Notices => (MIXER + 2.0 * SIDE, TOP + 62.0 + self.notices().len().clamp(1, NOTICES) as f32 * NOTICE + SIDE),
            Kind::Settings if self.guide.is_some() => (SETTINGS.0 + 2.0 * SIDE, TOP + 590.0 + SIDE),
            Kind::Settings => (SETTINGS.0 + 2.0 * SIDE, TOP + SETTINGS.1 + SIDE),
            Kind::Menu if self.strip.is_some() => {
                let (wide, high) = stage(self.state.picker);
                (wide + 2.0 * SIDE, TOP + high + SIDE)
            }
            Kind::Menu if self.ring.is_some() => (RING_SIZE + 2.0 * SIDE, TOP + RING_SIZE + SIDE),
            Kind::Menu => (MENU + 2.0 * SIDE, TOP + 12.0 + self.menu.iter().map(|item| self.menu_line(item)).sum::<f32>() + SIDE),
            Kind::Ask => {
                // About 58 letters fit on a line.
                let lines = |per: usize| -> usize { self.ask.iter().flat_map(|a| a.text.lines()).map(|line| line.chars().count() / per + 1).sum() };
                // A long text gets a wider card, or its buttons would leave a small screen.
                let (wide, lines) = if lines(58) > 18 { (LONG_ASK, lines(100)) } else { (ASK, lines(58)) };
                (wide + 2.0 * SIDE, TOP + 122.0 + lines as f32 * 18.5 + SIDE)
            }
            // Lower down there is room for the headphones card or the volume. What is empty there lets clicks through.
            Kind::Island if self.state.mac() => (self.desktop_size.0, if self.buds_shown().is_some() { 208.0 } else if self.volume_told().is_some() { 92.0 } else { 30.0 }),
            Kind::Splash if self.mac_boot.is_some() => self.desktop_size,
            Kind::Splash => (SPLASH + 2.0 * SIDE, TOP + SPLASH + SIDE),
            Kind::Windows => (self.picture_place(self.windows.len().max(1) - 1).right + PICTURE_EDGE + SIDE, TOP + PICTURE_NAME + PICTURE.1 + PICTURE_EDGE + SIDE),
            Kind::Switch if self.switch.look > 0 => (crate::switch::PILL.0 + 2.0 * SIDE, TOP + crate::switch::PILL.1 + SIDE),
            Kind::Switch => {
                let (wide, high) = self.switch.grid.size();
                (wide + 2.0 * SIDE, TOP + high + SIDE)
            }
            Kind::Island => (ISLAND.1 + 2.0 * (SHELF + 7.0 + 20.0), if self.player || self.shelf_open || self.days || self.grow > 0.0 || self.peek.as_ref().is_some_and(|p| p.card) { PLAYER + 28.0 } else { 66.0 }),
            Kind::Computer => card(196.0),
            Kind::Month => card(206.0),
            Kind::Focus => card(190.0),
            Kind::Note => card(160.0),
            Kind::Trail => (BARS as f32 * BAR + 40.0 + 2.0 * SIDE, TOP + 108.0 + SIDE),
            Kind::Clock => CLOCK_SIZES[self.state.clock],
            Kind::Music if self.state.mac() => (276. + 2.*SIDE,TOP+194.+SIDE),
            Kind::Music => card(154.0),
            Kind::Graph => card(114.0),
            Kind::Disks => card(52.0 + 36.0 * self.disks.len().clamp(1, DISKS) as f32),
            Kind::World => card(24.0 + 4.0 * 31.0),
            Kind::Year => card(186.0),
            Kind::Often => card(118.0),
            Kind::Frame => (FRAME.0 + 2.0 * SIDE, TOP + FRAME.1 + SIDE),
            Kind::Buddy if self.state.perch => (BUDDY.0 * PERCH, (BUDDY.1 - STAGE) * PERCH),
            Kind::Buddy => (BUDDY.0, BUDDY.1),
            Kind::Countdown => card(130.0),
            Kind::Moon => card(156.0),
            Kind::Screen => (CARD + 60.0 + 2.0 * SIDE, TOP + 176.0 + SIDE),
            Kind::Hogs => (CARD + 110.0 + 2.0 * SIDE, TOP + 196.0 + SIDE), // room for the names
            Kind::Wave => card(120.0),
            Kind::Hills => (1280.0, crate::hills::HIGH), // as wide as the screen, see `Glimt::pixels`
            Kind::Box(b) => (BOX_WIDTH + 2.0 * SIDE, TOP + 46.0 + self.boxes[b].len().clamp(1, BOXED).div_ceil(BOX_COLUMNS) as f32 * BOX_ROW + SIDE),
        }
    }

    // ---------- Ljusspåret ----------

    pub fn day_and_minute(&self) -> (u32, usize) {
        let n = &self.now;
        (n.wYear as u32 * 10000 + n.wMonth as u32 * 100 + n.wDay as u32, n.wHour as usize * 60 + n.wMinute as usize)
    }

    pub fn bars(&self) -> Vec<Bar> {
        let (day, minute) = self.day_and_minute();
        self.state.trail.bars(day, minute)
    }

    pub fn trail_program(&self) -> Option<String> {
        Some(self.state.trail.apps[self.bars()[self.trail_bar?].app?].clone())
    }

    /// Names and colours of the programs in the trail, looked up once each.
    pub fn look_up_programs(&mut self) {
        if self.pending_looks.is_some() {
            return;
        }
        let missing: Vec<_> = self.state.trail.apps.iter().filter(|p| !self.looks.contains_key(*p)).cloned().collect();
        if missing.is_empty() {
            return;
        }
        let load = move || missing.into_iter().map(|path| {
            let color = sys::icon(&path, 32).map(|picture| main_color(&picture.pixels)).unwrap_or(white(0.7));
            let name = sys::display_name(&path);
            (path, (name, color))
        });
        if let Some(loader) = &self.icon_loader {
            let (send, receive) = std::sync::mpsc::channel();
            if loader.send((false, Box::new(move |_| _ = send.send(load().collect())))).is_ok() {
                self.pending_looks = Some(receive);
            }
        } else {
            self.looks.extend(load());
        }
    }

    pub fn finish_programs(&mut self) -> bool {
        let Some(reply) = &self.pending_looks else { return false };
        let Ok(found) = reply.try_recv() else { return false };
        self.pending_looks = None;
        self.looks.extend(found);
        true
    }

    // ---------- parts ----------

    /// Puts on what the style asks of one part, until `unwear`.
    fn wear(&self, g: &Gfx, kind: Kind) {
        let (own, look, on_dock) = (self.state.look == 0, self.look(), matches!(kind, Kind::Dock | Kind::Island));
        // What stands by itself on the wallpaper has no panel behind its words.
        let loose = matches!(kind, Kind::Clock | Kind::Buddy) || kind == Kind::Splash && self.state.opening != 2
            // The wallpapers to choose from have a dark plate of their own, whatever the style. Only the row lies on the style's card.
            || kind == Kind::Menu && (self.ring.is_some() || self.strip.is_some() && self.state.picker >= 2);
        let card = if self.state.mac() && kind.is_panel() { [1.0; 3] } else if self.state.style_all { look.card.ink } else { [1.0; 3] };
        // Windows can lie behind the dock and the panels, and then words would be lost in clear glass.
        g.windows.set(self.state.sees() && !Kind::WIDGETS.contains(&kind));
        g.clear.set(look.bends() && (kind == Kind::Dock && !self.covered || Kind::WIDGETS.contains(&kind) && self.state.style_all));
        let liquid = kind == Kind::Dock && self.state.liquid();
        g.light_shadow.set(self.state.mac() || liquid);
        // White words on glass that anything can shine through need their shadow, whatever lies there.
        g.floating.set(on_dock && (look.is_airy() || look.made == look::Made::Gloss) || g.clear.get() || liquid);
        g.typed.set(on_dock && look.typed);
        // The dock and the island write in the ink of their style themselves.
        let chosen = (self.state.colour > 0).then_some(g.light);
        // Words on glass that has become light are dark.
        let words = self.state.mac() && (matches!(kind, Kind::Search | Kind::Menu | Kind::Notices | Kind::Tray) || kind == Kind::Mixer && !(self.quick && self.page.is_none())) || kind == Kind::Windows && self.state.liquid();
        let day = if words { g.day() } else { 0.0 };
        let card = if day > 0.0 { std::array::from_fn(|i| card[i] + (look::DARK[i] - card[i]) * day) } else { card };
        let ink = if on_dock { look.ink } else if loose { [1.0; 3] } else { card };
        let mut theme = look.theme(ink, chosen, g.light);
        if on_dock && look.hides(theme.accent) {
            theme = look.theme(ink, Some(ink), g.light);
        }
        g.theme.set(Some(if on_dock { Theme { ink: [1.0; 3], ..theme } } else { theme }));
        // The panel and sidebar have configurable corners. Controls keep their own geometry.
        g.corners.set(if on_dock && own && self.state.corners == 0 { 0.0 } else { 1.0 });
    }

    fn unwear(g: &Gfx) {
        (g.floating.set(false), g.light_shadow.set(false), g.typed.set(false), g.theme.set(None), g.corners.set(1.0));
    }

    pub fn paint(&self, g: &Gfx, kind: Kind) -> Hits {
        self.wear(g, kind);
        let mut hits = match kind {
            Kind::Dock => self.dock(g),
            Kind::Island if self.state.mac() => self.mac_bar(g),
            Kind::Island => self.island(g),
            Kind::Computer => self.computer(g),
            Kind::Month => self.month(g),
            Kind::Focus => self.focus_timer(g),
            Kind::Note => self.note(g),
            Kind::Trail => self.trail(g),
            Kind::Clock => self.clock(g, self.state.clock),
            Kind::Music if self.state.mac() => self.mac_music(g),
            Kind::Music => self.music(g),
            Kind::Graph => self.graph(g),
            Kind::Disks => self.storage(g),
            Kind::World => self.world(g),
            Kind::Year => self.year(g),
            Kind::Often => self.often(g),
            Kind::Frame => self.frame(g),
            Kind::Buddy => self.buddy(g),
            Kind::Countdown => self.countdown(g),
            Kind::Moon => self.moon(g),
            Kind::Screen => self.screen_time(g),
            Kind::Hogs => self.hogs(g),
            Kind::Wave => self.wave(g),
            Kind::Hills => vec![], // not painted here
            Kind::Box(b) => self.desktop_box(g, b),
            Kind::Search => self.search_panel(g),
            Kind::Clean => self.clean_panel(g),
            Kind::Mixer => self.mixer_panel(g),
            Kind::Notices => self.notices_panel(g),
            Kind::Tray => self.tray_panel(g),
            Kind::Toolbox => self.toolbox_panel(g),
            Kind::Settings => self.settings_panel(g),
            Kind::Menu if let Some(strip) = &self.strip => match self.state.picker {
                2 => self.cards(g, strip),
                3 => self.orbs(g, strip),
                DEPTH => self.depth(g, strip),
                _ => self.strip_panel(g, strip),
            },
            Kind::Menu if self.ring.is_some() => self.ring_panel(g),
            Kind::Menu => self.menu_panel(g),
            Kind::Ask => self.ask_panel(g),
            Kind::Splash => self.splash(g),
            Kind::Windows => self.windows_panel(g),
            Kind::Switch => self.switch_panel(g),
        };
        if let Some((at, index)) = self.keyboard
            && at == kind
            && let Some((r, _)) = hits.get(index)
        {
            g.outline(*r, 8.0, white(0.95), 2.0);
        }
        Self::unwear(g);
        hits.shrink_to_fit();
        hits
    }

    pub(crate) fn pointed(&self, kind: Kind, r: &Rect) -> bool {
        self.pointer.is_some_and(|(at, x, y)| at == kind && contains(r, x, y))
    }

    /// Whether the chosen style has round corners.
    pub fn rounded(&self) -> bool {
        [0.0, LOOKS[self.state.look].card.radius, 10.0][self.state.corners] > 0.0
    }

    /// How round the panels are.
    pub(crate) fn round(&self) -> f32 {
        let own = if self.state.look == 0 || !self.state.style_all { 20.0 } else { LOOKS[self.state.look].card.radius };
        [0.0, own, own + 10.0][self.state.corners]
    }

    /// The sheet of a panel in the style of the dock. `part` makes the corners of a small one smaller.
    fn sheet(&self, g: &Gfx, r: Rect, part: f32) {
        g.keep(r);
        let (radius, look) = (self.round() * part, &LOOKS[self.state.look]);
        let theme = g.theme.get().map(|theme| Theme { ink: [1.0; 3], ..theme });
        g.plain(theme, 1.0, || if self.state.style_all && self.state.look != 0 { look.panel(g, r, radius) } else { g.glass(r, radius) });
    }

    /// The card behind a widget, in the look the user chose for it. Panels always have the style's.
    fn widget_sheet(&self, g: &Gfx, kind: Kind, r: Rect) {
        g.keep(r);
        if self.state.mac() && kind==Kind::Settings {
            g.liquid(r,21.);
            g.fill(r,21.,tone([0.142,0.14,0.173],0.93));
            g.glint(r,21.,0.35);
            return;
        }
        if self.state.mac() && matches!(kind, Kind::Search | Kind::Mixer | Kind::Menu | Kind::Notices | Kind::Tray) {
            g.liquid(r, match kind {
                Kind::Search if self.search.spotlight && self.is_grid() => 34.0,
                Kind::Menu => 14.0,
                _ => 26.0,
            });
            return;
        }
        if kind == Kind::Windows && self.state.liquid() {
            // Of the same glass as the dock that it comes out of.
            g.light_shadow.set(true);
            g.liquid(r, 20.0);
            g.light_shadow.set(self.state.mac());
            return;
        }
        match self.state.widget_looks.get(kind.name()).copied().filter(|_| Kind::WIDGETS.contains(&kind)).unwrap_or(0) {
            1 => g.plain(None, 1.0, || g.glass(r, self.round())),
            2 => {
                g.fill(r, self.round(), Color { r: 0.05, g: 0.055, b: 0.07, a: 0.88 });
                g.outline(r, self.round(), white(0.10), 1.0);
            }
            3 => g.fill(r, self.round(), Color { r: 0.0, g: 0.0, b: 0.0, a: 0.12 }), // barely seen, but it can be dragged and read on light pictures
            _ => self.sheet(g, r, 1.0),
        }
    }

    pub fn card(&self, g: &Gfx, kind: Kind) -> Rect {
        let (width, height) = self.size(kind);
        self.widget_sheet(g, kind, rect(SIDE, TOP, width - 2.0 * SIDE, height - TOP - SIDE));
        rect(SIDE + 18.0, TOP + 14.0, width - 2.0 * SIDE - 36.0, height - TOP - SIDE - 28.0)
    }

    /// A button with a text or a symbol. One without an action is grey.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn button(&self, g: &Gfx, kind: Kind, hits: &mut Hits, area: Rect, text: &str, strong: bool, action: Option<Action>) {
        let on = action.is_some();
        let ink = |a: f32| if kind == Kind::Island && !self.state.mac() { self.island_ink()(a) } else { white(a) }; // the menu bar's card is dark
        let pointed = on && self.pointed(kind, &area);
        let chosen = strong && on;
        let radius = if self.state.mac() { (area.bottom - area.top) / 2.0 } else { self.button_radius(kind) }; // capsules and circles in the macOS layout
        g.fill(area, radius, if chosen { tone(g.light, if pointed { 0.26 } else { 0.18 }) } else { ink(if pointed { 0.12 } else { 0.06 }) });
        let frame = rect(area.left + 0.5, area.top + 0.5, area.right - area.left - 1.0, area.bottom - area.top - 1.0);
        g.outline(frame, (radius - 0.5).max(0.0), if chosen { tone(g.light, 0.95) } else { ink(if pointed { 0.26 } else { 0.12 }) }, if chosen { 1.5 } else { 1.0 });
        let color = ink(if chosen { 1.0 } else if on { 0.92 } else { 0.4 });
        // Symbols have their place in a part of Unicode that no text uses.
        if text.starts_with(|c| ('\u{E000}'..'\u{F8FF}').contains(&c)) { g.symbol(text, area, if area.right - area.left > 30.0 { 14.0 } else { 11.0 }, color) } else { g.text(text, area, 13.0, 600, Align::Center, color) }
        hits.extend(action.map(|a| (area, a)));
    }

    /// Buttons follow what they lie on: the panels, or the plate of the island, which has the corners of the style whatever is chosen for the panels.
    fn button_radius(&self, kind: Kind) -> f32 {
        if kind == Kind::Island && self.island_has_edge() { LOOKS[self.state.look].plate_radius() } else { self.round() }.min(9.0)
    }

    /// So do the plates in the settings. `most` is how round they are where nothing else is chosen.
    pub(crate) fn corner(&self, most: f32) -> f32 {
        self.round().min(most)
    }

    pub(crate) fn close_button(&self, g: &Gfx, kind: Kind, hits: &mut Hits, r: Rect) {
        self.button(g, kind, hits, rect(r.right - 28.0, r.top - 4.0, 28.0, 28.0), "\u{E711}", false, Some(Action::Close(kind)));
    }

    pub(crate) fn heading(&self, g: &Gfx, r: Rect, text: &str) {
        g.text(text, rect(r.left, r.top, r.right - r.left, 18.0), 13.0, 600, Align::Left, white(0.95));
    }

    fn status_width(&self) -> f32 {
        if self.status.battery.is_some() { 112.0 } else { 68.0 }
    }

    fn bin_button(&self) -> f32 {
        if self.state.no_bin { 0.0 } else { 34.0 }
    }

    fn tray_button(&self) -> f32 {
        if self.tray.is_empty() { 0.0 } else { 30.0 }
    }

    fn field(&self) -> f32 {
        if self.state.no_field { return 0.0; }
        if self.state.liquid() { return 0.0; }
        if self.stands() || self.room < self.base_width() + FIELD + STEP { 38.0 } else { FIELD }
    }

    /// Room for the song in the dock. A standing dock is too narrow for it.
    pub fn song_room(&self) -> f32 {
        let space = SONG + 76.0;
        if self.state.dock_song && self.song.is_some() && !self.stands() && self.room >= self.base_width() + self.field() + STEP + space { space } else { 0.0 }
    }

    /// A lying dock from one end of the screen to the other, like the taskbar of Windows, see `State::wide`.
    pub fn wide(&self) -> bool {
        self.state.wide > 0 && !self.stands()
    }

    /// A floating lying dock that is pulled out longer than its content, see `State::long`. The dock of the macOS layout is always as long as what is in it.
    pub fn long(&self) -> bool {
        self.state.long > 0 && !self.state.mac() && !self.wide() && !self.stands()
    }

    /// What is chosen for the AI friend: 0 nowhere, 1 on the desktop, 2 in the dock.
    pub fn friend(&self) -> usize {
        if self.state.hidden.contains(Kind::Buddy.name()) { 0 } else if self.state.perch { 2 } else { 1 }
    }

    /// The friend is in the dock and has its place there.
    pub fn perched(&self) -> bool {
        self.friend() == 2
    }

    /// The corner of the friend's window in the dock's window, in the units of the dock: at its far end, in a place of its own.
    pub fn perch_at(&self) -> (f32, f32) {
        let ((width, height), depth) = (self.size(Kind::Dock), self.look().depth());
        let (x, y) = if self.stands() { (self.dock_left() + depth / 2.0, height - 6.0 - STEP / 2.0) } else { (width - SIDE - 6.0 - STEP / 2.0, self.dock_top() + depth / 2.0) };
        (x - BUDDY.0 / 2.0 * PERCH, y + FEET - (BUDDY.1 - 16.0 - STAGE) * PERCH)
    }

    /// The side of one cell of the friend's figure, in the units it is drawn in. In the dock it is a whole number of pixels, or the small cells
    /// are blurred, and the figure is never wider than its place, or than a slim dock that stands by more than a unit.
    fn cell(&self, columns: f32, rows: f32, zoom: f32) -> f32 {
        let pixel = (110.0 / rows).min(14.0);
        if !self.state.perch {
            return pixel;
        }
        let unit = PERCH * zoom;
        let most = if self.stands() { STEP.min(self.look().depth() + 1.0) } else { STEP };
        (pixel * unit).round().min((most * zoom / columns).floor()).max(1.0) / unit
    }

    /// The box of the friend's figure in the dock where it stands still: left, top, right and bottom from the corner of its window,
    /// in the units of the dock. Walls and floors stop this, not the window.
    pub fn figure(&self, zoom: f32) -> [f32; 4] {
        let (columns, rows) = if matches!(self.working(), Some(("Codex", _))) { (15.0, 10.0) } else { (11.0, 7.0) };
        let across = columns * self.cell(columns, rows, zoom) * PERCH;
        let (middle, floor) = (BUDDY.0 / 2.0 * PERCH, (BUDDY.1 - 16.0 - STAGE) * PERCH);
        [middle - across / 2.0, floor - across * rows / columns, middle + across / 2.0, floor]
    }

    /// The dock stands along the left or right side of the screen.
    pub fn stands(&self) -> bool {
        self.state.edge() >= 2
    }

    /// Where the glass of a lying dock begins in its window. The names of the programs are on the side away from the edge.
    pub fn dock_top(&self) -> f32 {
        if self.state.edge() != 1 { DOCK_TOP } else if self.wide() { 0.0 } else { AIR }
    }

    /// The same for a standing dock.
    pub fn dock_left(&self) -> f32 {
        if self.state.edge() == 3 { NAME } else { 0.0 }
    }

    /// The chosen style, without what the user has hidden.
    pub fn look(&self) -> Look {
        let look = LOOKS[self.state.look];
        if self.state.no_tiles { look.without_tiles() } else { look }
    }

    /// Between search and the apps, and between the apps and the symbols: more where each of them lies on a sheet of its own.
    fn gap(&self) -> f32 {
        if self.state.liquid() { 8.0 } else if LOOKS[self.state.look].parts == Parts::Three { 20.0 } else { 12.0 }
    }

    /// Finder is an app among the others in the macOS layout, so nothing parts it from them.
    fn lead_gap(&self) -> f32 {
        if self.state.liquid() { -4.0 } else { self.gap() }
    }

    pub(crate) fn start_width(&self) -> f32 {
        if self.state.liquid() { STEP } else if self.stands() { 38.0 } else { LOOKS[self.state.look].start_width() }
    }

    fn fixed_width(&self) -> f32 {
        self.base_width() + self.field() + self.song_room()
    }

    fn base_width(&self) -> f32 {
        12.0 + self.start_width() + 4.0 + self.lead_gap() + self.gap() + self.symbol_width()
    }

    /// Pulled out, the room between the apps and the symbols grows until the glass ends 2 from both ends of the screen.
    fn dock_width(&self) -> f32 {
        let short = self.fixed_width() + self.row_width();
        if !self.long() {
            return short;
        }
        short + (self.room - 4.0 - short).max(0.0) * self.state.long as f32 / 100.0
    }

    /// Everything at the far end of the dock.
    fn system_width(&self) -> f32 {
        self.song_room() + self.symbol_width()
    }

    fn symbol_width(&self) -> f32 {
        // The friend has its place after the last symbol, and nothing else is drawn there.
        let friend = if self.perched() { STEP } else { 0.0 };
        if self.state.liquid() {
            // The settings, the downloads and the bin, and in Windows the quick settings, which the menu bar has in the macOS layout.
            let quick = if self.state.mac() { 0.0 } else { STEP };
            return if self.state.no_bin { 2.0 } else { 3.0 } * STEP + quick + friend;
        }
        self.tray_button() + self.status_width() + 2.0 * 34.0 + self.bin_button() + if self.shows_time() { TIME } else { 0.0 } + friend
    }

    /// Without the island nothing else tells the time, so the dock does where it has the room.
    fn shows_time(&self) -> bool {
        self.wide() && self.state.hidden.contains(Kind::Island.name())
    }

    fn dock(&self, g: &Gfx) -> Hits {
        let ((width, height), stands, edge) = (self.size(Kind::Dock), self.stands(), self.state.edge());
        let (dock_top, dock_left) = (self.dock_top(), self.dock_left());
        let (wide, long, look, own) = (self.wide(), self.long(), &self.look(), self.state.look == 0);
        let (depth, slim) = (look.depth(), look.shape == Shape::Slim);
        let inset = if slim { 2.0 } else { 4.0 };
        // Standing, it fills the side of the screen, so only its inner edge shows.
        let whole = match edge {
            2 => rect(-20.0, -20.0, depth + 20.0, height + 40.0),
            3 => rect(dock_left, -20.0, depth + 20.0, height + 40.0),
            // Fill the last fractional pixel when Windows scales the taskbar.
            _ if self.wide() => rect(SIDE - 1.0, dock_top, width - 2.0 * SIDE + 2.0, depth + if edge == 0 { 1.0 } else { 0.0 }),
            _ => rect(SIDE, dock_top, width - 2.0 * SIDE, depth),
        };
        let ink = |alpha: f32| look.ink(alpha);
        // Where everything begins, along the dock: Start and search, the apps, and the symbols at the far end.
        let (apps, system, gap) = (self.row_width(), self.system_width(), self.gap());
        let end = if stands { height } else { width - SIDE } - 6.0 - system;
        let lead = self.start_width() + 4.0 + self.field();
        // In a pulled out dock the position along the edge says where the apps stand in it: at the start, in the middle or next to the symbols.
        let along = self.state.along();
        let first = if stands { 6.0 } else if long && along > 0 || self.state.wide == 2 && wide {
            let last = end - lead - 2.0 * gap - apps;
            let at = if long && along == 2 { last } else { ((width - lead - gap - apps) / 2.0).min(last) }.max(SIDE + 6.0);
            if self.row_moves() { at } else { at.floor() }
        } else { SIDE + 6.0 };
        let apps_at = first + lead + self.lead_gap();
        let system_at = if stands || wide || long { end.max(apps_at + apps + gap) } else { apps_at + apps + gap };
        if look.name == "Liquid Glass" && self.state.liquid() {
            let cursor = self.pointer.and_then(|(k,x,y)| (k == Kind::Dock).then_some((x,y)));
            g.glass_bar(whole, if wide {0.} else {13.},cursor,!self.covered);
        } else if own {
            g.glass(whole, if wide { 0.0 } else { look.radius });
        } else if look.shape == Shape::Line {
            let line = match edge {
                2 => rect(dock_left, 0.0, 2.0, height),
                3 => rect(dock_left + depth - 2.0, 0.0, 2.0, height),
                _ => rect(whole.left, dock_top + if edge == 0 { depth - 2.0 } else { 0.0 }, whole.right - whole.left, 2.0),
            };
            g.fill(line, 0.0, look.top);
        } else {
            let part = |from: f32, to: f32| if stands { rect(dock_left, from, depth, to - from) } else { rect(from, dock_top, to - from, depth) };
            let parts = [part(first - 6.0, apps_at - gap + 6.0), if apps > 0.0 { part(apps_at - 4.0, apps_at + apps + 4.0) } else { part(0.0, 0.0) }, part(system_at - 6.0, system_at + system + 6.0)];
            look.back(g, &Places { whole, parts, flush: wide, level: edge == 0 });
        }
        let part = |from: f32, to: f32| if stands { rect(dock_left, from, depth, to - from) } else { rect(from, dock_top, to - from, depth) };
        // Snow lies on a sheet seen from the front, so not on a standing dock, one at the top, a line, a shelf, loose tiles or bare icons. The lamps hang over it.
        if festive::on(&self.now, &self.state) && edge == 0 && !look.is_airy() && look.parts != Parts::Loose {
            let glass = look.name == "Liquid Glass" && self.state.liquid();
            let radius = if glass { 13.0 } else { look.radius };
            if look.parts == Parts::Three {
                [(first - 6.0, apps_at - gap + 6.0), (apps_at - 4.0, if apps > 0.0 { apps_at + apps + 4.0 } else { apps_at - 4.0 }), (system_at - 6.0, system_at + system + 6.0)].into_iter().for_each(|(from, to)| festive::snow(g, part(from, to), radius, &self.now));
            } else {
                festive::snow(g, whole, if wide { 0.0 } else { radius }, &self.now);
            }
        }
        if self.state.lights {
            if look.parts == Parts::Whole || wide {
                string_of_lamps(g, Rect { top: whole.top.max(0.0), bottom: whole.bottom.min(height), ..whole }, if wide { 0.0 } else { look.radius }, edge);
            } else {
                // One for each piece, with nothing over the gaps between them.
                [(first - 6.0, apps_at - gap + 6.0), (apps_at - 4.0, apps_at + apps + 4.0), (system_at - 6.0, system_at + system + 6.0)].into_iter().for_each(|(from, to)| string_of_lamps(g, part(from, to), look.radius, edge));
            }
        }
        // What a click does, behind the icons.
        let tap = self.tap.filter(|_| self.state.tap > 0);
        let light = tone(g.light, 1.0);
        g.clipped(whole, || {
            if self.state.tap == SPOT && let Some((Kind::Dock, x, y)) = self.pointer {
                g.glow(x, y, 64.0, Color { a: 0.35 + 0.45 * tap.map_or(0.0, |t| 1.0 - t.t), ..light });
            }
            let Some(Tap { x, y, t, .. }) = tap else { return };
            tap_effect(g, self.state.tap, x, y, t, &ink, light);
        });
        let mut hits = vec![];
        let mut label: Option<(f32, &str)> = None;
        // `x` and `wide` go along the dock, so from top to bottom when it stands.
        let mut x = first;
        let shelf = look.shape == Shape::Shelf && edge == 0;
        let floor = dock_top + 33.0;
        let compact = self.field() < FIELD;
        let along = |r: &Rect| if stands { (r.top + r.bottom) / 2.0 } else { (r.left + r.right) / 2.0 };
        let mut button = |x: &mut f32, wide: f32, action: Action, name: Option<&'static str>| {
            let area = if stands { rect(dock_left + inset, *x, depth - 2.0 * inset, wide) } else { rect(*x, dock_top + inset, wide, depth - 2.0 * inset) };
            *x += wide;
            let app = matches!(action, Action::Item(_));
            let start = name == Some("Start") || action == Action::Finder;
            let special = start && !self.state.liquid() && look.start(g, area, whole, !stands);
            // The bottoms of the flag, field and icons meet the same plane of glass.
            let area = if shelf && !matches!(action, Action::Source | Action::Media(_)) {
                let up = if start { 1.0 } else if app { 2.0 } else if matches!(action, Action::Search) { 3.0 } else { 4.0 };
                Rect { top: area.top - up, bottom: area.bottom - up, ..area }
            } else { area };
            // A layered window needs one alpha step to catch clicks through a transparent icon.
            // Keep the gaps between groups completely clear, including above the shelf.
            let hit = match edge {
                0 => Rect { bottom: height, ..area },
                1 => Rect { top: 0.0, ..area },
                2 => Rect { left: 0.0, ..area },
                _ => Rect { right: width, ..area },
            };
            if look.is_airy() || look.parts != Parts::Whole {
                g.fill(hit, 0.0, tone([0.5; 3], 1.0 / 255.0));
            }
            let slot = look.tiles == Tile::Slot;
            let (gap, out) = if slot { (0.0, 4.0) } else { (((wide - 36.0) / 2.0).clamp(1.0, 4.0), 0.0) };
            let tile = if stands { rect(area.left - out, area.top + gap, area.right - area.left + 2.0 * out, wide - 2.0 * gap) }
                else { rect(area.left + gap, area.top - out, wide - 2.0 * gap, area.bottom - area.top + 2.0 * out) };
            // Too narrow for a tile while the program is on its way in.
            if !(look.name == "Liquid Glass" && self.state.liquid()) && !special && !own && wide > 16.0 && (app || !look.only_apps && (start || compact && matches!(action, Action::Search))) {
                let (open, front) = if let Action::Item(i) = action { (!self.items[i].windows.is_empty(), self.items[i].windows.contains(&self.front)) } else { (false, false) };
                look.tile(g, tile, open, front);
            }
            if self.pointed(Kind::Dock, &hit) && !self.state.no_hover && wide > 16.0 && !matches!(action, Action::Search) {
                match self.state.behind() {
                    1 | 2 if app => {
                        let d = 36.0f32.min(depth - 4.0);
                        let spot = rect((area.left + area.right - d) / 2.0, (area.top + area.bottom - d) / 2.0, d, d);
                        g.fill(spot, if self.state.square { 0.0 } else { d / 2.0 }, ink(0.13));
                    }
                    0 if slot => g.fill(tile, 0.0, ink(0.14)),
                    0 if app && (own || look.tile.a > 0.0) && look.tiles != Tile::Slant => g.fill(tile, look.tile_radius, ink(0.11)),
                    _ => {}
                }
            }
            if self.pointed(Kind::Dock, &hit) || self.keyboard == Some((Kind::Dock, hits.len())) {
                label = name.map(|n| (along(&area), n)).or(label);
            }
            hits.push((hit, action));
            area
        };

        // The dock of the macOS layout begins with Finder there, and the others with Start.
        let start = if self.state.mac() {
            button(&mut x, self.start_width(), Action::Finder, Some(t("Filhanteraren")))
        } else { button(&mut x, self.start_width(), Action::Search, Some("Start")) };
        let flag = || {
            // A plain folder for the file manager.
            let paint = || if self.state.mac() { self.own_icons.draw(g, start, mac_icons::FILES) } else if self.state.liquid() { self.own_icons.draw(g, start, mac_icons::START) } else { look.logo(g, start) };
            if self.start_lift.at == 0.0 && self.start_play.at == 0.0 || start.right - start.left > 60.0 {
                return paint();
            }
            let p = pose(self.state.play, self.state.play != 3 && (!own || !self.state.square), self.start_lift.at, self.start_play.at);
            let rise = p.away + (p.high - ICON) * 0.5;
            let offset = match edge {
                0 => (p.along, -rise),
                1 => (p.along, rise),
                2 => (rise, p.along),
                _ => (-rise, p.along),
            };
            let center = ((start.left + start.right) * 0.5, (start.top + start.bottom) * 0.5);
            g.transformed(center, (p.wide / ICON, p.high / ICON), offset, p.turn, paint);
        };
        flag();
        // Dark on a light desktop and light on a dark one, and the same for every app.
        let dark_marks = self.state.liquid() && g.ambient_light(match edge {
            0 => rect(whole.left, whole.bottom - 8.0, whole.right - whole.left, 6.0),
            1 => rect(whole.left, whole.top + 2.0, whole.right - whole.left, 6.0),
            2 => rect(dock_left + 2.0, 0.0, 6.0, height),
            _ => rect(dock_left + depth - 8.0, 0.0, 6.0, height),
        }) > 0.30;
        if self.state.mac() { mac::running(g,start,edge,dark_marks); }
        if shelf {
            g.reflection(start, floor, flag);
        }
        x += 4.0;
        if !self.state.no_field && !self.state.liquid() {
            let field = button(&mut x, self.field(), Action::Search, compact.then_some(t("Sök")));
            if compact {
                g.symbol("\u{E721}", field, 15.0, ink(0.9));
            } else {
                let paint_field = || {
                    let [red, green, blue] = look.field(g, field, self.searching || !self.state.no_hover && self.pointed(Kind::Dock, &field), self.searching);
                    let words = |a: f32| Color { r: red, g: green, b: blue, a };
                    let glass = self.searching && look.field == look::Field::Soft;
                    g.symbol("\u{E721}", rect(field.left + 8.0, field.top, 20.0, field.bottom - field.top), 12.0, if glass { tone(g.light, 1.0) } else { words(0.84) });
                    let query = Some(self.search.query.as_str()).filter(|q| self.searching && !q.is_empty());
                    g.text(query.unwrap_or(t("Sök")), rect(field.left + 33.0, field.top, FIELD - 46.0, field.bottom - field.top), 12.5, 400, Align::Left, words(if query.is_some() { 1.0 } else { 0.84 }));
                };
                paint_field();
                if shelf {
                    g.reflection(field, floor, paint_field);
                }
            }
        }
        x = apps_at;

        // An icon that grows under the pointer is drawn last, so that the marks around its neighbours and itself do not cut through it.
        let mut lifted: Vec<Box<dyn Fn() + '_>> = vec![];
        let row = self.shown_items();
        let mut puffs = vec![];
        let mut pass = |x: &mut f32, after: usize| for ghost in self.ghosts.iter().filter(|ghost| ghost.after.min(row.len()) == after) {
            let wide = ghost.room.at.max(0.0) * STEP;
            puffs.push((*x + wide / 2.0, ghost));
            *x += wide;
        };
        for (n, &i) in row.iter().enumerate() {
            pass(&mut x, n);
            let item = &self.items[i];
            let grown = self.room_of(&item.program);
            let area = button(&mut x, STEP * grown, Action::Item(i), None);
            let active = item.windows.contains(&self.front);
            let middle = along(&area);
            // Grows away from the edge of the screen under the pointer. Above 1 it is hopping, because its program has just been started.
            let (lift, play) = (item.lift.at, item.play.at);
            // In a circle or on a tile it stays in the middle, and only a little larger so that it fits.
            let round = self.state.play != 3 && (!own || !self.state.square);
            let still = lift == 0.0 && play == 0.0;
            let pose = if still { Pose { wide: ICON, high: ICON, away: 0.0, along: 0.0, turn: 0.0, pivot: 0.5 } } else { pose(self.state.play, round, lift, play) };
            let size = if slim { 22.0 } else { ICON };
            let baseline = (depth - 2.0 * inset + size) / 2.0;
            let (wide, high, away) = (pose.wide * size / ICON, pose.high * size / ICON, pose.away * size / ICON);
            let side = if still && !self.row_moves() { (middle - size / 2.0).round() } else { middle - wide / 2.0 + pose.along };
            let place = match edge {
                0 => rect(side, area.top + baseline - high - away, wide, high),
                1 => rect(side, area.bottom - baseline + away, wide, high),
                2 => rect(area.right - baseline + away, side, high, wide),
                _ => rect(area.left + baseline - high - away, side, high, wide),
            };
            // A click bounces the icon, or lifts it while the ones beside it step aside.
            let (rise, aside, squash) = match tap {
                Some(tap) if self.state.tap == 3 && tap.item == Some(i) => (0.0, 0.0, 1.0 - 0.24 * (1.0 - tap.t).powi(2) * (tap.t * 10.0).cos()),
                Some(tap) if self.state.tap == 6 => {
                    let (wave, from) = ((tap.t * std::f32::consts::PI).sin(), if stands { tap.y } else { tap.x });
                    let d = middle - from;
                    if tap.item == Some(i) { (10.0 * wave, 0.0, 1.0) } else if d.abs() < STEP * 1.6 { (0.0, d.signum() * 6.0 * wave, 1.0) } else { (0.0, 0.0, 1.0) }
                }
                _ => (0.0, 0.0, 1.0),
            };
            let rise = rise + item.hop;
            let squash = squash * grown.min(1.0);
            let place = if (rise, aside, squash) == (0.0, 0.0, 1.0) {
                place
            } else {
                let (dx, dy) = match edge {
                    0 => (aside, -rise),
                    1 => (aside, rise),
                    2 => (rise, aside),
                    _ => (-rise, aside),
                };
                let (w, h) = ((place.right - place.left) * squash, (place.bottom - place.top) * squash);
                rect((place.left + place.right - w) / 2.0 + dx, (place.top + place.bottom - h) / 2.0 + dy, w, h)
            };
            if self.carried == Some(i) {
                g.fill(rect(area.left + 1.0, area.top + 1.0, area.right - area.left - 2.0, area.bottom - area.top - 2.0), 10.0, ink(0.18)); // held
            }
            let paint = move || match if self.state.liquid() { item.big.as_ref().or(item.icon.as_ref()) }
                else if still {item.icon.as_ref()} else {item.big.as_ref()} {
                Some(icon) if self.state.liquid() => mac::app_tile(g,place,icon),
                Some(icon) => g.icon(icon, place),
                None => g.symbol("\u{E7C3}", place, 18.0, ink(0.9)),
            };
            let icon = move || if pose.turn != 0.0 { g.tilted(pose.turn, (place.left + place.right) / 2.0, place.top + (place.bottom - place.top) * pose.pivot, paint) } else { paint() };
            if shelf {
                g.reflection(area, floor, icon);
            }
            if still { icon() } else { lifted.push(Box::new(icon)) }
            if grown < 0.5 {
                // No room for a mark yet.
            } else if !item.windows.is_empty() && self.state.liquid() {
                mac::running(g,area,edge,dark_marks);
            } else if !item.windows.is_empty() && !own {
                look.mark(g, if shelf { Rect { top: area.top + 2.0, bottom: area.bottom + 2.0, ..area } } else { area }, edge, active);
            } else if !item.windows.is_empty() {
                let wide = if active { 16.0 } else { 5.0 };
                let line = match edge {
                    0 => rect(middle - wide / 2.0, area.bottom - 3.0, wide, 3.0),
                    1 => rect(middle - wide / 2.0, area.top, wide, 3.0),
                    2 => rect(area.left, middle - wide / 2.0, 3.0, wide),
                    _ => rect(area.right - 3.0, middle - wide / 2.0, 3.0, wide),
                };
                g.fill(line, 1.5, if active { tone(g.light, 1.0) } else { white(0.55) });
            }
        }
        lifted.iter().for_each(|icon| icon());
        pass(&mut x, row.len());
        // What has left shrinks and becomes a small cloud that spreads and thins out.
        for (middle, ghost) in puffs {
            let (t, across) = (ghost.t, if stands { dock_left } else { dock_top } + depth / 2.0);
            let (cx, cy) = if stands { (across, middle) } else { (middle, across) };
            let size = if slim { 22.0 } else { ICON } * (1.0 + 0.6 * t - 5.5 * t * t).max(0.0);
            if let Some(icon) = ghost.icon.as_ref().filter(|_| size > 1.0) {
                g.picture(icon, rect(cx - size / 2.0, cy - size / 2.0, size, size), 0.0, (1.0 - 1.6 * t).clamp(0.0, 1.0));
            }
            let spread = 1.0 - (1.0 - t).powi(3);
            let smoke = |alpha: f32| ink(alpha * (t * 4.0).min(1.0) * (1.0 - t));
            g.glow(cx, cy, 10.0 + 10.0 * spread, smoke(0.6));
            for i in 0..7 {
                let (sin, cos) = (i as f32 * std::f32::consts::TAU / 7.0 + 0.3).sin_cos();
                let (away, r) = ((4.0 + 13.0 * spread) * [1.0, 0.75, 0.9][i % 3], 7.0 + 5.0 * spread * [0.6, 1.0][i % 2]);
                g.glow(cx + cos * away, cy + sin * away, r, smoke(0.75));
            }
        }
        x = system_at;
        if let Some(song) = self.song.as_ref().filter(|_| self.song_room() > 0.0) {
            let pad = if slim { 3.0 } else { 5.0 };
            // On the shelf it stands behind the edge, where there is room for one line.
            let (top, high) = if shelf { (dock_top + 2.0, 26.0) } else { (dock_top + pad, depth - 2.0 * pad) };
            let all = rect(x, top, SONG + 68.0, high);
            g.fill(all, 10.0, Color { a: 0.34, ..self.cover_color.unwrap_or(tone(g.light, 1.0)) });
            g.outline(rect(all.left + 0.5, all.top + 0.5, SONG + 67.0, high - 1.0), 9.5, white(0.12), 1.0);
            let place = button(&mut x, SONG, Action::Source, None);
            let cover = rect(place.left + 4.0, all.top + 4.0, high - 8.0, high - 8.0);
            match &self.cover {
                Some(bitmap) => g.picture(bitmap, cover, 6.0, 1.0),
                None => g.symbol("\u{E8D6}", cover, 14.0, ink(0.9)),
            }
            let line = |y, h, size, weight, text: &str, alpha| g.text(text, rect(cover.right + 8.0, all.top + y, SONG - 42.0, h), size, weight, Align::Left, ink(alpha));
            if slim || shelf || song.artist.is_empty() {
                line(0.0, high, 12.0, 600, &song.title, 1.0);
            } else {
                line(3.0, 15.0, 11.5, 600, &song.title, 1.0);
                line(17.0, 14.0, 10.5, 400, &song.artist, 0.8);
            }
            for (symbol, command) in [(if song.playing { "\u{E769}" } else { "\u{E768}" }, Command::Toggle), ("\u{E893}", Command::Next)] {
                let place = button(&mut x, 34.0, Action::Media(command), None);
                g.symbol(symbol, Rect { top: all.top, bottom: all.bottom, ..place }, 13.0, ink(0.95));
            }
            x += 8.0;
        }
        if self.state.liquid() {
            let separator = if stands { rect(dock_left + 9.0, x - 5.0, depth - 18.0, 1.0) } else { rect(x - 5.0, dock_top + 9.0, 1.0, depth - 18.0) };
            g.fill(separator, 0.5, white(0.35));
            let settings = button(&mut x, STEP, Action::Settings, Some(t("Inställningar")));
            self.own_icons.draw(g, settings, mac_icons::SETTINGS);
            let folder = button(&mut x, STEP, Action::MacOpen("shell:Downloads"), Some(t("Hämtade filer")));
            self.own_icons.draw(g, folder, mac_icons::DOWNLOADS);
            if !self.state.no_bin {
                let bin = button(&mut x, STEP, Action::Bin, Some(t("Papperskorg")));
                self.own_icons.draw(g, bin, if self.bin_full { mac_icons::FULL_TRASH } else { mac_icons::TRASH });
            }
            if !self.state.mac() {
                let quick = button(&mut x, STEP, Action::Quick, Some(t("Snabbval")));
                self.own_icons.draw(g, quick, mac_icons::QUICK);
            }
        } else {
        // Bubbles belong to launchers. Leave the system symbols and clock unframed.
        if look.parts == Parts::Loose && (look.tiles == Tile::Bubble || self.state.no_tiles) {
            g.floating.set(true);
        }
        let last = system_at + system;
        if !own && !look.only_apps && look.tiles != Tile::Bubble && last > x {
            let (out, from) = if look.tiles == Tile::Slot { (0.0, 0.0) } else { (4.0, 0.0) };
            look.tile(g, if stands { rect(dock_left + out, x - from, depth - 2.0 * out, last - x) } else { rect(x - from, dock_top + out, last - x, depth - 2.0 * out) }, false, false);
        }
        if !self.tray.is_empty() {
            let small = button(&mut x, 30.0, Action::Tray, Some(t("Program i bakgrunden")));
            g.symbol(["\u{E70E}", "\u{E70D}", "\u{E76C}", "\u{E76B}"][edge], small, 12.0, ink(0.9));
        }
        let tools = button(&mut x, 34.0, Action::Toolbox, Some(t("Verktyg")));
        g.symbol("\u{E90F}", tools, 15.0, ink(0.9));
        let quick = button(&mut x, 34.0, Action::Quick, Some(t("Snabbval")));
        // Sliders, not a globe: Windows shows a globe when there is no internet.
        g.symbol(if self.status.online { "\u{E9E9}" } else { "\u{E783}" }, quick, 15.0, ink(0.9));
        let speaker = button(&mut x, 34.0, Action::Mixer, Some(t("Ljud")));
        g.symbol(speaker_symbol(self.status.volume), speaker, 15.0, ink(0.9));
        if let Some((percent, charging)) = self.status.battery {
            let color = if charging || percent > 20 { ink(0.9) } else { Color { r: 1.0, g: 0.5, b: 0.45, a: 1.0 } };
            let place = button(&mut x, 44.0, Action::Quick, Some(t("Batteri")));
            g.text(&format!("{percent}%"), place, if stands { 11.5 } else { 12.5 }, 500, Align::Center, color);
        }
        let bell = button(&mut x, 34.0, Action::Notices, Some(t("Aviseringar")));
        g.symbol("\u{EA8F}", bell, 15.0, ink(0.9));
        if !self.state.no_bin {
            let bin = button(&mut x, 34.0, Action::Bin, Some(t("Papperskorg")));
            g.symbol("\u{E74D}", bin, 15.0, ink(0.9));
            if self.bin_full {
                let (cx, cy) = ((bin.left + bin.right) / 2.0 + 6.0, (bin.top + bin.bottom) / 2.0 - 7.0);
                g.fill(rect(cx - 3.0, cy - 3.0, 6.0, 6.0), 3.0, tone(g.light, 1.0));
            }
        }

        if self.shows_time() {
            let clock = button(&mut x, TIME, Action::Notices, None);
            // A thin band has no room for the date.
            g.text(&format!("{:02}:{:02}", self.now.wHour, self.now.wMinute), rect(clock.left, clock.top + if slim { (depth - 2.0 * inset - 17.0) / 2.0 } else if shelf { 1.0 } else { 2.0 }, TIME - 8.0, 17.0), 12.5, 600, Align::Right, ink(0.95));
            if !slim {
                g.text(&format!("{:04}-{:02}-{:02}", self.now.wYear, self.now.wMonth, self.now.wDay), rect(clock.left, clock.top + if shelf { 16.0 } else { 18.0 }, TIME - 8.0, 15.0), 10.5, 400, Align::Right, ink(0.8));
            }
        }

        }
        // Names of programs, looked up here because they live as long as the list itself.
        for (area, action) in &hits {
            if let Action::Item(i) = action
                && (self.pointed(Kind::Dock, area) || self.keyboard.is_some_and(|(k, n)| k == Kind::Dock && hits.get(n).is_some_and(|h| h.1 == *action)))
            {
                label = Some((along(area), &self.items[*i].name));
            }
        }
        // The dock lies above a menu, so its name would cover the menu.
        if let Some((middle, name)) = label.filter(|_| self.menu.is_empty() && !self.glancing) {
            let wide = name.chars().count() as f32 * 7.2 + 24.0;
            let r = if stands {
                let wide = wide.min(NAME - 14.0);
                rect(if edge == 2 { depth + 10.0 } else { NAME - 10.0 - wide }, (middle - 13.0).clamp(4.0, height - 30.0), wide, 26.0)
            } else {
                // At the ends of the screen the empty space beside the dock lies outside.
                let room = |end: usize| if long || self.state.along() == end { SIDE } else { 4.0 };
                let wide = wide.min(width - 2.0 * SIDE);
                rect((middle - wide / 2.0).clamp(room(0), width - wide - room(2)), if edge == 1 { dock_top + depth + 8.0 } else { 4.0 }, wide, 26.0)
            };
            if self.over_dock.iter().any(|p| p.left < r.right && r.left < p.right && p.top < r.bottom && r.top < p.bottom) {
                return hits; // only its edge would stick out from behind the panel
            }
            if self.state.liquid() && !stands {
                mac::bubble(g, r, middle.clamp(r.left + 14., r.right - 14.), edge != 1, name);
                return hits;
            }
            let (back, words) = if own { (Color { r: 0.075, g: 0.085, b: 0.11, a: 0.94 }, white(1.0)) } else { (Color { a: 0.97, ..look.card.back }, tone(look.card.ink, 1.0)) };
            let radius = 8.0 * if self.state.corners == 0 { 0.0 } else { (look.card.radius / 16.0).min(1.5) };
            g.floating.set(false);
            g.fill(r, radius, back);
            g.outline(rect(r.left + 0.5, r.top + 0.5, r.right - r.left - 1.0, 25.0), (radius - 0.5).max(0.0), tone(g.light, 0.28), 1.0);
            g.text(name, rect(r.left + 8.0, r.top, r.right - r.left - 16.0, 26.0), 12.0, 500, Align::Center, words);
        }
        hits
    }

    fn search_panel(&self, g: &Gfx) -> Hits {
        let r = self.card(g, Kind::Search);
        let search = &self.search;
        let mut hits = vec![];
        let field = rect(r.left + 40.0, r.top, r.right - r.left - 80.0, 38.0);
        if search.spotlight || self.state.mac() {
            // Only the words on the glass, with neither a frame nor buttons.
            let words = rect(r.left + 46., r.top, r.right - r.left - 56., 38.);
            g.symbol("\u{E721}", rect(r.left, r.top, 32., 38.), 21., white(0.92));
            if search.query.is_empty() {
                g.text(if search.spotlight { "Spotlight" } else { t("Appar") }, words, 22., 400, Align::Left, white(0.62));
            } else {
                g.text(&search.query, words, 22., 400, Align::Left, white(1.));
            }
            if self.caret {
                let x = if search.query.is_empty() { 0. } else { g.width(&search.query, 22., 400).min(words.right - words.left - 4.) + 1. };
                g.fill(rect(words.left - 2. + x, r.top + 7., 2., 25.), 1., tone(mac_settings::BLUE, 1.));
            }
            if self.is_grid() {
                if !search.spotlight { self.mac_apps(g, &mut hits, r); }
                return hits;
            }
            g.fill(rect(r.left - 2., field.bottom + 4., r.right - r.left + 4., 0.8), 0., white(0.16));
        } else {
        for (x, symbol, action) in [(r.left - 4.0, "\u{E713}", Action::Settings), (r.right - 34.0, "\u{E7E8}", Action::PowerMenu)] {
            let place = rect(x, field.top, 38.0, 38.0);
            if self.pointed(Kind::Search, &place) {
                g.fill(rect(x + 2.0, field.top + 2.0, 34.0, 34.0), 10.0, tone([0.55; 3], 0.22));
            }
            g.symbol(symbol, place, 16.0, white(0.95));
            hits.push((place, action));
        }
        g.fill(field, 19.0, white(0.10));
        g.outline(rect(field.left + 0.75, field.top + 0.75, field.right - field.left - 1.5, 36.5), 18.25, tone(g.light, 0.85), 1.5);
        // While a folder is named the field is for that, and a name that is not taken is said by its edge.
        if search.naming.as_ref().is_some_and(|n| n.bad) {
            g.outline(rect(field.left + 0.75, field.top + 0.75, field.right - field.left - 1.5, 36.5), 18.25, Color { r: 1.0, g: 0.5, b: 0.45, a: 1.0 }, 2.0);
        }
        g.symbol(if search.naming.is_some() { "\u{E8B7}" } else { "\u{E721}" }, rect(field.left + 10.0, field.top, 26.0, 38.0), 14.0, tone(g.light, 1.0));
        if search.naming.is_some() {
            hits.push((field, Action::NameField));
        }
        let text = rect(field.left + 44.0, field.top, field.right - field.left - 62.0, 38.0);
        let typed = search.naming.as_ref().map_or(&search.query, |naming| &naming.text);
        if typed.is_empty() {
            let asks = if search.naming.is_some() { t("Namnet på mappen") } else if self.state.mac() { t("Sök appar och inställningar") } else { t("Sök program, filer och webben") };
            g.text(asks, text, 14.5, 400, Align::Left, white(0.55));
            if self.caret {
                g.fill(rect(text.left - 3.0, text.top + 10.0, 2.0, 18.0), 1.0, tone(g.light, 1.0));
            }
        } else {
            g.text(&format!("{typed}{}", if self.caret { "|" } else { "" }), text, 14.5, 400, Align::Left, white(1.0));
        }
        }
        if self.is_grid() {
            let area = Rect { top: field.bottom, left: r.left - 4.0, right: r.right + 4.0, ..r };
            match self.search.open.as_ref().or(self.search.closing.as_ref()).and_then(|id| self.folder(id)) {
                None => _ = self.grid(g, &mut hits, area),
                Some(folder) => {
                    // Nothing behind an open folder is pressed, one that is shrinking takes no more presses, and the words behind the sheet are under it on purpose.
                    let open = self.search.open.is_some();
                    #[cfg(test)]
                    let heard = g.hears.replace(false);
                    let mut unused = vec![];
                    let tile = self.grid(g, if open { &mut unused } else { &mut hits }, area);
                    #[cfg(test)]
                    g.hears.set(heard);
                    let mut presses = vec![];
                    self.folder_sheet(g, &mut presses, field, area, tile, folder);
                    if open {
                        hits.append(&mut presses);
                    }
                }
            }
        }
        if search.results.is_empty() && !self.is_grid() {
            g.text(t("Inget hittades"), rect(r.left + 44.0, field.bottom + 8.0, r.right - r.left - 60.0, ROW), 14.0, 400, Align::Left, white(0.6));
        }
        for (i, found) in search.results.iter().enumerate().skip(search.scroll).take(ROWS).filter(|_| !self.is_grid()) {
            let row = rect(r.left - 4.0, field.bottom + 8.0 + (i - search.scroll) as f32 * ROW, r.right - r.left + 8.0, ROW);
            if i == search.chosen || self.pointed(Kind::Search, &row) {
                g.fill(rect(row.left, row.top + 1.0, row.right - row.left, ROW - 2.0), if search.spotlight || self.state.mac() { 13.0 } else { 10.0 }, white(if i == search.chosen { 0.11 } else { 0.06 }));
            }
            let place = rect(row.left + 9.0, row.top + 8.0, 28.0, 28.0);
            match &found.icon {
                Some(icon) => g.picture(icon, place, 0.0, 1.0),
                None => g.symbol(found.symbol, place, 16.0, white(0.85)),
            }
            let room = row.right - row.left - 60.0;
            g.text(&found.name, rect(row.left + 48.0, row.top, room, ROW), 14.0, 400, Align::Left, white(0.97));
            hits.push((row, Action::Result(i)));
        }
        if let Some((found, (_, x, y))) = search.carried.as_ref().and_then(|carried| search.results.iter().find(|r| r.target == *carried)).zip(self.pointer.filter(|p| p.0 == Kind::Search)) {
            let place = rect(x - 23.0, y - 23.0, 46.0, 46.0);
            match &found.icon {
                Some(picture) => g.picture(picture, place, 0.0, 0.92),
                None => g.symbol(found.symbol, place, 26.0, white(0.9)),
            }
        }
        if search.power {
            let choices = [("\u{E72E}", t("Lås"), Power::Lock), ("\u{E708}", t("Vila"), Power::Sleep), ("\u{E72C}", t("Starta om"), Power::Restart), ("\u{E7E8}", t("Stäng av"), Power::Off)];
            let list = rect(r.right + 4.0 - 190.0, field.bottom + 6.0, 190.0, choices.len() as f32 * LINE + 12.0);
            let back = if self.state.look == 0 || !self.state.style_all { Color { r: 0.085, g: 0.095, b: 0.125, a: 1.0 } } else { Color { a: 1.0, ..LOOKS[self.state.look].card.back } };
            g.fill(list, 14.0, back);
            g.outline(list, 14.0, tone(g.light, 0.45), 1.0);
            for (i, (symbol, text, power)) in choices.into_iter().enumerate() {
                let row = rect(list.left + 6.0, list.top + 6.0 + i as f32 * LINE, 178.0, LINE);
                if self.pointed(Kind::Search, &row) {
                    g.fill(row, 9.0, white(0.12));
                }
                g.symbol(symbol, rect(row.left + 6.0, row.top, 28.0, LINE), 14.0, tone(g.light, 1.0));
                g.text(text, rect(row.left + 42.0, row.top, 130.0, LINE), 13.5, 400, Align::Left, white(0.97));
                hits.insert(i, (row, Action::Power(power))); // before the programs behind it
            }
        }
        hits
    }

    /// Height of the pinned programs with their heading.
    fn pin_area(&self) -> f32 {
        if self.search.pins == 0 { 0.0 } else { 28.0 + self.search.pins.div_ceil(COLUMNS) as f32 * TILE + 4.0 }
    }

    /// The open folder, on a sheet that lies over Start where its tile is.
    fn folder_sheet(&self, g: &Gfx, hits: &mut Hits, field: Rect, r: Rect, tile: Option<Rect>, folder: &Shown) {
        let search = &self.search;
        let members = &folder.members;
        // It grows out of its square, and what is in it comes when there is room.
        let out = search.unfold.at.clamp(0.0, 1.05);
        let fade = ((out - 0.7) / 0.3).clamp(0.0, 1.0);
        let veil = rect(r.left, field.bottom + 4.0, r.right - r.left, r.bottom - field.bottom - 4.0);
        g.fill(veil, self.corner(14.0), Color { r: 0.0, g: 0.0, b: 0.0, a: 0.30 * out.min(1.0) });
        let rows = members.len().div_ceil(COLUMNS);
        // With two rows of folders it covers both of them, so that no edge runs through the second.
        let below = search.lines.iter().filter(|line| line.high == TILE).count() as f32;
        let high = (46.0 + rows.min(FOLDER_ROWS) as f32 * TILE + 10.0).max((2.0 * HEAD + below * TILE).min(r.bottom - r.top - 10.0 - self.pin_area()));
        let lowest = (r.bottom - high).max(field.bottom + 8.0);
        // It begins where the heading of the folders does, so that no edge of it runs through the names of the pinned programs above.
        let top = (r.top + 10.0 + self.pin_area()).clamp(field.bottom + 8.0, lowest);
        let sheet = rect(r.left, top, r.right - r.left, high);
        let back = if self.state.look == 0 || !self.state.style_all { Color { r: 0.085, g: 0.095, b: 0.125, a: 1.0 } } else { Color { a: 1.0, ..LOOKS[self.state.look].card.back } };
        let from = tile.map_or(sheet, |tile| rect((tile.left + tile.right) / 2.0 - 25.0, tile.top + 3.0, 50.0, 50.0));
        let grown = |a: f32, b: f32| a + (b - a) * out;
        let shape = Rect { left: grown(from.left, sheet.left), top: grown(from.top, sheet.top), right: grown(from.right, sheet.right), bottom: grown(from.bottom, sheet.bottom) };
        g.fill(shape, self.corner(14.0), back);
        g.outline(shape, self.corner(14.0), tone(g.light, 0.45), 1.0);
        // Nothing of it is seen outside the sheet while that is still on its way.
        g.clipped(shape, || {
            g.text(&folder.name, rect(sheet.left + 16.0, sheet.top + 10.0, 320.0, 26.0), 15.0, 600, Align::Left, white(0.97 * fade));
            let wide = (sheet.right - sheet.left - 12.0) / COLUMNS as f32;
            for (n, i) in members.iter().enumerate().skip(search.inner * COLUMNS).take(FOLDER_ROWS * COLUMNS) {
                let row = n / COLUMNS - search.inner;
                let tile = rect(sheet.left + 6.0 + (n % COLUMNS) as f32 * wide + 1.0, sheet.top + 46.0 + row as f32 * TILE, wide - 2.0, TILE - 2.0);
                if *i == search.chosen || self.pointed(Kind::Search, &tile) {
                    g.fill(tile, self.corner(12.0), white(if *i == search.chosen { 0.12 } else { 0.07 } * fade));
                }
                self.program_tile(g, &search.results[*i], tile, fade * self.faded(&search.results[*i].target));
                hits.push((tile, Action::Result(*i)));
            }
            // How far down the folder has been scrolled.
            if rows > FOLDER_ROWS {
                let all = FOLDER_ROWS as f32 * TILE;
                let from = sheet.top + 46.0 + all * search.inner as f32 / rows as f32;
                g.fill(rect(sheet.right - 6.0, from, 3.0, all * FOLDER_ROWS as f32 / rows as f32), self.corner(1.5), white(0.3 * fade));
            }
        });
        hits.push((sheet, Action::Sheet));
        hits.push((veil, Action::CloseFolder));
    }

    /// How much is seen of a program's place while it is carried away from it.
    fn faded(&self, target: &str) -> f32 {
        if self.search.carried.as_deref() == Some(target) { 0.3 } else { 1.0 }
    }

    /// The icon of a program over its name.
    fn program_tile(&self, g: &Gfx, found: &Found, tile: Rect, fade: f32) {
        let place = rect(((tile.left + tile.right - BIG) / 2.0).round(), tile.top + 9.0, BIG, BIG);
        match &found.icon {
            Some(picture) => g.picture(picture, place, 0.0, fade),
            None => g.symbol(found.symbol, place, BIG * 0.55, white(0.6 * fade)),
        }
        g.text(&found.name, rect(tile.left + 5.0, tile.top + 54.0, tile.right - tile.left - 10.0, 20.0), 12.0, 400, Align::Center, white(0.92 * fade));
    }

    /// A folder: a small square with the four programs used most in it, over its name.
    fn folder_tile(&self, g: &Gfx, folder: &Shown, tile: Rect) {
        let mid = ((tile.left + tile.right) / 2.0).round();
        // It swells for a moment when something lands in it.
        let swell = self.search.pop.as_ref().filter(|pop| pop.0 == folder.id).map_or(0.0, |pop| pop.1.at * 4.0);
        let square = rect(mid - 25.0 - swell, tile.top + 4.0 - swell, 50.0 + 2.0 * swell, 50.0 + 2.0 * swell);
        let over = self.search.carried.is_some() && self.pointed(Kind::Search, &tile);
        g.fill(square, self.corner(12.0), if over { tone(g.light, 0.22) } else { white(0.08) });
        g.outline(square, self.corner(12.0), if over { tone(g.light, 0.95) } else { white(0.16) }, if over { 1.5 } else { 1.0 });
        for (n, i) in folder.members.iter().take(4).enumerate() {
            // Half the size that the icons are made in, which scales down cleanly.
            let place = rect(square.left + 4.0 + (n % 2) as f32 * 22.0, square.top + 4.0 + (n / 2) as f32 * 22.0, 20.0, 20.0);
            match &self.search.results[*i].icon {
                Some(picture) => g.picture(picture, place, 0.0, 1.0),
                None => g.symbol(self.search.results[*i].symbol, place, 11.0, white(0.6)),
            }
        }
        // In a row of eight the longest names need the whole tile and a slightly smaller letter.
        let (side, size) = if tile.right - tile.left < 85.0 { (0.0, 11.5) } else { (5.0, 12.0) };
        g.text(&folder.name, rect(tile.left + side, tile.top + 57.0, tile.right - tile.left - 2.0 * side, 20.0), size, 400, Align::Center, white(0.92));
    }

    /// The pinned programs, and below them the folders and every program from A to Z. Answers where the tile of the open folder is.
    fn grid(&self, g: &Gfx, hits: &mut Hits, r: Rect) -> Option<Rect> {
        let search = &self.search;
        let modal = search.open.is_some();
        let mut opened = None;
        let title = |text: &str, top: f32| g.text(text, rect(r.left + 8.0, top, 300.0, 20.0), 13.0, 600, Align::Left, white(0.80));
        let behind = |area: Rect, i: usize, round: f32| if !modal && (i == search.chosen || self.pointed(Kind::Search, &area)) {
            g.fill(area, round, white(if i == search.chosen { 0.12 } else { 0.07 }));
        };
        let icon = |found: &Found, place: Rect, fade: f32| match &found.icon {
            Some(picture) => g.picture(picture, place, 0.0, fade),
            None => g.symbol(found.symbol, place, (place.right - place.left) * 0.55, white(0.6 * fade)),
        };
        if search.pins > 0 {
            title(t("Fästa"), r.top + 10.0);
            let wide = (r.right - r.left) / COLUMNS as f32;
            for (i, found) in search.results.iter().enumerate().take(search.pins) {
                let tile = rect(r.left + (i % COLUMNS) as f32 * wide + 1.0, r.top + 34.0 + (i / COLUMNS) as f32 * TILE, wide - 2.0, TILE - 2.0);
                behind(tile, i, 12.0);
                self.program_tile(g, found, tile, self.faded(&found.target));
                hits.push((tile, Action::Result(i)));
            }
        }
        let head = r.top + 10.0 + self.pin_area();
        let heading = |text: &str, hint: &str, top: f32, side: f32| {
            title(text, top);
            g.text(hint, rect(r.left + 200.0, top, r.right - r.left - 208.0 - side, 20.0), 11.5, 400, Align::Right, white(0.5));
        };
        // Without folders the one heading stays where it is.
        if search.folders.is_empty() {
            heading(t("Alla program"), t("Högerklicka på en app för att lägga den i dockan"), head, 0.0);
        }
        // The letters that there are, at the side: a click goes to their programs.
        let top = head + HEAD;
        let letters: Vec<(usize, char)> = search.lines.iter().enumerate().filter_map(|(i, line)| Some((i, line.letter?))).collect();
        let all = LINES as f32 * LINE_HIGH;
        let high = (all / letters.len().max(1) as f32).min(17.0);
        let here = letters.iter().rposition(|l| l.0 <= search.scroll).unwrap_or(0);
        // Not beside an open folder, whose edge would run through one of them.
        for (n, (line, letter)) in letters.iter().enumerate().filter(|_| search.open.is_none() && search.closing.is_none()) {
            let place = rect(r.right - INDEX, top + (all - high * letters.len() as f32) / 2.0 + n as f32 * high, INDEX, high);
            let on = !modal && self.pointed(Kind::Search, &place);
            if on {
                g.fill(rect(place.left + 1.0, place.top, INDEX - 2.0, high), 5.0, white(0.14));
            }
            g.text(&letter.to_string(), place, 10.5, if n == here { 700 } else { 500 }, Align::Center, if n == here { tone(g.light, 1.0) } else { white(if on { 1.0 } else { 0.6 }) });
            hits.push((place, Action::Letter(*line)));
        }
        // Each letter stands beside its programs, with a thin line between it and the one before.
        const LETTER: f32 = 34.0;
        let wide = (r.right - r.left - INDEX - LETTER - 6.0) / LIST_COLUMNS as f32;
        let bottom = top + LINES as f32 * LINE_HIGH;
        let mut y = if search.folders.is_empty() { top } else { head };
        for (n, line) in search.lines.iter().enumerate().skip(search.scroll) {
            if y + line.high > bottom + 0.5 {
                break;
            }
            if let Some((text, hint)) = line.head {
                heading(text, hint, y, INDEX);
                y += line.high;
                continue;
            }
            if line.high == TILE {
                // A row of eight takes a little of the letters' strip too, whose letters stand in its middle.
                let tiles = if line.count > COLUMNS { (r.right - r.left - INDEX + 6.0) / line.count as f32 } else { (r.right - r.left - INDEX) / COLUMNS as f32 };
                for i in line.first..line.first + line.count {
                    let folder = &search.folders[i - search.pins];
                    let tile = rect(r.left + (i - line.first) as f32 * tiles + 1.0, y + 1.0, tiles - 2.0, TILE - 2.0);
                    if search.open.as_ref().or(search.closing.as_ref()).is_some_and(|open| *open == folder.id) {
                        opened = Some(tile);
                    }
                    behind(tile, i, self.corner(12.0));
                    self.folder_tile(g, folder, tile);
                    hits.push((tile, Action::Result(i)));
                }
                y += line.high;
                continue;
            }
            if let Some(letter) = line.letter {
                g.text(&letter.to_string(), rect(r.left + 4.0, y, LETTER - 8.0, LINE_HIGH), 15.0, 700, Align::Center, tone(g.light, 1.0));
                if n > search.scroll && search.lines[n - 1].head.is_none() {
                    g.fill(rect(r.left + 8.0, y - 0.5, r.right - r.left - INDEX - 14.0, 1.0), 0.0, white(0.08));
                }
            }
            for (i, found) in search.results.iter().enumerate().skip(line.first).take(line.count) {
                let row = rect(r.left + LETTER + (i - line.first) as f32 * wide + 1.0, y + 2.0, wide - 2.0, LINE_HIGH - 4.0);
                behind(row, i, 9.0);
                let fade = self.faded(&found.target);
                icon(found, rect(row.left + 8.0, row.top + 5.0, 28.0, 28.0), fade);
                g.text(&found.name, rect(row.left + 45.0, row.top, wide - 53.0, LINE_HIGH - 4.0), 13.0, 400, Align::Left, white(0.95 * fade));
                hits.push((row, Action::Result(i)));
            }
            y += line.high;
        }
        opened
    }

    fn notices(&self) -> &[Notice] {
        self.outside.as_ref().map_or(&[], |o| &o.notices)
    }

    fn tray_panel(&self, g: &Gfx) -> Hits {
        let r = self.card(g, Kind::Tray);
        let mut hits = vec![];
        let mut tip = t("Program i bakgrunden");
        for (i, small) in self.tray.iter().enumerate() {
            let place = rect(r.left + (i % TRAY) as f32 * SMALL, r.top - 4.0 + (i / TRAY) as f32 * SMALL, SMALL, SMALL);
            if self.pointed(Kind::Tray, &place) {
                g.fill(rect(place.left + 3.0, place.top + 3.0, SMALL - 6.0, SMALL - 6.0), 10.0, white(0.12));
                tip = small.tip.lines().next().filter(|t| !t.trim().is_empty()).unwrap_or(tip);
            }
            match &small.picture {
                Some(picture) => g.small_icon(picture, place),
                None => g.symbol("\u{E7C3}", place, 14.0, white(0.9)),
            }
            hits.push((place, Action::TrayIcon(i)));
        }
        g.text(tip, rect(r.left, r.bottom - 18.0, r.right - r.left, 18.0), 12.0, 500, Align::Center, white(0.75));
        hits
    }

    /// Where the picture of window `i` is in its panel.
    pub fn picture_place(&self, i: usize) -> Rect {
        let wide = |i: usize| self.windows_wide.get(i).copied().unwrap_or(PICTURE.0);
        rect(SIDE + PICTURE_EDGE + (0..i).map(|i| wide(i) + PICTURE_GAP).sum::<f32>(), TOP + PICTURE_NAME, wide(i), PICTURE.1)
    }

    /// The frames around the pictures of the windows, which Windows itself paints on top.
    fn windows_panel(&self, g: &Gfx) -> Hits {
        self.card(g, Kind::Windows);
        let mut hits = vec![];
        for (i, (window, title)) in self.windows.iter().enumerate() {
            let place = self.picture_place(i);
            let wide = place.right - place.left;
            let whole = rect(place.left - 5.0, place.top - 29.0, wide + 10.0, PICTURE.1 + 34.0);
            let close = rect(place.right - 22.0, place.top - 27.0, 22.0, 22.0);
            // The mark of the wheel looks as the pointer does, and only one of them shows.
            let pointed = self.marked.map_or_else(|| self.pointed(Kind::Windows, &whole), |marked| marked == *window);
            // One alone needs nothing to tell it from the others.
            if pointed || self.windows.len() > 1 && *window == self.front {
                g.fill(whole, 12.0, white(if pointed { 0.14 } else { 0.06 }));
            }
            g.text(title, rect(place.left + 4.0, place.top - 28.0, wide - 32.0, 24.0), 12.0, 600, Align::Left, white(0.95));
            g.fill(place, 8.0, white(0.05));
            if pointed {
                self.button(g, Kind::Windows, &mut hits, close, "\u{E711}", false, Some(Action::CloseWindow(i)));
            }
            hits.push((whole, Action::Window(i)));
        }
        hits
    }

    fn notices_panel(&self, g: &Gfx) -> Hits {
        let r = self.card(g, Kind::Notices);
        self.heading(g, r, t("Aviseringar"));
        let mut hits = vec![];
        let body = rect(r.left, r.top + 30.0, r.right - r.left, NOTICE);
        let info = |text: &str| g.text(text, rect(body.left, body.top, r.right - r.left, 34.0), 13.0, 400, Align::Center, white(0.65));
        match &self.outside {
            None => info(t("Hämtar…")),
            Some(o) if !o.allowed => {
                info(t("Windows låter inte Glimt läsa aviseringar"));
                self.button(g, Kind::Notices, &mut hits, rect((r.left + r.right) / 2.0 - 50.0, r.top + 68.0, 100.0, 28.0), t("Tillåt…"), false, Some(Action::AllowNotices));
            }
            Some(o) if o.notices.is_empty() => info(t("Inget nytt")),
            Some(_) => self.button(g, Kind::Notices, &mut hits, rect(r.right - 128.0, r.top - 4.0, 92.0, 28.0), t("Rensa alla"), false, Some(Action::DismissAll)),
        }
        self.close_button(g, Kind::Notices, &mut hits, r);
        for (i, notice) in self.notices().iter().enumerate().take(NOTICES) {
            let row = rect(r.left - 6.0, body.top + i as f32 * NOTICE, r.right - r.left + 12.0, NOTICE - 6.0);
            g.fill(row, 11.0, white(if self.pointed(Kind::Notices, &row) { 0.12 } else { 0.06 }));
            let line = |top: f32, size: f32, weight: i32, text: &str, alpha: f32| g.text(text, rect(row.left + 12.0, row.top + top, row.right - row.left - 48.0, 17.0), size, weight, Align::Left, white(alpha));
            line(4.0, 11.5, 400, &if notice.app.is_empty() { t(&notice.age).to_string() } else { format!("{} · {}", notice.app, t(&notice.age)) }, 0.65);
            line(20.0, 13.0, 600, &notice.title, 0.97);
            line(37.0, 12.0, 400, &notice.text, 0.8);
            self.button(g, Kind::Notices, &mut hits, rect(row.right - 32.0, row.top + 8.0, 24.0, 24.0), "\u{E711}", false, Some(Action::Dismiss(i)));
            if !notice.target.is_empty() {
                hits.push((row, Action::Notice(i)));
            }
        }
        hits
    }

    /// How high a line of a menu is. Those of macOS lie closer.
    fn menu_line(&self, (_, _, action): &(&'static str, String, Action)) -> f32 {
        if *action == Action::Line { 11.0 } else if self.state.mac() { 28.0 } else { LINE }
    }

    fn menu_panel(&self, g: &Gfx) -> Hits {
        let (width, height) = self.size(Kind::Menu);
        let (all, mac) = (rect(SIDE, TOP, width - 2.0 * SIDE, height - TOP - SIDE), self.state.mac());
        if mac { self.widget_sheet(g, Kind::Menu, all) } else { self.sheet(g, all, 0.7) }
        let mut hits = vec![];
        let mut y = TOP + 6.0;
        for item in &self.menu {
            let ((symbol, text, action), high) = (item, self.menu_line(item));
            let row = rect(SIDE + 6.0, y, MENU - 12.0, high);
            y += high;
            if *action == Action::Line {
                g.fill(rect(row.left + 10.0, row.top + 5.0, MENU - 32.0, 1.0), 0.0, white(0.18));
                continue;
            }
            if mac {
                // White on blue, also when the rest is dark on light.
                let on = self.pointed(Kind::Menu, &row);
                let ink = |a: f32| if on { bright(a) } else { white(a) };
                if on {
                    g.fill(row, 8.0, tone(mac_settings::BLUE, 0.92));
                }
                g.symbol(symbol, rect(row.left + 5.0, row.top, 26.0, high), 13.0, ink(0.96));
                // The keys that do the same stand at the right.
                let (name, keys) = text.split_once('\t').unwrap_or((text, ""));
                let keys = &mac::keys(keys);
                let room = if keys.is_empty() { 0.0 } else { g.width(keys, 12.0, 400) + 8.0 };
                g.text(t(name), rect(row.left + 36.0, row.top, MENU - 56.0 - room, high), 13.0, 500, Align::Left, ink(1.0));
                g.text(keys, rect(row.right - room - 8.0, row.top, room, high), 12.0, 400, Align::Right, ink(0.62));
                hits.push((row, *action));
                continue;
            }
            if self.pointed(Kind::Menu, &row) {
                g.fill(row, 9.0, white(0.12));
            }
            g.symbol(symbol, rect(row.left + 6.0, row.top, 28.0, LINE), 14.0, tone(g.light, 1.0));
            // A folder's name may be the user's own, which is not to be translated.
            let text = if matches!(action, Action::MoveTo(_)) { text.as_str() } else { t(text) };
            g.text(text, rect(row.left + 42.0, row.top, MENU - 62.0, LINE), 13.5, 400, Align::Left, white(0.97));
            hits.push((row, *action));
        }
        hits
    }

    /// The slice that the pointer is at.
    pub fn ring_pointed(&self) -> Option<usize> {
        let (_, x, y) = self.pointer.filter(|p| p.0 == Kind::Menu)?;
        ring_slice(x - SIDE - RING_SIZE / 2.0, y - TOP - RING_SIZE / 2.0)
    }

    /// The wallpaper that a slice shows.
    pub fn ring_scene(&self, slice: usize) -> Option<usize> {
        let scenes = ring_scenes(slice);
        scenes.get(self.ring.as_ref()?.shown[slice] % scenes.len().max(1)).copied()
    }

    fn ring_panel(&self, g: &Gfx) -> Hits {
        let (x, y, r) = (SIDE + RING_SIZE / 2.0, TOP + RING_SIZE / 2.0, RING_SIZE / 2.0);
        let round = rect(x - r, y - r, 2.0 * r, 2.0 * r);
        g.fill(round, r, Color { r: 0.02, g: 0.02, b: 0.04, a: 0.78 });
        g.outline(round, r, white(0.14), 1.5);
        g.outline(rect(x - 70.0, y - 70.0, 140.0, 140.0), 70.0, white(0.08), 1.0);
        let pointed = self.ring_pointed();
        for slice in 0..RING {
            let angle = (slice as f32 * 360.0 / RING as f32).to_radians();
            let (sx, sy) = (x + angle.sin() * r * 0.64, y - angle.cos() * r * 0.64);
            let on = pointed == Some(slice);
            let (w, h) = if on { (126.0, 71.0) } else { (112.0, 63.0) }; // larger ones would meet at the top
            let place = rect(sx - w / 2.0, sy - h / 2.0, w, h);
            if on {
                g.glow(sx, sy, 120.0, tone(g.light, 0.35));
            }
            if let Some(bitmap) = self.ring_scene(slice).and_then(|scene| self.scenes.get(scene)) {
                g.picture(bitmap, place, 10.0, if on { 1.0 } else { 0.7 });
            }
            g.outline(place, 10.0, if on { tone(g.light, 1.0) } else { white(0.22) }, if on { 2.5 } else { 1.0 });
            g.text(t(wallpaper::KINDS[slice + 1]), rect(sx - 90.0, place.bottom + 4.0, 180.0, 18.0), 11.5, 600, Align::Center, white(if on { 1.0 } else { 0.6 }));
        }
        // The middle tells what a release would pick.
        match pointed.and_then(|slice| Some((slice, self.ring_scene(slice)?))) {
            Some((slice, scene)) => {
                let (scenes, shown) = (ring_scenes(slice), self.ring.as_ref().map_or(0, |ring| ring.shown[slice]));
                g.text(t(SCENES[scene]), rect(x - 66.0, y - 26.0, 132.0, 24.0), 15.0, 600, Align::Center, white(1.0));
                g.text(&format!("{} / {}", shown % scenes.len() + 1, scenes.len()), rect(x - 66.0, y, 132.0, 18.0), 11.5, 400, Align::Center, white(0.6));
                g.text(t("Rulla för fler"), rect(x - 66.0, y + 18.0, 132.0, 18.0), 11.0, 400, Align::Center, white(0.45));
            }
            None => g.text(t("Peka och släpp"), rect(x - 66.0, y - 10.0, 132.0, 20.0), 12.5, 500, Align::Center, white(0.7)),
        }
        vec![(round, Action::RingPick)]
    }

    fn strip_panel(&self, g: &Gfx, strip: &Strip) -> Hits {
        let r = self.card(g, Kind::Menu);
        let (x, y) = ((r.left + r.right) / 2.0, r.top + 60.0);
        let (mut hits, all) = (vec![], rect(r.left - 18.0, r.top - 14.0, r.right - r.left + 36.0, r.bottom - r.top + 28.0));
        // From the ends to the middle, which lies on top.
        let mut places: Vec<i32> = (-4..=4).map(|i| strip.at.at.round() as i32 + i).collect();
        places.sort_by(|a, b| (*b as f32 - strip.at.at).abs().total_cmp(&(*a as f32 - strip.at.at).abs()));
        g.clipped(all, || for i in places {
            let away = i as f32 - strip.at.at;
            let near = (1.0 - away.abs()).clamp(0.0, 1.0);
            let alpha = (3.6 - away.abs()).clamp(0.0, 1.0) * (0.72 + 0.28 * near);
            let (wide, middle) = (134.0 + 66.0 * near, x + away * 148.0 + 34.0 * away.clamp(-1.0, 1.0));
            let high = wide * 9.0 / 16.0;
            let place = rect(middle - wide / 2.0, y - high / 2.0, wide, high);
            if alpha <= 0.0 || place.right < all.left || place.left > all.right {
                continue;
            }
            if near > 0.0 {
                g.glow(middle, y, wide * 0.8, tone(g.light, 0.28 * near));
            }
            let scene = strip.scene(i);
            match self.scenes.get(scene) {
                Some(bitmap) => g.picture(bitmap, place, 10.0, alpha),
                None => g.fill(place, 10.0, white(0.08 * alpha)),
            }
            let pointed = self.pointed(Kind::Menu, &place);
            g.outline(place, 10.0, if near > 0.5 { tone(g.light, 1.0) } else { white(if pointed { 0.8 } else { 0.2 } * alpha) }, if near > 0.5 { 2.5 } else { 1.2 });
            g.text(t(SCENES[scene]), rect(middle - 72.0, y + high / 2.0 + 5.0, 144.0, 20.0), 11.5 + 2.5 * near, if near > 0.5 { 600 } else { 500 }, Align::Center, white((0.65 + 0.35 * near) * alpha));
            hits.insert(0, (rect(place.left.max(all.left), place.top, place.right.min(all.right) - place.left.max(all.left), high), if i == strip.chosen { Action::StripKeep } else { Action::StripTo(i) }));
        });
        g.text(t("Rulla eller piltangenter · Enter behåller · Esc ångrar"), rect(r.left, r.bottom - 14.0, r.right - r.left, 18.0), 11.5, 400, Align::Center, white(0.6));
        hits
    }

    /// Those that can be seen around the chosen one, with how far from the middle they are. What comes last lies on top.
    fn around(strip: &Strip, before: i32, after: i32) -> Vec<(i32, f32)> {
        let middle = strip.at.at.round() as i32;
        let mut all: Vec<_> = (middle - before..=middle + after).map(|i| (i, i as f32 - strip.at.at)).collect();
        all.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
        all
    }

    /// The part of a place in the row that the window has room for.
    fn within(&self, r: &Rect) -> Rect {
        let (wide, high) = self.size(Kind::Menu);
        Rect { left: r.left.clamp(0.0, wide), top: r.top.clamp(0.0, high), right: r.right.clamp(0.0, wide), bottom: r.bottom.clamp(0.0, high) }
    }

    fn strip_action(strip: &Strip, i: i32) -> Action {
        if i == strip.chosen { Action::StripKeep } else { Action::StripTo(i) }
    }

    /// What the chosen one is called and how to go on, on a plate of their own because only the desktop lies behind.
    fn strip_foot(&self, g: &Gfx, strip: &Strip, y: f32) {
        let x = self.size(Kind::Menu).0 / 2.0;
        let plate = rect(x - 190.0, y, 380.0, 46.0);
        g.fill(plate, 23.0, Color { r: 0.03, g: 0.035, b: 0.05, a: 0.74 });
        g.outline(plate, 23.0, white(0.16), 1.0);
        let count = format!("{}  ·  {} / {}", t(SCENES[strip.scene(strip.chosen)]), strip.chosen.rem_euclid(strip.order.len() as i32) + 1, strip.order.len());
        g.text(&count, rect(plate.left + 12.0, y + 5.0, 356.0, 20.0), 14.0, 600, Align::Center, white(1.0));
        g.text(t("Rulla eller piltangenter · Enter behåller · Esc ångrar"), rect(plate.left + 12.0, y + 24.0, 356.0, 17.0), 11.0, 400, Align::Center, white(0.62));
    }

    /// The wallpapers as a hand of cards. The chosen one is pulled up out of it.
    fn cards(&self, g: &Gfx, strip: &Strip) -> Hits {
        const FAR: f32 = 780.0; // to where the hand holds them
        let (x, mut hits) = (self.size(Kind::Menu).0 / 2.0, vec![]);
        for (i, away) in Self::around(strip, 5, 5) {
            let near = (1.0 - away.abs()).clamp(0.0, 1.0);
            let alpha = (4.5 - away.abs()).clamp(0.0, 1.0);
            let degrees = away * 6.6 + away.clamp(-1.0, 1.0) * 2.4;
            let turn = degrees.to_radians();
            let (wide, high) = (138.0 + 26.0 * near, 196.0 + 37.0 * near);
            let (cx, cy) = (x + turn.sin() * FAR, TOP + 168.0 + (1.0 - turn.cos()) * FAR - 36.0 * near);
            if alpha <= 0.0 {
                continue;
            }
            let place = rect(cx - wide / 2.0, cy - high / 2.0, wide, high);
            let pointed = self.pointed(Kind::Menu, &place);
            g.tilted(degrees, cx, cy, || {
                for s in 1..=6 {
                    let s = s as f32 * 1.6;
                    g.fill(rect(place.left - s, place.top + 3.0 - s, wide + 2.0 * s, high + 2.0 * s), 14.0 + s, Color { a: 0.055 * alpha, ..Default::default() });
                }
                g.fill(place, 14.0, Color { r: 0.96, g: 0.96, b: 0.97, a: alpha });
                let inner = rect(place.left + 5.0, place.top + 5.0, wide - 10.0, high - 10.0);
                if let Some(bitmap) = self.scenes.get(strip.scene(i)) {
                    g.cut_out(bitmap, inner, 10.0, alpha);
                }
                if near < 1.0 && !pointed {
                    g.fill(place, 14.0, Color { a: 0.30 * (1.0 - near) * alpha, ..Default::default() });
                }
                if near > 0.0 {
                    g.outline(rect(place.left - 2.0, place.top - 2.0, wide + 4.0, high + 4.0), 16.0, tone(g.light, near), 2.5);
                }
            });
            hits.insert(0, (self.within(&place), Self::strip_action(strip, i)));
        }
        self.strip_foot(g, strip, TOP + stage(2).1 - 48.0);
        hits
    }

    /// The wallpapers in balls of glass that bob beside each other.
    fn orbs(&self, g: &Gfx, strip: &Strip) -> Hits {
        let (x, mut hits) = (self.size(Kind::Menu).0 / 2.0, vec![]);
        for (i, away) in Self::around(strip, 5, 5) {
            let near = (1.0 - away.abs()).clamp(0.0, 1.0);
            let alpha = (4.5 - away.abs()).clamp(0.0, 1.0);
            let radius = 62.0 - 4.5 * away.abs() + 46.0 * near;
            let (cx, cy) = (x + away * 103.0 + away.clamp(-1.0, 1.0) * 62.0, TOP + 118.0 + (away * 1.5).sin() * 15.0);
            if alpha <= 0.0 {
                continue;
            }
            if near > 0.0 {
                g.glow(cx, cy, radius * 1.3, tone(g.light, 0.45 * near));
            }
            let place = rect(cx - radius, cy - radius, 2.0 * radius, 2.0 * radius);
            g.glow(cx, cy + radius * 0.92, radius * 0.95, Color { a: 0.5 * alpha, ..Default::default() });
            let scene = strip.scene(i);
            // Made when it is first seen. All of them at once would take too long.
            let mut orbs = strip.orbs.borrow_mut();
            let ball = orbs.entry(scene).or_insert_with(|| g.bitmap(&crate::draw::orb(&g.picture_from_bytes(wallpaper::PICTURES[scene], 376, 212).ok()?, 216)).ok());
            if let Some(ball) = ball {
                g.picture(ball, place, 0.0, alpha);
            }
            if self.pointed(Kind::Menu, &place) {
                g.outline(place, radius, tone(g.light, 0.9 * alpha), 2.0);
            }
            hits.insert(0, (self.within(&place), Self::strip_action(strip, i)));
        }
        self.strip_foot(g, strip, TOP + stage(3).1 - 48.0);
        hits
    }

    /// The wallpapers behind each other. Those that are passed fly by, past the one who looks.
    fn depth(&self, g: &Gfx, strip: &Strip) -> Hits {
        let (x, mut hits) = (self.size(Kind::Menu).0 / 2.0, vec![]);
        let mut all = Self::around(strip, 1, 6);
        all.sort_by(|a, b| b.1.total_cmp(&a.1)); // the furthest away first
        for (i, away) in all {
            let (size, alpha) = if away >= 0.0 { (1.0 / (1.0 + 0.20 * away), (6.0 - away).clamp(0.0, 1.0)) } else { (1.0 - 0.45 * away, 1.0 + 1.25 * away) };
            if alpha <= 0.0 {
                continue;
            }
            let (wide, high) = (480.0 * size, 270.0 * size);
            let cy = TOP + 292.0 - if away >= 0.0 { 330.0 * (1.0 - size) } else { 70.0 * away };
            let place = rect(x - wide / 2.0, cy - high / 2.0, wide, high);
            let radius = 16.0 * size;
            for s in 1..=7 {
                let s = s as f32 * 1.8 * size;
                g.fill(rect(place.left - s, place.top - s, wide + 2.0 * s, high + 2.0 * s), radius + s, Color { a: 0.05 * alpha, ..Default::default() });
            }
            if let Some(bitmap) = self.scenes.get(strip.scene(i)) {
                g.picture(bitmap, place, radius, alpha);
            }
            let front = 1.0 - away.abs().min(1.0);
            let pointed = i != strip.chosen && self.pointed(Kind::Menu, &place);
            g.fill(place, radius, Color { a: if pointed { 0.0 } else { (0.13 * away.max(0.0)).min(0.6) * alpha }, ..Default::default() });
            g.outline(place, radius, if front > 0.5 { tone(g.light, alpha) } else { white(if pointed { 0.9 } else { 0.30 } * alpha) }, 1.0 + 1.5 * front);
            // One that has flown by cannot be clicked.
            if away > -0.5 {
                hits.insert(0, (self.within(&place), Self::strip_action(strip, i)));
            }
        }
        self.strip_foot(g, strip, TOP + stage(DEPTH).1 - 48.0);
        hits
    }

    /// A small drawing of one of the `PICKERS`.
    fn picker_sketch(g: &Gfx, picker: usize, x: f32, y: f32, ink: impl Fn(f32) -> Color) {
        let card = |x: f32, y: f32, wide: f32, high: f32, alpha: f32| g.fill(rect(x - wide / 2.0, y - high / 2.0, wide, high), 2.5, ink(alpha));
        match picker {
            0 => {
                g.outline(rect(x - 17.0, y - 17.0, 34.0, 34.0), 17.0, ink(0.6), 1.5);
                for i in 0..RING {
                    let turn = (i as f32 * 360.0 / RING as f32).to_radians();
                    g.fill(rect(x + turn.sin() * 11.0 - 2.5, y - turn.cos() * 11.0 - 2.5, 5.0, 5.0), 2.5, ink(if i == 1 { 1.0 } else { 0.5 }));
                }
            }
            1 => for (by, wide, high, alpha) in [(-27.0, 16.0, 10.0, 0.45), (27.0, 16.0, 10.0, 0.45), (0.0, 30.0, 19.0, 1.0)] {
                card(x + by, y, wide, high, alpha);
            },
            2 => for i in [-2.0, 2.0, -1.0, 1.0, 0.0f32] {
                let turn = (i * 14.0).to_radians();
                let (cx, cy) = (x + turn.sin() * 46.0, y + 4.0 + (1.0 - turn.cos()) * 46.0 - if i == 0.0 { 5.0 } else { 0.0 });
                g.tilted(i * 14.0, cx, cy, || {
                    g.fill(rect(cx - 8.0, cy - 12.0, 16.0, 24.0), 3.0, Color { r: 0.1, g: 0.1, b: 0.13, a: 1.0 });
                    g.fill(rect(cx - 7.0, cy - 11.0, 14.0, 22.0), 2.5, ink(if i == 0.0 { 1.0 } else { 0.5 }));
                });
            },
            3 => for (by, radius, alpha) in [(-26.0, 8.0, 0.45), (26.0, 8.0, 0.45), (0.0, 15.0, 0.9)] {
                g.fill(rect(x + by - radius, y - radius, 2.0 * radius, 2.0 * radius), radius, ink(alpha * 0.5));
                g.outline(rect(x + by - radius, y - radius, 2.0 * radius, 2.0 * radius), radius, ink(alpha), 1.3);
                g.glow(x + by - radius * 0.35, y - radius * 0.4, radius * 0.5, ink(alpha));
            },
            _ => for (up, size, alpha) in [(-14.0, 0.55, 0.3), (-7.0, 0.76, 0.55), (3.0, 1.0, 1.0)] {
                card(x, y + up, 42.0 * size, 24.0 * size, alpha);
            },
        }
    }

    fn ask_panel(&self, g: &Gfx) -> Hits {
        let r = self.card(g, Kind::Ask);
        let mut hits = vec![];
        let Some(ask) = &self.ask else { return hits };
        let wide = r.right - r.left;
        g.text(t(&ask.title), rect(r.left, r.top, wide, 26.0), 18.0, 600, Align::Left, white(1.0));
        g.text(t(&ask.text), rect(r.left, r.top + 34.0, wide, r.bottom - r.top - 78.0), 13.0, 400, Align::Page, white(0.85));
        let foot = r.bottom - 34.0;
        // The careful answer comes first, so that is the one the keyboard stands on.
        let (left, text) = if ask.yes.is_empty() { (r.right - 110.0, "OK") } else { (r.right - 262.0, t("Avbryt")) };
        self.button(g, Kind::Ask, &mut hits, rect(left, foot, 110.0, 34.0), text, false, Some(Action::No));
        if !ask.yes.is_empty() {
            self.button(g, Kind::Ask, &mut hits, rect(r.right - 142.0, foot, 142.0, 34.0), ask.yes, true, Some(Action::Yes));
        }
        if !ask.other.is_empty() {
            self.button(g, Kind::Ask, &mut hits, rect(r.left, foot, r.right - 272.0 - r.left, 34.0), ask.other, false, Some(Action::Other));
        }
        hits
    }

    fn splash(&self, g: &Gfx) -> Hits {
        if self.mac_boot.is_some() {
            let (w, h) = self.desktop_size;
            g.fill(rect(0.0, 0.0, w, h), 0.0, tone([0.0; 3], 1.0));
            g.emblem(rect(w / 2.0 - 48.0, h / 2.0 - 88.0, 96.0, 96.0));
            // The bar under it, filling while the layout comes.
            let done = self.mac_boot.map_or(1.0, |since| (since.elapsed().as_secs_f32() / BOOT.as_secs_f32()).clamp(0.0, 1.0));
            let bar = rect(w / 2.0 - 110.0, h / 2.0 + 62.0, 220.0, 5.0);
            g.fill(bar, 2.5, white(0.22));
            g.fill(Rect { right: bar.left + 5.0 + 215.0 * done * (2.0 - done), ..bar }, 2.5, white(0.95));
            return vec![];
        }
        let Some(splash) = &self.splash else { return vec![] };
        let t = splash.t.at;
        let (middle_x, middle_y) = (SIDE + SPLASH / 2.0, TOP + SPLASH / 2.0);
        let (tile, named) = (self.state.opening == 2, self.state.opening >= 1);
        if tile {
            let wide = ICON + 8.0 + (SPLASH - ICON - 8.0) * t;
            self.sheet(g, rect(middle_x - wide / 2.0, middle_y - wide / 2.0, wide, wide), 0.45 + 0.95 * t);
        }
        let icon = ICON + (if tile { 72.0 } else { 96.0 } - ICON) * t;
        let place = rect(middle_x - icon / 2.0, middle_y - icon / 2.0 - if named { 10.0 * t } else { 0.0 }, icon, icon);
        match splash.icon.get() {
            Some(Some(picture)) => g.picture(picture, place, 0.0, 1.0),
            Some(None) => g.symbol("\u{E7C3}", place, icon * 0.6, white(0.9)),
            None => {}
        }
        let alpha = ((t - 0.7) / 0.3).clamp(0.0, 1.0);
        if alpha > 0.0 && named {
            g.text(&splash.name, rect(SIDE + 10.0, TOP + SPLASH - 32.0, SPLASH - 20.0, 20.0), 12.5, 500, Align::Center, white(0.95 * alpha));
        }
        vec![]
    }

    // ---------- settings ----------

    pub fn section(&self) -> usize {
        PARTS.iter().position(|part| part.pages.iter().any(|p| p.0 == self.tab)).unwrap_or(0)
    }

    pub fn current_page(&self) -> Setting {
        match self.tab {
            page::READY => Setting::OwnReady(self.own_ready as usize),
            page::WALLPAPER => Setting::Gallery(self.gallery),
            _ => Setting::Tab(self.tab),
        }
    }

    /// The welcome: one thing at a time, and everything that is chosen is seen at once behind it.
    fn guide_panel(&self, g: &Gfx, step: usize) -> Hits {
        let r = self.card(g, Kind::Settings);
        let (wide, state, mut hits) = (r.right - r.left, &self.state, vec![]);
        let (title, detail) = [
            ("Välkommen till Glimt", "Några snabba val, så är skrivbordet ditt. Allt går att ändra sen."),
            ("Hur ska dockan ligga?", "Den ersätter aktivitetsfältet. Windows eget kommer tillbaka om du avslutar Glimt."),
            ("Välj en stil", "Du ser den på din riktiga docka direkt."),
            ("Välj en bakgrund", "De rör sig, och var och en svarar på sitt sätt när du klickar."),
            ("Klart!", "Fyra saker som är bra att veta."),
        ][step.min(GUIDE - 1)];
        g.text(t(title), rect(r.left, r.top + 34.0, wide, 40.0), 30.0, 700, Align::Center, white(1.0));
        g.text(t(detail), rect(r.left, r.top + 80.0, wide, 22.0), 14.0, 400, Align::Center, white(0.75));
        let top = r.top + 136.0;
        let place = |i: usize, columns: usize, high: f32| {
            let one = (wide - 12.0 * (columns - 1) as f32) / columns as f32;
            rect(r.left + (i % columns) as f32 * (one + 12.0), top + (i / columns) as f32 * (high + 12.0), one, high)
        };
        let card = |place: Rect, chosen: bool| {
            g.fill(place, 14.0, white(if chosen { 0.14 } else if self.pointed(Kind::Settings, &place) { 0.10 } else { 0.05 }));
            if chosen {
                g.outline(rect(place.left + 1.0, place.top + 1.0, place.right - place.left - 2.0, place.bottom - place.top - 2.0), 13.0, tone(g.light, 1.0), 2.0);
            }
        };
        let name = |place: Rect, text: &str| g.text(text, rect(place.left + 4.0, place.bottom - 32.0, place.right - place.left - 8.0, 22.0), 14.0, 600, Align::Center, white(0.97));
        match step {
            0 => {
                for (i, language) in LANGUAGES.iter().enumerate() {
                    let place = place(i, 2, 84.0);
                    card(place, state.language == i);
                    g.text(language.1, place, 18.0, 600, Align::Center, white(0.97));
                    hits.push((place, Action::Set(Setting::Language(i))));
                }
                let plate = rect(r.left, top + 216.0, wide, SETTING);
                g.fill(plate, 14.0, white(0.05));
                g.text(t("Starta Glimt med datorn"), rect(plate.left + 18.0, plate.top, 500.0, SETTING), 14.0, 600, Align::Left, white(0.97));
                self.switch(g, &mut hits, Rect { left: plate.left + 18.0, right: plate.right - 18.0, ..plate }, self.starts, Setting::Start);
            }
            1 => for (i, text) in [t("Svävande"), t("Aktivitetsfält"), t("Aktivitetsfält, mitten")].into_iter().enumerate() {
                let place = place(i, 3, 220.0);
                card(place, if self.stands() { 3 } else { state.wide } == i);
                g.plain(None, g.corners.get(), || screen_picture(g, rect(place.left + 14.0, place.top + 14.0, place.right - place.left - 28.0, 156.0), i, 1));
                name(place, text);
                hits.push((place, Action::Set(Setting::Wide(i))));
            },
            2 => for (n, i) in [0, 1, 4, 7, 17, 20, 13, 24].into_iter().filter(|i| *i < LOOKS.len()).enumerate() {
                let place = place(n, 4, 140.0);
                card(place, state.look == i);
                let back = rect(place.left + 8.0, place.top + 8.0, place.right - place.left - 16.0, 90.0);
                style_back(g, back);
                LOOKS[i].sample(g, rect(back.left + 12.0, back.top + 28.0, back.right - back.left - 24.0, 34.0));
                name(place, LOOKS[i].name);
                hits.push((place, Action::Set(Setting::Look(i))));
            },
            3 => for (n, i) in [0, 4, 8, 13, 43, 23, 49, 2].into_iter().filter(|i| *i < SCENES.len()).enumerate() {
                let (place, chosen) = (place(n, 4, 140.0), SCENES[i] == state.wallpaper);
                match self.scenes.get(i) {
                    Some(picture) => g.cut_out(picture, place, 14.0, 1.0),
                    None => g.fill(place, 14.0, white(0.08)),
                }
                if chosen || self.pointed(Kind::Settings, &place) {
                    g.outline(place, 14.0, if chosen { tone(g.light, 1.0) } else { white(0.5) }, if chosen { 3.0 } else { 1.5 });
                }
                hits.push((place, Action::Set(Setting::Wallpaper(i + 1))));
            },
            _ => for (i, (symbol, name, detail)) in [
                ("\u{E721}", "Windows-knappen öppnar Start", "Skriv för att hitta appar, filer och inställningar"),
                ("\u{E713}", "Högerklicka på dockan", "Där finns inställningarna och alla stilar och bakgrunder"),
                ("\u{E8D6}", "Klicka på ön högst upp", "Musiken, kalendern och dina aviseringar"),
                ("\u{E7A7}", "Windows går alltid att få tillbaka", "Inställningar, Allmänt, Ta bort Glimt ställer tillbaka allt"),
            ].into_iter().enumerate() {
                let place = place(i, 1, 76.0);
                g.fill(place, 14.0, white(0.05));
                g.symbol(symbol, rect(place.left + 16.0, place.top, 44.0, 76.0), 22.0, tone(g.light, 1.0));
                g.text(t(name), rect(place.left + 78.0, place.top + 16.0, wide - 100.0, 22.0), 15.5, 600, Align::Left, white(0.97));
                g.text(t(detail), rect(place.left + 78.0, place.top + 40.0, wide - 100.0, 20.0), 13.0, 400, Align::Left, white(0.7));
            },
        }
        let foot = r.bottom - 42.0;
        for i in 0..GUIDE {
            let (size, x) = (if i == step { 9.0 } else { 7.0 }, (r.left + r.right) / 2.0 + (i as f32 - (GUIDE - 1) as f32 / 2.0) * 18.0);
            g.fill(rect(x - size / 2.0, foot + 19.0 - size / 2.0, size, size), size / 2.0, if i == step { tone(g.light, 1.0) } else { white(0.3) });
        }
        let last = step + 1 >= GUIDE;
        if !last {
            self.button(g, Kind::Settings, &mut hits, rect(r.left, foot, 130.0, 38.0), t("Hoppa över"), false, Some(Action::Set(Setting::Guide(GUIDE))));
        }
        if step > 0 {
            self.button(g, Kind::Settings, &mut hits, rect(r.right - 274.0, foot, 130.0, 38.0), t("Tillbaka"), false, Some(Action::Set(Setting::Guide(step - 1))));
        }
        self.button(g, Kind::Settings, &mut hits, rect(r.right - 136.0, foot, 136.0, 38.0), if last { t("Börja") } else { t("Nästa") }, true, Some(Action::Set(Setting::Guide(step + 1))));
        hits
    }

    fn settings_panel(&self, g: &Gfx) -> Hits {
        const SIDEBAR: f32 = 196.0;
        if self.news.is_some() {
            return self.news_panel(g);
        }
        if let Some(step) = self.guide {
            return self.guide_panel(g, step);
        }
        let r = self.card(g, Kind::Settings);
        let mut hits = vec![];
        let part = self.section();
        if self.state.mac() {
            self.mac_header(g,r,&mut hits);
        } else {
            g.text(t("Inställningar"), rect(r.left + 4.0, r.top - 4.0, SIDEBAR, 28.0), 20.0, 600, Align::Left, white(1.0));
            let sidebar = |at: f32| rect(r.left - 4.0, r.top + 40.0 + at * 35.0, SIDEBAR - 16.0, 33.0);
            let radius = (self.round() * 0.6).min(18.0);
            if self.finding.is_empty() {
                let row = sidebar(self.sidebar.map_or(part as f32, |s| s.at));
                g.fill(row, radius.min(12.0), tone(g.light, 0.16));
                g.fill(rect(row.left, row.top + 8.0, 3.0, 17.0), 1.5, tone(g.light, 1.0));
            }
            for (i, Part { symbol, name, pages, .. }) in PARTS.iter().enumerate() {
                let row = sidebar(i as f32);
                if (i != part || !self.finding.is_empty()) && self.pointed(Kind::Settings, &row) {
                    g.fill(row, radius.min(12.0), white(0.07));
                }
                g.symbol(symbol, rect(row.left + 8.0, row.top, 28.0, 33.0), 15.0, tone(g.light, 1.0));
                let size = if g.width(t(name), 13.5, 600) > SIDEBAR - 62.0 { 11.7 } else { 13.5 };
                g.text(t(name), rect(row.left + 42.0, row.top, SIDEBAR - 60.0, 33.0), size, 600, Align::Left, white(0.97));
                hits.push((row, Action::Set(opens(pages[0]))));
            }
            // Nothing that is tried out here is hard to get away from.
            for (i, (symbol, name, setting)) in [("\u{E7A7}", t("Ångra"), (!self.undo.is_empty()).then_some(Setting::Undo)), ("\u{E72C}", t("Återställ sidan"), (!self.changed_on_page().is_empty()).then_some(Setting::ResetPage))].into_iter().enumerate() {
                let place = rect(r.left - 4.0, r.bottom - 132.0 + i as f32 * 38.0, SIDEBAR - 16.0, 34.0);
                let on = setting.is_some();
                g.fill(place, self.corner(9.0), white(if on && self.pointed(Kind::Settings, &place) { 0.15 } else if on { 0.08 } else { 0.03 }));
                g.symbol(symbol, rect(place.left + 8.0, place.top, 28.0, 34.0), 13.0, if on { tone(g.light, 1.0) } else { white(0.3) });
                g.text(name, rect(place.left + 44.0, place.top, SIDEBAR - 64.0, 34.0), 13.0, 600, Align::Left, white(if on { 0.95 } else { 0.35 }));
                hits.extend(setting.map(|s| (place, Action::Set(s))));
            }
            // One switch turns all of it into the Mac style, wherever one is in the settings.
            let place = rect(r.left - 4.0, r.bottom - 48.0, SIDEBAR - 16.0, 52.0);
            g.fill(place, radius, white(if self.pointed(Kind::Settings, &place) { 0.12 } else { 0.07 }));
            g.emblem(rect(place.left + 14.0, place.top + 16.0, 20.0, 20.0));
            g.text(t("Mac-stil"), rect(place.left + 48.0, place.top, 70.0, 52.0), 14.5, 600, Align::Left, white(0.97));
            self.switch(g, &mut hits, Rect { right: place.right - 12.0, ..place }, false, Setting::Mac);
            self.close_button(g, Kind::Settings, &mut hits, r);
        }

        let left = r.left + SIDEBAR;
        // Around what is chosen.
        let accent = if self.state.mac() { mac_settings::BLUE } else { g.light };

        // Write anywhere in the settings to search them.
        let field = if self.state.mac() { rect(r.left-3.,r.top+37.,SIDEBAR-18.,29.) } else { rect(r.right - 340.0, r.top - 6.0, 300.0, 30.0) };
        g.fill(field, 15.0, white(if self.pointed(Kind::Settings, &field) { 0.11 } else { 0.07 }));
        g.symbol(if self.finding.is_empty() { "\u{E721}" } else { "\u{E711}" }, rect(field.left + 3.0, field.top, 24.0, 30.0), 11.0, white(0.75));
        let empty = self.finding.is_empty();
        g.text(if empty && self.state.mac() { t("Sök") } else if empty { t("Skriv för att söka i inställningarna") } else { &self.finding }, rect(field.left + 32.0, field.top, field.right - field.left - 40.0, 30.0), 12.0, 400, Align::Left, white(if empty { 0.5 } else { 0.97 }));
        hits.push((field, Action::Set(Setting::Find)));
        if !empty {
            g.text(t("Sökresultat"), if self.state.mac() { rect(left + 79.0, r.top - 2.0, 300.0, 31.0) } else { rect(left, r.top - 4.0, 300.0, 28.0) }, 17.0, 600, Align::Left, white(1.0));
            let found = self.found_settings();
            if found.is_empty() {
                g.text(t("Inget hittades"), rect(left, r.top + 54.0, r.right - left, SETTING), 14.0, 500, Align::Left, white(0.65));
            }
            for (i, (page, name, detail)) in found.iter().enumerate() {
                let plate = rect(left, r.top + 54.0 + i as f32 * (SETTING + 5.0), r.right - left, SETTING);
                g.fill(plate, self.corner(11.0), white(if self.pointed(Kind::Settings, &plate) { 0.11 } else { 0.05 }));
                let symbol = PARTS.iter().find(|part| part.pages.iter().any(|p| opens(*p) == *page)).map_or("", |part| part.symbol);
                g.symbol(symbol, rect(plate.left + 10.0, plate.top, 26.0, SETTING), 15.0, tone(g.light, 1.0));
                g.text(name, rect(plate.left + 46.0, plate.top + 7.0, 520.0, 20.0), 14.0, 500, Align::Left, white(0.97));
                g.text(detail, rect(plate.left + 46.0, plate.top + 27.0, 560.0, 17.0), 11.5, 400, Align::Left, white(0.65));
                g.symbol("\u{E76C}", rect(plate.right - 34.0, plate.top, 24.0, SETTING), 11.0, white(0.6));
                hits.push((plate, Action::Set(Setting::Found(i))));
            }
            return hits;
        }
        // The page behind a row of the advanced settings has a way back to them instead of others beside it.
        let deeper = self.tab == page::DISCORD;
        let pages = if deeper || self.tab == page::ADVANCED { &[] } else { PARTS[part].pages };
        if !self.state.mac() {
            g.text(self.part_title(), rect(left, r.top - 4.0, 340.0, 28.0), 20.0, 600, Align::Left, white(1.0));
        }
        if deeper {
            let name = t("Avancerat");
            let back = rect(left - 2.0, r.top + 32.0, g.width(name, 12.5, 500) + 40.0, 28.0);
            g.fill(back, 14.0, white(if self.pointed(Kind::Settings, &back) { 0.16 } else { 0.08 }));
            g.symbol("\u{E76B}", rect(back.left + 6.0, back.top, 20.0, 28.0), 10.0, white(0.85));
            g.text(name, rect(back.left + 26.0, back.top, back.right - back.left - 32.0, 28.0), 12.5, 500, Align::Left, white(0.92));
            hits.push((back, Action::Set(Setting::Tab(page::ADVANCED))));
        }
        if pages.len() > 1 {
            let mut x = left;
            let controls: Vec<_> = pages.iter().map(|page| {
                let name = t(page.2);
                let wide = (g.width(name, 13.0, 600) + 30.0).ceil();
                let place = rect(x, r.top + 32.0, wide, 36.0);
                x += wide;
                (place, name, opens(*page))
            }).collect();
            self.segments(g, &mut hits, &controls, self.current_page(), 13.0);
        }
        let top = std::cell::Cell::new(r.top + if pages.len() > 1 { 80.0 } else if deeper { 72.0 } else { 44.0 });
        // Group adjacent Mac controls. Pages with previews can also insert space between groups.
        let previous = std::cell::Cell::new((0usize, -1000.0f32));
        // Remembers what there is to search for, and marks what a search led to.
        let noted = |name: &str, detail: &str, place: Rect| {
            let (page, mut seen) = (self.current_page(), self.seen_rows.borrow_mut());
            if !seen.iter().any(|s| s.0 == page && s.1 == name) {
                seen.push((page, name.into(), detail.into()));
            }
            if self.sought == name {
                g.fill(place, self.corner(10.0), tone(accent, 0.20));
                g.outline(rect(place.left + 1.0, place.top + 1.0, place.right - place.left - 2.0, place.bottom - place.top - 2.0), self.corner(9.0), tone(accent, 1.0), 2.0);
            }
        };
        // The name of the rows below it, up to the next one.
        let head = |name: &str| {
            let y = top.get() + if previous.get().0 > 0 { 7.0 } else { 0.0 };
            g.text(name, rect(left + 2.0, y, 400.0, 20.0), 13.0, 600, Align::Left, white(0.85));
            top.set(y + 24.0);
            previous.set((0, -1000.0));
        };
        let row = |name: &str, detail: &str| {
            let plate = rect(left, top.replace(top.get() + SETTING + GAP), r.right - left, SETTING);
            if self.state.mac() {
                let (index, last) = previous.get();
                mac_settings::grouped_row(g, plate, index == 0, last);
                previous.set((index + 1, plate.bottom));
            } else {
                previous.set((1, plate.bottom));
                g.fill(plate, self.corner(11.0), white(0.05));
            }
            noted(name, detail, plate);
            let area = Rect { left: plate.left + 14.0, right: plate.right - 14.0, ..plate };
            if detail.is_empty() {
                g.text(name, rect(area.left, area.top, 400.0, SETTING), 14.0, 500, Align::Left, white(0.97));
            } else {
                g.text(name, rect(area.left, area.top + 7.0, 400.0, 20.0), 14.0, 500, Align::Left, white(0.97));
                g.text(detail, rect(area.left, area.top + 27.0, 440.0, 17.0), 11.5, 400, Align::Left, white(0.65));
            }
            area
        };
        // A picture to choose, with its name on it.
        let picture = |card: Rect, bitmap: Option<&ID2D1Bitmap>, name: &str, chosen: bool| {
            match bitmap {
                Some(picture) => g.picture(picture, card, self.corner(12.0), 1.0),
                None => g.fill(card, self.corner(12.0), white(0.08)),
            }
            if !name.is_empty() {
                let label = rect(card.left + 6.0, card.top + 6.0, g.width(name, 11.5, 600) + 18.0, 19.0);
                g.fill(label, 9.5, Color { a: 0.55, ..Default::default() });
                g.text(name, label, 11.5, 600, Align::Center, bright(1.0));
            }
            if chosen || self.pointed(Kind::Settings, &card) {
                g.outline(card, self.corner(12.0), if chosen { tone(accent, 1.0) } else { white(0.5) }, if chosen { 3.0 } else { 1.5 });
            }
        };
        // A small one among many, without a name.
        let small = |card: Rect, bitmap: Option<&ID2D1Bitmap>, chosen: bool| {
            match bitmap {
                Some(picture) => g.picture(picture, card, self.corner(7.0), 1.0),
                None => g.fill(card, self.corner(7.0), white(0.08)),
            }
            if chosen || self.pointed(Kind::Settings, &card) {
                let around = rect(card.left - 2.0, card.top - 2.0, card.right - card.left + 4.0, card.bottom - card.top + 4.0);
                g.outline(around, self.corner(9.0), if chosen { tone(accent, 1.0) } else { white(0.6) }, if chosen { 2.5 } else { 1.5 });
            }
        };
        let state = &self.state;
        let on = |kind: Kind| !state.hidden.contains(kind.name());
        // Shows how far the page has been pulled, and pulls it when somebody clicks above or below.
        let scroll = |hits: &mut Hits, high: f32| {
            let (rows, room) = self.rows();
            if rows > room {
                let (track, part) = (rect(r.right + 3.0, top.get() + 3.0, 12.0, room as f32 * high), high * room as f32 / rows as f32);
                let thumb = rect(track.left + 3.0, track.top + part * self.row as f32, 5.0, part * room as f32);
                g.fill(Rect { left: thumb.left, right: thumb.right, ..track }, 2.5, white(0.07));
                g.fill(thumb, 2.5, white(if self.pointed(Kind::Settings, &track) { 0.6 } else { 0.35 }));
                if self.row > 0 {
                    hits.push((Rect { bottom: thumb.top, ..track }, Action::Set(Setting::Scroll(false))));
                }
                if self.row + room < rows {
                    hits.push((Rect { top: thumb.bottom, ..track }, Action::Set(Setting::Scroll(true))));
                }
            }
        };
        // Three lists that open below their rows, each with a picture of what is chosen.
        let list = |hits: &mut Hits, which: usize, name: &str, detail: &str, chosen: &str| {
            let area = row(name, detail);
            self.dropdown(g, hits, rect(area.right - 180.0, area.top + 10.0, 180.0, 32.0), chosen, self.list_open == which, Setting::Menu(which));
        };
        let picker = |hits: &mut Hits, names: &[(usize, &str)], chosen: usize, setting: fn(usize) -> Setting, picture: &dyn Fn(Rect)| {
            let high = (names.len().div_ceil(3) as f32 * 38.0 + 22.0).max(PICKER);
            let plate = rect(left, top.replace(top.get() + high + GAP), r.right - left, high);
            g.fill(plate, self.corner(11.0), white(0.05));
            picture(rect(plate.left + 12.0, plate.top + (high - PICKER) / 2.0 + 12.0, PICKER - 24.0, PICKER - 24.0));
            let (first, wide) = (plate.left + PICKER, (r.right - left - PICKER - 12.0) / 3.0);
            let above = (high - names.len().div_ceil(3) as f32 * 38.0 + 6.0) / 2.0;
            for (n, (value, name)) in names.iter().enumerate() {
                let place = rect(first + (n % 3) as f32 * wide, plate.top + above + (n / 3) as f32 * 38.0, wide - 8.0, 32.0);
                self.button(g, Kind::Settings, hits, place, name, *value == chosen, Some(Action::Set(setting(*value))));
            }
        };
        match self.tab {
            page::ADVANCED => {
                let area = row(t("Se fönstren bakom glaset"), t("Tar cirka 80 MB minne till. Vilar i spel"));
                self.switch(g, &mut hits, area, state.sees(), Setting::Through);
                let area = row(t("Urklippshistorik"), t("Texter och de tre senaste bilderna, under Verktyg. Aldrig på disken"));
                self.switch(g, &mut hits, area, state.clips, Setting::Clips);
                let area = row(t("Visa när AI tänker"), t("Claude Code och Codex. Glimt ser bara om de arbetar."));
                self.switch(g, &mut hits, area, !state.no_work, Setting::Work);
                let area = row(t("Discord-vakt"), t("Vem som läser din inloggning"));
                let plate = Rect { left: area.left - 14.0, right: area.right + 14.0, ..area };
                if self.pointed(Kind::Settings, &plate) {
                    g.fill(plate, self.corner(10.0), white(0.06));
                }
                g.symbol("\u{E76C}", rect(area.right - 22.0, area.top, 22.0, SETTING), 11.0, white(0.6));
                hits.push((plate, Action::Set(Setting::Tab(page::DISCORD))));
            }
            page::MOTION => {
                let area = row(t("Animationer"), t("Mjuka rörelser när appar och paneler öppnas"));
                self.switch(g, &mut hits, area, !state.still, Setting::Still);
                let area = row(t("Animationernas fart"), t("Dockan, panelerna och allt annat som rör sig"));
                self.choice(g, &mut hits, area, &[t("Lugn"), t("Normal"), t("Snabb")], state.pace, Setting::Pace);
                head(t("Appar och fönster"));
                let area = row(t("När en app öppnas"), t("Det som syns mitt på skärmen medan den startar"));
                self.choice(g, &mut hits, area, &[t("Bara ikonen"), t("Med namn"), t("Med ruta")], state.opening, Setting::Opening);
                let area = row(t("Fönster till och från dockan"), t("När du minimerar med dockan"));
                self.choice(g, &mut hits, area, &[t("Häll"), t("Genie"), t("Zooma"), t("Tona")], state.flight, Setting::Flight);
                head(t("Docka"));
                list(&mut hits, MENU_PLAY, t("När du pekar på en ikon"), t("Klicka för att se alla och prova dem"), t(PLAY_NAMES[state.play]));
                if self.list_open == MENU_PLAY {
                    let names: Vec<_> = PLAY_ORDER.iter().map(|play| (*play, t(PLAY_NAMES[*play]))).collect();
                    picker(&mut hits, &names, state.play, Setting::Play, &|stage| self.play_picture(g, stage));
                }
                list(&mut hits, MENU_TAP, t("När du klickar i dockan"), t("Hur dockan svarar"), t(TAP_NAMES[state.tap]));
                if self.list_open == MENU_TAP {
                    let names: Vec<_> = TAP_NAMES.iter().enumerate().map(|(i, name)| (i, t(name))).collect();
                    picker(&mut hits, &names, state.tap, Setting::Tap, &|stage| self.tap_picture(g, stage));
                }
                let area = row(t("När dockan göms"), if state.keep_dock { t("Du har valt att dockan alltid syns, så det märks bara när den kommer tillbaka") } else { t("Och när den kommer fram. Klicka för att prova dem.") });
                self.dropdown(g, &mut hits, rect(area.right - 180.0, area.top + 10.0, 180.0, 32.0), t(TUCK_NAMES[state.tuck]), self.list_open == MENU_TUCK, Setting::Menu(MENU_TUCK));
                if self.list_open == MENU_TUCK {
                    let plate = rect(left, top.replace(top.get() + PICKER + GAP), r.right - left, PICKER);
                    g.fill(plate, self.corner(11.0), white(0.05));
                    self.tuck_picture(g, rect(plate.left + 12.0, plate.top + 12.0, SMALL_DOCK.0, PICKER - 24.0), self.preview.0.at);
                    let (names, wide) = (plate.left + SMALL_DOCK.0 + 24.0, (r.right - left - SMALL_DOCK.0 - 32.0) / 3.0);
                    for (n, name) in TUCK_NAMES.into_iter().enumerate() {
                        let place = rect(names + (n % 3) as f32 * wide, plate.top + 14.0 + (n / 3) as f32 * 38.0, wide - 8.0, 32.0);
                        self.button(g, Kind::Settings, &mut hits, place, t(name), state.tuck == n, Some(Action::Set(Setting::Tuck(n))));
                    }
                }
            }
            page::SCREEN => {
                head(t("Skärm"));
                let area = row(t("Panelernas storlek"), t("Start, inställningarna och de andra panelerna"));
                self.slider(g, &mut hits, area, Slider::Panels, [t("Mindre"), t("Större")]);
                let area = row(t("Nattljus"), t("Varmare färger på skärmen, snällare mot ögonen"));
                self.choice(g, &mut hits, area, &[t("Av"), t("Kväll"), t("Alltid")], state.night, Setting::Night);
                if state.night != 0 {
                    let area = row(t("Styrka"), t("Kvällen är 19.30 till 06.30"));
                    self.choice(g, &mut hits, area, &[t("Svag"), t("Mellan"), t("Stark")], state.night_strength, Setting::NightStrength);
                }
                let area = row(t("Upplösning och ljusstyrka"), t("Ställs in i Windows"));
                self.button(g, Kind::Settings, &mut hits, rect(area.right - 110.0, area.top + 10.0, 110.0, 32.0), t("Öppna"), false, Some(Action::Screen));
                head(t("Muspekare"));
                let area = row(t("Muspekare i Mac-stil"), t("Dina egna kommer tillbaka när du stänger av det eller Glimt"));
                self.switch(g, &mut hits, area, state.mac_pointer(), Setting::Pointer);
            }
            page::LOCK => {
                let area = row(t("Glimts låsskärm"), t("Levande. Visas när du trycker Lås i Start, och efter en stund utan dig"));
                self.button(g, Kind::Settings, &mut hits, rect(area.right - 152.0, area.top + 10.0, 96.0, 32.0), t("Prova"), false, Some(Action::Set(Setting::TryLock)));
                self.switch(g, &mut hits, area, self.own_lock, Setting::OwnLock);
                let area = row(t("Widgetar på låsskärmen"), t("Under Glimts klocka"));
                for (i, kind) in Kind::ON_LOCK.into_iter().enumerate() {
                    self.button(g, Kind::Settings, &mut hits, rect(area.right - (Kind::ON_LOCK.len() - i) as f32 * 92.0 + 4.0, area.top + 10.0, 88.0, 32.0), t(kind.name()), state.lock_parts.contains(kind.name()), Some(Action::Set(Setting::LockPart(kind))));
                }
                let area = row(t("Win+L och när datorn startar"), if self.lock_note.is_empty() { t("Windows visar samma bild bakom sin egen klocka") } else { self.lock_note });
                self.button(g, Kind::Settings, &mut hits, rect(area.right - 230.0, area.top + 10.0, 110.0, 32.0), t("Glimts bild…"), false, Some(Action::Set(Setting::LockPicture(true))));
                self.button(g, Kind::Settings, &mut hits, rect(area.right - 112.0, area.top + 10.0, 112.0, 32.0), t("Förra bilden"), false, self.lock_back.then_some(Action::Set(Setting::LockPicture(false))));
            }
            page::NOTICES => {
                let area = row(t("Dina aviseringar"), t("Allt som har kommit från dina appar"));
                self.button(g, Kind::Settings, &mut hits, rect(area.right - 110.0, area.top + 10.0, 110.0, 32.0), t("Visa"), false, Some(Action::Notices));
                let area = row(if state.mac() { t("Notiser i menyraden") } else { t("Notiser i ön") }, t("Meddelanden från appar visas en stund där uppe"));
                self.switch(g, &mut hits, area, !state.no_news, Setting::News);
                if !state.no_news {
                    let area = row(t("Tyst i helskärm"), t("Notiser och nya låtar väntar medan du spelar eller ser på film"));
                    self.switch(g, &mut hits, area, !state.no_quiet, Setting::Quiet);
                    let area = row(t("Bara Glimts notiser"), if state.mac() { t("Göm Windows egna rutor, så kommer notiserna i menyraden i stället") } else { t("Göm Windows egna rutor, så kommer notiserna tydligt ur ön i stället") });
                    self.switch(g, &mut hits, area, state.no_boxes, Setting::Boxes);
                }
            }
            page::READY => {
                let (now, worn) = (state.outfit(), self.worn());
                let cards = if self.own_ready { 0 } else { READY.len() + 1 + (!state.mine.is_empty() && state.mine != self.worn_here() && state.mine != now) as usize };
                let (gap, high) = (8.0, if cards > 12 { 100.0 } else { 126.0 }); // a fifth row has to fit too
                let wide = (r.right - left - 2.0 * gap) / 3.0;
                let place = |i: usize| rect(left + (i % 3) as f32 * (wide + gap), top.get() + (i / 3) as f32 * (high + gap), wide, high);
                // An empty place with something to do.
                let offer = |hits: &mut Hits, card: Rect, symbol: &str, text: &str, setting: Setting| {
                    g.fill(card, self.corner(12.0), white(if self.pointed(Kind::Settings, &card) { 0.12 } else { 0.05 }));
                    g.outline(card, self.corner(12.0), white(0.16), 1.0);
                    g.symbol(symbol, rect(card.left, card.top + 28.0, wide, 30.0), 20.0, tone(g.light, 1.0));
                    g.text(text, rect(card.left + 6.0, card.top + 66.0, wide - 12.0, 22.0), 13.0, 600, Align::Center, white(0.95));
                    hits.push((card, Action::Set(setting)));
                };
                if self.own_ready {
                    for (i, (name, saved)) in state.presets.iter().enumerate() {
                        let ((look, own), card) = (State::from_worn(saved), place(i));
                        let scene = SCENES.iter().position(|name| *name == look.wallpaper);
                        let bitmap = scene.map_or_else(|| own.and_then(App::still_named).and_then(|i| self.stills.get(i)).or_else(|| self.pictures.iter().find(|p| Some(p.0.as_str()) == own).and_then(|p| p.1.as_ref())), |i| self.scenes.get(i));
                        picture(card, bitmap, "", State::matches_desktop(saved, &worn));
                        LOOKS[look.look].sample(g, rect(card.left + 10.0, card.bottom - 31.0, wide - 20.0, 22.0));
                        let writes = self.naming.filter(|n| n.0 == i);
                        let label = rect(card.left + 6.0, card.top + 6.0, wide - 61.0, 20.0);
                        g.fill(label, 10.0, Color { a: if self.pointed(Kind::Settings, &label) || writes.is_some() { 0.85 } else { 0.55 }, ..Default::default() });
                        if writes.is_some() {
                            g.outline(label, 10.0, tone(g.light, 1.0), 1.5);
                        }
                        let shown = if writes.is_some_and(|n| !n.1) { format!("{name}|") } else { name.clone() };
                        g.text(&shown, rect(label.left + 9.0, label.top, label.right - label.left - 27.0, 20.0), 11.5, 600, Align::Left, bright(if writes.is_some_and(|n| n.1) { 0.6 } else { 1.0 }));
                        g.symbol("\u{E70F}", rect(label.right - 20.0, label.top, 16.0, 20.0), 9.0, bright(0.8));
                        hits.push((label, Action::Set(Setting::NamePreset(i))));
                        let cross = rect(card.right - 26.0, card.top + 6.0, 20.0, 20.0);
                        g.fill(cross, 10.0, Color { a: if self.pointed(Kind::Settings, &cross) { 0.9 } else { 0.55 }, ..Default::default() });
                        g.symbol("\u{E711}", cross, 8.5, bright(1.0));
                        hits.push((cross, Action::Set(Setting::DropPreset(i))));
                        let share = rect(card.right - 50.0, card.top + 6.0, 20.0, 20.0);
                        g.fill(share, 10.0, Color { a: if self.pointed(Kind::Settings, &share) { 0.9 } else { 0.55 }, ..Default::default() });
                        g.symbol("\u{E72D}", share, 9.0, bright(1.0));
                        hits.push((share, Action::Set(Setting::SharePreset(i))));
                        hits.push((card, Action::Set(Setting::Preset(i))));
                    }
                    if state.presets.len() < PRESETS {
                        offer(&mut hits, place(state.presets.len()), "\u{E710}", t("Spara det jag har nu"), Setting::SavePreset);
                        if state.presets.len() + 1 < PRESETS {
                            offer(&mut hits, place(state.presets.len() + 1), "\u{E8E5}", t("Öppna ett delat"), Setting::OpenPreset);
                        }
                    }
                    if state.presets.is_empty() {
                        g.text(t("Bakgrund, färg, docka, klocka och widgetar sparas tillsammans, och ett klick tar fram dem igen."), rect(left, top.get() + high + 18.0, r.right - left, 40.0), 13.0, 400, Align::Page, white(0.7));
                    }
                    return hits;
                }
                if cards > READY.len() + 1 {
                    offer(&mut hits, place(READY.len() + 1), "\u{E7A7}", t("Tillbaka till mitt"), Setting::Ready(READY.len()));
                }
                offer(&mut hits, place(READY.len()), "\u{E8B1}", t("Överraska mig"), Setting::Surprise);
                for (i, (name, outfit, _)) in READY.iter().enumerate() {
                    let Some([scene, _, _, look, _]) = pieces(outfit) else { continue };
                    let card = place(i);
                    picture(card, scene.checked_sub(1).and_then(|i| self.scenes.get(i)), t(name), state.ready() == Some(i));
                    LOOKS[look].sample(g, rect(card.left + 10.0, card.bottom - 31.0, wide - 20.0, 22.0));
                    hits.push((card, Action::Set(Setting::Ready(i))));
                }
            }
            page::COLOUR => {
                head(t("Glas"));
                noted(t("Glas"), t("Hur mycket du ser igenom panelerna"), rect(left, top.get() - 3.0, r.right - left, GLASS_CARD + 6.0));
                self.glass_cards(g, &mut hits, rect(left + 4.0, top.get(), r.right - left, GLASS_CARD));
                top.set(top.get() + GLASS_CARD + 14.0);
                head(t("Färg"));
                let area = row(t("Färg"), t("Vit eller stilens egen först, dagens ljus sist"));
                self.colours(g, &mut hits, area);
                let area = row(t("Fler färger"), t("Används på knappar, markeringar och ljus"));
                for (n, color) in MORE.into_iter().enumerate() {
                    let dot = rect(area.right - 30.0 * (MORE.len() - n) as f32, area.top + 12.0, 28.0, 28.0);
                    g.fill(rect(dot.left + 4.0, dot.top + 4.0, 20.0, 20.0), 10.0, tone(color, 1.0));
                    let chosen = state.colour == COLOURS.len() + 1 + n;
                    if chosen || self.pointed(Kind::Settings, &dot) {
                        g.outline(dot, 14.0, white(if chosen { 1.0 } else { 0.4 }), 2.0);
                    }
                    hits.push((dot, Action::Set(Setting::Colour(COLOURS.len() + 1 + n))));
                }
                let area = row(t("Samma stil överallt"), t("Start, inställningarna, menyer och widgetar ser ut som dockan"));
                self.switch(g, &mut hits, area, state.style_all, Setting::StyleAll);
                head(t("Appar och fönster"));
                let area = row(t(TWEAKS[0].name), t(TWEAKS[0].detail));
                self.switch(g, &mut hits, area, self.tweaks[0], Setting::Tweak(0));
                let area = row(t("Samma tema på alla fönster"), t("Ram och namnlist i dagens ljus"));
                self.switch(g, &mut hits, area, !state.plain_windows, Setting::Theme);
                let area = row(t("Hörn"), t("Gäller paneler, menyer, widgetar och andra appars fönster"));
                self.choice(g, &mut hits, area, &[t("Raka"), t("Stilens"), t("Rundare")], state.corners, Setting::Corners);
                self.hint(g, &mut hits, rect(left, r.bottom - 42.0, r.right - left, 42.0));
            }
            page::WALLPAPER if self.gallery == 2 => {
                let area = row(t("Matcha Windows-stilen"), t("Byt även bakgrund när du väljer en Windows-docka"));
                self.switch(g, &mut hits, area, state.pair_wallpaper, Setting::PairWallpaper);
                let wide = (r.right - left - 20.0) / 3.0;
                for (i, (name, file, _)) in crate::pictures::CLASSICS.iter().enumerate() {
                    let tile = rect(left + (i % 3) as f32 * (wide + 10.0), top.get() + 10.0 + (i / 3) as f32 * 164.0, wide, 154.0);
                    let bitmap = self.classics.get(i).and_then(Option::as_ref);
                    let selected = state.wallpaper.is_empty() && self.picture_now.and_then(|n| self.pictures.get(n)).is_some_and(|p| p.0 == file.split('.').next().unwrap_or(""));
                    g.fill(tile, self.corner(12.0), white(if self.pointed(Kind::Settings, &tile) { 0.14 } else { 0.06 }));
                    if let Some(bitmap) = bitmap {
                        g.picture(bitmap, rect(tile.left + 5.0, tile.top + 5.0, wide - 10.0, 115.0), 9.0, 1.0);
                        hits.push((tile, Action::Classic(i)));
                    }
                    if selected { g.outline(tile, self.corner(12.0), tone(accent, 1.0), 2.0); }
                    g.text(name, rect(tile.left, tile.bottom - 34.0, wide, 34.0), 13.0, 600, Align::Center, white(0.96));
                }
                g.text(&self.picture_note, rect(left, top.get() + 186.0, r.right - left, 24.0), 12.0, 400, Align::Left, white(0.7));
            }
            page::WALLPAPER if self.gallery == 0 => {
                // One wallpaper large, the one that is pointed at or else the one that is on, and all of them small below it.
                let (motifs, (columns, room), now) = (self.motifs_shown(), self.motifs_wide(), self.motif_now());
                let mac = self.state.mac();
                let large = if mac {
                    g.fill(rect(left, top.get(), r.right - left, 168.0), 13.0, mac_settings::GROUP);
                    rect(left + 12.0, top.get() + 12.0, 256.0, 144.0)
                } else {
                    rect(left, top.get() + 2.0, 256.0, 144.0)
                };
                let kinds = large.bottom + if mac { 20.0 } else { 14.0 };
                let gap = if mac { 14.0 } else { 7.0 };
                let wide = (r.right - left - (columns - 1) as f32 * gap) / columns as f32;
                let high = (wide * 9.0 / 16.0).floor();
                let stride = high + if mac { 30.0 } else { gap };
                let place = |n: usize| rect(left + (n % columns) as f32 * (wide + gap), kinds + 62.0 + (n / columns) as f32 * stride, wide, high);
                let adjusting = self.adjusting && matches!(now, Some(Motif::Live(_)));
                let seen = || motifs.iter().copied().skip(self.row * columns).take(if adjusting { 0 } else { room * columns }).enumerate();
                let pointed = seen().find(|(n, _)| self.pointed(Kind::Settings, &place(*n))).map(|(_, motif)| motif);
                let shown = pointed.or(now);

                // Beside the large one: what it is, and what can be done with it.
                let x = large.right + 18.0;
                let mut bitmap = shown.map_or_else(|| self.picture_now.and_then(|i| self.pictures.get(i)).and_then(|p| p.1.as_ref()), |motif| match pointed {
                    Some(Motif::Still(family)) => self.stills.get(self.card_still(family)),
                    _ => self.motif_picture(motif),
                });
                g.text(shown.map_or(t("Din egen bild"), |motif| t(motif.name())), rect(x, large.top, r.right - x, 28.0), if mac { 16.0 } else { 20.0 }, 600, Align::Left, white(1.0));
                let detail = match shown {
                    Some(Motif::Live(_)) if shown == now && self.other_wallpaper => t("Väntar, ett annat program är igång"),
                    Some(Motif::Live(_)) => t("Rör sig och svarar när du klickar"),
                    _ if shown == now && !self.picture_note.is_empty() => &self.picture_note,
                    Some(Motif::Still(_)) => t("En stilla bild i din skärms storlek. Drar ingen ström"),
                    None => t("Välj en av bakgrunderna här nedanför"),
                };
                g.text(detail, rect(x, large.top + 29.0, r.right - x, 18.0), 12.0, 400, Align::Left, white(0.65));
                let buttons = rect(x, large.bottom - 34.0, 124.0, 32.0);
                match shown {
                    Some(Motif::Live(_)) if shown == now => {
                        self.button(g, Kind::Settings, &mut hits, buttons, t("Justera…"), self.adjusting, Some(Action::Set(Setting::Adjust)));
                        self.button(g, Kind::Settings, &mut hits, rect(buttons.right + 8.0, buttons.top, 124.0, 32.0), t("Sluta visa"), false, Some(Action::Set(Setting::Wallpaper(0))));
                    }
                    Some(Motif::Still(family)) if shown == now => {
                        // The same picture in its other colours.
                        for number in 0..STILLS[family] {
                            let still = wallpaper::stills().iter().position(|still| *still == (family, number)).unwrap_or(0);
                            let card = rect(x + (number % 4) as f32 * 80.0, large.top + 56.0 + (number / 4) as f32 * 46.0, 73.0, 41.0);
                            let pointed = self.pointed(Kind::Settings, &card);
                            if pointed {
                                bitmap = self.stills.get(still);
                            }
                            small(card, self.stills.get(still), self.still_now == Some(still));
                            hits.push((card, Action::Set(Setting::StillPicture(still))));
                        }
                    }
                    Some(motif) => {
                        let text = match motif {
                            Motif::Still(family) => fill("Klicka för att använda den. Finns i {} färger", STILLS[family]),
                            Motif::Live(_) => t("Klicka för att använda den").into(),
                        };
                        g.text(&text, rect(x, buttons.top, r.right - x, 32.0), 12.5, 500, Align::Left, white(0.80));
                    }
                    None if mac => {
                        bitmap = bitmap.or_else(|| g.wallpaper_preview());
                        self.button(g, Kind::Settings, &mut hits, buttons, t("Lägg till…"), false, Some(Action::Set(Setting::AddPictures)));
                    }
                    None => {}
                }
                match bitmap {
                    Some(picture) => g.picture(picture, large, self.corner(12.0), 1.0),
                    None => g.fill(large, self.corner(12.0), white(0.08)),
                }
                if adjusting && let Some(Motif::Live(scene)) = now {
                    top.set(kinds);
                    let [speed, light, hue, mirror, letters] = state.scene_looks.get(SCENES[scene]).copied().unwrap_or(crate::wallpaper::PLAIN_LOOK);
                let area = row(t("Fart"), t("Bara för den här bakgrunden"));
                self.choice(g, &mut hits, area, &[t("Lugn"), t("Normal"), t("Snabb")], speed, |i| Setting::SceneLook(0, i));
                let area = row(t("Ljus"), t("Hur ljus bakgrunden är"));
                self.choice(g, &mut hits, area, &[t("Mörkare"), t("Normal"), t("Ljusare")], light, |i| Setting::SceneLook(1, i));
                let area = row(t("Spegelvänd"), t("Höger blir vänster"));
                self.switch(g, &mut hits, area, mirror == 1, Setting::SceneLook(3, 1 - mirror));
                let area = row(t("ASCII-konst"), t("Bakgrunden ritad med tecken"));
                self.switch(g, &mut hits, area, letters == 1, Setting::SceneLook(4, 1 - letters));
                let area = row(t("Färgton"), t("Alla färger vrids ett steg runt färgcirkeln"));
                for i in 0..6 {
                    let dot = rect(area.right - 34.0 * (6 - i) as f32 + 6.0, area.top + 12.0, 28.0, 28.0);
                    // What its red would become.
                    let turn = i as f32 * std::f32::consts::TAU / 6.0;
                    let color = [0.5 + 0.45 * turn.cos(), 0.5 + 0.45 * (turn - 2.094).cos(), 0.5 + 0.45 * (turn + 2.094).cos()];
                    g.fill(rect(dot.left + 4.0, dot.top + 4.0, 20.0, 20.0), 10.0, tone(color, 1.0));
                    if i == 0 {
                        g.symbol("\u{E7A7}", dot, 11.0, INK);
                    }
                    if hue == i || self.pointed(Kind::Settings, &dot) {
                        g.outline(dot, 14.0, white(if hue == i { 1.0 } else { 0.4 }), 2.0);
                    }
                    hits.push((dot, Action::Set(Setting::SceneLook(2, i))));
                }
                    return hits;
                }

                // The kinds, and what the little sign on some of the pictures means.
                let mut x = left;
                for (kind, name) in wallpaper::KINDS.into_iter().enumerate() {
                    let chip = rect(x, kinds, g.width(t(name), 12.5, 600) + 24.0, 28.0);
                    let chosen = kind == self.kinds;
                    g.fill(chip, 14.0, white(if chosen { 0.22 } else if self.pointed(Kind::Settings, &chip) { 0.12 } else { 0.06 }));
                    g.text(t(name), chip, 12.5, 600, Align::Center, white(if chosen { 1.0 } else { 0.80 }));
                    hits.push((chip, Action::Set(Setting::Kinds(kind))));
                    x = chip.right + 6.0;
                }
                let sign = |corner: Rect| {
                    g.fill(corner, 7.0, Color { a: 0.60, ..Default::default() });
                    g.symbol("\u{E768}", corner, 6.5, bright(1.0));
                };
                let about = g.width(t("Levande"), 11.5, 500);
                if x + about + 24.0 < r.right {
                    g.text(t("Levande"), rect(r.right - about - 2.0, kinds, about + 2.0, 28.0), 11.5, 500, Align::Left, white(0.65));
                    sign(rect(r.right - about - 22.0, kinds + 7.0, 14.0, 14.0));
                }
                // The colours, on a row of their own: beside the kinds there is not room in every language.
                let mut said = self.colour;
                for (colour, (_, dot)) in wallpaper::COLOURS.into_iter().enumerate() {
                    let area = rect(left + colour as f32 * 24.0, kinds + 33.0, 22.0, 22.0);
                    let near = self.pointed(Kind::Settings, &area);
                    g.fill(rect(area.left + 4.0, area.top + 4.0, 14.0, 14.0), 7.0, hex(dot));
                    g.outline(rect(area.left + 4.0, area.top + 4.0, 14.0, 14.0), 7.0, white(0.35), 1.0);
                    if near || self.colour == Some(colour) {
                        g.outline(area, 11.0, white(if self.colour == Some(colour) { 1.0 } else { 0.4 }), 2.0);
                    }
                    said = if near { Some(colour) } else { said };
                    hits.push((area, Action::Set(Setting::Hue(colour))));
                }
                if let Some(colour) = said {
                    g.text(t(wallpaper::COLOURS[colour].0), rect(left + 24.0 * wallpaper::COLOURS.len() as f32 + 8.0, kinds + 33.0, 200.0, 22.0), 12.0, 500, Align::Left, white(0.80));
                }
                top.set(kinds + 59.0);
                scroll(&mut hits, stride);
                for (n, motif) in seen() {
                    let card = place(n);
                    let selected = now == Some(motif);
                    small(card, match motif { Motif::Still(family) => self.stills.get(self.card_still(family)), Motif::Live(_) => self.motif_picture(motif) }, selected);
                    if mac {
                        let label = rect(card.left + 2.0, card.bottom + 3.0, wide - 4.0, 19.0);
                        g.text(t(motif.name()), label, 12.0, 500, Align::Center, white(if selected { 1.0 } else { 0.88 }));
                    }
                    if let Motif::Live(_) = motif {
                        sign(rect(card.right - 18.0, card.bottom - 18.0, 14.0, 14.0));
                    }
                    hits.push((card, Action::Set(match motif {
                        Motif::Live(scene) => Setting::Wallpaper(scene + 1),
                        Motif::Still(family) => Setting::StillPicture(self.card_still(family)),
                    })));
                }
            }
            page::WALLPAPER => {
                let note = if self.picture_note.is_empty() { t("Kopieras till Glimt. Växlande bilder från Windows stängs av") } else { &self.picture_note };
                let area = row(t("Egna bilder och videor"), note);
                self.button(g, Kind::Settings, &mut hits, rect(area.right - 120.0, area.top + 10.0, 120.0, 32.0), t("Lägg till…"), true, Some(Action::Set(Setting::AddPictures)));
                let (gap, high) = (6.0, 54.0);
                let wide = (r.right - left - (PICTURES_WIDE - 1) as f32 * gap) / PICTURES_WIDE as f32;
                scroll(&mut hits, high + gap);
                // The earlier wallpaper first, if there is one.
                let first = self.picture_before.iter().map(|before| (before, t("Förra"), Setting::Picture(0), None));
                let own = self.pictures.iter().enumerate().map(|(i, (name, picture))| (picture, name.as_str(), Setting::Picture(i + 1), Some(i)));
                for (n, (bitmap, name, setting, own)) in first.chain(own).skip(self.row * PICTURES_WIDE).take(PICTURE_ROWS * PICTURES_WIDE).enumerate() {
                    let card = rect(left + (n % PICTURES_WIDE) as f32 * (wide + gap), top.get() + 3.0 + (n / PICTURES_WIDE) as f32 * (high + gap), wide, high);
                    let cross = rect(card.right - 25.0, card.top + 5.0, 20.0, 20.0);
                    // The picture says more than its file name, unless it cannot be read.
                    let short: String = if own.is_some() && bitmap.is_some() { String::new() } else { name.chars().take(9).collect() };
                    picture(card, bitmap.as_ref(), &short, own.is_some() && own == self.picture_now && state.wallpaper.is_empty());
                    if own.is_some() && crate::film::is_film(name.as_ref()) {
                        let corner = rect(card.right - 20.0, card.bottom - 20.0, 15.0, 15.0);
                        g.fill(corner, 7.5, Color { a: 0.60, ..Default::default() });
                        g.symbol("\u{E768}", corner, 7.0, bright(1.0));
                    }
                    if let Some(i) = own {
                        g.fill(cross, 10.0, Color { a: if self.pointed(Kind::Settings, &cross) { 0.9 } else { 0.55 }, ..Default::default() });
                        g.symbol("\u{E711}", cross, 8.5, bright(1.0));
                        hits.push((cross, Action::Set(Setting::DropPicture(i))));
                    }
                    hits.push((card, Action::Set(setting)));
                }
                if self.pictures.is_empty() && self.picture_before.is_none() {
                    g.text(t("Dina bilder och videor hamnar här"), rect(left, top.get() + 60.0, r.right - left, 24.0), 13.0, 500, Align::Center, white(0.55));
                }
            }
            page::CHANGE => {
                let area = row(t("Byt av sig själv"), t("Till en annan av samma slag som den du har"));
                self.choice(g, &mut hits, area, &[t("Av"), "10 min", "30 min", "1 h"], state.change, Setting::Change);
                let area = row(t("Stilen följer bakgrunden"), t("Färgen och dockan byts så att de passar till bakgrunden"));
                self.switch(g, &mut hits, area, state.match_style, Setting::MatchStyle);
                _ = row(t("Byta bakgrund på skrivbordet"), t("Mittenklicka på skrivbordet, eller Byt bakgrund i högerklicksmenyn"));
                const HIGH: f32 = 78.0;
                let wide = (r.right - left - 4.0 * GAP) / PICKERS.len() as f32;
                for (i, name) in PICKERS.into_iter().enumerate() {
                    let plate = rect(left + i as f32 * (wide + GAP), top.get(), wide, HIGH);
                    let (on, pointed) = (state.picker == i, self.pointed(Kind::Settings, &plate));
                    g.fill(plate, self.corner(11.0), if on { tone(accent, if pointed { 0.30 } else { 0.22 }) } else { white(if pointed { 0.11 } else { 0.05 }) });
                    if on {
                        g.outline(rect(plate.left + 0.75, plate.top + 0.75, wide - 1.5, HIGH - 1.5), self.corner(10.25), tone(accent, 0.9), 1.5);
                    }
                    let light = g.light;
                    Self::picker_sketch(g, i, plate.left + wide / 2.0, plate.top + 30.0, |a| if on { tone(light, a) } else { white(0.8 * a) });
                    g.text(t(name), rect(plate.left + 4.0, plate.bottom - 24.0, wide - 8.0, 18.0), 12.0, if on { 600 } else { 500 }, Align::Center, white(if on { 1.0 } else { 0.8 }));
                    hits.push((plate, Action::Set(Setting::Picker(i))));
                }
                top.set(top.get() + HIGH + GAP);
                let how = if state.picker == 0 { t("Håll mittenknappen och peka, rulla för fler") } else { t("Bläddra med mushjulet eller pilarna, skrivbordet byts direkt") };
                g.text(how, rect(left + 2.0, top.get(), r.right - left, 18.0), 11.5, 400, Align::Left, white(0.6));
            }
            page::DESKTOP => {
                let area = row(t("Ikoner på skrivbordet"), t("Papperskorgen och allt annat som ligger där"));
                self.switch(g, &mut hits, area, !state.no_desktop_icons, Setting::DesktopIcons);
                let area = row(t("Glimts mus på skrivbordet"), t("Markera med höger musknapp, högerklicka för menyn"));
                self.switch(g, &mut hits, area, !state.plain_desktop, Setting::Mouse);
                let area = row(t("Lås alla delars plats"), t("Så att ingen flyttas av misstag"));
                self.switch(g, &mut hits, area, Kind::WIDGETS.iter().all(|k| state.locked.contains(k.name())), Setting::LockAll);
            }
            page::SOUND => {
                let area = row(t("Ljudutgång"), t("Volym och ljudutgång"));
                self.button(g, Kind::Settings, &mut hits, rect(area.right - 145.0, area.top + 10.0, 145.0, 32.0), t("Ljudinställningar"), false, Some(Action::Mixer));
                let area = row(t("Volym med mushjulet"), if state.mac() { t("Rulla över dockan") } else { t("Rulla över dockan eller ön") });
                self.switch(g, &mut hits, area, !state.no_wheel, Setting::Wheel);
                head(t("Skrivbordsbild"));
                let area = row(t("Ljud till bakgrunden"), t("Hörs när skrivbordet är i fokus, tar inget minne annars"));
                self.switch(g, &mut hits, area, state.sound, Setting::Sound);
                let area = row(t("Volym"), t("Bara för bakgrundens ljud"));
                self.slider(g, &mut hits, area, Slider::Volume, ["\u{E992}", "\u{E995}"]);
                let area = row(t("Ljud när du rör bakgrunden"), t("Klicka på skrivbordet så svarar den"));
                self.switch(g, &mut hits, area, !state.no_effects, Setting::Effects);
                head("Spotify");
                let area = row(t("Reklam i Spotify"), if state.ads == 2 { t("Spotify startas om. Mot deras regler, på egen risk") } else { t("Hoppa över startar om Spotify") });
                self.choice(g, &mut hits, area, &[t("Av"), t("Tyst"), t("Hoppa över")], state.ads, Setting::Ads);
                let area = row(t("Spotify på webben"), t("Eget fönster med samma val. Logga in en gång"));
                self.button(g, Kind::Settings, &mut hits, rect(area.right - 110.0, area.top + 10.0, 110.0, 32.0), t("Öppna"), false, Some(Action::Set(Setting::SpotifyWeb)));
            }
            page::DOCK => {
                // Pictures of the screen, because they say more than the names do.
                let cards = |hits: &mut Hits, title: &str, names: [(&str, &str); 3], chosen: usize, setting: fn(usize) -> Setting, paint: &dyn Fn(usize, Rect)| {
                    const HIGH: f32 = 118.0;
                    g.text(title, rect(left + 2.0, top.get(), 400.0, 20.0), 13.0, 600, Align::Left, white(0.85));
                    let wide = (r.right - left - 2.0 * 8.0) / 3.0;
                    for (i, (name, detail)) in names.into_iter().enumerate() {
                        let card = rect(left + i as f32 * (wide + 8.0), top.get() + 24.0, wide, HIGH);
                        noted(name, detail, card);
                        g.fill(card, self.corner(12.0), white(if i == chosen { 0.13 } else if self.pointed(Kind::Settings, &card) { 0.09 } else { 0.05 }));
                        paint(i, rect(card.left + 10.0, card.top + 10.0, wide - 20.0, 60.0));
                        g.text(name, rect(card.left + 12.0, card.top + 73.0, wide - 24.0, 19.0), 13.5, 600, Align::Left, white(0.97));
                        g.text(detail, rect(card.left + 12.0, card.top + 92.0, wide - 22.0, 17.0), 11.0, 400, Align::Left, white(0.65));
                        if i == chosen {
                            g.outline(rect(card.left + 1.0, card.top + 1.0, wide - 2.0, HIGH - 2.0), self.corner(11.0), tone(accent, 1.0), 2.0);
                        }
                        hits.push((card, Action::Set(setting(i))));
                    }
                    top.set(top.get() + 24.0 + HIGH + 12.0);
                };
                let area = row(t("Dockans storlek"), t("Dockan och dess ikoner"));
                self.slider(g, &mut hits, area, Slider::Dock, [t("Liten"), t("Stor")]);
                let shape = if self.stands() { 0 } else { state.wide };
                cards(&mut hits, t("Form"), [(t("Svävande"), t("Rundad, med luft runt om")), (t("Aktivitetsfält"), t("Hela kanten, apparna till vänster")), (t("Aktivitetsfält, mitten"), t("Hela kanten, apparna i mitten"))], shape, Setting::Wide, &|i, r| g.plain(None, g.corners.get(), || screen_picture(g, r, i, 0)));
                let shows = if state.hide_dock { 2 } else if state.keep_dock { 0 } else { 1 };
                cards(&mut hits, t("När en app är öppen"), [(t("Syns alltid"), t("Som aktivitetsfältet i Windows")), (t("Viker undan"), t("Göms när en app behöver platsen")), (t("Gömd"), t("Peka vid kanten så kommer den"))], shows, |i| Setting::Aside(2 - i), &|i, r| g.plain(None, g.corners.get(), || screen_picture(g, r, shape, i + 1)));
                let area = row(t("Sida av skärmen"), t("Du kan också dra dockan i en tom plats i den"));
                self.choice(g, &mut hits, area, &[t("Nere"), t("Uppe"), t("Vänster"), t("Höger")], state.edge(), Setting::Edge);
                if !self.stands() && !self.wide() {
                    if !state.mac() {
                        let area = row(t("Längd"), t("Från så kort som den kan vara till hela kanten"));
                        self.slider(g, &mut hits, area, Slider::Long, [t("Kort"), t("Lång")]);
                    }
                    let area = row(t("Läge längs kanten"), t("Var den svävande dockan ligger"));
                    self.choice(g, &mut hits, area, &[t("Vänster"), t("Mitten"), t("Höger")], state.along(), Setting::Along);
                }
                let area = row(t("Syns också i helskärm"), t("Även över spel och film"));
                self.switch(g, &mut hits, area, state.full_dock, Setting::FullDock);
            }
            page::LOOK => {
                let (gap, high) = (8.0, 58.0);
                let wide = (r.right - left + gap) / LOOKS_WIDE as f32;
                // On a piece of the wallpaper, because much of it is see-through. All of them take three times as long as the rest of the page.
                let row = |group: usize| top.get() + 12.0 + group as f32 * (high + 20.0);
                let samples = || for (group, _) in look::GROUPS.iter().enumerate() {
                    for (n, look) in LOOKS.iter().filter(|l| l.group == group).enumerate() {
                        let picture = rect(left + n as f32 * wide + 4.0, row(group) + 4.0, wide - gap - 8.0, 33.0);
                        style_back(g, picture);
                        look.sample(g, rect(picture.left + 8.0, picture.top + 4.0, wide - gap - 24.0, 25.0));
                    }
                };
                // The plates, then the docks on them, and last the words, so that no dock's shadow falls on its name.
                for (group, _) in look::GROUPS.iter().enumerate() {
                    for (n, (i, _)) in LOOKS.iter().enumerate().filter(|l| l.1.group == group).enumerate() {
                        let card = rect(left + n as f32 * wide, row(group), wide - gap, high);
                        g.fill(card, self.corner(10.0), white(if state.look == i { 0.15 } else if self.pointed(Kind::Settings, &card) { 0.10 } else { 0.05 }));
                    }
                }
                g.kept(Rect { left, top: row(0), right: r.right, bottom: row(look::GROUPS.len() - 1) + high }, samples);
                for (group, name) in look::GROUPS.into_iter().enumerate() {
                    let y = top.get() - 8.0 + group as f32 * (high + 20.0);
                    g.text(t(name), rect(left + 2.0, y, 300.0, 18.0), 12.0, 600, Align::Left, white(0.75));
                    for (n, (i, look)) in LOOKS.iter().enumerate().filter(|l| l.1.group == group).enumerate() {
                        let card = rect(left + n as f32 * wide, y + 20.0, wide - gap, high);
                        let chosen = state.look == i;
                        g.text(look.name, rect(card.left + 3.0, card.bottom - 20.0, wide - gap - 6.0, 18.0), 12.0, if chosen { 600 } else { 500 }, Align::Center, white(0.95));
                        if chosen {
                            g.outline(rect(card.left + 1.0, card.top + 1.0, wide - gap - 2.0, high - 2.0), self.corner(9.0), tone(accent, 1.0), 2.0);
                        }
                        hits.push((card, Action::Set(Setting::Look(i))));
                    }
                }
                self.hint(g, &mut hits, rect(left, r.bottom - 42.0, r.right - left, 42.0));
            }
            page::ICONS => {
                let area = row(t("Visa i dockan"), if state.liquid() {t("Musik, papperskorg och appar")} else {t("Sökfält, musik, papperskorg och appar")});
                for (i, (name, on, setting)) in [(t("Sök"), !state.no_field, Setting::Field), (t("Musik"), state.dock_song, Setting::DockSong), (t("Papperskorg"), !state.no_bin, Setting::Bin), (t("Appar"), !state.no_apps, Setting::Apps)].into_iter().enumerate() {
                    if state.liquid() && setting==Setting::Field { continue; }
                    self.button(g, Kind::Settings, &mut hits, rect(area.right - (4 - i) as f32 * 94.0 + 4.0, area.top + 10.0, 90.0, 32.0), name, on, Some(Action::Set(setting)));
                }
                if !state.no_apps && !self.items.is_empty() {
                    let area = row(t("Välj appar"), t("Klicka för att dölja eller visa"));
                    let step = ((area.right - area.left - 190.0) / self.items.len() as f32).min(38.0);
                    for (i, item) in self.items.iter().enumerate() {
                        let place = rect(area.right - (self.items.len() - i) as f32 * step, area.top + 8.0, step, SETTING - 16.0);
                        let away = item.hidden(&state.away);
                        if self.pointed(Kind::Settings, &place) {
                            g.fill(place, self.corner(9.0), white(0.12));
                        }
                        let size = 26f32.min(step - 2.0);
                        let icon = rect((place.left + place.right - size) / 2.0, (place.top + place.bottom - size) / 2.0, size, size);
                        match &item.big {
                            Some(big) => g.picture(big, icon, 0.0, if away { 0.25 } else { 1.0 }),
                            None => g.symbol("\u{E7C3}", icon, 16.0, white(if away { 0.25 } else { 0.9 })),
                        }
                        if away {
                            g.symbol("\u{ED1A}", icon, 15.0, white(0.95));
                        }
                        hits.push((place, Action::Set(Setting::App(i))));
                    }
                }
                let area = row(t("AI-kompisen"), t("Vaknar när Claude Code eller Codex arbetar"));
                self.choice(g, &mut hits, area, &[t("Dold"), t("Skrivbordet"), t("Dockan")], self.friend(), Setting::Friend);
                list(&mut hits, MENU_ICONS, t("Ikonernas utseende"), t("Hur apparna ser ut i dockan"), t(ICON_LOOKS[state.icon_look]));
                if self.list_open == MENU_ICONS {
                    let names: Vec<_> = ICON_LOOKS.iter().enumerate().map(|(i, name)| (i, t(name))).collect();
                    picker(&mut hits, &names, state.icon_look, Setting::IconLook, &|stage| self.icons_picture(g, stage));
                }
                let area = row(t("Bakom ikonerna"), [t("Det som hör till dockstilen"), t("En cirkel där du pekar"), t("En fyrkant där du pekar"), t("Ingenting alls")][state.behind()]);
                self.choice(g, &mut hits, area, &[t("Stilens"), t("Cirkel"), t("Fyrkant"), t("Inget")], state.behind(), Setting::Behind);
                let area = row(t("Ljusslinga"), t("Små lampor längs dockans kant"));
                self.switch(g, &mut hits, area, state.lights, Setting::Lights);
                let area = row(t("Julpynt i december"), t("Tomteluva på ön och snö på dockan"));
                self.switch(g, &mut hits, area, !state.no_festive, Setting::Festive);
                let area = row(t("Se fönstren i dockan"), t("Peka på en öppen app en stund, så visas dess fönster levande"));
                self.switch(g, &mut hits, area, !state.no_glance, Setting::Glance);
            }
            page::ISLAND if state.mac() => {
                let area=row(t("Visa menyraden"),t("Alltid högst upp i Mac-stil"));
                self.switch(g,&mut hits,area,on(Kind::Island),Setting::Part(Kind::Island));
                for (i,(name,detail)) in [
                    ("Wi-Fi",t("Nätverk och internet")),
                    (t("Ljud"),t("Volym och ljudutgång")),
                    (t("Batteri"),t("Visas på datorer med batteri")),
                    ("Spotlight",t("Sök appar och inställningar")),
                    (t("Program i bakgrunden"),t("Öppna ikonerna i meddelandefältet")),
                    (t("Visa datum"),t("Veckodag och datum bredvid klockan")),
                ].into_iter().enumerate() {
                    let area=row(name,detail);
                    self.switch(g,&mut hits,area,state.mac_status & (1<<i)!=0,Setting::MacStatus(i as u8));
                }
                let area=row(t("Kontrollcenter"),t("Välj genvägar för de nedersta knapparna"));
                self.button(g,Kind::Settings,&mut hits,rect(area.right-160.,area.top+10.,160.,32.),t("Redigera reglage"),false,Some(Action::MacEditControls));
            }
            page::ISLAND => {
                let area = row(t("Ön"), t("Klocka, musik och programmet du använder"));
                self.switch(g, &mut hits, area, on(Kind::Island), Setting::Part(Kind::Island));
                let area = row(t("Ön i helskärm"), t("Även över spel och film"));
                self.switch(g, &mut hits, area, !state.no_game_island, Setting::GameIsland);
                let area = row(t("Datorns belastning i ön"), t("Processor, grafik och minne medan något täcker skärmen"));
                self.switch(g, &mut hits, area, state.game_load, Setting::GameLoad);
                let area = row(t("Fönster ur ön"), t("När du öppnar något från den"));
                self.dropdown(g, &mut hits, rect(area.right - 180.0, area.top + 10.0, 180.0, 32.0), t(UNFOLD_NAMES[state.unfold]), self.list_open == MENU_UNFOLD, Setting::Menu(MENU_UNFOLD));
                if self.list_open == MENU_UNFOLD {
                    let plate = rect(left, top.replace(top.get() + PICKER + GAP), r.right - left, PICKER);
                    g.fill(plate, self.corner(11.0), white(0.05));
                    let wide = (PICKER - 24.0) * 16.0 / 9.0;
                    self.unfold_picture(g, rect(plate.left + 12.0, plate.top + 12.0, wide, PICKER - 24.0), self.preview.2);
                    let (names, wide) = (plate.left + wide + 24.0, (r.right - left - wide - 32.0) / 2.0);
                    for (n, name) in UNFOLD_NAMES.into_iter().enumerate() {
                        let place = rect(names + (n % 2) as f32 * wide, plate.top + 14.0 + (n / 2) as f32 * 38.0, wide - 8.0, 32.0);
                        self.button(g, Kind::Settings, &mut hits, place, t(name), state.unfold == n, Some(Action::Set(Setting::Unfold(n))));
                    }
                }
            }
            page::CLOCK => {
                let (gap, across) = (8.0, 5);
                let (wide, high) = ((r.right - left - (across - 1) as f32 * gap) / across as f32, 96.0);
                for (i, (name, (clock_wide, clock_high))) in CLOCK_NAMES.iter().zip(CLOCK_SIZES).enumerate() {
                    let card = rect(left + (i % across) as f32 * (wide + gap), top.get() + (i / across) as f32 * (high + gap), wide, high);
                    g.fill(card, self.corner(12.0), Color { r: 0.09, g: 0.10, b: 0.15, a: if self.round() == 20.0 { 0.45 } else { 0.92 } });
                    if i == CLOCKS {
                        // The last stands in the wallpaper, so its card shows a picture of that. The widget looks like the first where no wallpaper can.
                        g.depth_card(rect(card.left + 5.0, card.top + 5.0, wide - 10.0, high - 30.0), self.corner(8.0));
                    } else if i > 0 {
                        let size = ((wide - 16.0) / clock_wide).min((high - 30.0) / clock_high);
                        g.plain(None, 1.0, || g.smaller((card.left + card.right - clock_wide * size) / 2.0, card.top + 6.0 + (high - 30.0 - clock_high * size) / 2.0, size, || _ = self.clock(g, i)));
                    }
                    g.text(t(name), rect(card.left, card.bottom - 23.0, wide, 20.0), 11.5, 600, Align::Center, bright(0.9));
                    if state.clock == i || self.pointed(Kind::Settings, &card) {
                        g.outline(card, self.corner(12.0), if state.clock == i { tone(accent, 1.0) } else { white(0.5) }, if state.clock == i { 3.0 } else { 1.5 });
                    }
                    hits.push((card, Action::Set(Setting::Clock(i))));
                }
            }
            page::PARTS => {
                // One click on a picture shows the widget or takes it away. The clock has a page of its own.
                const HIGH: f32 = 60.0;
                for (name, kinds) in GROUPS {
                    // Six in a row, or all of a longer group in narrower ones: the page does not scroll, and another line would push its last rows out.
                    let columns = kinds.len().max(6) as f32;
                    let wide = (r.right - left - (columns - 1.0) * GAP) / columns;
                    g.text(t(name), rect(left + 2.0, top.get() + 2.0, 300.0, 18.0), 12.0, 600, Align::Left, white(0.65));
                    for (i, (kind, symbol)) in kinds.iter().enumerate() {
                        let plate = rect(left + i as f32 * (wide + GAP), top.get() + 23.0, wide, HIGH);
                        let (on, pointed) = (on(*kind), self.pointed(Kind::Settings, &plate));
                        g.fill(plate, self.corner(11.0), if on { tone(accent, if pointed { 0.30 } else { 0.22 }) } else { white(if pointed { 0.11 } else { 0.05 }) });
                        if on {
                            g.outline(rect(plate.left + 0.75, plate.top + 0.75, wide - 1.5, HIGH - 1.5), self.corner(10.25), tone(accent, 0.9), 1.5);
                        }
                        g.symbol(symbol, rect(plate.left, plate.top + 9.0, wide, 22.0), 17.0, if on { tone(g.light, 1.0) } else { white(0.75) });
                        let name = t(kind.name());
                        let name = name.split_once(": ").map_or(name, |box_| box_.1);
                        let weight = if on { 600 } else { 500 };
                        let size = (12.0 * (wide - 4.0) / g.width(name, 12.0, weight)).min(12.0);
                        g.text(name, rect(plate.left + 2.0, plate.top + 35.0, wide - 4.0, 18.0), size, weight, Align::Center, white(if on { 1.0 } else { 0.8 }));
                        hits.push((plate, Action::Set(Setting::Part(*kind))));
                        noted(t(kind.name()), "", plate);
                    }
                    top.set(top.get() + 23.0 + HIGH + 7.0);
                }
                top.set(top.get() + 4.0);
                // What belongs to a widget is only here while it is shown.
                if on(Kind::World) {
                    let area = row(t("Städer i världsklockan"), t("Klicka för nästa stad"));
                    for (i, city) in state.cities.iter().enumerate() {
                        let place = rect(area.right - (4 - i) as f32 * 104.0, area.top + 10.0, 98.0, 32.0);
                        self.button(g, Kind::Settings, &mut hits, place, sys::CITIES[city % sys::CITIES.len()].0, false, Some(Action::Set(Setting::City(i))));
                    }
                }
                if on(Kind::Countdown) {
                let area = row(t("Nedräkning till"), "");
                let (month, day) = state.countdown;
                let label = format!("{day} {}", capitalised(MONTHS[month as usize - 1]));
                g.text(&label, rect(area.right - 300.0, area.top, 150.0, SETTING), 14.0, 600, Align::Center, white(0.95));
                for (i, (x, symbol)) in [(area.right - 340.0, "\u{E76B}"), (area.right - 150.0, "\u{E76C}")].into_iter().enumerate() {
                    self.button(g, Kind::Settings, &mut hits, rect(x, area.top + 10.0, 36.0, 32.0), symbol, false, Some(Action::Set(Setting::Countdown(i))));
                }
                for (i, (x, text)) in [(area.right - 100.0, "−"), (area.right - 56.0, "+")].into_iter().enumerate() {
                    self.button(g, Kind::Settings, &mut hits, rect(x, area.top + 10.0, 40.0, 32.0), text, false, Some(Action::Set(Setting::Countdown(2 + i))));
                }
                }
                // Screen time counts the same.
                if on(Kind::Trail) || on(Kind::Screen) || state.paused {
                    let area = row(t("Pausa Ljusspåret"), t("Det visar vilka program du använt idag"));
                    self.button(g, Kind::Settings, &mut hits, rect(area.right - 168.0, area.top + 10.0, 100.0, 32.0), t("Rensa…"), false, Some(Action::Set(Setting::ClearTrail)));
                    self.switch(g, &mut hits, area, state.paused, Setting::PauseTrail);
                }
                g.text(t("Högerklicka på en widget för storlek, utseende och lås"), rect(left + 2.0, top.get() + 2.0, r.right - left, 18.0), 12.0, 400, Align::Left, white(0.6));
            }
            page::GENERAL => {
                // A new version comes first.
                if let Some((version, busy)) = &self.newer {
                    let area = row(&fill("Glimt {} finns", version), if *busy { t("Hämtar och kontrollerar…") } else if state.auto_update { t("Kommer av sig själv när du tar en paus") } else { t("Hämtas från GitHub. Dina inställningar är kvar") });
                    self.button(g, Kind::Settings, &mut hits, rect(area.right - 110.0, area.top + 10.0, 110.0, 32.0), t("Uppdatera"), true, (!busy).then_some(Action::Set(Setting::Update)));
                }
                let area = row(t("Språk"), "Language · Sprache · Idioma");
                self.choice(g, &mut hits, area, &LANGUAGES.map(|l| l.1), state.language, Setting::Language);
                let area = row(t("Starta Glimt med datorn"), t("Glimt öppnas när du har loggat in"));
                self.switch(g, &mut hits, area, self.starts, Setting::Start);
                let area = row(t("Uppdatera automatiskt"), t("Nya Glimt hämtas från GitHub och startar när du tar en paus"));
                self.switch(g, &mut hits, area, state.auto_update, Setting::AutoUpdate);
                let area = row(if state.mac() { t("Windows-knappen öppnar Spotlight") } else { t("Windows-knappen öppnar Glimts Start") }, t("Även i spel och helskärm"));
                self.switch(g, &mut hits, area, !state.windows_start, Setting::WindowsKey);
                head(t("Hjälp och avsluta"));
                let end = |area: &Rect| rect(area.right - 112.0, area.top + 10.0, 112.0, 32.0);
                let area = row(t("Välkomstguiden"), t("Språk, docka och bakgrund steg för steg"));
                self.button(g, Kind::Settings, &mut hits, rect(area.right - 110.0, area.top + 10.0, 110.0, 32.0), t("Visa"), false, Some(Action::Set(Setting::Guide(0))));
                let area = row(t("Det här är nytt"), t("Nyheterna i den här versionen"));
                self.button(g, Kind::Settings, &mut hits, rect(area.right - 110.0, area.top + 10.0, 110.0, 32.0), t("Visa"), false, Some(Action::Set(Setting::WhatsNew(1))));
                let area = row(t("Avsluta Glimt"), t("Aktivitetsfältet i Windows kommer tillbaka"));
                self.button(g, Kind::Settings, &mut hits, end(&area), t("Avsluta"), false, Some(Action::Quit));
                let area = row(t("Ta bort Glimt"), t("Allt i Windows blir som innan du började med Glimt"));
                self.button(g, Kind::Settings, &mut hits, end(&area), t("Ta bort…"), false, Some(Action::Set(Setting::RemoveGlimt)));
            }
            page::DISCORD => {
                let area = row(t("Vakta Discords inloggning"), t("Windows antecknar alla program som läser den. Godkänn en gång som administratör"));
                self.switch(g, &mut hits, area, self.watch_on != self.watch_busy, Setting::Watch);
                if self.watch_on && self.readers.is_empty() {
                    row(t("Inget program har läst den än"), t("Discord själv visas också här"));
                }
                // Not with `row`, so that the programs never turn up when the settings are searched.
                for reader in self.readers.iter().take(8).filter(|_| self.watch_on) {
                    let plate = rect(left, top.replace(top.get() + SETTING + GAP), r.right - left, SETTING);
                    g.fill(plate, self.corner(11.0), if reader.discord { white(0.05) } else { Color { r: 1.0, g: 0.3, b: 0.25, a: 0.16 } });
                    let who = if reader.discord { t("Discord själv") } else { t("Inte Discord") };
                    g.text(&reader.name(), rect(plate.left + 14.0, plate.top + 7.0, 226.0, 20.0), 14.0, 500, Align::Left, white(0.97));
                    let detail = format!("{who} · {} · {}", reader.when(), if reader.count == 1 { t("en gång").to_string() } else { fill("{} gånger", reader.count) });
                    g.text(&detail, rect(plate.left + 14.0, plate.top + 27.0, 226.0, 17.0), 11.5, 400, Align::Left, white(0.65));
                    g.text(&reader.program, rect(plate.left + 250.0, plate.top, plate.right - plate.left - 264.0, SETTING), 11.0, 400, Align::Right, white(0.5));
                }
            }
            page::WINDOWS => {
                let area = row(t("Ersätt aktivitetsfältet"), t("Stäng av för att se Windows eget fält"));
                self.switch(g, &mut hits, area, !state.windows_taskbar, Setting::Taskbar);
                let area = row(t("Glimts Alt+Tab"), t("Stora levande bilder av fönstren. Spel i helskärm behåller Windows egen"));
                // In the same row. Before the switch, which answers in the whole row.
                self.dropdown(g, &mut hits, rect(area.right - 180.0, area.top + 10.0, 120.0, 32.0), t(crate::stage::NAMES[state.alt_look]), self.list_open == MENU_ALT, Setting::Menu(MENU_ALT));
                self.switch(g, &mut hits, area, state.alt_tab, Setting::AltTab);
                if self.list_open == MENU_ALT {
                    let plate = rect(left, top.replace(top.get() + PICKER + GAP), r.right - left, PICKER);
                    g.fill(plate, self.corner(11.0), white(0.05));
                    let wide = (plate.right - plate.left - 12.0) / crate::stage::LOOKS as f32;
                    for (n, name) in crate::stage::NAMES.into_iter().enumerate() {
                        let card = rect(plate.left + 6.0 + n as f32 * wide, plate.top + 6.0, wide, PICKER - 12.0);
                        let high = PICKER - 46.0;
                        let narrow = (high * 16.0 / 9.0).min(wide - 12.0);
                        let picture = rect((card.left + card.right - narrow) / 2.0, card.top + 6.0, narrow, high);
                        self.alt_picture(g, picture, n, self.preview.2);
                        if state.alt_look == n {
                            g.outline(picture, 8.0, tone(accent, 1.0), 2.0);
                        }
                        g.text(t(name), rect(card.left, picture.bottom + 4.0, wide, 20.0), 12.5, 600, Align::Center, white(0.97));
                        hits.push((card, Action::Set(Setting::AltLook(n))));
                    }
                }
                let moves = !state.still && sys::animations_on();
                let area = row(t("Kasta fönster"), if moves { t("Släpp det i farten, så glider det vidare och stannar mjukt") } else { t("Kräver att animationer är på") });
                self.switch(g, &mut hits, area, state.throw, Setting::Throw);
                let area = row(t("Ordna fönster automatiskt"), t("Fönster delar på skärmen när ett öppnas eller stängs"));
                self.switch(g, &mut hits, area, state.tiles, Setting::Tiles);
                // The Mac style has all its apps as large icons instead.
                if !state.mac() {
                    let area = row(t("Start visar"), t("Mappar som sorterar sig själva, eller bara listan"));
                    self.choice(g, &mut hits, area, &[t("Mappar"), t("A–Ö")], state.start_list as usize, Setting::StartView);
                }
                let area = row(t("Print Screen öppnar Glimts skärmklipp"), t("Spel i helskärm behåller den från Windows"));
                self.switch(g, &mut hits, area, state.snip_key, Setting::SnipKey);
                head(t("Appar och filer"));
                let area = row(t("Rensa Windows"), t("Appar, reklam, spårning, AI och skräp på ett ställe"));
                self.button(g, Kind::Settings, &mut hits, rect(area.right - 112.0, area.top + 10.0, 112.0, 32.0), t("Öppna"), false, Some(Action::Clean));
                self.button(g, Kind::Settings, &mut hits, rect(area.right - 270.0, area.top + 10.0, 150.0, 32.0), t("Alla program"), false, Some(Action::Installed));
                let area = row(t("Textfiler"), t("Visa Glimt under Öppna med i Utforskaren"));
                self.switch(g, &mut hits, area, self.opens_text, Setting::OpenText);
            }
            _ => {}
        }
        hits
    }

    /// An icon, with nothing behind it, that the pointer comes to again and again, with the chosen way to move.
    /// A piece of a dock with three of its apps, for the pictures in the settings: the plate, and where each icon sits.
    fn dock_plate(&self, g: &Gfx, stage: Rect) -> [Rect; 3] {
        let (middle, size) = ((stage.top + stage.bottom) / 2.0, 30.0);
        g.fill(rect(stage.left - 2.0, middle - 25.0, stage.right - stage.left + 4.0, 50.0), 16.0, Color { r: 0.07, g: 0.08, b: 0.11, a: 0.85 });
        let step = (stage.right - stage.left) / 3.0;
        std::array::from_fn(|i| rect(stage.left + step * (i as f32 + 0.5) - size / 2.0, middle - size / 2.0, size, size))
    }

    fn small_icon(&self, g: &Gfx, i: usize, place: Rect) {
        match self.items.get(i).and_then(|item| item.big.as_ref().or(item.icon.as_ref())) {
            Some(icon) => g.icon(icon, place),
            None => g.symbol("\u{E7C3}", place, 18.0, white(0.9)),
        }
    }

    /// Three apps as they look in the dock right now.
    fn icons_picture(&self, g: &Gfx, stage: Rect) {
        for (i, place) in self.dock_plate(g, stage).into_iter().enumerate() {
            self.small_icon(g, i, place);
        }
    }

    /// A click on the middle one, again and again.
    fn tap_picture(&self, g: &Gfx, stage: Rect) {
        let places = self.dock_plate(g, stage);
        let t = ((self.preview.2 - 0.25) / 1.2).clamp(0.0, 1.0);
        let middle = |r: Rect| ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
        let (x, y) = middle(places[1]);
        let light = tone(g.light, 1.0);
        if self.state.tap == SPOT {
            g.glow(x + 34.0 * (self.preview.2 * 2.6).sin(), y, 40.0, Color { a: 0.55, ..light });
        }
        let clicked = self.preview.2 > 0.25 && t < 1.0;
        g.clipped(rect(stage.left - 2.0, y - 25.0, stage.right - stage.left + 4.0, 50.0), || if clicked { tap_effect(g, self.state.tap, x, y, t, &white, light) });
        for (i, place) in places.into_iter().enumerate() {
            let fade = if clicked { 1.0 - t } else { 0.0 };
            let place = match self.state.tap {
                3 if i == 1 => {
                    let squash = 1.0 - 0.24 * (1.0 - t).powi(2) * (t * 10.0).cos() * fade.signum();
                    let (w, h) = ((place.right - place.left) * squash, (place.bottom - place.top) * squash);
                    rect((place.left + place.right - w) / 2.0, (place.top + place.bottom - h) / 2.0, w, h)
                }
                6 => {
                    let wave = (t * std::f32::consts::PI).sin() * fade.signum();
                    let (dx, dy) = if i == 1 { (0.0, -8.0 * wave) } else { ((i as f32 - 1.0) * 5.0 * wave, 0.0) };
                    rect(place.left + dx, place.top + dy, place.right - place.left, place.bottom - place.top)
                }
                _ => place,
            };
            self.small_icon(g, i, place);
        }
    }

    fn play_picture(&self, g: &Gfx, stage: Rect) {
        let size = (stage.right - stage.left) / (3.4 * ICON);
        // The icon rests in the middle of its place.
        let (middle, base) = ((stage.left + stage.right) / 2.0, (stage.top + stage.bottom) / 2.0 + (ICON / 2.0 + 4.0) * size);
        let (lift, swing) = (self.preview.0.at, self.preview.1.at);
        let pose = pose(self.state.play, self.state.play != 3, lift, swing);
        let place = rect(middle + (pose.along - pose.wide / 2.0) * size, base - 4.0 * size - (pose.high + pose.away) * size, pose.wide * size, pose.high * size);
        let paint = || match self.items.first().and_then(|i| i.big.as_ref()) {
            Some(icon) => g.icon(icon, place),
            None => g.symbol("\u{E7C3}", place, 18.0 * size, tone(g.light, 1.0)),
        };
        if pose.turn != 0.0 { g.tilted(pose.turn, (place.left + place.right) / 2.0, place.top + (place.bottom - place.top) * pose.pivot, paint) } else { paint() }
    }

    /// The dock for `tuck_picture`, at the lower edge of its picture.
    pub fn paint_small_dock(&self, g: &Gfx) {
        LOOKS[self.state.look].sample(g, rect(16.0, SMALL_DOCK.1 - 8.0 - 36.0, SMALL_DOCK.0 - 32.0, 36.0));
    }

    /// The lower part of a small screen, where the dock hides in the chosen way. The pieces are those of the real one.
    fn tuck_picture(&self, g: &Gfx, stage: Rect, t: f32) {
        g.clipped_round(stage, 8.0, || {
            g.sheen(stage, 0.0, hex(0x2b3a5c), hex(0x8fa4c8), false);
            let Some((dock, scale)) = &self.small_dock else { return };
            let pieces = tuck_pieces(self.state.tuck, 0, SMALL_DOCK, (16.0, SMALL_DOCK.0 - 16.0), 54.0, t);
            g.smaller(stage.left, stage.bottom - SMALL_DOCK.1, 1.0, || g.pieces(dock, *scale, pieces));
        });
    }

    /// A small screen where six made-up windows stand in one of the looks of Alt+Tab, `seconds` after it began. The places are those of the real one.
    pub(crate) fn alt_picture(&self, g: &Gfx, stage: Rect, look: usize, seconds: f32) {
        use crate::stage::{self, Scene, Seat};
        const COUNT: usize = 6;
        let (wide, high) = (stage.right - stage.left, stage.bottom - stage.top);
        let step = alt_step(seconds);
        let mut glide = (seconds / ALT_TURN).floor() + step * step * (3.0 - 2.0 * step);
        let grey = |light: f32| Color { r: light, g: light, b: light, a: 1.0 };
        let window = |r: Rect, light: f32| {
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            g.fill(r, 2.0, grey(0.93 * light));
            g.fill(rect(r.left, r.top, w, h * 0.16), 2.0, grey(0.62 * light));
            let block = tone(g.light, 1.0);
            g.fill(rect(r.left + w * 0.12, r.top + h * 0.34, w * 0.6, h * 0.28), 1.0, Color { r: block.r * light, g: block.g * light, b: block.b * light, a: 1.0 });
        };
        g.clipped_round(stage, 8.0, || {
            g.sheen(stage, 0.0, hex(0x1a2440), hex(0x0c1020), false);
            if look == 0 {
                let chosen = glide.floor() as usize % 3;
                let (cw, ch) = (wide * 0.27, high * 0.34);
                for i in 0..COUNT {
                    let cell = rect(stage.left + wide * 0.06 + (i % 3) as f32 * wide * 0.305, stage.top + high * 0.12 + (i / 3) as f32 * high * 0.42, cw, ch);
                    if i == chosen {
                        g.outline(rect(cell.left - 3.0, cell.top - 3.0, cw + 6.0, ch + 6.0), 4.0, tone(g.light, 1.0), 2.0);
                    }
                    window(cell, 1.0);
                }
                return;
            }
            // The fan does not go round: there and back.
            if look == stage::FAN {
                glide = 1.0 + if glide <= 2.0 { glide } else { 2.0 * (3.0 - glide) };
            }
            let area = [0, 0, wide as i32 * 8, high as i32 * 8];
            let seats: Vec<Seat> = (0..COUNT).map(|i| Seat { slot: i as f32, shape: (area[2] as f32 * 0.6, area[3] as f32 * 0.6), home: None, pictured: 1.0 }).collect();
            let scene = Scene { look, count: COUNT as f32, glide, open: 1.0, top: 0, area };
            for card in stage::arrange(&scene, &seats) {
                let pose = card.pose;
                let c = stage::corners(&pose, scene.stage());
                let (x, y) = (stage.left + (c[0].0 + c[3].0) / 16.0, stage.top + (c[0].1 + c[3].1) / 16.0);
                let (w, h) = ((c[1].0 - c[0].0).hypot(c[1].1 - c[0].1) / 8.0, (c[2].0 - c[0].0).hypot(c[2].1 - c[0].1) / 8.0);
                if pose.clear < 0.05 {
                    continue;
                }
                let place = rect(x - w / 2.0, y - h / 2.0, w, h);
                g.tilted(-pose.roll.to_degrees(), x, y, || {
                    window(place, pose.light);
                    if card.chosen > 0.5 {
                        g.outline(place, 2.0, tone(g.light, 1.0), 1.5);
                    }
                });
            }
        });
    }

    /// How far the window in the preview has come, `seconds` after it began.
    pub fn unfolded(&self, seconds: f32) -> f32 {
        ((seconds - 0.3) / crate::shell::flight_time(crate::shell::UNFOLDS[self.state.unfold], self.state.pace)).clamp(0.0, 1.0)
    }

    /// A small screen where a window comes out of the island in the chosen way, `seconds` after it began. The pieces are those of the real flight.
    fn unfold_picture(&self, g: &Gfx, stage: Rect, seconds: f32) {
        use windows::Win32::Foundation::RECT;
        const WINDOW: RECT = RECT { left: 300, top: 190, right: 2260, bottom: 1330 };
        const PILL: RECT = RECT { left: 1080, top: 40, right: 1480, bottom: 130 };
        let style = crate::shell::UNFOLDS[self.state.unfold];
        let t = self.unfolded(seconds);
        let size = (stage.right - stage.left) / 2560.0;
        let at = |l: f32, t: f32, r: f32, b: f32| Rect { left: stage.left + l * size, top: stage.top + t * size, right: stage.left + r * size, bottom: stage.top + b * size };
        let colour = tone(g.light, 1.0);
        let grey = |light: f32| Color { r: light, g: light, b: light, a: 1.0 };
        // What is in the window: where it is, and its colour.
        let mut inside = vec![((0, 0, 1960, 1140), grey(0.95)), ((0, 0, 1960, 130), grey(0.80)), ((50, 35, 520, 130), grey(0.95)), ((0, 130, 420, 1140), grey(0.88)), ((520, 230, 1860, 560), colour)];
        inside.extend((0..4).map(|i| ((60, 230 + i * 150, 360, 290 + i * 150), grey(0.72))));
        inside.extend((0..3).map(|i| ((520 + i * 460, 650, 940 + i * 460, 1040), grey(0.78))));
        g.clipped_round(stage, 8.0, || {
            g.fill(stage, 0.0, Color { r: 0.16, g: 0.19, b: 0.29, a: 1.0 });
            let away = ((seconds - PREVIEW + 0.25) / 0.2).clamp(0.0, 1.0); // gone before it begins again
            if t > 0.0 && away < 1.0 {
                let pieces = crate::shell::flight_out(style, 25, WINDOW, PILL, t);
                // Each goes a little over the next one, so that no line shows between them.
                let lowest = pieces.last().map_or(0, |p| p.1.bottom) as f32;
                for (part, place, clear) in pieces.into_iter().filter(|p| p.1.bottom > p.1.top) {
                    let (fx, fy) = ((place.right - place.left) as f32 / (part.right - part.left).max(1) as f32, (place.bottom - place.top) as f32 / (part.bottom - part.top).max(1) as f32);
                    for ((l, t, r, b), colour) in &inside {
                        let (l, t, r, b) = (part.left.max(*l), part.top.max(*t), part.right.min(*r), part.bottom.min(*b));
                        if r > l && b > t {
                            let (x, y) = (|x: i32| place.left as f32 + (x - part.left) as f32 * fx, |y: i32| place.top as f32 + (y - part.top) as f32 * fy);
                            g.fill(at(x(l), y(t), x(r), (y(b) + 1.5 / size).min(lowest)), 0.0, Color { a: clear * (1.0 - away), ..*colour });
                        }
                    }
                }
            }
            // The island: it goes into the window in that way, and comes out as a new one.
            let (alpha, whole) = if style != crate::shell::BECOME || t == 0.0 { (1.0, 1.0) } else {
                let new = ((seconds - 0.3 - crate::shell::flight_time(style, self.state.pace) - 0.1) / 0.3).clamp(0.0, 1.0);
                if new > 0.0 { (1.0, 1.0 + 2.7 * (new - 1.0).powi(3) + 1.7 * (new - 1.0).powi(2)) } else { (1.0 - (seconds - 0.3) / 0.1, 1.0) }
            };
            if alpha > 0.0 {
                let (x, y, w, h) = (1280.0, 85.0, 200.0 * whole, 45.0 * whole);
                g.fill(at(x - w, y - h, x + w, y + h), h * size, Color { r: 0.03, g: 0.03, b: 0.05, a: alpha });
            }
        });
    }

    /// What takes this setting back to how it is now. None when it changes nothing, only looks around, or asks first.
    pub fn back_from(&self, setting: Setting) -> Option<Back> {
        use Setting::*;
        let s = &self.state;
        let scene = SCENES.iter().position(|name| *name == s.wallpaper).map_or(0, |i| i + 1);
        let shows = if s.hide_dock { 0 } else if s.keep_dock { 2 } else { 1 };
        // The glass dock comes and goes with its style, and some styles bring a wallpaper: then all of the desktop is kept.
        if let Look(i) = setting && (!s.mac() && s.has_liquid_look() && s.liquid() != (LOOKS[i].name == "Liquid Glass") || crate::pictures::paired(s.pair_wallpaper, LOOKS[i].name).is_some()) {
            return Some(Back { settings: vec![Look(s.look)], worn: Some(self.worn_here()) });
        }
        // Those that have a value go back to the one they have.
        let before = match setting {
            Wide(_) => Some(Wide(s.wide)),
            Long(_) => Some(Long(s.long)),
            Aside(_) => Some(Aside(shows)),
            Edge(_) | Along(_) | Place(_) => Some(Place(s.place)),
            Dock(_) => Some(Dock(s.dock)),
            Look(i) if s.no_tiles && LOOKS[i].tiles == Tile::Bubble => {
                return Some(Back { settings: vec![Look(s.look), Behind(s.behind())], worn: None });
            }
            Look(_) => Some(Look(s.look)),
            IconLook(_) => Some(IconLook(s.icon_look)),
            Behind(_) => Some(Behind(s.behind())),
            Friend(_) => Some(Friend(self.friend())),
            Play(_) => Some(Play(s.play)),
            Tap(_) => Some(Tap(s.tap)),
            Colour(_) => Some(Colour(s.colour)),
            Glass(_) => Some(Glass(s.glass)),
            Night(_) => Some(Night(s.night)),
            NightStrength(_) => Some(NightStrength(s.night_strength)),
            Corners(_) => Some(Corners(s.corners)),
            StartView(_) => Some(StartView(s.start_list as usize)),
            Panels(_) => Some(Panels(s.panels)),
            Pace(_) => Some(Pace(s.pace)),
            Opening(_) => Some(Opening(s.opening)),
            Flight(_) => Some(Flight(s.flight)),
            Unfold(_) => Some(Unfold(s.unfold)),
            Tuck(_) => Some(Tuck(s.tuck)),
            // To choose a look turns Alt+Tab on.
            AltLook(_) if !s.alt_tab => return Some(Back { settings: vec![AltLook(s.alt_look), AltTab], worn: None }),
            AltLook(_) => Some(AltLook(s.alt_look)),
            Picker(_) => Some(Picker(s.picker)),
            Ads(_) => Some(Ads(s.ads)),
            Clock(_) | Part(Kind::Clock) => Some(Clock(s.clock)),
            Change(_) => Some(Change(s.change)),
            Volume(_) => Some(Volume(s.volume)),
            Language(_) => Some(Language(s.language)),
            SceneLook(part, _) => Some(SceneLook(part, s.scene_looks.get(&s.wallpaper).copied().unwrap_or(wallpaper::PLAIN_LOOK)[part.min(4)])),
            _ => None,
        };
        if let Some(before) = before {
            let mut settings = vec![before];
            if matches!(setting, Wide(_)) {
                settings.push(Place(s.place)); // a standing dock is laid down by it
            }
            return (before != setting).then_some(Back { settings, worn: None });
        }
        match setting {
            // A switch goes back when it is pressed once more.
            Field | DockSong | Lights | Festive | AutoUpdate | Bin | Apps | App(_) | FullDock | StyleAll | Still | Theme | Sound | Effects | Wheel | GameIsland | Glance | News | Boxes | Quiet | Clips | LockPart(_) | GameLoad | Work | Pointer | Throw | Part(_) | PauseTrail | Lock(_) | Mouse | Tiles | DesktopIcons | WindowsKey | SnipKey | Start | Taskbar | Tweak(_) | WhatsNew(2) => Some(Back { settings: vec![setting], worn: None }),
            Countdown(i) => Some(Back { settings: vec![Countdown(i ^ 1)], worn: None }),
            // shortcut: undoing a step past the largest or smallest size moves one step back anyway; rare enough to leave.
            Size(kind, larger) => Some(Back { settings: vec![Size(kind, !larger)], worn: None }),
            WidgetLook(kind) => Some(Back { settings: vec![WidgetLook(kind); WIDGET_LOOKS.len() - 1], worn: None }), // round to the look before
            Mac => None,
            MacStatus(_) | PairWallpaper => Some(Back { settings: vec![setting], worn: None }),
            MatchStyle => Some(Back { settings: vec![MatchStyle], worn: Some(self.worn_here()) }),
            // These change many things at once. A picture that Glimt does not know cannot be found again.
            // A live one is only turned off, and then Windows shows its own again.
            Wallpaper(_) | Ready(_) | Surprise | Preset(_) | WhatsNew(4 | 5) => Some(Back { settings: vec![], worn: Some(self.worn_here()) }),
            StillPicture(_) if scene > 0 || self.still_now.is_some() || self.picture_now.is_some() => Some(Back { settings: vec![], worn: Some(self.worn_here()) }),
            _ => None,
        }
    }

    /// What on the open page is not as it is for someone new.
    pub fn changed_on_page(&self) -> Vec<Setting> {
        use Setting::*;
        let (s, mut plain) = (&self.state, State::new());
        // The dock of the macOS layout and the glass one have defaults of their own.
        if s.mac() {
            plain.switch_mac();
        } else if s.liquid() {
            plain.look = s.look;
            plain.bring_glass_dock();
        }
        let look = if s.mac() { plain.look } else { State::new().look };
        let switches = |all: &[(bool, Setting)]| all.iter().filter(|(changed, _)| *changed).map(|(_, setting)| *setting).collect::<Vec<_>>();
        let hidden = |kind: Kind| s.hidden.contains(kind.name()) != plain.hidden.contains(kind.name());
        match self.tab {
            page::DOCK => switches(&[(s.dock != plain.dock, Dock(plain.dock)), (s.wide != plain.wide, Wide(plain.wide)), (s.hide_dock || !s.keep_dock, Aside(2)), (s.place != plain.place, Place(plain.place)), (s.full_dock, FullDock), (s.long != 0 && !s.mac(), Long(0))]),
            page::LOOK => switches(&[(s.look != look, Look(look))]),
            page::ICONS => switches(&[(s.no_field, Field), (s.dock_song, DockSong), (s.lights, Lights), (s.no_festive, Festive), (s.no_bin, Bin), (s.no_apps, Apps), (s.icon_look != 0, IconLook(0)), (s.behind() != 0, Behind(0)), (s.no_glance, Glance), (self.friend() != 0, Friend(0))]),
            page::COLOUR => switches(&[(s.colour != 0, Colour(0)), (s.glass != plain.glass, Glass(plain.glass)), (!s.style_all, StyleAll), (s.plain_windows, Theme), (s.corners != plain.corners, Corners(plain.corners))]),
            page::SCREEN => switches(&[(s.panels != plain.panels, Panels(plain.panels)), (s.night != 0, Night(0)), (s.night_strength != plain.night_strength, NightStrength(plain.night_strength)), (s.mac_pointer() != s.mac(), Pointer)]),
            page::MOTION => switches(&[(s.still, Still), (s.pace != plain.pace, Pace(plain.pace)), (s.opening != 0, Opening(0)), (s.flight != plain.flight, Flight(plain.flight)), (s.play != plain.play, Play(plain.play)), (s.tap != 0, Tap(0)), (s.tuck != 0, Tuck(0))]),
            page::ADVANCED => switches(&[(s.sees() != plain.sees(), Through), (s.clips, Clips), (s.no_work, Work)]),
            page::CHANGE => switches(&[(s.picker != 0, Picker(0)), (s.match_style, MatchStyle), (s.change != 0, Change(0))]),
            page::DESKTOP => switches(&[(s.no_desktop_icons, DesktopIcons), (s.plain_desktop, Mouse)]),
            page::SOUND => switches(&[(s.sound, Sound), (s.volume != plain.volume, Volume(plain.volume)), (s.no_wheel, Wheel), (s.no_effects, Effects), (s.ads != plain.ads, Ads(plain.ads))]),
            page::ISLAND if s.mac() => switches(&[(hidden(Kind::Island), Part(Kind::Island))]).into_iter()
                .chain((0..6).filter(|n| s.mac_status & (1 << n) == 0).map(MacStatus)).collect(),
            page::ISLAND => switches(&[(hidden(Kind::Island), Part(Kind::Island)), (s.no_game_island, GameIsland), (s.game_load, GameLoad), (s.unfold != 0, Unfold(0))]),
            page::NOTICES => switches(&[(s.no_news, News), (s.no_quiet, Quiet), (s.no_boxes, Boxes)]),
            page::CLOCK => switches(&[(s.clock != plain.clock, Clock(plain.clock))]),
            page::PARTS => Kind::WIDGETS.into_iter().filter(|kind| *kind != Kind::Clock && hidden(*kind)).map(Part).collect(),
            _ => vec![],
        }
    }

    /// Two choices that work against each other: what that means, the name of the button that helps, and what it does.
    fn advice(&self) -> Option<(&'static str, &'static str, Setting)> {
        let (s, look) = (&self.state, &LOOKS[self.state.look]);
        if s.no_tiles && look.tile.a.max(look.front.a) > 0.0 {
            Some(("Rutorna bakom ikonerna är dolda, så hela stilen syns inte", "Visa dem", Setting::Behind(0)))
        } else if s.colour != 0 && look.accent.is_some() {
            Some(("Din egen färg ersätter den som hör till stilen", "Använd stilens", Setting::Colour(0)))
        } else if !s.style_all && s.look != 0 {
            Some(("Start och inställningarna har ett annat utseende än dockan", "Gör lika", Setting::StyleAll))
        } else {
            None
        }
    }

    /// The part that is open, or the page where that has a name of its own.
    pub fn part_title(&self) -> &'static str {
        if self.tab == page::DISCORD { t("Discord-vakt") } else { page_title(PARTS[self.section()].name, self.state.mac()) }
    }

    /// Pages and rows whose name, text or everyday words have what is written in the search field: page, name, and where it is.
    pub fn found_settings(&self) -> Vec<(Setting, String, String)> {
        let query = self.finding.trim().to_lowercase();
        if query.is_empty() {
            return vec![];
        }
        let found = self.settings_with(&|text| text.to_lowercase().contains(&query));
        if found.is_empty() { self.settings_with(&|text| slips(text, &query).is_some()) } else { found } // misspelt
    }

    fn settings_with(&self, has: &dyn Fn(&str) -> bool) -> Vec<(Setting, String, String)> {
        let mac = self.state.mac();
        let place = |page: Setting| PARTS.iter().find_map(|part| {
            let (part, own) = (page_title(part.name, mac), page_title(part.pages.iter().find(|p| opens(**p) == page)?.2, mac));
            Some(if part == own { part.to_string() } else { format!("{part} · {own}") })
        }).unwrap_or_default();
        // The best come first: those with the word in their name, then those that people call by it, then those that only tell of it.
        let mut found = vec![];
        for part in &PARTS {
            for (i, page) in part.pages.iter().enumerate() {
                let name = page_title(page.2, mac);
                if has(name) || i == 0 && has(page_title(part.name, mac)) {
                    found.push((0, opens(*page), name.to_string(), place(opens(*page))));
                }
            }
        }
        for (page, name, detail) in self.seen_rows.borrow().iter() {
            let also = || ALSO.iter().any(|(row, words)| t(row) == name && words.split('|').any(has));
            let rank = if has(name) { 1 } else if also() { 2 } else if has(detail) { 3 } else { continue };
            if !found.iter().any(|f| f.1 == *page && f.2 == *name) {
                found.push((rank, *page, name.clone(), if detail.is_empty() { place(*page) } else { format!("{} · {detail}", place(*page)) }));
            }
        }
        found.sort_by_key(|f| f.0);
        found.truncate(10);
        found.into_iter().map(|(_, page, name, detail)| (page, name, detail)).collect()
    }

    /// The three kinds of glass, each as a piece of a dock over the same bright picture.
    fn glass_cards(&self, g: &Gfx, hits: &mut Hits, area: Rect) {
        const PICTURE: f32 = GLASS_CARD - 25.0;
        let wide = 206.0;
        for (i, (glass, name)) in [(0, t("Klart")), (1, t("Normalt")), (2, t("Mörkt"))].into_iter().enumerate() {
            let card = rect(area.left + 3.0 + i as f32 * (wide + 18.0), area.top + 3.0, wide, PICTURE - 3.0);
            let place = Rect { bottom: area.bottom, ..card };
            let (chosen, pointed) = (self.state.glass == glass, self.pointed(Kind::Settings, &place));
            g.plain(None, g.corners.get(), || g.clipped_round(card, 11.0, || {
                let (x, y) = (card.left, card.top);
                // Soft behind frosted glass, and sharp everywhere else.
                let scenery = |soft: bool| {
                    g.sheen(card, 0.0, hex(0x3d6df2), hex(0xb05be0), false);
                    for (cx, cy, radius, colour) in [(30.0, 74.0, 34.0, 0xff8a3c), (92.0, 26.0, 24.0, 0xffd84d), (128.0, 84.0, 30.0, 0x35d6b4), (182.0, 40.0, 32.0, 0xff5f8f)] {
                        if soft {
                            g.glow(x + cx, y + cy, radius * 1.75, hex(colour));
                        } else {
                            g.fill(rect(x + cx - radius, y + cy - radius, 2.0 * radius, 2.0 * radius), radius, hex(colour));
                        }
                    }
                };
                scenery(false);
                let plate = rect(x + 22.0, y + 27.0, wide - 44.0, 46.0);
                if glass > 0 {
                    g.clipped_round(plate, 15.0, || scenery(true));
                    g.fill(plate, 15.0, Color { r: 0.10, g: 0.11, b: 0.16, a: if glass == 1 { 0.42 } else { 0.72 } });
                } else {
                    g.fill(plate, 15.0, bright(0.10));
                }
                g.outline(plate, 15.0, bright(if glass > 0 { 0.35 } else { 0.75 }), 1.0);
                for n in 0..4 {
                    let icon = rect(plate.left + 13.0 + n as f32 * 36.0, plate.top + 9.0, 28.0, 28.0);
                    g.fill(icon, 8.0, bright(0.95));
                    g.fill(rect(icon.left + 8.0, icon.top + 8.0, 12.0, 12.0), 6.0, hex([0x3478f6, 0x34c759, 0xff9f0a, 0xff375f][n]));
                }
            }));
            if chosen || pointed {
                let around = rect(card.left - 3.0, card.top - 3.0, wide + 6.0, card.bottom - card.top + 6.0);
                g.outline(around, 14.0, if chosen { tone(if self.state.mac() { mac_settings::BLUE } else { g.light }, 1.0) } else { white(0.35) }, if chosen { 3.0 } else { 1.5 });
            }
            g.text(name, rect(card.left, card.bottom + 5.0, wide, 20.0), 12.5, if chosen { 600 } else { 400 }, Align::Center, white(if chosen { 1.0 } else { 0.85 }));
            hits.push((place, Action::Set(Setting::Glass(glass))));
        }
    }

    /// A line to drag along, with words or symbols for small and large at its ends.
    fn slider(&self, g: &Gfx, hits: &mut Hits, area: Rect, which: Slider, ends: [&str; 2]) {
        const LONG: f32 = 190.0;
        let ((low, high), value) = (which.range(), self.pulling.filter(|p| p.0 == which).map_or(which.value(&self.state), |p| p.1));
        let end = |text: &str| if text.starts_with(|c| c >= '\u{E000}') { 20.0 } else { g.width(text, 12.0, 400) + 2.0 };
        let track = rect(area.right - end(ends[1]) - 12.0 - LONG, area.top + 10.0, LONG, 32.0);
        let middle = (track.top + track.bottom) / 2.0;
        let mark = |text: &str, place: Rect, align: Align| if text.starts_with(|c| c >= '\u{E000}') { g.symbol(text, place, 13.0, white(0.75)) } else { g.text(text, place, 12.0, 400, align, white(0.75)) };
        mark(ends[0], rect(track.left - 12.0 - end(ends[0]), track.top, end(ends[0]), 32.0), Align::Right);
        mark(ends[1], rect(track.right + 12.0, track.top, end(ends[1]), 32.0), Align::Left);
        let at = |value: usize| track.left + 9.0 + (LONG - 18.0) * (value.clamp(low, high) - low) as f32 / (high - low) as f32;
        let accent = if self.state.mac() { tone(mac_settings::BLUE, 1.0) } else { tone(g.light, 1.0) };
        if which.sized() {
            g.fill(rect(at(100) - 0.75, middle + 5.0, 1.5, 6.0), 0.0, white(0.35)); // the usual size
        }
        g.fill(rect(track.left + 2.0, middle - 2.0, LONG - 4.0, 4.0), 2.0, white(0.18));
        g.fill(rect(track.left + 2.0, middle - 2.0, at(value) - track.left - 2.0, 4.0), 2.0, accent);
        let grip = if self.pointed(Kind::Settings, &track) || self.pulling.is_some_and(|p| p.0 == which) { 9.0 } else { 8.0 };
        g.fill(rect(at(value) - grip, middle - grip + 1.0, 2.0 * grip, 2.0 * grip), grip, Color { a: 0.25, ..Default::default() });
        g.fill(rect(at(value) - grip, middle - grip, 2.0 * grip, 2.0 * grip), grip, bright(1.0));
        // Its ends are where the middle of the knob can be.
        hits.push((Rect { left: track.left + 9.0, right: track.right - 9.0, ..track }, Action::Slide(which)));
    }

    /// The light of the day, and the colours beside it.
    fn colours(&self, g: &Gfx, hits: &mut Hits, area: Rect) {
        // White is the first already, so the white one among the others is left out.
        let all = [0].into_iter().chain(1..COLOURS.len()).chain([DAYLIGHT]);
        for (n, i) in all.enumerate() {
            let dot = rect(area.right - 34.0 * (COLOURS.len() + 1 - n) as f32 + 6.0, area.top + 12.0, 28.0, 28.0);
            let color = match i {
                0 => LOOKS[self.state.look].accent.unwrap_or(WHITE),
                DAYLIGHT => light_color(self.now.wHour as f32 + self.now.wMinute as f32 / 60.0),
                _ => COLOURS[i - 1],
            };
            let inner = rect(dot.left + 4.0, dot.top + 4.0, 20.0, 20.0);
            g.plain(None, 1.0, || {
                g.fill(inner, 10.0, tone(color, 1.0));
                if i == DAYLIGHT || i == 0 {
                    g.symbol(if i == 0 { "\u{E73E}" } else { "\u{E706}" }, dot, 11.0, if look::brightness(color) > 0.5 { INK } else { white(1.0) });
                }
            });
            let chosen = self.state.colour == i || i == 0 && self.state.colour == COLOURS.len();
            if chosen || self.pointed(Kind::Settings, &dot) {
                g.outline(dot, 14.0, white(if chosen { 1.0 } else { 0.4 }), 2.0);
            }
            hits.push((dot, Action::Set(Setting::Colour(i))));
        }
    }

    /// Tells when two choices work against each other, with a button that helps.
    fn hint(&self, g: &Gfx, hits: &mut Hits, place: Rect) {
        let Some((text, button, setting)) = self.advice() else { return };
        g.fill(place, self.corner(11.0), tone(g.light, 0.13));
        g.symbol("\u{E946}", rect(place.left + 10.0, place.top, 26.0, place.bottom - place.top), 15.0, tone(g.light, 1.0));
        let wide = g.width(t(button), 13.0, 600) + 28.0;
        g.text(t(text), rect(place.left + 44.0, place.top, place.right - place.left - wide - 60.0, place.bottom - place.top), 12.5, 500, Align::Left, white(0.95));
        self.button(g, Kind::Settings, hits, rect(place.right - wide - 6.0, place.top + 6.0, wide, place.bottom - place.top - 12.0), t(button), true, Some(Action::Set(setting)));
    }

    fn selected_from(&self, setting: Setting) -> Option<(Setting, f32)> {
        self.selection.filter(|s| s.1 == setting).map(|(from, _, t)| (from, t * t * (3.0 - 2.0 * t)))
    }

    /// A closed list: what is chosen, and an arrow that shows that more opens below.
    fn dropdown(&self, g: &Gfx, hits: &mut Hits, place: Rect, chosen: &str, open: bool, setting: Setting) {
        let pointed = self.pointed(Kind::Settings, &place);
        g.fill(place, self.corner(9.0), white(if open { 0.10 } else if pointed { 0.09 } else { 0.06 }));
        g.outline(place, self.corner(9.0), if open { tone(g.light, 0.85) } else { white(if pointed { 0.26 } else { 0.14 }) }, if open { 1.5 } else { 1.0 });
        g.text(chosen, rect(place.left + 14.0, place.top, place.right - place.left - 44.0, place.bottom - place.top), 13.0, 600, Align::Left, white(0.95));
        g.symbol(if open { "\u{E70E}" } else { "\u{E70D}" }, rect(place.right - 30.0, place.top, 20.0, place.bottom - place.top), 10.0, white(0.8));
        hits.push((place, Action::Set(setting)));
    }

    fn switch(&self, g: &Gfx, hits: &mut Hits, area: Rect, on: bool, setting: Setting) {
        if self.state.mac() {return self.mac_switch(g,hits,area,on,setting);}
        let track = rect(area.right - 42.0, area.top + (SETTING - 24.0) / 2.0, 42.0, 24.0);
        let bright = if self.pointed(Kind::Settings, &area) { 0.22 } else { 0.14 };
        g.fill(track, 12.0, if on { tone(g.light, 1.0) } else { white(bright) });
        let progress = self.selected_from(setting).map_or(1.0, |s| s.1);
        let x = track.left + 3.0 + 18.0 * if on { progress } else { 1.0 - progress };
        g.fill(rect(x, track.top + 3.0, 18.0, 18.0), 9.0, if on { INK } else { white(0.85) });
        hits.push((area, Action::Set(setting)));
    }

    fn choice(&self, g: &Gfx, hits: &mut Hits, area: Rect, names: &[&str], chosen: usize, setting: fn(usize) -> Setting) {
        let most = names.iter().map(|name| g.width(name, 12.5, 600)).fold(0.0, f32::max);
        let wide = if names.len() > 4 { 60.0 } else { (most + 24.0).ceil().clamp(78.0, 124.0) };
        let left = area.right - names.len() as f32 * wide;
        let y = (area.top + area.bottom - 34.0) / 2.0;
        let controls: Vec<_> = names.iter().enumerate().map(|(i, name)| {
            (rect(left + i as f32 * wide, y, wide, 34.0), *name, setting(i))
        }).collect();
        self.segments(g, hits, &controls, setting(chosen), 12.5);
    }

    /// Choices as words in a row. The chosen one is bright with a line under it, which slides to the next one chosen; the one pointed at gets a faint line.
    fn segments(&self, g: &Gfx, hits: &mut Hits, controls: &[(Rect, &str, Setting)], chosen: Setting, size: f32) {
        if self.state.mac() {return self.mac_segments(g,hits,controls,chosen,size);}
        let line = |place: Rect, name: &str| {
            let wide = (g.width(name, size, 600) + 10.0).min(place.right - place.left - 6.0);
            rect((place.left + place.right - wide) / 2.0, place.bottom - 5.0, wide, 3.0)
        };
        let target = controls.iter().find(|c| c.2 == chosen).unwrap_or(&controls[0]);
        let mut under = line(target.0, target.1);
        if let Some((from, progress)) = self.selected_from(chosen)
            && let Some(old) = controls.iter().find(|c| c.2 == from)
        {
            let before = line(old.0, old.1);
            under.left = before.left + (under.left - before.left) * progress;
            under.right = before.right + (under.right - before.right) * progress;
        }
        for &(place, name, setting) in controls {
            let (is_chosen, pointed) = (setting == chosen, self.pointed(Kind::Settings, &place));
            if pointed && !is_chosen {
                g.fill(line(place, name), 1.5, white(0.24));
            }
            let color = white(if is_chosen { 1.0 } else if pointed { 0.92 } else { 0.62 });
            g.text(name, Rect { bottom: place.bottom - 4.0, ..place }, size, if is_chosen { 600 } else { 500 }, Align::Center, color);
            hits.push((place, Action::Set(setting)));
        }
        g.fill(under, 1.5, tone(g.light, 1.0));
    }

    fn near_rows(&self) -> usize {
        let near = &self.nearby;
        let count = match self.page {
            Some(Page::Devices) => near.devices.as_ref().map_or(0, Vec::len),
            Some(Page::New) => near.fresh.as_ref().map_or(0, Vec::len),
            _ => near.networks.as_ref().map_or(0, Vec::len),
        };
        if self.joining.is_some() { 1 } else { count.clamp(1, NEARBY) }
    }

    /// Bluetooth devices or networks.
    fn near_panel(&self, g: &Gfx, page: Page) -> Hits {
        let r = self.card(g, Kind::Mixer);
        let (wide, near) = (r.right - r.left, &self.nearby);
        let mut hits = vec![];
        let (title, radio, switch) = match page {
            Page::Devices => ("Bluetooth", self.outside.as_ref().and_then(|o| o.bluetooth), Action::Bluetooth),
            Page::New => (t("Lägg till enhet"), None, Action::Bluetooth),
            Page::Networks => (if near.cable { t("Internet via kabel") } else { "Internet" }, self.outside.as_ref().and_then(|o| o.wifi), Action::Wifi),
        };
        self.button(g, Kind::Mixer, &mut hits, rect(r.left - 4.0, r.top - 4.0, 28.0, 28.0), "\u{E72B}", false, Some(Action::Page((page == Page::New).then_some(Page::Devices))));
        g.text(title, rect(r.left + 34.0, r.top, 150.0, 20.0), 14.0, 600, Align::Left, white(0.97));
        if let Some(on) = radio {
            let text = match (page, on) {
                (Page::Devices, true) => t("Slå av"),
                (Page::Devices, false) => t("Slå på"),
                (_, true) => t("Wi-Fi av"),
                (_, false) => t("Wi-Fi på"),
            };
            self.button(g, Kind::Mixer, &mut hits, rect(r.right - 120.0, r.top - 4.0, 84.0, 28.0), text, false, Some(switch));
        }
        self.close_button(g, Kind::Mixer, &mut hits, r);

        let off = radio == Some(false);
        let hidden = page == Page::Networks && near.hidden && !off;
        let status = match &self.joining {
            _ if !self.connecting.is_empty() => fill("Arbetar med {}…", &self.connecting),
            Some((network, _)) => fill("Lösenord till {}", &network.name),
            None if !near.message.is_empty() => t(near.message).into(),
            None if page == Page::New => t("Sätt den i parkopplingsläge, så dyker den upp här").into(),
            None if page == Page::Networks && !hidden && !near.address.is_empty() => fill("Datorns adress: {}", &near.address),
            None if hidden => t("Windows visar bara nätverken om platsen är på").into(),
            None => String::new(),
        };
        g.text(&status, rect(r.left, r.top + 30.0, wide, 20.0), 12.5, 400, Align::Left, white(0.75));
        let top = r.top + 54.0;
        let foot = rect(r.left, r.bottom - 32.0, wide, 32.0);

        if let Some((network, password)) = &self.joining {
            let field = rect(r.left, top, wide, 40.0);
            g.fill(field, 11.0, white(0.08));
            let inside = rect(field.left + 14.0, field.top, wide - 28.0, 40.0);
            if password.is_empty() {
                g.text(t("Skriv lösenordet"), inside, 14.0, 400, Align::Left, white(0.55));
            } else {
                g.text(&format!("{}|", "•".repeat(password.chars().count().min(32))), inside, 14.0, 400, Align::Left, white(1.0));
            }
            let half = (wide - 10.0) / 2.0;
            self.button(g, Kind::Mixer, &mut hits, rect(r.left, top + 52.0, half, 34.0), t("Avbryt"), false, Some(Action::Join(false)));
            self.button(g, Kind::Mixer, &mut hits, rect(r.left + half + 10.0, top + 52.0, half, 34.0), t("Anslut"), true, network.accepts(password).then_some(Action::Join(true)));
            return hits;
        }
        let mut all = foot;
        if page == Page::Devices && radio == Some(true) {
            let half = (wide - 10.0) / 2.0;
            self.button(g, Kind::Mixer, &mut hits, Rect { right: foot.left + half, ..foot }, t("Lägg till enhet"), true, Some(Action::Page(Some(Page::New))));
            all.left += half + 10.0;
        }
        self.button(g, Kind::Mixer, &mut hits, all, t("Alla inställningar…"), false, Some(Action::More));

        // Symbol, name, detail and button.
        let mut rows: Vec<(&str, &str, String, Option<(&str, Action)>)> = vec![];
        let order = |connected: bool| if connected { t("Koppla från") } else { t("Anslut") };
        match page {
            _ if off => {}
            Page::Devices => for (i, d) in near.devices.iter().flatten().enumerate() {
                let detail = if d.connected { t("Ansluten") } else if d.sound { t("Inte ansluten") } else { t("Ansluter själv när den slås på") };
                let detail = d.battery.map_or(detail.into(), |battery| format!("{detail} · {}", match battery.sides() { Some(sides) => sides, None => fill("Batteri {}%", &battery.least().to_string()) }));
                rows.push((if d.sound { "\u{E7F6}" } else { "\u{E702}" }, &d.name, detail, d.sound.then_some((order(d.connected), Action::Device(i)))));
            },
            Page::New => rows.extend(near.fresh.iter().flatten().enumerate().map(|(i, f)| ("\u{E702}", f.name.as_str(), t("Ny").into(), Some((t("Parkoppla"), Action::Pair(i)))))),
            Page::Networks => for (i, n) in near.networks.iter().flatten().enumerate() {
                let symbol = match n.signal { 75.. => "\u{E701}", 50.. => "\u{E874}", 25.. => "\u{E873}", _ => "\u{E872}" };
                let (detail, button) = match n.lock {
                    _ if n.connected => (t("Anslutet"), (order(true), Action::Network(i))),
                    _ if !n.profile.is_empty() => (t("Sparat"), (order(false), Action::Network(i))),
                    Lock::Open => (t("Öppet, utan lösenord"), (order(false), Action::Network(i))),
                    Lock::Password(..) => (t("Lösenord"), (order(false), Action::Network(i))),
                    Lock::Other => (t("Kräver mer än ett lösenord"), ("Windows…", Action::More)),
                };
                rows.push((symbol, &n.name, detail.into(), Some(button)));
            },
        }
        if rows.is_empty() {
            let place = rect(r.left, top, wide, NEAR - 8.0);
            if hidden {
                self.button(g, Kind::Mixer, &mut hits, rect(r.left, top + 4.0, wide, 32.0), t("Slå på plats i Windows…"), true, Some(Action::AllowPlace));
            } else {
                let known = match page { Page::Devices => near.devices.is_some(), Page::New => near.fresh.is_some(), Page::Networks => near.networks.is_some() };
                let text = match page {
                    Page::Devices if off => t("Bluetooth är av"),
                    Page::Networks if off => t("Wi-Fi är av"),
                    Page::New if !known => t("Letar…"),
                    _ if !known => t("Hämtar…"),
                    Page::New => t("Hittar inget nytt än"),
                    Page::Devices => t("Inga enheter har kopplats till datorn"),
                    Page::Networks => t("Hittar inga nätverk"),
                };
                g.text(text, place, 13.0, 400, Align::Center, white(0.65));
            }
        }
        for (i, (symbol, name, detail, button)) in rows.into_iter().enumerate().take(NEARBY) {
            let row = rect(r.left - 6.0, top + i as f32 * NEAR, wide + 12.0, NEAR - 4.0);
            g.fill(row, 11.0, white(0.06));
            match near.devices.as_ref().filter(|_| page == Page::Devices).map(|d| d[i].shape) {
                Some(shape) if shape != buds::Shape::Other => buds::glyph(g, rect(row.left + 9.0, row.top + (NEAR - 30.0) / 2.0, 26.0, 26.0), shape, false, 1.0),
                _ => g.symbol(symbol, rect(row.left + 6.0, row.top, 32.0, NEAR - 4.0), 16.0, tone(g.light, 1.0)),
            }
            // What Windows remembers can be forgotten.
            let known = match page { Page::Devices => true, Page::New => false, Page::Networks => near.networks.as_ref().is_some_and(|n| !n[i].profile.is_empty()) };
            let cross = rect(row.right - 32.0, row.top + 8.0, 28.0, 28.0);
            let right = if known { cross.left } else { row.right - 4.0 };
            let space = right - row.left - 50.0 - if button.is_some() { 98.0 } else { 0.0 };
            if known {
                self.button(g, Kind::Mixer, &mut hits, cross, "\u{E711}", false, self.connecting.is_empty().then_some(Action::Forget(i)));
            }
            g.text(name, rect(row.left + 44.0, row.top + 5.0, space, 18.0), 13.5, 500, Align::Left, white(0.97));
            g.text(&detail, rect(row.left + 44.0, row.top + 23.0, space, 16.0), 11.5, 400, Align::Left, white(0.65));
            if let Some((text, action)) = button {
                self.button(g, Kind::Mixer, &mut hits, rect(right - 98.0, row.top + 8.0, 94.0, 28.0), text, false, self.connecting.is_empty().then_some(action));
            }
        }
        hits
    }

    /// What the quick settings have now, from the top, and how high each row is.
    fn quick_rows(&self) -> Vec<(Quick, f32)> {
        let sound = self.mixer.first().is_some_and(|c| c.sound.program == MASTER);
        let rows = [
            (Quick::Radios, 48.0, true), (Quick::Switches, 48.0, true), (Quick::Song, 60.0, self.song.is_some()), (Quick::Sound, 42.0, sound), (Quick::Bright, 42.0, self.bright.is_some()),
            (Quick::Tools, 60.0, true),
            (Quick::More, 60.0, self.state.liquid() && !self.state.mac()),
            (Quick::Power, 56.0, true),
        ];
        rows.into_iter().filter(|row| row.2).map(|row| (row.0, row.1)).collect()
    }

    /// A square button with a symbol over its name.
    fn tile(&self, g: &Gfx, area: Rect, radius: f32, fill: Color, color: Color, symbol: &str, name: &str) {
        g.fill(area, radius, fill);
        // Some have a second line that tells how it is set.
        let (name, below) = name.split_once('\n').unwrap_or((name, ""));
        let middle = (area.top + area.bottom) / 2.0 - if below.is_empty() { 0.0 } else { 6.0 };
        g.text(below, rect(area.left + 2.0, middle + 19.0, area.right - area.left - 4.0, 14.0), 9.5, 400, Align::Center, color);
        let sign = rect(area.left, middle - 24.0, area.right - area.left, 26.0);
        // The language of the keyboard is written out.
        if symbol.is_ascii() { g.text(symbol, sign, 13.5, 700, Align::Center, color) } else { g.symbol(symbol, sign, 17.0, color) }
        let wide = area.right - area.left - 4.0;
        g.text(name, rect(area.left + 2.0, middle + 3.0, wide, 16.0), if g.width(name, 10.5, 500) > wide { 9.5 } else { 10.5 }, 500, Align::Center, color);
    }

    /// The bar of the snip, in the units of a window of `snip::BAR`.
    pub fn snip_bar(&self, g: &Gfx, bar: &snip::Bar) -> Vec<(Rect, snip::Tile)> {
        use snip::{Tile, Tool};
        self.wear(g, Kind::Menu);
        g.windows.set(false);
        self.sheet(g, rect(SIDE, TOP, snip::BAR.0 - 2.0 * SIDE, snip::SHEET), 0.7);
        let mut hits = vec![];
        let tiles = [
            (8.0, Tile::Tool(Tool::Copy), "\u{E8C8}", t("Kopiera")), (84.0, Tile::Tool(Tool::Save), "\u{E74E}", t("Spara")),
            (160.0, Tile::Tool(Tool::Pin), "\u{E718}", t("Överst")), (236.0, Tile::Tool(Tool::Text), "\u{E8C1}", t("Text")),
            (312.0, Tile::Tool(Tool::Colour), "\u{EF3C}", t("Färg")),
            // While drawing, Undo and Done stand where Draw and All stood.
            if bar.drawing { (396.0, Tile::Undo, "\u{E7A7}", t("Ångra")) } else { (396.0, Tile::Pen, "\u{E70F}", t("Rita")) },
            if bar.drawing { (480.0, Tile::Done, "\u{E73E}", t("Klar")) } else { (480.0, Tile::All, "\u{E740}", t("Allt")) },
            (556.0, Tile::Close, "\u{E711}", ""),
        ];
        for (x, what, symbol, name) in tiles {
            let area = rect(SIDE + x, TOP + 8.0, if name.is_empty() { 40.0 } else { 72.0 }, 52.0);
            let grey = match what {
                Tile::All => bar.lit == Tool::Colour,
                Tile::Undo => bar.strokes == 0,
                Tile::Tool(Tool::Text | Tool::Colour) => bar.drawing,
                _ => false,
            };
            let lit = what == Tile::Tool(bar.lit) || what == Tile::Pen && bar.pen;
            let fill = if lit { tone(g.light, 1.0) } else { white(if grey { 0.04 } else if bar.pointed == Some(what) { 0.16 } else { 0.08 }) };
            let color = if lit { INK } else { white(if grey { 0.4 } else { 1.0 }) };
            let radius = self.corner(13.0);
            if name.is_empty() {
                g.fill(area, radius, fill);
                g.symbol(symbol, area, 15.0, color);
            } else {
                self.tile(g, area, radius, fill, color, symbol, name);
            }
            if !grey {
                hits.push((area, what));
            }
        }
        let hint = match bar.pointed {
            // While drawing, and with the pen lit, nothing is taken at letting go.
            None | Some(Tile::Done) | Some(Tile::Tool(Tool::Copy | Tool::Save | Tool::Pin)) if bar.drawing || bar.pen && bar.pointed.is_some() => t("Rita i bilden. Enter eller Klar tar den, Ctrl+Z ångrar"),
            Some(Tile::Tool(Tool::Copy)) => t("Bilden kopieras när du släpper"),
            Some(Tile::Tool(Tool::Save)) => t("Bilden sparas bland dina skärmbilder när du släpper"),
            Some(Tile::Tool(Tool::Pin)) => t("Bilden stannar överst på skärmen när du släpper"),
            Some(Tile::Tool(Tool::Text)) => t("Texten i bilden kopieras när du släpper"),
            Some(Tile::Tool(Tool::Colour)) => t("Färgen du klickar på kopieras"),
            Some(Tile::Pen) => t("Rita i bilden innan den tas"),
            Some(Tile::Undo) => t("Ta tillbaka det senaste strecket"),
            // Only when the key is Glimt's does it do the same.
            Some(Tile::All) if bar.key => t("Hela den här skärmen. Print Screen en gång till gör samma sak"),
            Some(Tile::All) => t("Hela den här skärmen"),
            Some(Tile::Close) => t("Stäng utan att ta något"),
            Some(Tile::Done) => "",
            None if bar.lit == Tool::Colour => t("Klicka på en färg för att kopiera den"),
            None => t("Dra en ram eller klicka på ett fönster. Esc stänger"),
        };
        g.text(hint, rect(SIDE + 8.0, TOP + 64.0, snip::BAR.0 - 2.0 * SIDE - 16.0, 20.0), 11.5, 400, Align::Center, white(0.65));
        Self::unwear(g);
        hits
    }

    fn quick_row(&self, g: &Gfx, row: Quick, r: Rect, hits: &mut Hits) {
        let back = |area: &Rect| {
            let hover = self.pointed(Kind::Mixer, area);
            if self.state.mac() {
                g.sheen(*area, 16., white(if hover {0.30} else {0.17}), white(0.065), false);
                g.outline(*area, 16., white(0.23), 0.85);
            } else { g.fill(*area, 13.0, white(if hover { 0.16 } else { 0.08 })); }
        };
        // So many places beside each other.
        let places = |count: usize| {
            let wide = (r.right - r.left - 10.0 * (count - 1) as f32) / count as f32;
            (0..count).map(move |i| rect(r.left + i as f32 * (wide + 10.0), r.top, wide, r.bottom - r.top))
        };
        let tile = |area: Rect, on: bool, symbol: &str, name: &str| {
            if on && self.state.mac() {
                g.sheen(area, 16.0, tone(g.light, 0.94), tone(g.light, 0.74), false);
                g.outline(area, 16.0, white(0.65), 1.0);
            }
            let fill = if on && self.state.mac() { white(0.0) } else if on { tone(g.light, 1.0) } else { white(if self.pointed(Kind::Mixer, &area) { 0.16 } else { 0.08 }) };
            self.tile(g, area, 13.0, fill, if on { INK } else { white(1.0) }, symbol, name);
        };
        match row {
            Quick::Radios => {
                let (wifi, bluetooth) = self.outside.as_ref().map_or((None, None), |o| (o.wifi, o.bluetooth));
                let net = if wifi.is_some() { ("\u{E701}", "Wi-Fi", wifi, Action::Wifi, Page::Networks) } else { ("\u{E774}", "Internet", Some(self.status.online), Action::Page(Some(Page::Networks)), Page::Networks) };
                let radios: Vec<_> = [net, ("\u{E702}", "Bluetooth", bluetooth, Action::Bluetooth, Page::Devices)].into_iter().filter(|radio| radio.2.is_some()).collect();
                for (tile, (symbol, name, on, action, page)) in places(radios.len()).zip(radios) {
                    let on = on == Some(true);
                    if on { g.fill(tile, 13.0, tone(g.light, 1.0)) } else { back(&tile) }
                    let color = |alpha: f32| if on { Color { a: alpha, ..INK } } else { white(alpha) };
                    let wide = tile.right - tile.left - 50.0;
                    g.symbol(symbol, rect(tile.left + 8.0, tile.top, 30.0, 48.0), 17.0, color(1.0));
                    g.text(name, rect(tile.left + 44.0, tile.top + 7.0, wide, 18.0), 13.0, 600, Align::Left, color(1.0));
                    g.text(if on { t("På") } else { t("Av") }, rect(tile.left + 44.0, tile.top + 24.0, wide, 16.0), 11.5, 400, Align::Left, color(0.75));
                    let arrow = rect(tile.right - 38.0, tile.top + 8.0, 32.0, 32.0);
                    if self.pointed(Kind::Mixer, &arrow) {
                        g.fill(arrow, 9.0, color(0.14));
                    }
                    g.symbol("\u{E76C}", arrow, 12.0, color(0.9));
                    hits.extend([(Rect { right: arrow.left, ..tile }, action), (arrow, Action::Page(Some(page)))]);
                }
            }
            Quick::Song => {
                let Some(song) = &self.song else { return };
                g.fill(r, 13.0, self.cover_color.map_or(white(0.08), |color| Color { a: 0.34, ..color }));
                let cover = rect(r.left + 8.0, r.top + 8.0, 44.0, 44.0);
                match &self.cover {
                    Some(bitmap) => g.picture(bitmap, cover, 8.0, 1.0),
                    None => g.symbol("\u{E8D6}", cover, 20.0, tone(g.light, 1.0)),
                }
                let buttons = r.right - 118.0;
                let words = |y, h, size, weight, text: &str, alpha| g.text(text, rect(cover.right + 10.0, r.top + y, buttons - cover.right - 14.0, h), size, weight, Align::Left, white(alpha));
                words(if song.artist.is_empty() { 21.0 } else { 12.0 }, 18.0, 13.0, 600, &song.title, 1.0);
                words(31.0, 16.0, 11.5, 400, &song.artist, 0.8);
                if !self.source_is_up(song) {
                    hits.push((Rect { right: buttons, ..r }, Action::Source));
                }
                for (i, (symbol, command)) in [("\u{E892}", Command::Previous), (if song.playing { "\u{E769}" } else { "\u{E768}" }, Command::Toggle), ("\u{E893}", Command::Next)].into_iter().enumerate() {
                    let area = rect(buttons + i as f32 * 37.0, r.top + 13.0, 34.0, 34.0);
                    if self.pointed(Kind::Mixer, &area) {
                        g.fill(area, 17.0, white(0.16));
                    }
                    g.symbol(symbol, area, 14.0, white(0.95));
                    hits.push((area, Action::Media(command)));
                }
            }
            Quick::Sound | Quick::Bright => {
                let (level, symbol, action) = if row == Quick::Bright { (self.bright.unwrap_or(0.0), "\u{E706}", Action::Bright) } else {
                    let Sound { level, muted, .. } = self.mixer[0].sound;
                    if muted { (0.0, "\u{E74F}", Action::Level(0)) } else { (level, "\u{E995}", Action::Level(0)) }
                };
                const END: f32 = 42.0; // the part with the symbol is always lit
                let bar = if row == Quick::Sound { Rect { right: r.right - 46.0, ..r } } else { r };
                let slider = Rect { left: bar.left + END, ..bar };
                back(&bar);
                g.clipped(bar, || g.fill(rect(bar.left, bar.top, END + (slider.right - slider.left) * level, END), 13.0, tone(g.light, 1.0)));
                let sign = rect(bar.left, bar.top, END, END);
                g.symbol(symbol, sign, 16.0, INK);
                // Read on whichever of the two it lies.
                let end = slider.left + (slider.right - slider.left) * level;
                for (part, ink) in [(Rect { right: end, ..bar }, INK), (Rect { left: end, ..bar }, white(0.9))] {
                    g.clipped(part, || g.text(&format!("{:.0}%", level * 100.0), rect(slider.right - 54.0, bar.top, 44.0, END), 12.0, 600, Align::Right, ink));
                }
                if row == Quick::Sound {
                    let more = rect(r.right - 36.0, r.top + 3.0, 36.0, 36.0);
                    back(&more);
                    g.symbol("\u{E76C}", more, 12.0, white(0.9));
                    hits.extend([(sign, Action::Mute(0)), (more, Action::Mixer)]);
                }
                hits.push((slider, action));
            }
            Quick::Tools => {
                let night = format!("{}\n{}", t("Nattljus"), [t("Av"), t("Kväll"), t("Alltid")][self.state.night]);
                let mut tools = vec![("\u{F08C}", night.as_str(), self.state.night > 0, Action::Set(Setting::Night((self.state.night + 1) % 3))), ("\u{E8C6}", t("Skärmklipp"), false, Action::Snip(snip::Tool::Copy)), ("\u{E8C8}", t("Läs text"), false, Action::Snip(snip::Tool::Text))];
                // The taskbar of Windows has a button of its own for the language of the keyboard.
                if let Some(now) = self.layouts.iter().find(|l| l.0 == self.layout).or(self.layouts.first()) {
                    tools.push((&now.2, t("Tangentbord"), false, Action::Keyboard(self.layouts.len() > 1)));
                }
                for (area, (symbol, name, on, action)) in places(tools.len()).zip(tools) {
                    tile(area, on, symbol, name);
                    hits.push((area, action));
                }
            }
            Quick::Switches => {
                // As the radios, with a press on all of it: the symbol, what it is, how it stands and the fill it has when it is not as usual.
                let mic = self.has_mic.then(|| if self.mic_off { ("\u{EC54}", t("Mikrofon"), t("Avstängd").to_string(), Some(self.talk_color(true, 1.0)), Action::Mic) } else { ("\u{E720}", t("Mikrofon"), t("Påslagen").to_string(), None, Action::Mic) });
                // A press goes on to the next: off, one hour, on, off.
                let (stands, next) = match &self.awake {
                    None => (t("Avstängd").to_string(), Some(60)),
                    Some((Some(_), clock)) => (fill("till {}", clock), Some(0)),
                    Some((None, _)) => (t("Påslagen").to_string(), None),
                };
                let awake = ("\u{EC32}", t("Håll vaken"), stands, self.awake.is_some().then(|| tone(g.light, 1.0)), Action::Awake(next));
                let switches: Vec<_> = mic.into_iter().chain([awake]).collect();
                for (tile, (symbol, name, state, lit, action)) in places(switches.len()).zip(switches) {
                    match lit {
                        Some(color) => g.fill(tile, 13.0, color),
                        None => back(&tile),
                    }
                    let color = |alpha: f32| if lit.is_some() { Color { a: alpha, ..INK } } else { white(alpha) };
                    let wide = tile.right - tile.left - 50.0;
                    g.symbol(symbol, rect(tile.left + 8.0, tile.top, 30.0, 48.0), 17.0, color(1.0));
                    g.text(name, rect(tile.left + 44.0, tile.top + 7.0, wide, 18.0), 13.0, 600, Align::Left, color(1.0));
                    g.text(&state, rect(tile.left + 44.0, tile.top + 24.0, wide, 16.0), 11.5, 400, Align::Left, color(0.75));
                    hits.push((tile, action));
                }
            }
            Quick::More => {
                let mut more = vec![(speaker_symbol(self.status.volume), t("Ljud"), Action::Mixer), ("\u{EA8F}", t("Aviseringar"), Action::Notices)];
                if !self.tray.is_empty() {
                    more.push(("\u{E70E}", t("I bakgrunden"), Action::Tray));
                }
                more.push(("\u{E90F}", t("Verktyg"), Action::Toolbox));
                for (area, (symbol, name, action)) in places(more.len()).zip(more) {
                    tile(area, false, symbol, name);
                    hits.push((area, action));
                }
            }
            Quick::Power => {
                let ways = [("\u{E72E}", t("Lås"), Power::Lock), ("\u{E708}", t("Vila"), Power::Sleep), ("\u{E72C}", t("Starta om"), Power::Restart), ("\u{E7E8}", t("Stäng av"), Power::Off)];
                for (area, (symbol, name, power)) in places(4).zip(ways) {
                    tile(area, false, symbol, name);
                    hits.push((area, Action::Power(power)));
                }
            }
        }
    }

    fn route_of(&self, program: &str) -> Option<&Route> {
        self.routes.as_ref()?.iter().find(|r| r.program.eq_ignore_ascii_case(program))
    }

    /// Windows can give it a loudspeaker of its own, and there is more than one to choose from, or a choice to take back.
    fn can_route(&self, program: &str) -> bool {
        self.routes.is_some() && (self.speakers.len() >= 2 || self.route_of(program).is_some()) && program != MASTER && program != SYSTEM_SOUNDS
    }

    /// The row of the program whose list of loudspeakers is open.
    fn routing_row(&self) -> Option<&Channel> {
        let program = self.routing.as_ref().filter(|p| self.can_route(p))?;
        self.mixer.iter().find(|c| c.sound.program == *program)
    }

    fn away(&self, route: &Route) -> bool {
        !self.speakers.iter().any(|s| s.id.eq_ignore_ascii_case(&route.id))
    }

    /// The list under the programs: its symbols, names, which one is ticked and what a press does. A loudspeaker that is away cannot be pressed.
    fn speaker_list(&self) -> Vec<(&'static str, &str, bool, Option<Action>)> {
        let Some(row) = self.routing_row() else {
            return self.speakers.iter().enumerate().take(SPEAKERS).map(|(i, s)| ("\u{E7F5}", s.name.as_str(), s.used, Some(Action::Speaker(i)))).collect();
        };
        let own = self.route_of(&row.sound.program);
        let away = own.filter(|route| self.away(route));
        let mut list = vec![("\u{E7F4}", t("Samma som datorn"), own.is_none(), Some(Action::RouteTo(0)))];
        list.extend(self.speakers.iter().enumerate().take(SPEAKERS - away.is_some() as usize).map(|(i, s)| ("\u{E7F5}", s.name.as_str(), own.is_some_and(|route| s.id.eq_ignore_ascii_case(&route.id)), Some(Action::RouteTo(i + 1)))));
        list.extend(away.map(|route| ("\u{E7F5}", if route.name.is_empty() { t("Inte ansluten") } else { route.name.as_str() }, true, None)));
        list
    }

    /// With a single one there is nothing to choose, except to follow the computer again.
    fn speakers_high(&self) -> f32 {
        if self.speakers.len() < 2 && self.routing_row().is_none() { 0.0 } else { 34.0 + self.speaker_list().len() as f32 * SPEAKER }
    }

    /// The first row of programs that shows, and how many do: no more than there is room for. The wheel reaches the others.
    pub fn channels_shown(&self) -> (usize, usize) {
        let room = ((self.mixer_room - TOP - 56.0 - self.speakers_high() - SIDE) / CHANNEL).floor().max(1.0) as usize;
        let shown = self.mixer.len().min(CHANNELS).min(room);
        (self.mixer_scroll.min(self.mixer.len() - shown), shown)
    }

    pub fn scroll_mixer(&mut self, lines: isize) -> bool {
        let (first, shown) = self.channels_shown();
        self.mixer_scroll = first.saturating_add_signed(lines).min(self.mixer.len() - shown);
        self.mixer_scroll != first
    }

    fn mixer_panel(&self, g: &Gfx) -> Hits {
        if let Some(page) = self.page {
            return self.near_panel(g, page);
        }
        if self.quick && self.state.mac() { return self.mac_controls(g); }
        let r = self.card(g, Kind::Mixer);
        self.heading(g, r, if self.quick { t("Snabbval") } else { t("Ljud") });
        let mut hits = vec![];
        if self.quick {
            let mut top = r.top + 32.0;
            for (row, high) in self.quick_rows() {
                self.quick_row(g, row, rect(r.left, top, r.right - r.left, high), &mut hits);
                top += high + 10.0;
            }
        }
        self.close_button(g, Kind::Mixer, &mut hits, r);
        if self.quick {
            return hits;
        }
        if self.mixer.is_empty() {
            g.text(t("Ingen ljudenhet hittades"), rect(r.left, r.top + 26.0, r.right - r.left, CHANNEL), 14.0, 400, Align::Center, white(0.6));
        }
        let (first, shown) = self.channels_shown();
        if self.mixer.len() > shown {
            let (high, all) = (shown as f32 * CHANNEL, self.mixer.len() as f32);
            g.fill(rect(r.right + 7.0, r.top + 28.0 + high * first as f32 / all, 3.0, high * shown as f32 / all), 1.5, white(0.3));
        }
        let routing = self.routing_row().map(|c| c.sound.program.as_str());
        for (i, channel) in self.mixer.iter().enumerate().skip(first).take(shown) {
            let Sound { level, muted, .. } = channel.sound;
            let top = r.top + 28.0 + (i - first) as f32 * CHANNEL;
            let alpha = if muted { 0.4 } else { 1.0 };
            let program = channel.sound.program.as_str();
            let choosing = routing == Some(program);
            if choosing {
                g.fill(rect(r.left - 4.0, top + 1.0, r.right - r.left + 8.0, CHANNEL - 2.0), 9.0, white(0.07));
            }
            let mute = rect(r.left - 4.0, top + 6.0, 36.0, 36.0);
            if self.pointed(Kind::Mixer, &mute) {
                g.fill(mute, 9.0, white(0.10));
            }
            let place = rect(mute.left + 6.0, mute.top + 6.0, 24.0, 24.0);
            match channel.icon.get() {
                _ if muted => g.symbol("\u{E74F}", place, 16.0, white(0.6)),
                Some(Some(icon)) => g.picture(icon, place, 0.0, 1.0),
                Some(None) => g.symbol(if i == 0 { "\u{E995}" } else { "\u{E7F4}" }, place, 16.0, white(0.9)),
                None => {}
            }
            // A press on the name opens the list of loudspeakers. Before the number stands an arrow for that, or the sign of a
            // loudspeaker when the program has one of its own, grey while that is away.
            let (own, can) = (self.route_of(program), self.can_route(program));
            let way = rect(r.left + 38.0, top + 2.0, r.right - r.left - 88.0, 20.0);
            let pointed = can && self.pointed(Kind::Mixer, &way);
            if pointed {
                g.fill(way, 9.0, white(0.07));
            }
            if can {
                hits.push((way, Action::Route(i)));
            }
            let sign = rect(r.right - 64.0, top + 4.0, 14.0, 18.0);
            if let Some(route) = own {
                g.symbol("\u{E7F5}", sign, 12.0, if self.away(route) { white(0.45 * alpha) } else { tone(g.light, alpha) });
            } else if can {
                g.symbol(if choosing { "\u{E70E}" } else { "\u{E70D}" }, sign, 9.0, white(if pointed || choosing { 0.9 } else { 0.45 }));
            }
            g.text(&channel.name, rect(r.left + 42.0, top + 4.0, r.right - r.left - if can || own.is_some() { 114.0 } else { 92.0 }, 18.0), 13.0, 500, Align::Left, white(0.95 * alpha));
            g.text(&format!("{:.0}", level * 100.0), rect(r.right - 44.0, top + 4.0, 44.0, 18.0), 12.0, 500, Align::Right, white(0.75 * alpha));
            let slider = rect(r.left + 42.0, top + 22.0, r.right - r.left - 42.0, 22.0);
            let (middle, wide) = (slider.top + 11.0, slider.right - slider.left);
            g.fill(rect(slider.left, middle - 2.0, wide, 4.0), 2.0, white(0.14));
            g.fill(rect(slider.left, middle - 2.0, wide * level, 4.0), 2.0, tone(g.light, alpha));
            let grip = if self.pointed(Kind::Mixer, &slider) { 8.0 } else { 6.5 };
            g.fill(rect(slider.left + (wide * level).clamp(grip, wide - grip) - grip, middle - grip, 2.0 * grip, 2.0 * grip), grip, if muted { white(0.5) } else { white(1.0) });
            hits.extend([(mute, Action::Mute(i)), (slider, Action::Level(i))]);
        }
        if self.speakers_high() > 0.0 {
            let top = r.bottom - self.speakers_high() + 10.0;
            // While a program is being given one, the heading says which, in the accent colour.
            let (heading, color) = self.routing_row().map_or((t("Spela upp i").to_string(), white(0.75)), |c| (fill("Ljud från {}", &c.name), tone(g.light, 1.0)));
            g.text(&heading, rect(r.left, top, r.right - r.left, 18.0), 12.5, 600, Align::Left, color);
            for (i, (symbol, name, ticked, action)) in self.speaker_list().into_iter().enumerate() {
                let row = rect(r.left - 4.0, top + 24.0 + i as f32 * SPEAKER, r.right - r.left + 8.0, SPEAKER - 2.0);
                if ticked || action.is_some() && self.pointed(Kind::Mixer, &row) {
                    g.fill(row, 9.0, white(if ticked { 0.12 } else { 0.07 }));
                }
                let strength = if action.is_some() { 1.0 } else { 0.5 };
                g.symbol(symbol, rect(row.left + 6.0, row.top, 28.0, row.bottom - row.top), 15.0, white(0.9 * strength));
                g.text(name, rect(row.left + 42.0, row.top, row.right - row.left - 78.0, row.bottom - row.top), 13.0, if ticked { 600 } else { 500 }, Align::Left, white(0.95 * strength));
                if ticked {
                    g.symbol("\u{E73E}", rect(row.right - 34.0, row.top, 28.0, row.bottom - row.top), 13.0, tone(g.light, 1.0));
                }
                hits.extend(action.map(|action| (row, action)));
            }
        }
        hits
    }

    /// The rows of the tab that is chosen: what is left to do there, or in the last one everything that is clean.
    fn clean_shown(&self) -> Vec<usize> {
        let tab = self.clean.tab;
        self.clean.rows.iter().enumerate().filter(|(_, r)| if tab == tab::DONE { r.done && r.what != What::Link } else { r.group == tab && !r.done }).map(|(i, _)| i).collect()
    }

    pub fn scroll_clean(&mut self, lines: isize) -> bool {
        let most = self.clean_shown().len().saturating_sub(CLEAN_ROWS);
        let scroll = self.clean.scroll.saturating_add_signed(lines).min(most);
        std::mem::replace(&mut self.clean.scroll, scroll) != scroll
    }

    /// What a button for this level ticks: never a link, and never a program that starts with Windows.
    pub fn level_set(&self, level: u8) -> BTreeSet<usize> {
        self.clean.rows.iter().enumerate().filter(|(_, r)| !r.done && r.level <= level && r.level < BY_HAND && r.what != What::Link).map(|(i, _)| i).collect()
    }

    /// The number on a tab, and whether it only counts what is left to choose by hand.
    fn clean_count(&self, tab: u8) -> (String, bool) {
        let here = || self.clean.rows.iter().filter(move |r| r.group == tab && !r.done && r.what != What::Link);
        if tab == tab::DONE {
            let done = self.clean.rows.iter().filter(|r| r.done && r.what != What::Link).count();
            return (done.to_string(), done == 0);
        }
        if tab == tab::JUNK {
            let bytes = here().map(|r| r.bytes).sum();
            return (clean::size(bytes), bytes == 0);
        }
        let left = here().filter(|r| r.level < BY_HAND).count();
        let (number, grey) = if left > 0 { (left, false) } else { (here().count(), true) };
        let ticked = self.clean.ticked.iter().filter(|&&i| self.clean.rows.get(i).is_some_and(|r| r.group == tab)).count();
        match ticked {
            0 => (number.to_string(), grey),
            // With rows ticked by hand, out of all of them.
            _ => (format!("{ticked} / {}", if ticked > number { here().count() } else { number }), false),
        }
    }

    /// The line under the title.
    fn clean_info(&self) -> String {
        let clean = &self.clean;
        if clean.asking {
            return t("Svara på Windows fråga om administratör").into();
        }
        if clean.busy {
            return t(if clean.rows.is_empty() { "Tittar efter vad som går att rensa…" } else { "Arbetar…" }).into();
        }
        if !clean.message.is_empty() {
            return clean.message.clone();
        }
        if !clean.ticked.is_empty() {
            let chosen = || clean.ticked.iter().filter_map(|&i| clean.rows.get(i));
            let count = chosen().count();
            let text = if count == 1 { t("1 vald").to_string() } else { fill("{} valda", count) };
            let bytes: u64 = chosen().map(|r| r.bytes).sum();
            return if bytes == 0 { text } else { format!("{text} · {}", clean::size(bytes)) };
        }
        if !clean.back.is_empty() {
            return fill("Tillbaka: {}", clean::first_of(&clean.back, 3));
        }
        let count = |wanted: &dyn Fn(&Row) -> bool| clean.rows.iter().filter(|r| r.what != What::Link && wanted(r)).count();
        let left = count(&|r| !r.done && r.level < BY_HAND);
        let hand = count(&|r| !r.done && r.level == BY_HAND);
        let done = count(&|r| r.done);
        let mut parts = vec![];
        if left > 0 {
            parts.push(if left == 1 { t("1 sak att rensa").to_string() } else { fill("{} saker att rensa", left) });
        }
        if hand > 0 {
            parts.push(fill("{} att välja själv", hand));
        }
        if done > 0 {
            parts.push(if done == 1 { t("1 redan rensad").to_string() } else { fill("{} redan rensade", done) });
        }
        parts.join(" · ")
    }

    /// How much higher the cleaner gets when the line under its title needs more lines. What went wrong can be long.
    fn clean_more(&self) -> f32 {
        // shortcut: reckoned from the letters, since nothing can be measured where the height is asked for. At least 100 have room in a line.
        (self.clean_info().chars().count().div_ceil(100).max(1) - 1) as f32 * 17.0
    }

    fn clean_panel(&self, g: &Gfx) -> Hits {
        let r = self.card(g, Kind::Clean);
        let clean = &self.clean;
        let wide = r.right - r.left;
        g.text(t("Rensa Windows"), rect(r.left, r.top - 4.0, wide - 50.0, 30.0), 20.0, 600, Align::Left, white(1.0));
        let more = self.clean_more();
        g.text(&self.clean_info(), rect(r.left, r.top + 26.0, wide, 18.0 + more), 12.5, 400, if more > 0.0 { Align::Page } else { Align::Left }, white(0.75));

        let mut hits = vec![];
        self.close_button(g, Kind::Clean, &mut hits, r);
        let looking = clean.busy && clean.rows.is_empty();
        let tab_wide = (wide - 6.0 * 6.0) / 7.0;
        for (i, name) in CLEAN_TABS.iter().enumerate() {
            let area = rect(r.left + i as f32 * (tab_wide + 6.0), r.top + 50.0 + more, tab_wide, 42.0);
            let chosen = clean.tab == i as u8;
            g.fill(area, 10.0, white(if chosen { 0.14 } else if self.pointed(Kind::Clean, &area) { 0.10 } else { 0.06 }));
            if chosen {
                g.outline(area, 10.0, tone(g.light, 0.95), 1.5);
            }
            let (number, grey) = if looking { ("–".into(), true) } else { self.clean_count(i as u8) };
            let color = if grey { white(0.4) } else if number.contains(" / ") { tone(g.light, 1.0) } else { white(1.0) };
            g.text(&number, rect(area.left, area.top + 3.0, tab_wide, 20.0), 15.0, 600, Align::Center, color);
            g.text(t(name), rect(area.left, area.top + 22.0, tab_wide, 16.0), 11.0, 400, Align::Center, white(0.7));
            if !clean.busy {
                hits.push((area, Action::CleanTab(i as u8)));
            }
        }

        // Warm on the dark sheets, and darker where the words are dark.
        let warm = if g.theme.get().is_some_and(|theme| theme.ink[0] < 0.5) { Color { r: 0.55, g: 0.24, b: 0.0, a: 1.0 } } else { Color { r: 1.0, g: 0.72, b: 0.36, a: 1.0 } };
        let alpha = if clean.busy { 0.45 } else { 1.0 };
        let shown = self.clean_shown();
        let top = r.top + 98.0 + more;
        for (place, &i) in shown.iter().skip(clean.scroll).take(CLEAN_ROWS).enumerate() {
            let row = &clean.rows[i];
            let area = rect(r.left, top + place as f32 * ROW, wide, ROW);
            let ticked = clean.ticked.contains(&i);
            let done = clean.tab == tab::DONE;
            if ticked || !done && !clean.busy && self.pointed(Kind::Clean, &area) {
                g.fill(rect(area.left, area.top + 1.0, wide, ROW - 2.0), 10.0, white(if ticked { 0.11 } else { 0.06 }));
            }
            let tick = rect(area.left + 11.0, area.top + 12.0, 20.0, 20.0);
            if row.what == What::Link {
                g.symbol("\u{E8A7}", tick, 14.0, white(0.8 * alpha));
            } else if ticked {
                g.fill(tick, 6.0, tone(g.light, alpha));
                g.symbol("\u{E73E}", tick, 12.0, INK);
            } else if !done {
                g.outline(tick, 6.0, white(0.45 * alpha), 1.5);
            }

            // What stands at the right end, and how much room it takes.
            let button = (done && row.ours && (row.what != What::Gone || !row.store().is_empty())).then(|| if row.what == What::Gone { (t("Hämta"), Action::Back(i)) } else { (t("Ångra"), Action::Back(i)) });
            let mut marks = vec![];
            if row.unfetchable() {
                marks.push(t("Kan inte hämtas igen"));
            }
            if !done && row.what == What::Junk {
                marks.push(t("Raderas för gott"));
            }
            if !done && row.admin() {
                marks.push(t("Kräver administratör"));
            }
            let mut color = warm;
            if marks.is_empty() && !done && row.level == BY_HAND {
                marks.push(t("Välj själv"));
                color = white(0.55);
            }
            if marks.is_empty() && done && !row.ours {
                marks.push(t("Var redan så"));
                color = white(0.55);
            }
            let marks = marks.join(" · ");
            let size = if !done && row.bytes > 0 { clean::size(row.bytes) } else { String::new() };
            let mut end = area.right - 10.0;
            if let Some((text, action)) = button {
                self.button(g, Kind::Clean, &mut hits, rect(end - 92.0, area.top + 8.0, 92.0, 28.0), text, false, (!clean.busy).then_some(action));
                end -= 104.0;
            }
            let taken = if marks.is_empty() && size.is_empty() { 0.0 } else { g.width(&marks, 11.5, 600).max(g.width(&size, 12.5, 600)).ceil() + 4.0 };
            let left = end - taken;
            let fade = Color { a: color.a * alpha, ..color };
            if size.is_empty() {
                g.text(&marks, rect(left, area.top, taken, ROW), 11.5, 600, Align::Right, fade);
            } else {
                g.text(&size, rect(left, area.top + 4.0, taken, 19.0), 12.5, 600, Align::Right, white(0.95 * alpha));
                g.text(&marks, rect(left, area.top + 22.0, taken, 16.0), 11.5, 600, Align::Right, fade);
            }
            let room = left - area.left - 44.0 - if taken > 0.0 { 12.0 } else { 0.0 };
            g.text(&row.name, rect(area.left + 44.0, area.top + 4.0, room, 19.0), 14.0, 500, Align::Left, white(0.97 * alpha));
            g.text(&row.detail, rect(area.left + 44.0, area.top + 22.0, room, 16.0), 11.5, 400, Align::Left, white(0.65 * alpha));
            if !clean.busy && !done {
                hits.push((area, if row.what == What::Link { Action::OpenLink(i) } else { Action::Tick(i) }));
            }
        }
        if shown.len() > CLEAN_ROWS {
            let high = CLEAN_ROWS as f32 * ROW;
            let part = high / shown.len() as f32;
            g.fill(rect(r.right + 7.0, top + clean.scroll as f32 * part, 3.0, CLEAN_ROWS as f32 * part), 1.5, white(0.35));
        }
        if !looking && shown.iter().all(|&i| clean.rows[i].what == What::Link) {
            let empty = if clean.tab == tab::DONE { "Inget är rensat än." } else { "Inget kvar här." };
            let under = top + shown.len() as f32 * ROW;
            g.text(t(empty), rect(r.left, under, wide, top + CLEAN_ROWS as f32 * ROW - under), 13.0, 400, Align::Center, white(0.55));
        }

        let foot = r.bottom - 34.0;
        if clean.tab == tab::DONE {
            let any = !clean.busy && clean.rows.iter().any(|r| r.done && r.ours && r.what != What::Gone);
            self.button(g, Kind::Clean, &mut hits, rect(r.right - 150.0, foot, 150.0, 34.0), t("Ångra allt…"), false, any.then_some(Action::BackAll));
        } else {
            for (level, x, width, name) in [(0, 0.0, 140.0, "Rekommenderat"), (1, 148.0, 72.0, "Max")] {
                let set = self.level_set(level);
                let on = !set.is_empty() && set == clean.ticked;
                self.button(g, Kind::Clean, &mut hits, rect(r.left + x, foot, width, 34.0), t(name), on, (!clean.busy && !set.is_empty()).then_some(Action::Levels(level)));
            }
            let count = clean.ticked.len();
            let text = if count == 0 { t("Rensa valda").to_string() } else { fill("Rensa {} valda…", count) };
            self.button(g, Kind::Clean, &mut hits, rect(r.right - 190.0, foot, 190.0, 34.0), &text, true, (count > 0 && !clean.busy).then_some(Action::CleanNow));
        }
        hits
    }

    /// Width that the closed island wants: the clock, the program in use and any AI at work.
    pub fn closed_pill(&self) -> f32 {
        ISLAND.0 + if self.used_icon().is_some() { 24.0 } else { 0.0 } + if self.working().is_some() { 48.0 } else { 0.0 } + if self.talk.is_some() { TALK.0 + TALK.1 } else { 0.0 } + if self.shows_load() { LOAD } else { 0.0 } + self.mic_room() + self.awake_room()
    }

    /// What the microphone's dot, and the name beside it, take at the end of the closed island.
    fn mic_room(&self) -> f32 {
        match self.mic { Some((_, true)) => 112.0, Some(_) => 16.0, None if self.shows_mic_off() => 16.0, None => 0.0 }
    }

    /// What the cup takes, which stands for a computer that is kept awake.
    fn awake_room(&self) -> f32 {
        if self.awake.is_some() { 20.0 } else { 0.0 }
    }

    /// A call has the sign of its own.
    fn shows_mic_off(&self) -> bool {
        self.mic_off && self.talk.is_none()
    }

    pub fn shows_load(&self) -> bool {
        self.state.game_load && self.game
    }

    /// Width of the open island. Without anything to play it only has the date and the time.
    pub fn open_pill(&self) -> f32 {
        // Wider with the sentence about the microphone, which would run into whoever works.
        const SHORT: f32 = 320.0;
        const TOLD_OF_MIC: f32 = 400.0;
        if self.song.is_some() || self.talk.is_some() || self.shelf_open || self.peek.as_ref().is_some_and(|p| p.notice.is_some()) { ISLAND.1 } else if self.days { SHORT + (ISLAND.1 - SHORT) * self.grow.min(1.0) } else if self.mic.is_some() || self.mic_off { TOLD_OF_MIC } else { SHORT }
    }

    /// Whether the open island is about the call and nothing else.
    pub fn talks(&self) -> bool {
        self.talk.is_some() && !self.player && !self.shelf_open && !self.days && self.peek.as_ref().is_none_or(|p| p.notice.is_none())
    }

    fn used_icon(&self) -> Option<&ID2D1Bitmap> {
        if self.talk.is_some() {
            return None; // the call has its place
        }
        self.items.iter().find(|i| i.windows.contains(&self.used))?.icon.as_ref()
    }

    /// Who works, or just finished, and whether it is still going on.
    pub fn working(&self) -> Option<(&'static str, bool)> {
        match self.work {
            Work { claude: 1.., .. } => Some(("Claude", true)),
            Work { codex: 1.., .. } => Some(("Codex", true)),
            _ => self.work_done.map(|(name, _)| (name, false)),
        }
    }

    /// The colour of the words in the island, which is as light or dark as its style.
    fn island_ink(&self) -> impl Fn(f32) -> Color + use<> {
        let [r, g, b] = LOOKS[self.state.look].ink;
        move |a| Color { r, g, b, a }
    }

    /// Whether the plate of the island has an edge of its own. Glass has not, and two styles have no plate at all.
    fn island_has_edge(&self) -> bool {
        let look = &LOOKS[self.state.look];
        self.state.look != 0 && (!look.is_airy() || look.shape == Shape::Shelf)
    }

    /// What is behind the island: the same as behind the dock.
    fn island_plate(&self, g: &Gfx, r: Rect, radius: f32) {
        if self.state.look == 0 { g.glass(r, radius) } else { LOOKS[self.state.look].plate(g, r) }
    }

    fn island(&self, g: &Gfx) -> Hits {
        let (full, _) = self.size(Kind::Island);
        let (middle, shown) = (full / 2.0, self.open);
        let wide = self.open_pill();
        let width = self.pill + (wide - self.pill) * shown;
        let pill = rect(middle - width / 2.0, 8.0, width, 38.0 + (PLAYER - 38.0) * self.grow);
        let ink = self.island_ink();
        self.island_plate(g, pill, LOOKS[0].radius + 5.0 * self.grow);
        // Under everything else on the island, so that it can never hide a word or a picture there.
        if festive::on(&self.now, &self.state) {
            festive::hat(g, pill.left + 13.0, pill.top + 4.0, 1.0);
        }
        let mut hits = vec![];
        if !self.shelf.is_empty() && !self.shelf_open {
            let ball = rect(pill.right + 7.0, pill.top, SHELF, SHELF);
            self.island_plate(g, ball, LOOKS[0].radius);
            if self.pointed(Kind::Island, &ball) {
                g.fill(ball, 19.0, ink(0.10));
            }
            g.symbol("\u{E8B7}", rect(ball.left, ball.top + 4.0, SHELF, 18.0), 14.0, tone(g.light, 1.0));
            g.text(&self.shelf.len().to_string(), rect(ball.left, ball.top + 20.0, SHELF, 13.0), 10.5, 600, Align::Center, ink(0.95));
            hits.push((ball, Action::Shelf));
        }
        if !self.player && !self.shelf_open && !self.days && let Some(card) = self.buds_shown() {
            let alpha = ((self.grow - 0.35) / 0.5).clamp(0.0, 1.0);
            hits.extend(self.buds_card(g, card, pill, alpha));
            self.island_ring(g, pill, alpha);
            return hits;
        }
        if !self.player && !self.shelf_open && !self.days && let Some(Peek { notice: Some(notice), icon, card: true, .. }) = &self.peek {
            hits.extend(self.notice_card(g, pill, notice, icon));
            return hits;
        }
        if let Some(talk) = self.talk.as_ref().filter(|_| self.talks() && self.grow > 0.4 * TOLD) {
            hits.extend(self.talk_card(g, pill, talk));
            return hits;
        }
        if self.grow > 0.4 {
            // A headphones card that is closed, or gives way to a line, shrinks as an empty plate, so that the song does not flash past in it.
            let closing = !self.player && self.buds.is_some();
            hits.extend(if self.days { self.days_card(g, pill) } else if self.shelf_open { self.shelf(g, pill) } else if closing { vec![] } else { self.player(g, pill) });
            return hits;
        }
        let mix = |closed: f32, open: f32| closed + (open - closed) * shown;
        let news = self.peek.as_ref().and_then(|p| Some((p.notice.as_ref()?, &p.icon)));
        let (used, working) = (self.used_icon(), self.working().filter(|_| news.is_none() || shown < 0.3));
        let edge = middle - self.pill / 2.0;
        let clock = rect(mix(edge + if used.is_some() { 24.0 } else if self.talk.is_some() { TALK.0 } else { 0.0 }, if news.is_some() || self.song.is_none() { middle + wide / 2.0 - 80.0 } else { middle - ISLAND.0 / 2.0 }), pill.top, ISLAND.0, 38.0);
        match &self.timer {
            Some(timer) => {
                let left = timer.until.saturating_duration_since(Instant::now()).as_secs();
                let color = if timer.pause { self.calm() } else { tone(g.light, 1.0) };
                g.text(&format!("{:02}:{:02}", left / 60, left % 60), clock, 15.0, 700, Align::Center, color);
                let gone = 1.0 - left as f32 / timer.total.as_secs_f32().max(1.0);
                let radius = if self.state.look == 0 { LOOKS[0].radius + 5.0 * self.grow } else { LOOKS[self.state.look].plate_radius() };
                g.clipped_round(pill, radius, || g.fill(rect(pill.left, pill.bottom - 3.0, (pill.right - pill.left) * gone, 3.0), 0.0, color));
            }
            None => g.text(&format!("{:02}:{:02}", self.now.wHour, self.now.wMinute), clock, 15.0, 600, Align::Center, ink(1.0)),
        }
        hits.push((clock, Action::Days));
        if let Some(icon) = used.filter(|_| shown < 0.98) {
            g.picture(icon, rect(edge + 11.0, pill.top + 9.0, 20.0, 20.0), 0.0, 1.0 - shown);
        }
        if let Some(talk) = self.talk.as_ref().filter(|_| shown < 0.98) {
            g.clipped(pill, || {
                g.symbol(if talk.muted { "\u{EC54}" } else { "\u{E717}" }, rect(edge + 11.0, pill.top + 10.0, 18.0, 18.0), 14.0, self.talk_color(talk.muted, 1.0 - shown));
                g.text(&crate::calls::length(talk.call.since), rect(edge + 33.0, pill.top, TALK.0 - 22.0, 38.0), 13.0, 600, Align::Left, if talk.muted { self.talk_color(true, 1.0 - shown) } else { ink(1.0 - shown) });
                self.voice(g, clock.right - 12.0, (pill.top + pill.bottom) / 2.0, talk, 1.0 - shown);
            });
        }
        if self.shows_load() && shown < 0.98 {
            g.clipped(pill, || {
                for (i, (name, value)) in [("CPU", self.cpu), ("GPU", self.gpu), ("RAM", self.ram)].into_iter().enumerate() {
                    let place = rect(edge + self.pill - self.mic_room() - self.awake_room() - LOAD + i as f32 * 62.0, pill.top, 28.0, 38.0);
                    g.text(name, rect(place.left - 4.0, pill.top, 28.0, 38.0), 10.5, 600, Align::Right, tone(g.light, 1.0 - shown));
                    g.text(&format!("{value:.0}%"), rect(place.left + 30.0, pill.top, 32.0, 38.0), 12.0, 600, Align::Left, ink(1.0 - shown));
                }
            });
        }
        if self.awake.is_some() && shown < 0.98 {
            g.clipped(pill, || g.symbol("\u{EC32}", rect(edge + self.pill - self.mic_room() - 26.0, pill.top + 11.0, 16.0, 16.0), 12.0, tone(g.light, 1.0 - shown)));
        }
        if (self.mic.is_some() || self.shows_mic_off()) && shown < 0.98 {
            g.clipped(pill, || {
                let x = edge + self.pill - self.mic_room() - 6.0;
                // The red sign of a microphone that is off stands where the dot of one in use does.
                if self.shows_mic_off() {
                    g.symbol("\u{EC54}", rect(x - 4.0, pill.top + 11.0, 16.0, 16.0), 12.0, self.talk_color(true, 1.0 - shown));
                } else {
                    g.fill(rect(x, pill.top + 15.0, 8.0, 8.0), 4.0, Color { a: 1.0 - shown, ..hex(MIC) });
                }
                if let Some((name, true)) = &self.mic {
                    g.text(name, rect(x + 14.0, pill.top, 94.0, 38.0), 12.0, 600, Align::Left, ink(1.0 - shown));
                }
            });
        }
        if let Some((name, busy)) = working {
            let x = mix(clock.right - 12.0 + if self.talk.is_some() { TALK.1 } else { 0.0 }, middle + if self.song.is_some() { 49.0 } else { 34.0 });
            g.clipped(pill, || {
                let place = rect(x, pill.top + 10.0, 18.0, 18.0);
                match self.work_icons[(name == "Codex") as usize].get().flatten() {
                    Some(icon) => g.picture(icon, place, 4.0, 1.0),
                    None => g.symbol("\u{E945}", place, 14.0, tone(g.light, 1.0)),
                }
                if busy {
                    for i in 0..3 {
                        let alpha = [1.0, 0.65, 0.35, 0.35][(self.beat + 3 - i) % 4];
                        g.fill(rect(x + 25.0 + i as f32 * 8.0, pill.top + 17.0, 5.0, 5.0), 2.5, tone(g.light, alpha));
                    }
                } else {
                    g.symbol("\u{E73E}", rect(x + 23.0, pill.top + 9.0, 20.0, 20.0), 13.0, tone(g.light, 1.0));
                }
            });
        }
        if shown < 0.02 || self.talks() {
            return hits;
        }

        g.clipped(pill, || {
            let left = middle - wide / 2.0;
            if let Some((notice, _)) = news && notice.app == t("Ljud") && let Some(volume) = self.status.volume {
                g.symbol(match volume { 0 => "\u{E74F}", 1..=33 => "\u{E993}", 34..=66 => "\u{E994}", _ => "\u{E995}" }, rect(left + 11.0, pill.top + 7.0, 24.0, 24.0), 16.0, tone(g.light, shown));
                let track = rect(left + 46.0, pill.top + 16.0, clock.left - left - 106.0, 6.0);
                g.fill(track, 3.0, ink(0.22 * shown));
                if volume > 0 {
                    g.fill(Rect { right: track.left + ((track.right - track.left) * volume as f32 / 100.0).max(6.0), ..track }, 3.0, tone(g.light, shown));
                }
                g.text(&volume.to_string(), rect(track.right + 8.0, pill.top, 40.0, 38.0), 14.0, 600, Align::Center, ink(shown));
                return;
            }
            if let Some((notice, icon)) = news {
                let place = rect(left + 9.0, pill.top + 7.0, 24.0, 24.0);
                match icon.get() {
                    Some(Some(icon)) => g.picture(icon, place, 5.0, shown),
                    None => {}
                    Some(None) => match self.buds.as_ref().filter(|b| notice.app == "Bluetooth" && notice.title == b.device.name) {
                        Some(b) => buds::glyph(g, rect(left + 8.0, pill.top + 6.0, 26.0, 26.0), b.device.shape, false, shown),
                        None => g.symbol(if notice.app == "Bluetooth" { "\u{E702}" } else { "\u{EA8F}" }, place, 15.0, tone(g.light, shown)),
                    },
                }
                let line = |y, size, weight, text: &str, alpha: f32| g.text(text, rect(left + 42.0, pill.top + y, 336.0, 16.0), size, weight, Align::Left, ink(alpha * shown));
                let title = if notice.app.is_empty() || notice.app == "Bluetooth" { notice.title.clone() } else { format!("{} · {}", notice.app, notice.title) };
                line(if notice.text.is_empty() { 11.0 } else { 4.0 }, 12.0, 600, &title, 1.0);
                line(19.0, 11.0, 400, &notice.text, 0.8);
                if let Some(battery) = self.peek.as_ref().and_then(|p| p.battery) {
                    let percent = battery.least();
                    let (body, part) = (rect(clock.left - 34.0, pill.top + 13.0, 26.0, 12.0), percent as f32 / 100.0);
                    let color = if percent <= 20 { self.talk_color(true, 1.0) } else { self.calm() };
                    g.outline(body, 4.0, ink(0.55 * shown), 1.2);
                    g.fill(rect(body.right + 1.0, body.top + 4.0, 2.0, 4.0), 1.0, ink(0.55 * shown));
                    g.fill(rect(body.left + 2.0, body.top + 2.0, (22.0 * part).max(2.0), 8.0), 2.5, Color { a: shown, ..color });
                    g.text(&battery.sides().unwrap_or_else(|| format!("{percent}%")), rect(body.left - 156.0, pill.top, 150.0, 38.0), 12.5, 600, Align::Right, ink(shown));
                }
                if !notice.target.is_empty() {
                    hits.insert(0, (pill, Action::Peek)); // before the clock
                }
                return;
            }
            if let Some(song) = &self.song {
                let cover = rect(left + 7.0, pill.top + 6.0, 26.0, 26.0);
                let all = rect(left + 2.0, pill.top + 2.0, 174.0, 34.0);
                if self.pointed(Kind::Island, &all) {
                    g.fill(all, 17.0, ink(0.08));
                }
                hits.push((all, Action::Player));
                match &self.cover {
                    Some(bitmap) => g.picture(bitmap, cover, 8.0, shown),
                    None => g.symbol("\u{E8D6}", cover, 15.0, tone(g.light, shown)),
                }
                let off = self.mic_off_words();
                let room = if self.mic.is_some() || off.is_some() { 168.0 } else { 132.0 };
                let place = |y, h| rect(left + 41.0, pill.top + y, room, h);
                let text = |y, h, size, weight, content: &str, alpha: f32| g.text(content, place(y, h), size, weight, Align::Left, ink(alpha * shown));
                // What the sign means has the lower line, and the artist goes up beside the title.
                let told = off.is_some() || self.mic.is_some();
                let first = if told && !song.artist.is_empty() { format!("{} · {}", song.title, song.artist) } else { song.title.clone() };
                let below = match (&off, &self.mic) {
                    (Some(words), _) => words.clone(),
                    (None, Some((name, _))) => fill("Mikrofon: {}", name),
                    (None, None) => song.artist.clone(),
                };
                if below.is_empty() {
                    text(0.0, 38.0, 12.5, 600, &first, 1.0);
                } else {
                    text(4.0, 16.0, 12.0, 600, &first, 1.0);
                    if off.is_some() {
                        g.text(&below, place(19.0, 15.0), 11.0, 400, Align::Left, self.talk_color(true, 0.9 * shown));
                    } else {
                        text(19.0, 15.0, 11.0, 400, &below, 0.75);
                    }
                }
            } else {
                let date = format!("{} {} {}", capitalised(WEEKDAYS[self.now.wDayOfWeek as usize % 7]), self.now.wDay, lang::inside(MONTHS[(self.now.wMonth as usize + 11) % 12]));
                let text = match working {
                    Some((name, true)) => {
                        let jobs = self.work.claude + self.work.codex;
                        let minutes = self.work_since.map_or(0, |t| t.elapsed().as_secs() / 60);
                        format!("{}{}{}", fill("{} tänker", name), if minutes > 0 { format!(" · {minutes} min") } else { String::new() }, if jobs > 1 { format!(" · {}", fill("{} jobb", jobs)) } else { String::new() })
                    }
                    Some((name, false)) => fill("{} är klar", name),
                    None => date,
                };
                let off = self.mic_off_words();
                if let Some((below, color)) = off.map(|words| (words, self.talk_color(true, 0.9 * shown))).or_else(|| self.mic.as_ref().map(|(name, _)| (fill("{} använder mikrofonen", name), ink(0.75 * shown)))) {
                    g.text(&text, rect(left + 18.0, pill.top + 3.0, 212.0, 17.0), 12.5, 500, Align::Left, ink(0.9 * shown));
                    g.text(&below, rect(left + 18.0, pill.top + 19.0, 212.0, 15.0), 11.0, 400, Align::Left, color);
                } else {
                    g.text(&text, rect(left + 18.0, pill.top, 164.0, 38.0), 13.0, 400, Align::Left, ink(0.8 * shown));
                }
            }
            let Some(song) = &self.song else { return };
            for (i, (symbol, command)) in [("\u{E892}", Command::Previous), (if song.playing { "\u{E769}" } else { "\u{E768}" }, Command::Toggle), ("\u{E893}", Command::Next)].into_iter().enumerate() {
                let r = rect(middle + ISLAND.1 / 2.0 - 126.0 + i as f32 * 39.0, pill.top + 3.0, 36.0, 32.0);
                if self.pointed(Kind::Island, &r) {
                    g.fill(r, 16.0, ink(0.14));
                }
                g.symbol(symbol, r, 14.0, tone(g.light, shown));
                if shown > 0.5 {
                    hits.push((r, Action::Media(command)));
                }
            }
        });
        hits
    }

    /// What the open island says while the microphones are off, with whoever listens meanwhile.
    fn mic_off_words(&self) -> Option<String> {
        self.shows_mic_off().then(|| match &self.mic {
            Some((name, _)) => format!("{} · {name}", t("Mikrofonen är av")),
            None => t("Mikrofonen är av").into(),
        })
    }

    /// The files that wait in the island, or a place to drop them.
    fn shelf(&self, g: &Gfx, pill: Rect) -> Hits {
        let ink = self.island_ink();
        const FIT: usize = 6;
        let (alpha, mut hits) = (((self.grow - 0.4) / 0.5).clamp(0.0, 1.0), vec![]);
        let (left, right) = (pill.left + 14.0, pill.right - 14.0);
        g.clipped(pill, || {
            g.text(t("Hylla"), rect(left + 4.0, pill.top + 10.0, 120.0, 24.0), 13.5, 600, Align::Left, ink(alpha));
            let inside = rect(left, pill.top + 42.0, right - left, PLAYER - 54.0);
            if self.dropping || self.shelf.is_empty() {
                g.fill(inside, 14.0, tone(g.light, 0.12 * alpha));
                g.outline(rect(inside.left + 1.0, inside.top + 1.0, right - left - 2.0, PLAYER - 56.0), 13.0, tone(g.light, 0.9 * alpha), 2.0);
                g.symbol("\u{E896}", rect(inside.left, inside.top + 18.0, right - left, 34.0), 24.0, tone(g.light, alpha));
                g.text(t("Släpp filerna här"), rect(inside.left, inside.top + 56.0, right - left, 22.0), 13.0, 600, Align::Center, ink(alpha));
                return;
            }
            self.button(g, Kind::Island, &mut hits, rect(right - 74.0, pill.top + 9.0, 74.0, 26.0), t("Töm"), false, Some(Action::ShelfClear));
            if self.shelf.len() > 1 {
                self.button(g, Kind::Island, &mut hits, rect(right - 180.0, pill.top + 9.0, 100.0, 26.0), t("Dra alla"), false, Some(Action::ShelfAll));
            }
            let wide = (right - left) / FIT as f32;
            // shortcut: the rest show as a number and come along with "Dra alla", add scrolling if someone fills it up
            let shown = if self.shelf.len() > FIT { FIT - 1 } else { self.shelf.len() };
            for (i, file) in self.shelf.iter().enumerate().take(shown) {
                let place = rect(inside.left + i as f32 * wide, inside.top, wide, PLAYER - 54.0);
                if self.pointed(Kind::Island, &place) {
                    g.fill(place, 12.0, ink(0.10 * alpha));
                }
                let middle = (place.left + place.right) / 2.0;
                match &file.picture {
                    Some(picture) => {
                        let size = unsafe { picture.GetSize() };
                        let scale = 52.0 / size.width.max(size.height).max(1.0);
                        let (w, h) = (size.width * scale, size.height * scale);
                        g.picture(picture, rect(middle - w / 2.0, place.top + 36.0 - h / 2.0, w, h), 4.0, alpha);
                    }
                    None => g.symbol("\u{E7C3}", rect(middle - 26.0, place.top + 10.0, 52.0, 52.0), 34.0, ink(0.9 * alpha)),
                }
                g.text(&file.name, rect(place.left + 2.0, place.top + 72.0, wide - 4.0, 20.0), 11.0, 500, Align::Center, ink(0.9 * alpha));
                hits.push((place, Action::ShelfItem(i)));
            }
            if self.shelf.len() > shown {
                g.text(&format!("+{}", self.shelf.len() - shown), rect(right - wide, inside.top, wide, PLAYER - 54.0), 18.0, 600, Align::Center, ink(0.85 * alpha));
            }
        });
        hits
    }

    /// Green, or red while the microphone is off, and darker where the words are dark.
    fn talk_color(&self, muted: bool, alpha: f32) -> Color {
        let light = LOOKS[self.state.look].ink[1] < 0.5;
        Color { a: alpha, ..hex(match (muted, light) { (false, false) => TALKING, (false, true) => 0x14873a, (true, false) => MUTED, (true, true) => 0xc9302c }) }
    }

    /// The soft green of a break and of a battery, or a dark one where the words are dark.
    fn calm(&self) -> Color {
        hex(if LOOKS[self.state.look].ink[1] < 0.5 { 0x0b5c26 } else { 0x7fd88f })
    }

    /// Five lines that follow the voices, and dots while nobody speaks.
    fn voice(&self, g: &Gfx, x: f32, y: f32, talk: &Talk, alpha: f32) {
        const SHAPES: [[f32; 5]; 4] = [[0.5, 0.9, 0.6, 1.0, 0.4], [0.8, 0.5, 1.0, 0.6, 0.7], [0.4, 1.0, 0.7, 0.8, 0.5], [0.7, 0.6, 0.9, 0.5, 0.9]];
        for (i, part) in SHAPES[self.beat % 4].into_iter().enumerate() {
            let high = 3.0 + 15.0 * talk.level.clamp(0.0, 1.0).sqrt() * part;
            g.fill(rect(x + i as f32 * 5.0, y - high / 2.0, 3.0, high), 1.5, self.talk_color(talk.muted, alpha));
        }
    }

    /// The call with its buttons, as on a phone.
    fn talk_card(&self, g: &Gfx, pill: Rect, talk: &Talk) -> Hits {
        let ink = self.island_ink();
        let alpha = ((self.grow / TOLD - 0.4) / 0.5).clamp(0.0, 1.0);
        let (left, right, y) = (pill.left + 20.0, pill.right - 18.0, (pill.top + pill.bottom) / 2.0);
        let color = self.talk_color(talk.muted, alpha);
        let mut hits = vec![];
        g.clipped(pill, || {
            let place = rect(left, y - 26.0, 52.0, 52.0);
            match talk.icon.get() {
                Some(Some(icon)) => g.picture(icon, place, 12.0, alpha),
                Some(None) => g.symbol("\u{E717}", place, 30.0, color),
                None => {}
            }
            // Round buttons from the right. Nothing to open when it is in front already.
            let mut buttons = vec![];
            if !self.items.iter().any(|i| i.windows.contains(&self.front) && same_program(&i.program, &talk.call.program)) {
                buttons.push(("\u{E8A7}", Action::CallOpen));
            }
            buttons.push((if talk.muted { "\u{EC54}" } else { "\u{E720}" }, Action::CallMic));
            if self.song.is_some() {
                buttons.push(("\u{E8D6}", Action::Player));
            }
            let mut x = right;
            for (symbol, action) in buttons {
                let area = rect(x - 46.0, y - 23.0, 46.0, 46.0);
                x -= 56.0;
                let on = self.pointed(Kind::Island, &area);
                let (plate, sign) = match action {
                    Action::CallOpen => (hex(TALKING), hex(0xffffff)),
                    Action::CallMic if talk.muted => (hex(0xffffff), hex(MUTED)),
                    _ => (ink(if on { 0.22 } else { 0.13 }), ink(1.0)),
                };
                g.fill(area, 23.0, Color { a: plate.a * alpha, ..plate });
                g.symbol(symbol, area, 18.0, Color { a: alpha, ..sign });
                if on {
                    g.outline(area, 23.0, ink(0.5 * alpha), 1.5);
                }
                if alpha > 0.5 {
                    hits.push((area, action));
                }
            }
            let clock = rect(right - 46.0, pill.top + 5.0, 46.0, 16.0);
            g.text(&format!("{:02}:{:02}", self.now.wHour, self.now.wMinute), clock, 12.0, 600, Align::Right, ink(0.75 * alpha));
            if alpha > 0.5 {
                hits.push((clock, Action::Days));
            }
            let text = left + 66.0;
            let wide = x - text;
            g.text(&talk.call.name, rect(text, y - 24.0, wide, 24.0), 16.0, 700, Align::Left, ink(alpha));
            let time = crate::calls::length(talk.call.since);
            g.text(&format!("{} · {time}", t(if talk.muted { "Mikrofonen är av" } else { "Samtal" })), rect(text, y + 2.0, wide, 20.0), 13.0, 600, Align::Left, color);
            if !talk.muted {
                let after = g.width(&format!("{} · {time}", t("Samtal")), 13.0, 600);
                self.voice(g, text + after + 10.0, y + 12.0, talk, alpha);
            }
        });
        hits
    }

    /// The island at its largest.
    /// What an app has to say, with room to be read from a distance.
    fn notice_card(&self, g: &Gfx, pill: Rect, notice: &Notice, icon: &Icon) -> Hits {
        let ink = self.island_ink();
        let alpha = ((self.grow / TOLD - 0.4) / 0.5).clamp(0.0, 1.0);
        let (left, right) = (pill.left + 16.0, pill.right - 16.0);
        let mut hits = vec![];
        g.clipped(pill, || {
            let place = rect(left, pill.top + 26.0, 46.0, 46.0);
            match icon.get() {
                Some(Some(icon)) => g.picture(icon, place, 10.0, alpha),
                Some(None) => g.symbol("\u{EA8F}", place, 28.0, tone(g.light, alpha)),
                None => {}
            }
            let text = left + 62.0;
            let app = if notice.app.is_empty() { t("Aviseringar") } else { &notice.app };
            let calls = crate::calls::rings(&notice.title, &notice.text);
            if calls {
                g.fill(rect(place.right - 15.0, place.bottom - 15.0, 22.0, 22.0), 11.0, Color { a: alpha, ..hex(TALKING) });
                g.symbol("\u{E717}", rect(place.right - 15.0, place.bottom - 15.0, 22.0, 22.0), 12.0, Color { a: alpha, ..hex(0xffffff) });
            }
            g.text(app, rect(text, pill.top + 11.0, right - text - 90.0, 16.0), 12.0, 600, Align::Left, if calls { self.talk_color(false, alpha) } else { tone(g.light, alpha) });
            g.text(&format!("{:02}:{:02}", self.now.wHour, self.now.wMinute), rect(right - 84.0, pill.top + 11.0, 54.0, 16.0), 12.0, 600, Align::Right, ink(0.8 * alpha));
            let wide = right - text;
            let (first, second) = g.two_lines(&notice.text, wide, 13.0, 400);
            g.text(&notice.title, rect(text, pill.top + if first.is_empty() { 42.0 } else if second.is_empty() { 34.0 } else { 29.0 }, wide, 21.0), 15.5, 700, Align::Left, ink(alpha));
            for (i, line) in [first, second].into_iter().enumerate().filter(|l| !l.1.is_empty()) {
                g.text(line, rect(text, pill.top + if second.is_empty() { 57.0 } else { 51.0 } + i as f32 * 18.0, wide, 18.0), 13.0, 400, Align::Left, ink(0.88 * alpha));
            }
            if alpha > 0.5 {
                self.button(g, Kind::Island, &mut hits, rect(right - 24.0, pill.top + 7.0, 24.0, 24.0), "\u{E711}", false, Some(Action::PeekAway));
            }
        });
        self.island_ring(g, pill, alpha);
        hits.push((pill, if notice.target.is_empty() { Action::PeekAway } else { Action::Peek }));
        hits
    }

    /// Without a plate of its own a card of the island gets a ring instead.
    fn island_ring(&self, g: &Gfx, pill: Rect, alpha: f32) {
        if !self.island_has_edge() {
            // The style that is a line has it along the lower edge, and a round ring would leave its ends outside.
            let radius = if LOOKS[self.state.look].shape == Shape::Line { 1.0 } else { LOOKS[0].radius + 5.0 * self.grow };
            g.outline(pill, radius, tone(g.light, 0.75 * alpha), 1.8);
        }
    }

    fn source_is_up(&self, song: &Song) -> bool {
        self.items.iter().any(|i| i.windows.contains(&self.front) && crate::media::is_up(song, self.front, &i.program))
    }

    /// The time and the day to the left, and a month to turn to the right.
    fn days_card(&self, g: &Gfx, pill: Rect) -> Hits {
        const CELL: (f32, f32) = (31.0, 19.5);
        let (ink, now, alpha) = (self.island_ink(), &self.now, ((self.grow - 0.4) / 0.5).clamp(0.0, 1.0));
        let (year, month, first) = month_after(now.wYear, now.wMonth, self.turned);
        let (left, grid) = (pill.left + 20.0, pill.right - 16.0 - 7.0 * CELL.0);
        let mut hits = vec![];
        g.clipped(pill, || {
            let wide = grid - left - 16.0;
            let time = rect(left, pill.top + 12.0, wide, 70.0);
            g.text(&format!("{:02}:{:02}", now.wHour, now.wMinute), rect(left, pill.top + 11.0, wide, 48.0), 38.0, 600, Align::Left, ink(alpha));
            g.text(&long_date(now), rect(left, pill.top + 60.0, wide, 20.0), 13.0, 500, Align::Left, ink(0.8 * alpha));
            let foot = pill.top + PLAYER - 46.0; // in its place while the island still grows
            for (x, symbol, by) in [(left - 4.0, "\u{E76B}", -1), (left + wide - 26.0, "\u{E76C}", 1)] {
                let area = rect(x, foot, 30.0, 30.0);
                g.fill(area, 15.0, ink(if self.pointed(Kind::Island, &area) { 0.18 } else { 0.08 } * alpha));
                g.symbol(symbol, area, 12.0, ink(0.95 * alpha));
                hits.push((area, Action::Turn(by)));
            }
            let title = rect(left + 28.0, foot, wide - 56.0, 30.0);
            g.text(&format!("{} {year}", capitalised(MONTHS[month as usize - 1])), title, 12.5, 600, Align::Center, if self.turned == 0 { ink(alpha) } else { tone(g.light, alpha) });
            hits.extend([(title, Action::Turn(0)), (time, Action::Days)]);
            let place = |column: u16, row: u16| rect(grid + column as f32 * CELL.0, pill.top + 11.0 + row as f32 * CELL.1, CELL.0, CELL.1);
            for (i, day) in t("MTOTFLS").chars().enumerate() {
                g.text(&day.to_string(), place(i as u16, 0), 11.0, 500, Align::Center, ink(0.6 * alpha));
            }
            for day in 1..=days_in_month(year, month) {
                let at = first + day - 1;
                let area = place(at % 7, 1 + at / 7);
                let today = day == now.wDay && self.turned == 0;
                if today {
                    g.fill(rect((area.left + area.right) / 2.0 - 12.0, area.top, 24.0, CELL.1), CELL.1 / 2.0, tone(g.light, alpha));
                }
                let color = if today { Color { a: alpha, ..INK } } else { ink(if at % 7 > 4 { 0.6 } else { 0.95 } * alpha) };
                g.text(&day.to_string(), area, 12.0, if today { 700 } else { 500 }, Align::Center, color);
            }
        });
        hits
    }

    fn player(&self, g: &Gfx, pill: Rect) -> Hits {
        let ink = self.island_ink();
        let (Some(song), alpha) = (&self.song, ((self.grow - 0.4) / 0.5).clamp(0.0, 1.0)) else { return vec![] };
        let (left, right) = (pill.left + 16.0, pill.right - 16.0);
        let cover = rect(left, pill.top + 16.0, 88.0, 88.0);
        // Nothing to open when it is in front already.
        let up = self.source_is_up(song);
        let mut hits = if up { vec![] } else { vec![(cover, Action::Source)] };
        g.clipped(pill, || {
            match &self.cover {
                Some(bitmap) => g.picture(bitmap, cover, 12.0, alpha),
                None => {
                    g.fill(cover, 12.0, ink(0.08 * alpha));
                    g.symbol("\u{E8D6}", cover, 34.0, tone(g.light, alpha));
                }
            }
            if !up && self.pointed(Kind::Island, &cover) {
                g.outline(cover, 12.0, ink(0.7 * alpha), 2.0);
            }
            let text = left + 104.0;
            g.text(&song.title, rect(text, pill.top + 15.0, right - text - 52.0, 22.0), 15.0, 600, Align::Left, ink(alpha));
            g.text(&song.artist, rect(text, pill.top + 37.0, right - text - 52.0, 18.0), 12.5, 400, Align::Left, ink(0.75 * alpha));
            g.text(&format!("{:02}:{:02}", self.now.wHour, self.now.wMinute), rect(right - 50.0, pill.top + 16.0, 50.0, 20.0), 13.0, 600, Align::Right, ink(0.85 * alpha));
            if !up {
                self.button(g, Kind::Island, &mut hits, rect(text, pill.top + 69.0, 138.0, 32.0), t("Öppna ljudkällan"), false, Some(Action::Source));
            }
            for (i, (symbol, command)) in [("\u{E892}", Command::Previous), (if song.playing { "\u{E769}" } else { "\u{E768}" }, Command::Toggle), ("\u{E893}", Command::Next)].into_iter().enumerate() {
                let r = rect(right - 130.0 + i as f32 * 45.0, pill.top + 65.0, 40.0, 40.0);
                let (strong, on) = (command == Command::Toggle, self.pointed(Kind::Island, &r));
                g.fill(r, 20.0, if strong { tone(g.light, alpha) } else { ink(if on { 0.16 } else { 0.0 } * alpha) });
                g.symbol(symbol, r, 16.0, if strong { Color { a: alpha, ..INK } } else { ink(0.95 * alpha) });
                hits.push((r, Action::Media(command)));
            }
            let Some((now, length)) = self.place_in_song() else { return };
            let clock = |seconds: f32| format!("{}:{:02}", seconds as u32 / 60, seconds as u32 % 60);
            let bar = rect(left + 46.0, pill.top + 117.0, right - left - 92.0, 24.0);
            g.text(&clock(now), rect(left, bar.top, 40.0, 24.0), 11.5, 500, Align::Left, ink(0.75 * alpha));
            g.text(&clock(length), rect(right - 40.0, bar.top, 40.0, 24.0), 11.5, 500, Align::Right, ink(0.75 * alpha));
            self.song_bar(g, Kind::Island, &bar, bar.top + 12.0, now / length, &|a| ink(a * alpha), tone(g.light, alpha));
            hits.push((bar, Action::Seek));
        });
        hits
    }

    fn computer(&self, g: &Gfx) -> Hits {
        let r = self.card(g, Kind::Computer);
        self.heading(g, r, &capitalised(WEEKDAYS[self.now.wDayOfWeek as usize % 7]));
        g.text(&self.now.wDay.to_string(), rect(r.left - 2.0, r.top + 16.0, 160.0, 68.0), 52.0, 600, Align::Left, white(1.0));
        for (x, value, name) in [(r.left + 37.0, self.cpu, "CPU"), (r.right - 37.0, self.ram, "RAM")] {
            let y = r.bottom - 37.0;
            g.ring(x, y, 33.0, value / 100.0);
            g.text(&format!("{value:.0}%"), rect(x - 30.0, y - 18.0, 60.0, 22.0), 16.0, 600, Align::Center, white(1.0));
            g.text(name, rect(x - 30.0, y + 2.0, 60.0, 16.0), 11.0, 400, Align::Center, white(0.75));
        }
        vec![]
    }

    /// The day and the time in large letters, right on the wallpaper.
    fn clock(&self, g: &Gfx, style: usize) -> Hits {
        let (n, (wide, high)) = (&self.now, CLOCK_SIZES[style]);
        g.catch(rect(0.0, 0.0, wide, high)); // something to drag it by
        let mix = |part: f32| tone(g.light.map(|c| c * part + 1.0 - part), 1.0);
        let (large, small) = (mix(0.55), mix(0.2));
        // A soft shadow, so that it can be read on light wallpapers too.
        let line = |text: &str, y: f32, size: f32, weight: i32, gap: f32, color: Color| {
            let far = (size / 60.0).clamp(0.4, 1.0);
            let dark = Color { r: 0.04, g: 0.05, b: 0.10, a: if size < 24.0 { 0.24 } else { 0.13 } }; // under small text most of it is hidden
            let mut colours = [(0.0, 1.0), (1.5, 1.5), (-1.5, 1.5), (0.0, 3.0), (2.5, 3.5), (-2.5, 3.5)].map(|(x, y)| (x * far, y * far, dark)).to_vec();
            colours.push((0.0, 0.0, color));
            _ = g.centred(text, rect(10.0, y, wide - 20.0, size * 1.5), size, weight, gap, &colours);
        };
        let day = t(WEEKDAYS[n.wDayOfWeek as usize % 7]);
        let date = format!("{} {}", n.wDay, t(MONTHS[(n.wMonth as usize + 11) % 12]));
        let time = format!("{:02}:{:02}", n.wHour, n.wMinute);
        let circle = |x: f32, y: f32, radius: f32, color: Color| g.fill(rect(x - radius, y - radius, 2.0 * radius, 2.0 * radius), radius, color);
        let shade = |alpha: f32| Color { r: 0.03, g: 0.035, b: 0.06, a: alpha };
        match style {
            2 => {
                line(&time[..2], -31.0, 128.0, 700, 0.0, large);
                line(&time[3..], 67.0, 128.0, 700, 0.0, small);
                line(&format!("{day} {}", n.wDay), 232.0, 14.0, 600, 0.15, small);
            }
            3 => {
                line(&time, -25.0, 124.0, 200, 0.0, small);
                line(&format!("{day} {date}"), 138.0, 15.0, 600, 0.15, large);
            }
            4 => {
                const DIGITS: [[u8; 7]; 10] = [[14, 17, 17, 17, 17, 17, 14], [4, 12, 4, 4, 4, 4, 14], [14, 17, 1, 2, 4, 8, 31], [14, 17, 1, 6, 1, 17, 14], [2, 6, 10, 18, 31, 2, 2], [31, 16, 30, 1, 1, 17, 14], [6, 8, 16, 30, 17, 17, 14], [31, 1, 2, 4, 8, 8, 8], [14, 17, 17, 14, 17, 17, 14], [14, 17, 17, 15, 1, 2, 12]];
                const DOT: f32 = 15.0;
                // Some digits are narrower than their place. The dots have their air to the right.
                let columns = |c: char| DIGITS[c.to_digit(10).unwrap_or(0) as usize].iter().fold(0u8, |all, row| all | row);
                let (first, last) = (columns(time.chars().next().unwrap_or('0')), columns(time.chars().last().unwrap_or('0')));
                let mut x = (wide - 25.0 * DOT) / 2.0 + 0.25 - DOT / 2.0 * ((first.leading_zeros() - 3) as f32 - last.trailing_zeros() as f32);
                let dot = |x: f32, y: usize, color: Color| {
                    let r = rect(x + 1.5, 10.0 + y as f32 * DOT, DOT - 3.5, DOT - 3.5);
                    g.fill(Rect { top: r.top + 2.0, bottom: r.bottom + 2.0, ..r }, 6.0, Color { r: 0.04, g: 0.05, b: 0.10, a: 0.35 });
                    g.fill(r, 6.0, color);
                };
                for c in time.chars() {
                    if let Some(digit) = c.to_digit(10) {
                        for (y, row) in DIGITS[digit as usize].iter().enumerate() {
                            (0..5).filter(|i| row >> (4 - i) & 1 == 1).for_each(|i| dot(x + i as f32 * DOT, y, mix(0.1)));
                        }
                        x += 6.0 * DOT;
                    } else {
                        [2, 4].into_iter().for_each(|y| dot(x, y, tone(g.light, 1.0)));
                        x += 2.0 * DOT;
                    }
                }
                line(&format!("{day} {date}"), 124.0, 14.0, 600, 0.15, small);
            }
            5 => {
                // A flower with two hands.
                const LEAVES: usize = 10;
                let (x, y) = (wide / 2.0, 108.0);
                let round = |x: f32, y: f32, radius: f32, color: Color| g.fill(rect(x - radius, y - radius, 2.0 * radius, 2.0 * radius), radius, color);
                for (down, radius, color) in [(5.0, 2.0, Color { r: 0.02, g: 0.02, b: 0.05, a: 0.10 }), (0.0, 0.0, tone(g.light.map(|c| c * 0.13 + 0.03), 1.0))] {
                    round(x, y + down, 84.0 + radius, color);
                    for leaf in 0..LEAVES {
                        let (sin, cos) = (leaf as f32 / LEAVES as f32 * std::f32::consts::TAU).sin_cos();
                        round(x + 73.0 * sin, y + down - 73.0 * cos, 25.0 + radius, color);
                    }
                }
                for hour in 0..12 {
                    let (sin, cos) = (hour as f32 / 12.0 * std::f32::consts::TAU).sin_cos();
                    round(x + 76.0 * sin, y - 76.0 * cos, if hour % 3 == 0 { 3.5 } else { 2.0 }, if hour % 3 == 0 { tone(g.light, 0.95) } else { white(0.35) });
                }
                let hand = |turn: f32, long: f32, thick: f32, color: Color| g.tilted(turn * 360.0, x, y, || g.fill(rect(x - thick / 2.0, y - long, thick, long + thick / 2.0), thick / 2.0, color));
                hand((n.wHour as f32 % 12.0 + n.wMinute as f32 / 60.0) / 12.0, 46.0, 14.0, tone(g.light, 1.0));
                hand(n.wMinute as f32 / 60.0, 66.0, 10.0, mix(0.25));
                round(x, y, 3.0, tone(g.light.map(|c| c * 0.13), 1.0));
                line(&format!("{day} {}", n.wDay), 222.0, 14.0, 600, 0.15, small);
            }
            6 => {
                // The hour fills the ring in half a day, and sixty dots around it the minute.
                let (x, y) = (wide / 2.0, 112.0);
                circle(x, y, 92.0, shade(0.62));
                g.ring(x, y, 82.0, (n.wHour as f32 % 12.0 + n.wMinute as f32 / 60.0) / 12.0);
                for minute in 0..60 {
                    let (sin, cos) = (minute as f32 / 60.0 * std::f32::consts::TAU).sin_cos();
                    circle(x + 102.0 * sin, y - 102.0 * cos, if minute % 15 == 0 { 2.6 } else { 1.7 }, if minute <= n.wMinute { mix(0.35) } else { shade(0.55) });
                }
                line(&time, 72.0, 46.0, 600, 0.0, white(0.98));
                line(&format!("{day} {}", n.wDay), 226.0, 14.0, 600, 0.15, small);
            }
            7 => {
                let (x, y) = (wide / 2.0, high / 2.0);
                circle(x, y + 3.0, 117.0, shade(0.20));
                circle(x, y, 114.0, Color { r: 0.97, g: 0.965, b: 0.95, a: 0.97 });
                g.outline(rect(x - 114.0, y - 114.0, 228.0, 228.0), 114.0, shade(0.85), 3.0);
                for minute in 0..60 {
                    let (long, thick) = if minute % 5 == 0 { (15.0, 4.0) } else { (6.0, 1.5) };
                    g.tilted(minute as f32 * 6.0, x, y, || g.fill(rect(x - thick / 2.0, y - 104.0, thick, long), thick / 2.0, shade(0.92)));
                }
                g.text(&n.wDay.to_string(), rect(x + 44.0, y - 12.0, 30.0, 24.0), 15.0, 700, Align::Center, shade(0.92));
                let hand = |turn: f32, long: f32, back: f32, thick: f32, color: Color| g.tilted(turn * 360.0, x, y, || g.fill(rect(x - thick / 2.0, y - long, thick, long + back), thick / 2.0, color));
                hand((n.wHour as f32 % 12.0 + n.wMinute as f32 / 60.0) / 12.0, 58.0, 16.0, 8.0, shade(0.97));
                hand(n.wMinute as f32 / 60.0, 88.0, 18.0, 5.5, shade(0.97));
                circle(x, y, 7.0, shade(1.0));
                circle(x, y, 3.5, hex(0xd0302a));
            }
            8 => {
                // Two leaves that could fall over, each with a fold in the middle.
                for (i, text) in [&time[..2], &time[3..]].into_iter().enumerate() {
                    let leaf = rect(wide / 2.0 - 168.0 + 172.0 * i as f32, 10.0, 164.0, 152.0);
                    g.fill(Rect { top: leaf.top + 5.0, bottom: leaf.bottom + 5.0, ..leaf }, 20.0, shade(0.30));
                    g.sheen(leaf, 20.0, Color { r: 0.17, g: 0.18, b: 0.21, a: 1.0 }, Color { r: 0.07, g: 0.075, b: 0.09, a: 1.0 }, false);
                    _ = g.centred(text, Rect { top: leaf.top - 14.0, ..leaf }, 122.0, 700, 0.0, &[(0.0, 0.0, if i == 0 { white(0.97) } else { mix(0.45) })]);
                    g.fill(rect(leaf.left, leaf.top + 75.0, 164.0, 3.0), 0.0, shade(0.95));
                    for side in [leaf.left, leaf.right - 5.0] {
                        g.fill(rect(side, leaf.top + 66.0, 5.0, 21.0), 2.0, Color { r: 0.30, g: 0.31, b: 0.35, a: 1.0 });
                    }
                }
                line(&format!("{day} {date}"), 176.0, 15.0, 600, 0.15, small);
            }
            9 => line(&format!("{time}  ·  {day}  ·  {date}"), 8.0, 25.0, 600, 0.12, small),
            10 => {
                // Glass tubes: the colour around them, and nearly white inside.
                let color = g.light;
                let around: Vec<_> = (0..20).map(|i| {
                    let (sin, cos) = (i as f32 * std::f32::consts::TAU / 10.0).sin_cos();
                    let far = if i < 10 { 3.0 } else { 7.0 };
                    (far * cos, far * sin, tone(color, if i < 10 { 0.16 } else { 0.055 }))
                }).chain([(0.0, 0.0, tone(color.map(|c| c * 0.30 + 0.70), 1.0))]).collect();
                _ = g.centred(&time, rect(14.0, -18.0, wide - 28.0, 190.0), 128.0, 300, 0.02, &around);
                line(&format!("{day} {date}"), 152.0, 16.0, 600, 0.25, large);
            }
            11 => {
                // The whole day as a line, with a mark for now.
                let (left, long) = (40.0, wide - 80.0);
                let now = (n.wHour as f32 * 60.0 + n.wMinute as f32) / 1440.0;
                line(&format!("{time}  ·  {day} {date}"), 8.0, 20.0, 600, 0.10, small);
                let bar = rect(left, 62.0, long, 14.0);
                g.fill(Rect { top: bar.top + 3.0, bottom: bar.bottom + 3.0, ..bar }, 7.0, shade(0.25));
                g.fill(bar, 7.0, shade(0.62));
                g.fill(Rect { right: left + (long * now).max(14.0), ..bar }, 7.0, tone(g.light, 1.0));
                circle(left + long * now, 69.0, 11.0, shade(0.5));
                circle(left + long * now, 69.0, 9.0, white(1.0));
                for hour in [0, 6, 12, 18, 24] {
                    _ = g.centred(&format!("{hour:02}"), rect(left + long * hour as f32 / 24.0 - 20.0, 88.0, 40.0, 22.0), 13.0, 600, 0.0, &[(0.0, 1.0, shade(0.6)), (0.0, 0.0, white(0.9))]);
                }
            }
            12 => {
                // One column for every digit, with 8, 4, 2 and 1 from the top.
                for (column, digit) in time.chars().filter_map(|c| c.to_digit(10)).enumerate() {
                    let x = wide / 2.0 + (column as f32 - 1.5) * 46.0 + if column > 1 { 11.0 } else { -11.0 };
                    for bit in 0..4 {
                        let (y, on) = (26.0 + bit as f32 * 40.0, digit >> (3 - bit) & 1 == 1);
                        circle(x, y + 2.0, 15.0, shade(0.30));
                        circle(x, y, 15.0, if !on { shade(0.62) } else if column < 2 { tone(g.light, 1.0) } else { mix(0.35) });
                        if on {
                            circle(x - 4.0, y - 5.0, 3.5, white(0.55));
                        }
                    }
                }
                line(&format!("{day} {}", n.wDay), 178.0, 14.0, 600, 0.15, small);
            }
            13 => {
                line(&time, -40.0, 190.0, 100, 0.0, small);
                line(&format!("{day} {date}"), 212.0, 15.0, 600, 0.3, large);
            }
            14 => {
                // Seven bars for every digit, as on an old radio clock. The dark ones can be seen too.
                const SEGMENTS: [u8; 10] = [0x3F, 0x06, 0x5B, 0x4F, 0x66, 0x6D, 0x7D, 0x07, 0x7F, 0x6F];
                let (w, h, thick) = (62.0, 116.0, 11.0);
                let digits: Vec<u32> = time.chars().filter_map(|c| c.to_digit(10)).collect();
                for (i, digit) in digits.iter().enumerate() {
                    let left = wide / 2.0 - 2.0 * w - 34.0 + i as f32 * (w + 14.0) + if i > 1 { 40.0 } else { 0.0 };
                    let bars = [rect(left + thick, 10.0, w - 2.0 * thick, thick), rect(left + w - thick, 10.0 + thick, thick, h / 2.0 - 1.5 * thick), rect(left + w - thick, 10.0 + h / 2.0 + thick / 2.0, thick, h / 2.0 - 1.5 * thick),
                        rect(left + thick, 10.0 + h - thick, w - 2.0 * thick, thick), rect(left, 10.0 + h / 2.0 + thick / 2.0, thick, h / 2.0 - 1.5 * thick), rect(left, 10.0 + thick, thick, h / 2.0 - 1.5 * thick), rect(left + thick, 10.0 + h / 2.0 - thick / 2.0, w - 2.0 * thick, thick)];
                    for (bit, bar) in bars.into_iter().enumerate() {
                        g.fill(bar, thick / 2.0, if SEGMENTS[*digit as usize] >> bit & 1 == 1 { tone(g.light, 1.0) } else { shade(0.30) });
                    }
                }
                circle(wide / 2.0, 48.0, 6.0, mix(0.4));
                circle(wide / 2.0, 92.0, 6.0, mix(0.4));
                line(&format!("{day} {date}"), 150.0, 15.0, 600, 0.2, small);
            }
            15 => {
                let pill = rect(10.0, 14.0, wide - 20.0, 68.0);
                g.fill(Rect { top: pill.top + 3.0, bottom: pill.bottom + 3.0, ..pill }, 34.0, shade(0.25));
                g.fill(pill, 34.0, shade(0.62));
                g.outline(pill, 34.0, white(0.22), 1.5);
                circle(pill.left + 34.0, 48.0, 10.0, tone(g.light, 1.0));
                g.text(&time, rect(pill.left + 56.0, pill.top, 150.0, 68.0), 38.0, 600, Align::Left, white(0.98));
                g.text(&format!("{day}
{date}"), rect(pill.right - 170.0, pill.top, 146.0, 68.0), 13.5, 600, Align::Right, white(0.8));
            }
            16 => {
                // Only the edge of the digits has the colour.
                let around: Vec<_> = (0..16).map(|i| {
                    let (sin, cos) = (i as f32 * std::f32::consts::TAU / 16.0).sin_cos();
                    (2.5 * cos, 2.5 * sin, tone(g.light, 1.0))
                }).chain([(0.0, 0.0, shade(0.92))]).collect();
                _ = g.centred(&time, rect(14.0, -18.0, wide - 28.0, 190.0), 128.0, 800, 0.02, &around);
                line(&format!("{day} {date}"), 152.0, 16.0, 600, 0.25, large);
            }
            17 => {
                // No face, only twelve dots and the hands.
                let (x, y) = (wide / 2.0, 118.0);
                for hour in 0..12 {
                    let (sin, cos) = (hour as f32 / 12.0 * std::f32::consts::TAU).sin_cos();
                    circle(x + 100.0 * sin, y - 100.0 * cos + 2.0, if hour % 3 == 0 { 7.0 } else { 4.5 }, shade(0.3));
                    circle(x + 100.0 * sin, y - 100.0 * cos, if hour % 3 == 0 { 6.0 } else { 3.5 }, if hour % 3 == 0 { tone(g.light, 1.0) } else { white(0.8) });
                }
                let hand = |turn: f32, long: f32, thick: f32, color: Color| g.tilted(turn * 360.0, x, y, || {
                    g.fill(rect(x - thick / 2.0 + 1.0, y - long + 2.0, thick, long + thick / 2.0), thick / 2.0, shade(0.3));
                    g.fill(rect(x - thick / 2.0, y - long, thick, long + thick / 2.0), thick / 2.0, color);
                });
                hand((n.wHour as f32 % 12.0 + n.wMinute as f32 / 60.0) / 12.0, 52.0, 9.0, white(0.97));
                hand(n.wMinute as f32 / 60.0, 80.0, 6.0, tone(g.light, 1.0));
                circle(x, y, 6.0, white(1.0));
                line(&format!("{day} {}", n.wDay), 236.0, 14.0, 600, 0.15, small);
            }
            18 => {
                // A leaf of a calendar on the wall.
                let leaf = rect(wide / 2.0 - 90.0, 10.0, 180.0, 186.0);
                g.fill(Rect { top: leaf.top + 4.0, bottom: leaf.bottom + 4.0, ..leaf }, 18.0, shade(0.25));
                g.fill(leaf, 18.0, white(0.96));
                g.fill(Rect { bottom: leaf.top + 44.0, ..leaf }, 18.0, tone(g.light, 1.0));
                g.fill(rect(leaf.left, leaf.top + 26.0, 180.0, 18.0), 0.0, tone(g.light, 1.0));
                g.text(&t(MONTHS[(n.wMonth as usize + 11) % 12]).to_uppercase(), rect(leaf.left, leaf.top, 180.0, 44.0), 15.0, 700, Align::Center, INK);
                g.text(&n.wDay.to_string(), rect(leaf.left, leaf.top + 40.0, 180.0, 104.0), 80.0, 700, Align::Center, shade(0.92));
                g.text(day, rect(leaf.left, leaf.top + 140.0, 180.0, 30.0), 14.0, 600, Align::Center, shade(0.6));
                line(&time, 204.0, 22.0, 600, 0.1, small);
            }
            SOUND_CLOCK => {
                // The month as on a poster, the day written over it by hand, and the sound below them.
                let soft = |far: f32, color: Color| [(0.0, 2.0, 0.16), (2.0, 3.0, 0.12), (-2.0, 3.0, 0.12), (0.0, 5.0, 0.08)].map(|(x, y, a)| (x * far, y * far, shade(a))).into_iter().chain([(0.0, 0.0, color)]).collect::<Vec<_>>();
                g.face.set(Face::Poster);
                _ = g.centred(&t(MONTHS[(n.wMonth as usize + 11) % 12]).to_uppercase(), rect(16.0, -6.0, wide - 32.0, 120.0), 92.0, 400, 0.02, &soft(1.0, white(0.97)));
                g.face.set(Face::Hand);
                _ = g.centred(&format!("{} {}", capitalised(day), n.wDay), rect(16.0, 76.0, wide - 32.0, 76.0), 50.0, 700, 0.0, &soft(1.0, mix(0.75)));
                g.face.set(Face::Plain);
                let step = 8.0;
                for i in 0..=WAVE {
                    // The newest in the middle, and the line alone while nothing plays.
                    let back = (i as i32 - WAVE as i32 / 2).unsigned_abs() as usize;
                    let level = self.wave.iter().rev().nth(back * 2).copied().unwrap_or(0.0).sqrt();
                    let tall = 2.0 + level * 26.0 * (1.0 - back as f32 / WAVE as f32);
                    let x = wide / 2.0 + (i as f32 - WAVE as f32 / 2.0) * step;
                    g.fill(rect(x - step / 2.0, 168.0, step, 4.0), 0.0, shade(0.16));
                    g.fill(rect(x - step / 2.0, 169.0, step, 2.0), 0.0, white(0.85));
                    if tall > 3.0 {
                        g.fill(rect(x - 2.0, 170.0 - tall / 2.0, 4.0, tall), 2.0, mix(0.55));
                    }
                }
                line(&time, 181.0, 17.0, 600, 0.15, small);
            }
            20 => {
                // A wreath of fir with a lamp for every hour and a bow, around a face as dark as the wood.
                let (x, y) = (wide / 2.0, 112.0);
                circle(x, y + 4.0, 108.0, shade(0.16));
                circle(x, y, 92.0, Color { r: 0.035, g: 0.115, b: 0.080, a: 0.97 });
                let some = |n: usize| (n * 7919 % 101) as f32 / 101.0;
                for n in 0..420 {
                    let turn = n as f32 * 137.508;
                    let (sin, cos) = turn.to_radians().sin_cos();
                    let (far, long, lit) = (79.0 + 20.0 * some(n), 13.0 + 7.0 * some(n + 7), 0.35 + 0.65 * some(n + 31) * n as f32 / 420.0);
                    let (px, py) = (x + far * sin, y - far * cos);
                    let needle = Color { r: 0.16 * lit, g: 0.16 + 0.38 * lit, b: 0.10 + 0.14 * lit, a: 1.0 };
                    g.tilted(turn + 90.0 + 110.0 * (some(n + 53) - 0.5), px, py, || g.fill(rect(px - 1.2, py - long / 2.0, 2.4, long), 1.2, needle));
                }
                for hour in 1..12 {
                    if hour == 6 { continue } // the bow
                    let (sin, cos) = (hour as f32 * 30.0).to_radians().sin_cos();
                    lamp(g, x + 89.0 * sin, y - 89.0 * cos, 4.6, LAMPS[hour % LAMPS.len()]);
                }
                lamp(g, x, y - 89.0, 6.5, LAMPS[1]);
                let gold = Color { r: 1.0, g: 0.82, b: 0.42, a: 1.0 };
                for minute in 0..12 {
                    g.tilted(minute as f32 * 30.0, x, y, || g.fill(rect(x - 1.0, y - 66.0, 2.0, if minute % 3 == 0 { 9.0 } else { 5.0 }), 1.0, Color { a: 0.75, ..gold }));
                }
                let hand = |turn: f32, long: f32, thick: f32, color: Color| g.tilted(turn * 360.0, x, y, || g.fill(rect(x - thick / 2.0, y - long, thick, long + 10.0), thick / 2.0, color));
                hand((n.wHour as f32 % 12.0 + n.wMinute as f32 / 60.0) / 12.0, 36.0, 7.0, white(0.97));
                hand(n.wMinute as f32 / 60.0, 55.0, 4.5, gold);
                circle(x, y, 5.5, tone(LAMPS[0], 1.0));
                let (red, dark) = (Color { r: 0.86, g: 0.10, b: 0.12, a: 1.0 }, Color { r: 0.56, g: 0.04, b: 0.07, a: 1.0 });
                let knot = y + 89.0;
                for side in [-1.0, 1.0] {
                    let at = |dx: f32, dy: f32| (x + side * dx, knot + dy);
                    g.shape(&[at(0.0, 2.0), at(7.0, 0.0), at(17.0, 23.0), at(11.0, 20.0), at(7.0, 25.0)], dark, dark, false);
                    g.shape(&[at(2.0, 0.0), at(22.0, -12.0), at(26.0, 0.0), at(22.0, 11.0)], red, dark, false);
                }
                g.fill(rect(x - 5.5, knot - 6.0, 11.0, 12.0), 4.0, red);
                line(&format!("{day} {}", n.wDay), 238.0, 14.0, 600, 0.15, small);
            }
            _ => {
                line(&day.replace('A', "Λ"), 0.0, 62.0, 400, 0.30, large);
                line(&format!("{date}, {}", n.wYear), 92.0, 15.0, 600, 0.25, small);
                line(&format!("- {time} -"), 120.0, 15.0, 600, 0.15, large);
            }
        }
        vec![]
    }

    fn month(&self, g: &Gfx) -> Hits {
        let r = self.card(g, Kind::Month);
        let n = &self.now;
        self.heading(g, r, &capitalised(MONTHS[(n.wMonth as usize + 11) % 12]));
        let cell = (r.right - r.left) / 7.0;
        let place = |column: u16, row: u16| rect(r.left + column as f32 * cell, r.top + 22.0 + row as f32 * 22.0, cell, 22.0);
        for (i, day) in t("MTOTFLS").chars().enumerate() {
            g.text(&day.to_string(), place(i as u16, 0), 11.0, 400, Align::Center, white(0.65));
        }
        let first = first_column(n.wDay, n.wDayOfWeek);
        for day in 1..=days_in_month(n.wYear, n.wMonth) {
            let at = first + day - 1;
            let box_ = place(at % 7, 1 + at / 7);
            let today = day == n.wDay;
            if today {
                g.fill(rect((box_.left + box_.right) / 2.0 - 11.0, box_.top, 22.0, 22.0), 11.0, tone(g.light, 1.0));
            }
            let color = if today { INK } else { white(0.95) };
            g.text(&day.to_string(), box_, 12.0, if today { 700 } else { 400 }, Align::Center, color);
        }
        vec![]
    }

    fn focus_timer(&self, g: &Gfx) -> Hits {
        let r = self.card(g, Kind::Focus);
        let (x, y) = ((r.left + r.right) / 2.0, r.top + 60.0);
        let seconds = self.focus.left.as_secs_f32().ceil() as u32;
        g.ring(x, y, 54.0, self.focus.left.as_secs_f32() / self.focus.length.as_secs_f32());
        g.text(&format!("{:02}:{:02}", seconds / 60, seconds % 60), rect(x - 50.0, y - 22.0, 100.0, 32.0), 24.0, 600, Align::Center, white(1.0));
        let status = if self.focus.end.is_some() { t("Pausa") } else if seconds == 0 { t("Klar") } else { t("Starta") };
        g.text(status, rect(x - 50.0, y + 8.0, 100.0, 16.0), 11.0, 400, Align::Center, white(0.75));
        let mut hits = vec![(rect(x - 57.0, y - 57.0, 114.0, 114.0), Action::FocusToggle)];
        for (i, minutes) in [5u64, 15, 25, 50].into_iter().enumerate() {
            let b = rect(r.left + i as f32 * 41.0, r.bottom - 26.0, 38.0, 26.0);
            g.fill(b, 9.0, white(if self.pointed(Kind::Focus, &b) { 0.16 } else { 0.07 }));
            g.text(&minutes.to_string(), b, 13.0, 500, Align::Center, white(0.95));
            hits.push((b, Action::FocusStart(minutes)));
        }
        hits
    }

    fn note(&self, g: &Gfx) -> Hits {
        let r = self.card(g, Kind::Note);
        let empty = self.note.trim().is_empty();
        // What is written says itself what it is.
        if empty {
            self.heading(g, r, t("Anteckning"));
        }
        let page = if empty { Rect { top: r.top + 24.0, ..r } } else { r };
        g.text(if empty { t("Klicka för att skriva") } else { &self.note }, page, 14.0, 400, Align::Page, white(if empty { 0.6 } else { 0.95 }));
        vec![(page, Action::OpenNote)]
    }

    /// Seconds into the song and its length: what the player says, or where the pointer holds the bar.
    fn place_in_song(&self) -> Option<(f32, f32)> {
        let (now, length) = self.song.as_ref()?.position().filter(|(_, length)| *length > 0.0)?;
        Some((self.scrub.map_or(now, |part| part * length), length))
    }

    /// How far the song has come. It swells and gets something to hold when the pointer is there.
    #[allow(clippy::too_many_arguments)]
    fn song_bar(&self, g: &Gfx, kind: Kind, bar: &Rect, y: f32, part: f32, ink: &dyn Fn(f32) -> Color, full: Color) {
        let (held, near) = (self.scrub.is_some(), self.scrub.is_some() || self.pointed(kind, bar));
        let (wide, half) = (bar.right - bar.left, if near { 3.0 } else { 2.0 });
        let come = wide * part.clamp(0.0, 1.0);
        // Under a wave the track would show as a second line, so there it begins at the knob.
        let from = if self.swell > 0.0 && come > 2.0 * half { come - half } else { 0.0 };
        g.fill(rect(bar.left + from, y - half, wide - from, 2.0 * half), half, ink(0.16));
        if from > 0.0 || self.swell > 0.0 && come > 2.0 * half {
            const LONG: f32 = 14.0;
            let line = 2.0 * half - 1.0;
            let at = |x: f32| (bar.left + x, y + 1.8 * self.swell * (x / LONG * std::f32::consts::TAU - self.ripple).sin() * ((come - x) / 10.0).min(1.0));
            let points: Vec<_> = (0..).map(|i| line / 2.0 + i as f32 * 1.5).take_while(|x| *x < come).chain([come]).map(at).collect();
            g.line(&points, full, line);
        } else if come > 0.5 {
            g.fill(rect(bar.left, y - half, come, 2.0 * half), half.min(come / 2.0), full);
        }
        if near {
            let r = if held { 7.5 } else { 6.0 };
            g.fill(rect(bar.left + come - r, y - r, 2.0 * r, 2.0 * r), r, ink(1.0));
        }
    }

    fn music(&self, g: &Gfx) -> Hits {
        let r = self.card(g, Kind::Music);
        let cover = rect(r.left, r.top, 58.0, 58.0);
        let Some(song) = &self.song else {
            g.symbol("\u{E8D6}", rect(r.left, r.top + 18.0, r.right - r.left, 44.0), 32.0, tone(g.light, 0.9));
            g.text(t("Inget spelas"), rect(r.left, r.top + 72.0, r.right - r.left, 22.0), 13.5, 500, Align::Center, white(0.75));
            return vec![];
        };
        match &self.cover {
            Some(bitmap) => g.picture(bitmap, cover, 10.0, 1.0),
            None => {
                g.fill(cover, 10.0, white(0.08));
                g.symbol("\u{E8D6}", cover, 24.0, tone(g.light, 1.0));
            }
        }
        g.text(&song.title, rect(r.left + 68.0, r.top + 8.0, r.right - r.left - 68.0, 22.0), 14.0, 600, Align::Left, white(1.0));
        g.text(&song.artist, rect(r.left + 68.0, r.top + 30.0, r.right - r.left - 68.0, 18.0), 12.0, 400, Align::Left, white(0.75));
        let mut hits = vec![(cover, Action::Player)];
        if let Some((now, length)) = self.place_in_song() {
            let bar = rect(r.left, r.top + 62.0, r.right - r.left, 18.0);
            self.song_bar(g, Kind::Music, &bar, bar.top + 9.0, now / length, &white, tone(g.light, 1.0));
            hits.push((bar, Action::Seek));
        }
        let middle = (r.left + r.right) / 2.0;
        for (i, (symbol, command)) in [("\u{E892}", Command::Previous), (if song.playing { "\u{E769}" } else { "\u{E768}" }, Command::Toggle), ("\u{E893}", Command::Next)].into_iter().enumerate() {
            let b = rect(middle - 18.0 + (i as f32 - 1.0) * 48.0, r.bottom - 36.0, 36.0, 36.0);
            let strong = command == Command::Toggle;
            g.fill(b, 18.0, if strong { tone(g.light, 1.0) } else { white(if self.pointed(Kind::Music, &b) { 0.16 } else { 0.0 }) });
            g.symbol(symbol, b, 14.0, if strong { INK } else { white(0.95) });
            hits.push((b, Action::Media(command)));
        }
        hits
    }

    /// The last minute, the processor as bars and the memory as a line above them.
    fn graph(&self, g: &Gfx) -> Hits {
        let r = self.card(g, Kind::Graph);
        let area = rect(r.left, r.top + 2.0, r.right - r.left, 56.0);
        let step = (area.right - area.left) / LOADS as f32;
        for (i, (cpu, ram)) in self.loads.iter().rev().take(LOADS).enumerate() {
            let x = area.right - (i + 1) as f32 * step;
            let high = (56.0 * cpu / 100.0).max(1.5);
            g.fill(rect(x, area.bottom - high, step - 0.8, high), 0.8, tone(g.light, 0.95 - 0.5 * i as f32 / LOADS as f32));
            g.fill(rect(x, area.bottom - 56.0 * ram / 100.0 - 1.0, step, 2.0), 0.0, white(0.75));
        }
        g.fill(rect(r.left, area.bottom + 1.0, r.right - r.left, 1.0), 0.0, white(0.15));
        g.text(&format!("CPU {:.0}%", self.cpu), rect(r.left, r.bottom - 18.0, 80.0, 18.0), 12.0, 600, Align::Left, tone(g.light, 1.0));
        g.text(&format!("RAM {:.0}%", self.ram), rect(r.right - 80.0, r.bottom - 18.0, 80.0, 18.0), 12.0, 600, Align::Right, white(0.85));
        vec![]
    }

    fn storage(&self, g: &Gfx) -> Hits {
        let r = self.card(g, Kind::Disks);
        self.heading(g, r, t("Lagring"));
        for (i, disk) in self.disks.iter().take(DISKS).enumerate() {
            self.disk_row(g, r, r.top + 24.0 + i as f32 * 36.0, disk);
        }
        vec![]
    }

    /// The letter of a disk, what is free on it, and how full it is.
    pub(crate) fn disk_row(&self, g: &Gfx, r: Rect, y: f32, (letter, used, free): &(char, f32, u64)) {
        let size = *free as f64 / (1u64 << 30) as f64;
        let size = if size >= 1024.0 { format!("{:.1} TB", size / 1024.0) } else { format!("{size:.0} GB") };
        g.text(&format!("{letter}:"), rect(r.left, y, 30.0, 20.0), 13.0, 600, Align::Left, white(0.95));
        g.text(&fill("{} ledigt", &size), rect(r.left + 30.0, y, r.right - r.left - 30.0, 20.0), 12.0, 400, Align::Right, white(0.75));
        g.fill(rect(r.left, y + 22.0, r.right - r.left, 6.0), 3.0, white(0.14));
        let color = if *used > 0.92 { hex(0xff6a5a) } else { tone(g.light, 1.0) };
        g.fill(rect(r.left, y + 22.0, ((r.right - r.left) * used).max(6.0), 6.0), 3.0, color);
    }

    fn world(&self, g: &Gfx) -> Hits {
        let r = self.card(g, Kind::World);
        for (i, (place, time)) in sys::world(self.state.cities).into_iter().enumerate() {
            let y = r.top - 2.0 + i as f32 * 31.0;
            // Only a day that is another than here is worth a word.
            let day = match (time.wDayOfWeek + 7 - self.now.wDayOfWeek) % 7 {
                0 => "",
                1 => t("Imorgon"),
                _ => t("Igår"),
            };
            g.text(place, rect(r.left, y, 110.0, if day.is_empty() { 30.0 } else { 18.0 }), 13.0, 600, Align::Left, white(0.97));
            g.text(day, rect(r.left, y + 15.0, 110.0, 15.0), 10.5, 400, Align::Left, white(0.6));
            g.text(&format!("{:02}:{:02}", time.wHour, time.wMinute), rect(r.right - 60.0, y + 2.0, 60.0, 26.0), 16.0, 600, Align::Right, white(1.0));
        }
        vec![]
    }

    /// A pixel friend of Glimt's own. It acts out what an AI does, and sleeps when nobody works until the pointer wakes it.
    fn buddy(&self, g: &Gfx) -> Hits {
        use std::f32::consts::TAU;
        enum Act { Sleep, Awake, Think, Type, Run, Look, Dance, Dizzy }
        let (wide, high) = BUDDY;
        let small = self.state.perch;
        if !small {
            g.catch(rect(0.0, 0.0, wide, high)); // something to drag it by
        }
        let working = self.working();
        let busy = working.is_some_and(|w| w.1);
        let time = self.dance as f32 * DANCE_STEP as f32 / 1000.0;
        let poke = self.poked.map(|at| at.elapsed().as_secs_f32()).filter(|s| *s < POKE);
        let awake = matches!(self.pointer, Some((Kind::Buddy, ..))) || poke.is_some();
        // The one on the desktop is never thrown.
        let tossed = self.tossed.filter(|_| small);
        let act = match (busy, self.work.doing) {
            _ if tossed.is_some_and(|t| t.dizzy) => Act::Dizzy,
            _ if tossed.is_some() => Act::Awake,
            (false, _) if working.is_some() || awake => Act::Awake,
            (false, _) => Act::Sleep,
            (true, "{} skriver kod") => Act::Type,
            (true, "{} kör kommandon") => Act::Run,
            (true, "{} läser filer" | "{} letar i filer" | "{} söker på nätet") => Act::Look,
            (true, "{} tar hjälp av fler" | "{} använder verktyg") => Act::Dance,
            (true, _) => Act::Think,
        };
        let shade = |alpha: f32| Color { r: 0.03, g: 0.035, b: 0.06, a: alpha };
        // The bubble, with the icon of the program itself when it is installed. Asleep it says nothing until it is woken.
        let dots = &"..."[..(time * 2.5) as usize % 4];
        let say = match working {
            Some((name, true)) => format!("{}{dots}", fill(t(if self.work.doing.is_empty() { crate::ai::THINKING } else { self.work.doing }), name)),
            Some((name, false)) => fill(t("{} är klar"), name),
            None => t("Ingen AI arbetar").to_string(),
        };
        // In the dock there is no room for words, and the island says them.
        if !small && !matches!(act, Act::Sleep) {
            let bubble = rect(14.0, 6.0, wide - 28.0, 40.0);
            g.fill(Rect { top: bubble.top + 3.0, bottom: bubble.bottom + 3.0, ..bubble }, 14.0, shade(0.18));
            g.fill(bubble, 14.0, white(0.94));
            g.tilted(45.0, wide / 2.0, bubble.bottom, || g.fill(rect(wide / 2.0 - 7.0, bubble.bottom - 7.0, 14.0, 14.0), 3.0, white(0.94)));
            let icon = working.and_then(|(name, _)| self.work_icons[(name == "Codex") as usize].get().flatten());
            if let Some(icon) = icon {
                g.picture(icon, rect(bubble.left + 10.0, bubble.top + 10.0, 20.0, 20.0), 4.0, 1.0);
            }
            g.text(&say, Rect { left: bubble.left + if icon.is_some() { 26.0 } else { 0.0 }, ..bubble }, 13.0, 600, Align::Center, shade(0.92));
        }
        let (sprite, colour): (&[&str], Color) = match working {
            Some(("Codex", _)) => (&CLOUD, Color { r: 0.56, g: 0.58, b: 0.98, a: 1.0 }),
            Some(_) => (&CRAB, Color { r: 215.0 / 255.0, g: 119.0 / 255.0, b: 87.0 / 255.0, a: 1.0 }),
            None => (&CRAB, Color { r: 0.62, g: 0.60, b: 0.72, a: 1.0 }),
        };
        // How each act moves: along the floor, up, the legs, the claws, the eyes and the lean.
        let wave = |speed: f32| (time * TAU * speed).sin();
        let hop = poke.map_or(0.0, |s| (s / POKE * std::f32::consts::PI).sin() * 34.0);
        let (walk, bounce, legs, claws, glance, lean) = match act {
            Act::Sleep => (0.0, 0.0, false, None, 0.0, 0.0),
            Act::Awake => (0.0, if tossed.is_some() { 0.0 } else { hop }, false, Some(wave(1.5) > 0.0), 0.0, 0.0),
            Act::Dizzy => (0.0, 0.0, wave(2.4) > 0.0, None, 0.0, 0.0),
            Act::Think => (wave(0.12) * 46.0, 0.0, wave(1.0) > 0.0, None, 0.0, 0.0),
            Act::Type => (0.0, wave(5.0).abs() * 2.0, false, Some(wave(4.0) > 0.0), 0.25, 0.0),
            Act::Run => (wave(0.2) * 30.0, wave(1.2).abs() * 18.0, wave(2.4) > 0.0, None, 0.0, 0.0),
            Act::Look => (wave(0.08) * 24.0, 0.0, false, None, wave(0.5), 0.0),
            Act::Dance => (0.0, wave(1.1).abs() * 16.0, wave(2.2) > 0.0, Some(wave(1.1) > 0.0), 0.0, wave(0.55) * 9.0),
        };
        let (columns, rows) = (sprite[0].len() as f32, sprite.len() as f32);
        let zoom = g.zoom();
        let pixel = self.cell(columns, rows, zoom);
        // In the dock it stays inside its own place, and in one that stands a step to the side would be off the glass.
        let walk = if !small {
            walk
        } else if self.stands() {
            0.0
        } else {
            let room = ((STEP / PERCH - columns * pixel) / 2.0).max(0.0);
            walk.clamp(-room, (room - 2.0 / PERCH).max(0.0)) // the glass may end round
        };
        let snap = |v: f32| if small { (v * PERCH * zoom).round() / (PERCH * zoom) } else { v };
        let (left, floor) = (snap((wide - columns * pixel) / 2.0 + walk), high - 16.0);
        let top = snap(floor - rows * pixel - bounce - STAGE) + STAGE;
        let middle = left + columns * pixel / 2.0;
        // Cells that meet on whole pixels need no overlap, which would only blur their edges.
        let lap = if small { 0.0 } else { 0.5 };
        let figure = || {
        if tossed.is_none_or(|t| t.dizzy) {
            g.fill(rect(middle - 60.0 + bounce, floor - 2.0, 120.0 - 2.0 * bounce, 10.0), 5.0, shade(0.25)); // the shadow shrinks in the air
        }
        let darker = Color { r: colour.r * 0.78, g: colour.g * 0.78, b: colour.b * 0.78, a: 1.0 };
        let asleep = matches!(act, Act::Sleep | Act::Dizzy);
        // Leaning, the small cells would not meet the pixels and only blur. Turned all the way round about its middle they do meet them.
        let (turn, pivot) = if tossed.is_some_and(|t| t.over || t.dizzy) { (180.0, top + rows * pixel / 2.0) } else { (if small { 0.0 } else { lean }, floor) };
        g.tilted(turn, middle, pivot, || {
            for (y, line) in sprite.iter().enumerate() {
                let foot = y + 2 >= sprite.len();
                for (x, cell) in line.chars().enumerate() {
                    // Every other leg is lifted, and the claws take turns going up.
                    let lift = if foot && legs && x % 4 == 0 { -pixel / 2.0 } else { 0.0 };
                    let claw = if y == 2 && (x == 0 || x + 1 == line.len()) && claws == Some(x == 0) { -pixel } else { 0.0 };
                    let at = rect(left + x as f32 * pixel, top + y as f32 * pixel + snap(lift) + claw, pixel + lap, pixel + lap);
                    match cell {
                        '#' => g.fill(at, 0.0, if foot { darker } else { colour }),
                        'e' if asleep => {
                            g.fill(at, 0.0, colour);
                            // In the dock at least one whole pixel of the screen, or the shut eyes are a grey smudge.
                            let (from, high) = if small { (snap(pixel * 0.55), snap(pixel * 0.2).max(1.0 / (PERCH * zoom))) } else { (pixel * 0.55, pixel * 0.2) };
                            g.fill(Rect { top: at.top + from, bottom: at.top + from + high, ..at }, 0.0, shade(0.9));
                        }
                        'e' => {
                            g.fill(at, 0.0, colour);
                            let dx = snap(glance * pixel * 0.3);
                            g.fill(Rect { left: at.left + dx, right: at.right + dx, ..at }, 0.0, shade(0.95));
                        }
                        'm' => g.fill(at, 0.0, if busy && wave(1.2) > 0.0 { colour } else { shade(0.85) }), // the cursor blinks
                        'k' => g.fill(at, 0.0, shade(0.85)),
                        _ => {}
                    }
                }
            }
        });
        match act {
            // Stars go round over its head.
            Act::Dizzy => {
                for i in 0..3 {
                    let round = time * TAU * 0.8 + i as f32 * TAU / 3.0;
                    g.fill(rect(snap(middle + round.cos() * 35.0 - pixel / 2.0), snap(top - 20.0 + round.sin() * 5.0 - STAGE) + STAGE, pixel, pixel), 0.0, Color { r: 1.0, g: 0.85, b: 0.3, a: 1.0 });
                }
            }
            // Small, the letters and notes are only specks. One z is drawn large enough to read, see below.
            _ if small => {}
            Act::Sleep => {
                for (i, size) in [11.0_f32, 14.0, 17.0].iter().enumerate() {
                    let rise = (time * 0.3 + i as f32 / 3.0).fract();
                    g.text("z", rect(middle + 64.0 + i as f32 * 12.0, top - 6.0 - i as f32 * 16.0, 24.0, 24.0), *size, 700, Align::Center, white(0.85 - 0.2 * rise));
                }
            }
            Act::Dance => {
                // Notes that float up.
                for i in 0..2 {
                    let rise = (time * 1.1 + i as f32 * 0.5).fract();
                    let note = rect(if i == 0 { middle - 110.0 } else { middle + 86.0 }, top + 20.0 - rise * 60.0, 24.0, 24.0);
                    g.text(if i == 0 { "\u{266A}" } else { "\u{266B}" }, note, 18.0, 600, Align::Center, white(0.9 * (1.0 - rise)));
                }
            }
            _ => {}
        }
        };
        if !small {
            figure();
            return vec![];
        }
        g.smaller(0.0, -STAGE * PERCH, PERCH, figure);
        // Only the figure as it stands takes the pointer. The rest of its window lets clicks through to the dock.
        let across = columns * pixel * PERCH;
        let (x, y) = (left * PERCH, (top - STAGE) * PERCH);
        g.catch(rect(x, y, across, (floor - bounce - top) * PERCH));
        // The z goes when the pointer wakes it, so its place takes the pointer awake too, or it would fall asleep under it again and again.
        // It lies on the inner side, for the glass may end round on the other.
        let z = rect(x - 4.0, y - 7.5, 12.0, 12.0);
        g.catch(z);
        if matches!(act, Act::Sleep) {
            g.text("z", z, 11.0, 700, Align::Center, self.look().ink(0.85));
        }
        vec![]
    }

    /// How long each program has been in front today.
    fn screen_time(&self, g: &Gfx) -> Hits {
        let r = self.card(g, Kind::Screen);
        let (day, _) = self.day_and_minute();
        let totals = self.state.trail.totals(day);
        let all: usize = totals.iter().map(|t| t.1).sum();
        let time = |minutes: usize| if minutes >= 60 { format!("{} h {} min", minutes / 60, minutes % 60) } else { format!("{minutes} min") };
        self.heading(g, r, t("Skärmtid"));
        g.text(&time(all), rect(r.left, r.top, r.right - r.left, 18.0), 13.0, 700, Align::Right, tone(g.light, 1.0));
        if totals.is_empty() {
            let text = if self.state.paused { t("Pausat") } else { t("Inget än idag") };
            g.text(text, rect(r.left, r.top + 30.0, r.right - r.left, 40.0), 12.0, 400, Align::Center, white(0.6));
        }
        let most = totals.first().map_or(1, |t| t.1) as f32;
        for (i, (app, minutes)) in totals.iter().take(4).enumerate() {
            let y = r.top + 26.0 + i as f32 * 31.0;
            let path = &self.state.trail.apps[*app];
            let (name, color) = self.looks.get(path).map_or((file_name(path), white(0.7)), |l| (l.0.as_str(), l.1));
            if let Some(Some(icon)) = self.small_icons.get(path) {
                g.picture(icon, rect(r.left, y, 16.0, 16.0), 3.0, 1.0);
            }
            g.text(name, rect(r.left + 22.0, y, r.right - r.left - 102.0, 16.0), 12.0, 500, Align::Left, white(0.95));
            g.text(&time(*minutes), rect(r.right - 80.0, y, 80.0, 16.0), 11.5, 400, Align::Right, white(0.7));
            g.fill(rect(r.left, y + 20.0, r.right - r.left, 5.0), 2.5, white(0.1));
            g.fill(rect(r.left, y + 20.0, ((r.right - r.left) * *minutes as f32 / most).max(5.0), 5.0), 2.5, color);
        }
        vec![]
    }

    /// The programs that take the most of the computer right now, with a way to close them.
    fn hogs(&self, g: &Gfx) -> Hits {
        let r = self.card(g, Kind::Hogs);
        self.heading(g, r, t("Toppappar"));
        for (name, right, wide) in [("CPU", 92.0, 52.0), ("RAM", 26.0, 66.0)] {
            g.text(name, rect(r.right - right - wide, r.top, wide, 18.0), 11.0, 600, Align::Right, white(0.55));
        }
        let mut hits = vec![];
        if self.hogs.is_empty() {
            g.text(t("Mäter…"), rect(r.left, r.top + 30.0, r.right - r.left, 40.0), 12.0, 400, Align::Center, white(0.6));
        }
        for (i, hog) in self.hogs.iter().take(5).enumerate() {
            let line = rect(r.left - 6.0, r.top + 22.0 + i as f32 * 28.0, r.right - r.left + 12.0, 26.0);
            if self.pointed(Kind::Hogs, &line) {
                g.fill(line, 8.0, white(0.08));
            }
            match self.small_icons.get(&hog.path) {
                Some(Some(icon)) => g.picture(icon, rect(line.left + 4.0, line.top + 4.0, 18.0, 18.0), 4.0, 1.0),
                _ => g.symbol("\u{E7C3}", rect(line.left + 4.0, line.top + 4.0, 18.0, 18.0), 12.0, white(0.6)),
            }
            let heat = (hog.cpu / 50.0).min(1.0);
            let hot = Color { r: 1.0, g: 0.95 - 0.5 * heat, b: 0.9 - 0.6 * heat, a: 1.0 };
            g.text(&hog.name, rect(line.left + 30.0, line.top, line.right - line.left - 166.0, 26.0), 12.0, 500, Align::Left, white(0.95));
            let ram = hog.ram as f32 / (1u64 << 20) as f32;
            let ram = if ram >= 1024.0 { format!("{:.1} GB", ram / 1024.0) } else { format!("{ram:.0} MB") };
            g.text(&format!("{:.0}%", hog.cpu), rect(line.right - 150.0, line.top, 52.0, 26.0), 11.5, 600, Align::Right, hot);
            g.text(&ram, rect(line.right - 98.0, line.top, 66.0, 26.0), 11.5, 500, Align::Right, white(0.8));
            if hog.windowed {
                let close = rect(line.right - 28.0, line.top + 2.0, 22.0, 22.0);
                if self.pointed(Kind::Hogs, &close) {
                    g.fill(close, 11.0, Color { r: 0.9, g: 0.3, b: 0.3, a: 0.8 });
                }
                g.symbol("\u{E711}", close, 10.0, white(if self.pointed(Kind::Hogs, &close) { 1.0 } else { 0.4 }));
                hits.push((close, Action::EndHog(i)));
            }
        }
        hits
    }

    /// Bars that dance to what the computer plays.
    fn wave(&self, g: &Gfx) -> Hits {
        let r = self.card(g, Kind::Wave);
        let title = self.song.as_ref().map_or("", |s| &s.title);
        self.heading(g, r, title);
        let top = if title.is_empty() { r.top } else { r.top + 24.0 };
        let area = rect(r.left, top, r.right - r.left, r.bottom - top);
        let (step, middle) = ((area.right - area.left) / WAVE as f32, (area.top + area.bottom) / 2.0);
        for i in 0..WAVE {
            // The newest in the middle, older outwards on both sides.
            let back = (i as i32 - WAVE as i32 / 2).unsigned_abs() as usize * 2;
            let level = self.wave.iter().rev().nth(back).copied().unwrap_or(0.0).sqrt();
            let high = (level * (area.bottom - area.top)).max(3.0);
            let fade = 1.0 - back as f32 / WAVE as f32 * 0.7;
            g.fill(rect(area.left + i as f32 * step + 1.0, middle - high / 2.0, step - 2.0, high), (step - 2.0) / 2.0, tone(g.light, fade));
        }
        vec![]
    }

    /// The days until a day that the user has chosen.
    fn countdown(&self, g: &Gfx) -> Hits {
        let (r, n) = (self.card(g, Kind::Countdown), &self.now);
        let (month, day) = self.state.countdown;
        let left = days_until(n.wYear.max(2000), n.wMonth.clamp(1, 12), n.wDay.max(1), month, day);
        self.heading(g, r, &format!("{} {day} {}", t("Till"), capitalised(MONTHS[month as usize - 1]).to_lowercase()));
        let wide = r.right - r.left;
        g.text(&left.to_string(), rect(r.left, r.top + 16.0, wide, 66.0), 56.0, 700, Align::Center, white(0.98));
        g.text(if left == 0 { t("Idag!") } else { t("dagar kvar") }, rect(r.left, r.top + 80.0, wide, 18.0), 12.5, 600, Align::Center, tone(g.light, 1.0));
        vec![]
    }

    /// The moon as it is tonight, lit row by row.
    fn moon(&self, g: &Gfx) -> Hits {
        const NAMES: [&str; 8] = ["Nymåne", "Tilltagande skära", "Första kvarteret", "Tilltagande måne", "Fullmåne", "Avtagande måne", "Sista kvarteret", "Avtagande skära"];
        let (r, n) = (self.card(g, Kind::Moon), &self.now);
        let phase = moon_phase(n.wYear.max(2000), n.wMonth.clamp(1, 12), n.wDay.max(1), n.wHour as f32 + n.wMinute as f32 / 60.0);
        let (x, y, radius) = ((r.left + r.right) / 2.0, r.top + 50.0, 48.0);
        let light = Color { r: 0.96, g: 0.94, b: 0.86, a: 1.0 };
        g.fill(rect(x - radius - 6.0, y - radius - 6.0, 2.0 * radius + 12.0, 2.0 * radius + 12.0), radius + 6.0, Color { a: 0.10 * (1.0 - (phase * 2.0 - 1.0).abs()), ..light });
        let turn = (phase * std::f32::consts::TAU).cos();
        g.fill(rect(x - radius, y - radius, 2.0 * radius, 2.0 * radius), radius, white(0.09));
        // Down along the rim of the moon, and up along the edge of the shadow.
        const STEPS: usize = 48;
        let side = if phase < 0.5 { 1.0 } else { -1.0 };
        let arc = |i: usize, wide: f32| { let (sin, cos) = (i as f32 * std::f32::consts::PI / STEPS as f32).sin_cos(); (x + side * wide * radius * sin, y - radius * cos) };
        let lit: Vec<(f32, f32)> = (0..=STEPS).map(|i| arc(i, 1.0)).chain((1..STEPS).rev().map(|i| arc(i, turn))).collect();
        g.shape(&lit, light, light, false);
        g.text(t(NAMES[(phase * 8.0 + 0.5) as usize % 8]), rect(r.left, r.bottom - 18.0, r.right - r.left, 18.0), 13.0, 600, Align::Center, white(0.95));
        vec![]
    }

    /// A dot for every day of the year.
    fn year(&self, g: &Gfx) -> Hits {
        const ACROSS: u16 = 21;
        let (r, n) = (self.card(g, Kind::Year), &self.now);
        let today = (1..n.wMonth).map(|m| days_in_month(n.wYear, m)).sum::<u16>() + n.wDay;
        let all: u16 = (1..=12).map(|m| days_in_month(n.wYear, m)).sum();
        self.heading(g, r, &n.wYear.to_string());
        g.text(&format!("{}%", today as u32 * 100 / all as u32), rect(r.left, r.top, r.right - r.left, 18.0), 12.0, 600, Align::Right, tone(g.light, 1.0));
        let step = (r.right - r.left) / ACROSS as f32;
        for day in 1..=all {
            let (x, y) = (r.left + ((day - 1) % ACROSS) as f32 * step, r.top + 24.0 + ((day - 1) / ACROSS) as f32 * 7.4);
            let (size, color) = if day == today { (6.4, white(1.0)) } else { (4.6, if day < today { tone(g.light, 0.95) } else { white(0.17) }) };
            g.fill(rect(x + (step - size) / 2.0, y + (7.4 - size) / 2.0, size, size), size / 2.0, color);
        }
        vec![]
    }

    fn often(&self, g: &Gfx) -> Hits {
        let r = self.card(g, Kind::Often);
        if self.often.is_empty() {
            g.text(t("Fylls på när du använder datorn"), rect(r.left, r.top + 20.0, r.right - r.left, 44.0), 12.5, 400, Align::Page, white(0.7));
        }
        let step = (r.right - r.left) / 4.0;
        self.often.iter().take(OFTEN).enumerate().map(|(i, program)| {
            let place = rect(r.left + (i % 4) as f32 * step, r.top + (i / 4) as f32 * 45.0, step, 45.0);
            let pointed = self.pointed(Kind::Often, &place);
            if pointed {
                g.fill(place, 10.0, white(0.14));
            }
            let half = if pointed { 17.0 } else { 15.0 }; // it grows under the pointer
            let icon = rect((place.left + place.right) / 2.0 - half, place.top + 22.5 - half, 2.0 * half, 2.0 * half);
            match &program.icon {
                Some(picture) => g.picture(picture, icon, 0.0, 1.0),
                None => g.symbol(program.symbol, icon, 18.0, white(0.9)),
            }
            (place, Action::Often(i))
        }).collect()
    }

    /// The files of one kind from the desktop, as icons with their names. What does not fit is in the desktop folder.
    fn desktop_box(&self, g: &Gfx, b: usize) -> Hits {
        let kind = Kind::Box(b);
        let (width, height) = self.size(kind);
        self.widget_sheet(g, kind, rect(SIDE, TOP, width - 2.0 * SIDE, height - TOP - SIDE));
        let r = rect(SIDE + 12.0, TOP + 10.0, width - 2.0 * SIDE - 24.0, height - TOP - SIDE - 16.0);
        let files = &self.boxes[b];
        let name = t(kind.name());
        self.heading(g, rect(r.left + 4.0, r.top, r.right - r.left - 40.0, 18.0), name.split_once(": ").map_or(name, |n| n.1));
        if files.is_empty() {
            if self.desktop_read {
                g.text(t("Inget här på skrivbordet"), rect(r.left, r.top + 34.0, r.right - r.left, BOX_ROW - 10.0), 12.5, 400, Align::Center, white(0.6));
            }
            return vec![];
        }
        let step = (r.right - r.left) / BOX_COLUMNS as f32;
        let full = files.len() > BOXED;
        let mut hits: Hits = files.iter().take(if full { BOXED - 1 } else { BOXED }).enumerate().map(|(i, file)| {
            let place = rect(r.left + (i % BOX_COLUMNS) as f32 * step, r.top + 24.0 + (i / BOX_COLUMNS) as f32 * BOX_ROW, step, BOX_ROW);
            let pointed = self.pointed(kind, &place);
            if pointed {
                g.fill(place, 10.0, white(0.14));
            }
            let half = if pointed { 18.0 } else { 16.0 };
            let icon = rect((place.left + place.right) / 2.0 - half, place.top + 22.0 - half, 2.0 * half, 2.0 * half);
            match &file.icon {
                Some(picture) => g.picture(picture, icon, if b == 3 { 4.0 } else { 0.0 }, 1.0),
                None => g.symbol(file.symbol, icon, 20.0, white(0.9)),
            }
            g.text(&file.name, rect(place.left + 3.0, place.top + 42.0, step - 6.0, 16.0), 11.0, 500, Align::Center, white(0.92));
            (place, Action::Boxed(b, i))
        }).collect();
        if full {
            let i = BOXED - 1;
            let place = rect(r.left + (i % BOX_COLUMNS) as f32 * step, r.top + 24.0 + (i / BOX_COLUMNS) as f32 * BOX_ROW, step, BOX_ROW);
            g.fill(place, 10.0, white(if self.pointed(kind, &place) { 0.16 } else { 0.07 }));
            g.text(&format!("+{}", files.len() - i), rect(place.left, place.top + 8.0, step, 26.0), 17.0, 600, Align::Center, white(0.95));
            g.text(t("Visa alla"), rect(place.left + 3.0, place.top + 42.0, step - 6.0, 16.0), 11.0, 500, Align::Center, white(0.75));
            hits.push((place, Action::DesktopFolder));
        }
        hits
    }

    /// One of the user's pictures, changed every hour.
    fn frame(&self, g: &Gfx) -> Hits {
        let r = rect(SIDE, TOP, FRAME.0, FRAME.1);
        match &self.photo {
            Some(photo) => g.plain(g.theme.get(), 1.0, || g.picture(photo, r, self.round(), 1.0)),
            None => {
                self.sheet(g, r, 1.0);
                g.symbol("\u{E91B}", rect(r.left, r.top + 36.0, FRAME.0, 44.0), 30.0, tone(g.light, 1.0));
                g.text(t("Lägg till egna bilder under Bakgrund, så visas de här"), rect(r.left + 30.0, r.top + 92.0, FRAME.0 - 60.0, 50.0), 12.5, 400, Align::Page, white(0.8));
            }
        }
        g.plain(None, 1.0, || g.outline(rect(r.left + 1.0, r.top + 1.0, FRAME.0 - 2.0, FRAME.1 - 2.0), (self.round() - 1.0).max(0.0), white(0.35), 2.0));
        vec![]
    }

    fn trail(&self, g: &Gfx) -> Hits {
        let r = self.card(g, Kind::Trail);
        self.heading(g, r, t("Ljusspåret"));
        let bars = self.bars();
        let chosen = self.trail_bar.filter(|&b| bars[b].app.is_some());
        let (from, to) = chosen.map_or((0, BARS - 1), |b| stretch(&bars, b));
        let info = match chosen.and_then(|b| bars[b].app) {
            Some(app) => {
                let (_, minute) = self.day_and_minute();
                let start = |bar: usize| (minute / BAR_MINUTES + bar + 1 - BARS) * BAR_MINUTES;
                let clock = |m: usize| format!("{:02}:{:02}", m / 60, m % 60);
                let path = &self.state.trail.apps[app];
                format!("{}–{}   {}", clock(start(from)), clock((start(to) + BAR_MINUTES).min(minute)), self.looks.get(path).map_or(file_name(path), |l| &l.0))
            }
            None if self.state.paused => t("Pausat").into(),
            None if self.pointer.is_some_and(|p| p.0 == Kind::Trail) => t("Klicka på ljuset för att hoppa tillbaka").into(),
            None => String::new(),
        };
        g.text(&info, rect(r.left + 100.0, r.top, r.right - r.left - 100.0, 18.0), 12.0, 400, Align::Right, white(0.85));

        let area = rect(r.left, r.top + 28.0, BARS as f32 * BAR, 52.0);
        let middle = area.top + 26.0;
        for (i, bar) in bars.iter().enumerate() {
            let x = area.left + i as f32 * BAR;
            let Some(app) = bar.app else {
                g.fill(rect(x, middle - 1.5, BAR - 1.0, 3.0), 1.5, white(0.18));
                continue;
            };
            let height = 12.0 + 40.0 * bar.active as f32 / BAR_MINUTES as f32;
            let mut color = self.looks.get(&self.state.trail.apps[app]).map_or(white(0.7), |l| l.1);
            if !(from..=to).contains(&i) {
                color.a *= 0.3;
            }
            g.fill(rect(x, middle - height / 2.0, BAR - 1.0, height), 1.5, color);
        }
        vec![(area, Action::Trail)]
    }
}

/// A colour as it is written on the web.
/// A cool grey behind the small docks, light enough for the dark ones and dark enough for white words, whatever wallpaper there is.
fn style_back(g: &Gfx, r: Rect) {
    g.sheen(r, 7.0, hex(0x7d8797), hex(0x566072), false);
}

/// A small screen with its dock: 0 floats and the others reach from edge to edge, see `State::wide`.
/// `window` is 0 for an empty desktop, or an app and what the dock does then: 1 it stays, 2 it gives way and 3 it is hidden until the pointer comes.
pub(crate) fn screen_picture(g: &Gfx, r: Rect, dock: usize, window: usize) {
    let (wide, light) = (r.right - r.left, tone(g.light, 1.0));
    g.sheen(r, 6.0, hex(0x2b3a5c), hex(0x8fa4c8), false);
    let bar = if dock == 0 { rect(r.left + wide * 0.26, r.bottom - 14.0, wide * 0.48, 11.0) } else { rect(r.left, r.bottom - 12.0, wide, 12.0) };
    if window > 0 {
        // Its three buttons are at the top right whatever the dock does.
        let app = Rect { bottom: if window == 1 { bar.top - if dock == 0 { 3.0 } else { 0.0 } } else { r.bottom }, ..r };
        g.fill(app, if window == 1 { 3.0 } else { 6.0 }, Color { r: 0.62, g: 0.67, b: 0.76, a: 1.0 });
        g.fill(rect(app.left, app.top, wide, 9.0), 3.0, Color { r: 0.86, g: 0.89, b: 0.94, a: 1.0 });
        (0..3).for_each(|i| g.fill(rect(app.right - 9.0 - i as f32 * 8.0, app.top + 2.5, 4.0, 4.0), 2.0, if i == 0 { hex(0xe0523f) } else { hex(0x6a7486) }));
        (0..3).for_each(|i| g.fill(rect(app.left + 10.0, app.top + 18.0 + i as f32 * 8.0, wide * [0.5, 0.62, 0.36][i], 3.0), 1.5, white(0.45)));
    }
    if window >= 2 {
        // Where it went, and the pointer that brings it back.
        g.outline(Rect { top: bar.top + 0.5, bottom: bar.bottom - 0.5, ..bar }, if dock == 0 { 4.0 } else { 0.0 }, Color { r: 0.1, g: 0.13, b: 0.2, a: if window == 2 { 0.55 } else { 0.25 } }, 1.0);
        let x = (r.left + r.right) / 2.0;
        g.symbol(if window == 2 { "\u{E70D}" } else { "\u{E8B0}" }, rect(x - 10.0, bar.top - if window == 2 { 12.0 } else { 6.0 }, 20.0, 18.0), if window == 2 { 10.0 } else { 14.0 }, Color { r: 0.07, g: 0.09, b: 0.14, a: 0.95 });
        return;
    }
    g.fill(bar, if dock == 0 { 4.0 } else { 0.0 }, Color { r: 0.05, g: 0.06, b: 0.09, a: 0.96 });
    let middle = (bar.top + bar.bottom) / 2.0;
    let dots = |from: f32, count: usize, size: f32, color: Color| (0..count).for_each(|i| g.fill(rect(from + i as f32 * (size + 3.0), middle - size / 2.0, size, size), 1.5, if i == 0 { light } else { color }));
    let from = match dock {
        0 => bar.left + 5.0,
        1 => r.left + 5.0,
        _ => r.left + wide * 0.34,
    };
    let small = wide < 130.0;
    dots(from, if small { 4 } else { 6 }, if small { 5.0 } else { 6.0 }, white(0.75));
    (0..3).for_each(|i| g.fill(rect(bar.right - 8.0 - i as f32 * 6.0, middle - 1.5, 3.0, 3.0), 1.5, white(0.75)));
}

pub(crate) fn hex(color: u32) -> Color {
    let part = |shift: u32| (color >> shift & 255) as f32 / 255.0;
    Color { r: part(16), g: part(8), b: part(0), a: 1.0 }
}

/// The volume at a point on a slider.
pub fn level_at(slider: &Rect, x: f32) -> f32 {
    ((x - slider.left) / (slider.right - slider.left)).clamp(0.0, 1.0)
}

/// The bar under a point in the trail's clickable area.
pub fn bar_at(area: &Rect, x: f32) -> usize {
    (((x - area.left) / BAR).max(0.0) as usize).min(BARS - 1)
}

/// For example "Onsdag 16 december".
pub fn long_date(now: &SYSTEMTIME) -> String {
    format!("{} {} {}", capitalised(WEEKDAYS[now.wDayOfWeek as usize % 7]), now.wDay, lang::inside(MONTHS[(now.wMonth as usize).clamp(1, 12) - 1]))
}

fn capitalised(text: &str) -> String {
    let mut letters = t(text).chars();
    letters.next().into_iter().chain(letters.flat_map(char::to_lowercase)).collect()
}

/// Average icon colour where vivid pixels count most, lifted so it stays visible on dark glass.
fn main_color(pixels: &[u8]) -> Color {
    let (mut total, mut weights) = ([0f32; 3], 0.001f32);
    for p in pixels.chunks(4) {
        let (low, high) = (p[..3].iter().min().unwrap(), p[..3].iter().max().unwrap());
        let vivid = (high - low) as f32;
        let weight = (vivid * vivid + 1.0) * p[3] as f32;
        (0..3).for_each(|i| total[i] += p[2 - i] as f32 / 255.0 * weight);
        weights += weight;
    }
    let mean = total.map(|t| t / weights);
    let lift = (0.78 / mean.iter().cloned().fold(0.01, f32::max)).max(1.0);
    tone(mean.map(|c| (c * lift).min(1.0)), 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    /// Draws every part on the real wallpaper: glimt-preview.png now, glimt-ljus.png at three times of day.
    #[test]
    fn pictures() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        let mut app = App::new(State::new(), SYSTEMTIME { wYear: 2026, wMonth: 12, wDay: 16, wDayOfWeek: 3, wHour: 16, wMinute: 42, ..Default::default() });
        // Avoid duplicate launch aliases and variable pin counts from the user's taskbar.
        app.state.pins = Some([r"C:\Windows\explorer.exe",r"C:\Windows\System32\notepad.exe",r"C:\Windows\System32\cmd.exe",r"C:\Windows\System32\mmc.exe"].map(String::from).into());
        app.load_pins(&g, 1.0);
        assert!(app.items.iter().all(|i| i.icon.is_some()), "every pinned program has an icon");
        let pinned = app.items.len();
        let open = |n: isize, path: &str| (HWND(n as _), path.to_string());
        let windows = [open(1, r"C:\Windows\explorer.exe"), open(2, r"C:\Windows\regedit.exe"), open(3, r"C:\Windows\REGEDIT.exe")];
        assert!(app.set_windows(&g, 1.0, &windows, HWND(2 as _)));
        assert!(!app.set_windows(&g, 1.0, &windows, HWND(2 as _)), "nothing new, nothing to redraw");
        assert_eq!(app.items.last().unwrap().windows.len(), 2, "two windows of one program share a place");
        // A program that is put away leaves no gap, and the others keep their own places in the list.
        let (wide, gone) = (app.dock_width(), app.items[0].program.clone());
        app.state.away.insert(gone.clone());
        assert!(app.dock_width() == wide - STEP && app.shown_items()[0] == 1);
        app.state.away.remove(&gone);
        // One leaves in a puff, and the row closes without a jump. Another one comes back before it has gone.
        let draw = |app: &App, file: &str| {
            let ((w, h), mut hits) = (app.size(Kind::Dock), vec![]);
            let paint = |g: &Gfx| {
                g.fill(rect(0.0, 0.0, w, h), 0.0, tone([0.3, 0.4, 0.5], 1.0));
                hits = app.paint(g, Kind::Dock);
            };
            g.canvas((2.0 * w) as i32, (2.0 * h) as i32, 2.0, paint, |_, pixels| save_png(&g.images, file, (2.0 * w) as u32, (2.0 * h) as u32, pixels)).unwrap();
            hits
        };
        assert!(!app.follow_row(true) && !app.row_moves(), "nothing has come the first time");
        app.state.away.insert(gone.clone());
        assert!(app.follow_row(true) && !app.follow_row(true) && app.dock_width() == wide, "it keeps its place at first");
        let mut last = wide;
        for step in 0..200 {
            if !app.move_row(0.016) {
                break;
            }
            assert!(step < 100 && app.dock_width() <= last + 0.01 && last - app.dock_width() < 9.0, "smoothly: {last} to {}", app.dock_width());
            last = app.dock_width();
            if [4, 10, 16].contains(&step) {
                let hits = draw(&app, &format!("glimt-docka-puff-{step}.png"));
                assert!(hits.iter().all(|h| h.1 != Action::Item(0)), "nothing to click");
            }
        }
        assert!(app.dock_width() == wide - STEP && !app.row_moves());
        app.state.away.remove(&gone);
        assert!(app.follow_row(true) && app.dock_width() == wide - STEP, "it starts without a place");
        (0..5).for_each(|_| _ = app.move_row(0.016));
        draw(&app, "glimt-docka-in.png");
        let halfway = app.dock_width();
        app.state.away.insert(gone.clone());
        assert!(app.follow_row(true) && app.dock_width() == halfway && halfway > wide - STEP && app.rooms.is_empty());
        app.state.away.remove(&gone);
        assert!(app.follow_row(true) && app.dock_width() == halfway && app.ghosts.is_empty(), "back from where it was");
        assert!(!app.follow_row(false) && app.dock_width() == wide && !app.row_moves(), "at once without animations");
        app.status = Status { volume: Some(60), online: true, battery: None, saver: false };
        (app.cpu, app.ram, app.note) = (23.0, 64.0, "Ring tandläkaren\nKöp kaffe".into());
        let song = Song { title: "En ganska lång låttitel".into(), artist: "Artisten".into(), playing: true, cover: vec![1, 2, 3], source: "Chrome".into(), time: Some(crate::media::Time { at: 63.0, seen: Instant::now(), length: 201.0 }) };
        app.set_song(&g, Some(song));
        assert!(app.cover.is_none(), "a damaged cover is ignored");

        // A made-up day, only for the picture.
        let programs = [r"C:\Windows\explorer.exe", r"C:\Windows\regedit.exe", r"C:\Windows\System32\cmd.exe", r"C:\Windows\System32\mmc.exe"];
        for m in (300..=1002).filter(|m| m / 47 % 5 != 3 && (m * 7 + m / 9) % 5 >= m / 30 % 3) {
            app.state.trail.record(20261216, m, programs[m / 55 % 4]);
        }
        app.look_up_programs();
        let program = |name: &str, file: &str| Program { name: name.into(), target: file.into(), icon: sys::icon(file, BIG as i32).ok(), folder: None, tool: false };
        let programs = [program("Paint", r"C:\Windows\System32\mspaint.exe"), program("Registereditorn", r"C:\Windows\regedit.exe"), program("Kontrollpanelen", r"C:\Windows\System32\control.exe")];
        app.search.query = "p".into();
        app.find(&g, &programs);
        assert_eq!(app.search.results.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Paint", "Kontrollpanelen", "Search files: p", "Search the web: p"]);
        let mut first = |words: &str| {
            app.search.query = words.into();
            app.find(&g, &programs);
            (app.search.results[0].name.clone(), app.search.results[0].target.clone())
        };
        for words in ["settings", "Settings", "windows settings", "windows set", "inställningar", "sett"] {
            assert_eq!(first(words).1, WINDOWS_SETTINGS, "{words}");
        }
        assert_eq!((first("bluetooth").1, first("display settings").1, first("wifi").1), ("ms-settings:bluetooth".into(), "ms-settings:display".into(), "ms-settings:network".into()));
        assert_eq!(first("12*8"), ("96 · Click to copy".into(), "copy:96".into()));
        assert!(!first("registered").1.starts_with(WINDOWS_SETTINGS));
        // Misspelt: programs, the settings and the pages in them.
        assert_eq!((first("piant").0, first("regsiter").0, first("kontrolpanel").0), ("Paint".into(), "Registereditorn".into(), "Kontrollpanelen".into()));
        assert_eq!((first("setings").1, first("bluetoth").1), (WINDOWS_SETTINGS.into(), "ms-settings:bluetooth".into()));

        let path = sys::wallpaper_path();
        let wall = g.picture_from_file(&path, 1600, 900).and_then(|p| g.bitmap(&p)).ok();
        g.load_wallpaper(&path);
        let parts = [
            (Kind::Computer, 1352.0, 0.0, 0.0), (Kind::Month, 1352.0, 210.0, 0.0), (Kind::Focus, 1352.0, 430.0, 0.0), (Kind::Note, 1352.0, 635.0, 0.0),
            (Kind::Trail, 90.0, 700.0, 0.0), (Kind::Search, 472.0, 570.0, 0.0), (Kind::Dock, 560.0, 816.0, 0.0), (Kind::Island, 550.0, 0.0, 0.0), (Kind::Island, 550.0, 60.0, 1.0),
        ];
        for (file, hour) in [("glimt-preview.png", 16.7), ("glimt-07.png", 7.5), ("glimt-12.png", 12.0), ("glimt-23.png", 23.0)] {
            g.set_hour(hour);
            g.origin = (0.0, 0.0);
            // One canvas per part, stacked by hand, because `paint` draws from the corner of its own window.
            let mut picture = g.canvas(1600, 900, 1.0, |g| match &wall {
                Some(wall) => g.picture(wall, rect(0.0, 0.0, 1600.0, 900.0), 0.0, 1.0),
                None => g.fill(rect(0.0, 0.0, 1600.0, 900.0), 0.0, tone([0.3, 0.4, 0.5], 1.0)),
            }, |_, pixels| Ok(pixels.to_vec())).unwrap();
            for (kind, x, y, open) in parts {
                (g.origin, app.open) = ((x, y), open);
                let size = app.size(kind);
                let (w, h) = (size.0 as usize, size.1 as usize);
                let part = g.canvas(w as i32, h as i32, 1.0, |g| _ = app.paint(g, kind), |_, pixels| Ok(pixels.to_vec())).unwrap();
                for (row, col) in (0..h.min(900 - y as usize)).flat_map(|r| (0..w).map(move |c| (r, c))) {
                    let (from, to) = ((row * w + col) * 4, ((row + y as usize) * 1600 + col + x as usize) * 4);
                    let rest = 255 - part[from + 3] as u32;
                    (0..4).for_each(|i| picture[to + i] = (part[from + i] as u32 + picture[to + i] as u32 * rest / 255).min(255) as u8);
                }
            }
            app.set_windows(&g, 1.0, &windows[..1], HWND(1 as _));
            assert_eq!(app.items.len(), pinned.max(1), "a closed program leaves the dock");
            app.set_windows(&g, 1.0, &windows, HWND(2 as _));
            save_png(&g.images, file, 1600, 900, &picture).unwrap();
        }
    }

    /// The pictures for the page on GitHub: whole desktops, with nothing of the computer that they are made on.
    #[test]
    #[ignore = "writes glimt-visa-*.png, which become the pictures of the README"]
    fn showcase() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        const SIZE: (usize, usize) = (2560, 1440);
        const ZOOM: f32 = 1.6;
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        let mut app = App::new(State::new(), SYSTEMTIME { wYear: 2026, wMonth: 12, wDay: 17, wDayOfWeek: 4, wHour: 20, wMinute: 26, ..Default::default() });
        app.load_pins(&g, ZOOM);
        app.status = Status { volume: Some(60), online: true, battery: None, saver: false };
        app.state.no_festive = true; // the pictures are looked at all year
        app.set_windows(&g, ZOOM, &[(HWND(1 as _), r"C:\Windows\explorer.exe".into())], HWND::default());
        app.set_song(&g, Some(Song { title: "Night drive".into(), artist: "Glimt".into(), playing: true, cover: vec![], source: "Music".into(), time: None }));
        for (file, scene, clock, look, colour, song) in [
            ("black-hole", "Svart hål", 1, "Squircle", 4, false), ("planet", "Planeten", 2, "", 5, true), ("sakura", "Sakura", 3, "", 4, false), ("glade", "Eldflugor", 1, "Squircle", 2, false),
            ("aurora", "Norrsken", 4, "", 1, true), ("neon", "Neonstad", 2, "Squircle", 4, true), ("forest", "Dimskog", 3, "", 1, false), ("meadow", "Sommaräng", 4, "", 5, false),
            ("eye", "Ögat", 1, "Squircle", 2, false), ("flower", "Blomman", 5, "", 4, true),
            ("dream-tree", "Drömträdet", 10, "Liquid Glass", 4, true), ("glass-keys", "Glastangenter", 9, "Keyboard", 5, false), ("earth", "Rymdfönster", 4, "", 1, true), ("city", "Stad från ovan", 11, "Glass Islands", 1, false), ("sword", "Svärdet", 6, "Shelf", 3, false),
        ] {
            let number = SCENES.iter().position(|s| *s == scene).unwrap();
            let wall = crate::wallpaper::Painter::new(number).unwrap().still((SIZE.0 as u32, SIZE.1 as u32), 60.0, 18.0).unwrap();
            let path = format!("{}\\glimt-visa.png", std::env::temp_dir().display());
            save_png(&g.images, &path, SIZE.0 as u32, SIZE.1 as u32, &wall).unwrap();
            g.load_wallpaper(&path);
            g.set_hour(20.4);
            g.light = COLOURS[colour];
            (app.state.clock, app.state.look, app.state.dock_song) = (clock, LOOKS.iter().position(|l| l.name == look).unwrap_or(0), song);
            let mut picture = wall;
            let ((clock_wide, _), (dock_wide, dock_high)) = (app.size(Kind::Clock), app.size(Kind::Dock));
            for (kind, x, y) in [(Kind::Clock, 800.0 - clock_wide / 2.0, 70.0), (Kind::Dock, 800.0 - dock_wide / 2.0, 898.0 - dock_high), (Kind::Island, 800.0 - app.size(Kind::Island).0 / 2.0, 0.0)] {
                g.origin = (x, y);
                let size = app.size(kind);
                let (w, h) = ((size.0 * ZOOM) as usize, (size.1 * ZOOM) as usize);
                let part = g.canvas(w as i32, h as i32, ZOOM, |g| _ = app.paint(g, kind), |_, pixels| Ok(pixels.to_vec())).unwrap();
                let (left, top) = ((x * ZOOM) as usize, (y * ZOOM) as usize);
                for (row, col) in (0..h.min(SIZE.1 - top)).flat_map(|r| (0..w).map(move |c| (r, c))) {
                    let (from, to) = ((row * w + col) * 4, ((row + top) * SIZE.0 + col + left) * 4);
                    let rest = 255 - part[from + 3] as u32;
                    (0..4).for_each(|i| picture[to + i] = (part[from + i] as u32 + picture[to + i] as u32 * rest / 255).min(255) as u8);
                }
            }
            save_png(&g.images, &format!("glimt-visa-{file}.png"), SIZE.0 as u32, SIZE.1 as u32, &picture).unwrap();
            _ = std::fs::remove_file(path);
        }
        // The pages of the settings, over the northern lights, with every small picture in them.
        app.load_scenes(&g);
        app.load_stills(&g);
        app.state.wallpaper = "Norrsken".into();
        g.load_wallpaper(&path_of(r"bilder\norrsken.jpg"));
        g.light = COLOURS[1];
        (app.state.look, app.state.clock) = (0, 1);
        for (tab, file) in [(page::READY, "settings"), (page::WALLPAPER, "backgrounds"), (page::CLOCK, "clocks"), (page::LOOK, "styles")] {
            app.tab = tab;
            let (w, h) = app.size(Kind::Settings);
            g.canvas(w as i32, h as i32, 1.0, |g| _ = app.paint(g, Kind::Settings), |_, pixels| save_png(&g.images, &format!("glimt-visa-{file}.png"), w as u32, h as u32, pixels)).unwrap();
        }
    }

    fn path_of(file: &str) -> String {
        format!("{}\\{file}", env!("CARGO_MANIFEST_DIR"))
    }

    /// Every line of every clock has its middle in the middle, whatever the day and the time.
    #[test]
    fn the_clocks_are_centred() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let g = Gfx::new().unwrap();
        // Where the bright pixels are between two heights; the shadows are far darker.
        let middle = |pixels: &[u8], wide: usize, (from, to): (usize, usize)| {
            let lit = |x: usize| (from..to).any(|y| pixels[(y * wide + x) * 4 + 3] > 128);
            let (first, last) = ((0..wide).find(|x| lit(*x)).unwrap(), (0..wide).rfind(|x| lit(*x)).unwrap());
            assert!(first > 5 && last < wide - 6, "nothing is cut");
            (first + last + 1) as f32 / 2.0
        };
        let rows: [&[(usize, usize)]; crate::logic::CLOCKS] = [&[(0, 88), (92, 118), (120, 148)], &[(0, 112), (124, 215), (232, 262)], &[(0, 130), (138, 170)], &[(8, 118), (124, 150)], &[(0, 215), (222, 250)],
            &[(0, 216), (224, 250)], &[(0, 250)], &[(0, 165), (174, 206)], &[(0, 50)], &[(10, 145), (150, 182)], &[(4, 36), (86, 115)], &[(0, 168), (176, 204)],
            &[(0, 200), (210, 240)], &[(150, 180)], &[(14, 82)], &[(0, 140), (150, 180)], &[(0, 225)], &[(10, 196)], &[(0, 80), (182, 212)], &[(242, 266)], &[(0, 88), (92, 118), (120, 148)]];
        let mut app = App::new(State::new(), SYSTEMTIME::default());
        for day in 0..84 {
            app.now = SYSTEMTIME { wYear: 2026, wMonth: 1 + day % 12, wDay: 1 + day % 31, wDayOfWeek: day % 7, wHour: day % 24, wMinute: day * 7 % 60, ..Default::default() };
            for (i, rows) in rows.iter().enumerate() {
                app.state.clock = i + 1;
                let (wide, high) = app.size(Kind::Clock);
                g.canvas(wide as i32, high as i32, 1.0, |g| _ = app.paint(g, Kind::Clock), |_, pixels| {
                    for row in *rows {
                        let off = middle(pixels, wide as usize, *row) - wide / 2.0;
                        assert!(off.abs() <= 1.5, "clock {} row {row:?} on day {day}: {off}", i + 1);
                    }
                    Ok(())
                }).unwrap();
            }
        }
        for long in ["DONNERSTAG 30 SEPTEMBER", "MIÉRCOLES 30 SEPTIEMBRE", "WEDNESDAY"] {
            g.canvas(230, 40, 1.0, |g| g.centred(long, rect(10.0, 0.0, 210.0, 36.0), 24.0, 600, 0.3, &[(0.0, 0.0, white(1.0))]).unwrap(), |_, pixels| {
                assert!((middle(pixels, 230, (0, 40)) - 115.0).abs() <= 1.5, "{long}");
                Ok(())
            }).unwrap();
        }
    }

    /// The clocks on light and dark wallpapers.
    #[test]
    fn the_clock_can_be_read_anywhere() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        (g.screen, g.light) = ((1600.0, 900.0), COLOURS[5]);
        let mut app = App::new(State::new(), SYSTEMTIME { wYear: 2026, wMonth: 12, wDay: 16, wDayOfWeek: 6, wHour: 20, wMinute: 48, ..Default::default() });
        let walls: Vec<_> = ["pastell", "paradis", "svart-hal", "snostuga", "rymden", "sakura"].iter().map(|n| g.bitmap(&g.picture_from_file(&path_of(&format!("bilder\\{n}.jpg")), 640, 360).unwrap()).unwrap()).collect();
        g.canvas(1280, 1080, 1.0, |g| {
            for (i, wall) in walls.iter().enumerate() {
                let (x, y) = ((i % 2) as f32 * 640.0, (i / 2) as f32 * 360.0);
                g.picture(wall, rect(x, y, 640.0, 360.0), 0.0, 1.0);
                app.state.clock = [SOUND_CLOCK, 2, 3, 4, SOUND_CLOCK, 5][i];
                // Its own canvas, because every part starts in its corner.
                let (w, h) = app.size(Kind::Clock);
                let part = Gfx::new().unwrap();
                let clock = part.canvas(w as i32, h as i32, 1.0, |p| _ = app.paint(p, Kind::Clock), |_, pixels| Ok(Picture { width: w as u32, height: h as u32, pixels: pixels.to_vec() })).unwrap();
                g.picture(&g.bitmap(&clock).unwrap(), rect(x + 20.0, y + 30.0, w, h), 0.0, 1.0);
            }
        }, |_, pixels| save_png(&g.images, "glimt-klockor.png", 1280, 1080, pixels)).unwrap();
    }

    /// Draws Start with the programs and icons of this computer, as it looks for real.
    #[test]
    #[ignore]
    fn real_start() {
        _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        g.load_wallpaper(&sys::wallpaper_path());
        let mut app = App::new(State::new(), sys::now());
        let mut found = shell::all_programs(true).unwrap();
        found.sort_by_cached_key(|p| p.0.to_lowercase());
        let programs: Vec<Program> = found.into_iter().map(|(name, target, folder, tool)| Program { icon: sys::icon(&target, BIG as i32).ok(), name, target, folder, tool }).collect();
        app.find(&g, &programs);
        for (scroll, file) in [(0, "glimt-start-riktig.png"), (30, "glimt-start-riktig-mitten.png"), (999, "glimt-start-riktig-sist.png")] {
            app.scroll(scroll);
            let (w, h) = app.size(Kind::Search);
            g.canvas(w as i32, h as i32, 1.0, |g| _ = app.paint(g, Kind::Search), |_, pixels| save_png(&g.images, file, w as u32, h as u32, pixels)).unwrap();
        }
    }

    #[test]
    fn store_apps_are_known_by_their_folder() {
        _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let (g, mut dock) = (Gfx::new().unwrap(), App::new(State::new(), SYSTEMTIME::default()));
        dock.set_windows(&g, 1.0, &[(HWND(7 as _), r"C:\Users\a\AppData\Local\Discord\app-1.0\Discord.exe".into())], HWND::default());
        assert_eq!(dock.open_window(r"shell:AppsFolder\com.squirrel.Discord.Discord"), Some(HWND(7 as _)), "a notice brings the window that is open");
        assert_eq!(dock.open_window(r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"), None);
        let spotify = r"shell:AppsFolder\SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify";
        assert!(same_program(spotify, r"C:\Program Files\WindowsApps\SpotifyAB.SpotifyMusic_1.2.3.0_x64__zpdnekdrzrea0\Spotify.exe"));
        assert!(!same_program(r"C:\C\chrome_proxy.exe", r"C:\C\chrome.exe"), "a web app does not take the windows of its browser");
        assert!(!same_program(spotify, r"C:\Program Files\WindowsApps\SpotifyAB.SpotifyMusicBeta_1.0.0.0_x64__zpdnekdrzrea0\Spotify.exe"));
        assert!(!same_program(spotify, r"C:\Program Files\Spotify\Spotify.exe"));
        assert!(same_program(r"C:\D\Discord.exe", r"C:\D\app-1.0.9275\Discord.exe") && !same_program(r"C:\D\Discord.exe", r"C:\Other\app-1\Discord.exe") && !same_program(r"C:\D\a.exe", r"C:\D\app-1\b.exe"));
        assert!(same_program(r"C:\D\Update.exe", r"C:\D\app-1.2.3\Discord.exe") && !same_program(r"C:\D\Update.exe", r"C:\D\other\Discord.exe"));
        assert!(same_program(r"C:\B\blender-launcher.exe", r"C:\B\blender.exe") && !same_program(r"C:\B\blender-launcher.exe", r"C:\B\other.exe"));
        assert!(same_program(r"C:\A\b.exe", r"c:\a\B.EXE") && !same_program(r"shell:AppsFolder\Microsoft.Windows.Explorer", r"C:\Windows\explorer.exe"));
    }

    #[test]
    fn a_late_icon_belongs_only_to_its_original_item() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let (g, mut app) = (Gfx::new().unwrap(), App::new(State::new(), sys::now()));
        let (send, jobs) = std::sync::mpsc::channel();
        app.icon_loader = Some(send);
        let windows = [(HWND(1 as _), r"C:\Windows\explorer.exe".into())];
        app.set_windows(&g, 1.0, &windows, HWND::default());
        let first = jobs.try_recv().unwrap().1;
        app.set_windows(&g, 1.0, &[], HWND::default());
        app.set_windows(&g, 1.0, &windows, HWND::default());
        first(&g);
        assert!(!app.finish_icons(&g));
        (jobs.try_recv().unwrap().1)(&g);
        assert!(app.finish_icons(&g));
        assert!(app.items[0].icon.is_some() && app.items[0].big.is_some());
        // Made again, it keeps its icon until the new one has come.
        let before = std::mem::take(&mut app.items);
        app.set_windows(&g, 1.0, &windows, HWND::default());
        assert!(app.items[0].icon.is_none());
        app.keep_icons(before);
        assert!(app.items[0].icon.is_some() && app.items[0].pending.is_some());
        assert_eq!(file_name(r"C:\Windows\explorer.exe"), "explorer.exe");
        // The pinned ones are there at once the first time, and after that they come later as well.
        app.items.clear();
        app.state.pins = Some(vec![r"C:\Windows\explorer.exe".into()]);
        assert!(app.load_pins(&g, 1.0).is_empty() && app.items[0].pending.is_none() && app.items[0].icon.is_some());
        let before = app.load_pins(&g, 2.0);
        app.keep_icons(before);
        assert!(app.items[0].pending.is_some() && app.items[0].icon.is_some());
    }

    #[test]
    fn an_icon_that_there_was_no_memory_for_is_tried_again() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let (g, mut app) = (Gfx::new().unwrap(), App::new(State::new(), sys::now()));
        // A picture that is not whole is refused, as one is that there is no memory for.
        let half = || Some(Picture { width: 9, height: 9, pixels: vec![] });
        app.late.0.send((Late::Small, "half.exe".into(), half())).unwrap();
        app.late.0.send((Late::Small, "none.exe".into(), None)).unwrap();
        assert!(app.take_late(&g).is_empty());
        assert!(matches!(app.late.1.try_recv(), Ok((Late::Small, file, Some(_))) if file == "half.exe") && app.late.1.try_recv().is_err(), "only one that has an icon");
        app.set_windows(&g, 1.0, &[(HWND(1 as _), r"C:\Windows\explorer.exe".into())], HWND::default());
        let answer = |app: &mut App, small| {
            let (send, reply) = std::sync::mpsc::channel();
            send.send(("Explorer".into(), small, None)).unwrap();
            app.items[0].pending = Some(reply);
        };
        answer(&mut app, half());
        assert!(!app.finish_icons(&g) && app.items[0].pending.is_some() && app.items[0].icon.is_some(), "it keeps the one it had meanwhile");
        answer(&mut app, Some(Picture { width: 1, height: 1, pixels: vec![255; 4] }));
        assert!(app.finish_icons(&g) && app.items[0].pending.is_none() && app.items[0].icon.is_some());
    }

    #[test]
    fn a_break_is_read_on_the_island_in_every_style() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let (g, mut app) = (Gfx::new().unwrap(), App::new(State::new(), sys::now()));
        app.timer = Some(Timer { until: Instant::now() + Duration::from_secs(250), total: Duration::from_secs(300), work: false, pause: true });
        let (wide, high) = app.size(Kind::Island);
        let mut lost = vec![];
        for (look, style) in LOOKS.iter().enumerate() {
            app.state.look = look;
            let mut clock = Rect::default();
            let pixels = g.canvas(wide as i32, high as i32, 1.0, |g| clock = app.paint(g, Kind::Island).into_iter().find(|h| h.1 == Action::Days).unwrap().0, |_, pixels| Ok(pixels.to_vec())).unwrap();
            // As bright as the eye sees it, over a wallpaper in the middle grey.
            let bright = |x: i32, y: i32| {
                let at = (y as usize * wide as usize + x as usize) * 4;
                let part = |i: usize| ((pixels[at + i] as f32 + (255 - pixels[at + 3]) as f32 * 0.5) / 255.0).powf(2.2);
                part(0) * 0.0722 + part(1) * 0.7152 + part(2) * 0.2126
            };
            let plate = bright(clock.left as i32 + 4, clock.top as i32 + 8);
            let most = (clock.left as i32..clock.right as i32).flat_map(|x| (clock.top as i32 + 6..clock.bottom as i32 - 8).map(move |y| (x, y)))
                .map(|(x, y)| bright(x, y)).map(|ink| (ink.max(plate) + 0.05) / (ink.min(plate) + 0.05)).fold(0.0, f32::max);
            println!("{} {most:.2}", style.name);
            if most < 2.5 {
                lost.push(style.name);
            }
        }
        assert!(lost.is_empty(), "{lost:?}");
    }

    /// Every way to move lies still at rest, the old ones as before, and the new ones move.
    #[test]
    fn icons_move_in_their_own_ways() {
        for play in 0..PLAYS {
            assert_eq!(pose(play, false, 0.0, 0.0), Pose { wide: ICON, high: ICON, away: 0.0, along: 0.0, turn: 0.0, pivot: if play == 2 { 0.2 } else { 0.5 } }, "{play}");
        }
        assert_eq!(pose(0, false, 1.0, 0.0).wide, LIFTED);
        assert_eq!(pose(3, false, 1.0, 0.0).wide, RISEN);
        assert_eq!(pose(1, false, 1.0, 0.5).away, 2.0 + 5.5);
        assert_eq!(pose(2, false, 1.0, 0.5).turn, 8.0);
        assert!(pose(5, false, 1.0, 0.5).wide > LIFTED && pose(6, false, 1.0, 0.5).along > 0.0 && pose(7, false, 1.0, 0.5).turn == 180.0);
        let jelly = pose(8, false, 1.0, 0.5);
        assert!(jelly.wide > jelly.high);
        let mut swing = Spring::default();
        kick(7, &mut swing);
        assert_eq!(swing, Spring::resting(1.0));
        kick(4, &mut swing);
        assert_eq!(swing, Spring::resting(1.0), "nothing moves");
        assert!(PLAY_ORDER.iter().copied().collect::<BTreeSet<_>>().len() == PLAYS && PLAY_ORDER[PLAYS - 1] == 4);
    }

    /// Writes glimt-*.png of every new panel, with made-up contents.
    /// A whole desktop in every style, to see that its parts belong together: glimt-ihop-*.png.
    #[test]
    #[ignore = "only for looking at"]
    fn together() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        const SIZE: (usize, usize) = (1600, 900);
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        let path = sys::wallpaper_path();
        // Another wallpaper and glass to look at: GLIMT_BILD=Paradis GLIMT_GLAS=0
        let asked = |name: &str| std::env::var(name).ok();
        let scene = SCENES.iter().position(|s| *s == asked("GLIMT_BILD").as_deref().unwrap_or("Dalen")).unwrap_or(0);
        let wall = g.bitmap(&g.picture_from_bytes(crate::wallpaper::PICTURES[scene], 1600, 900).unwrap()).unwrap();
        g.load_wallpaper(&path);
        g.set_wallpaper(g.picture_from_bytes(crate::wallpaper::PICTURES[scene], 960, 540).ok());
        g.tint = TINTS[asked("GLIMT_GLAS").and_then(|n| n.parse().ok()).unwrap_or(1)];
        g.set_hour(16.7);
        let mut app = App::new(State::new(), SYSTEMTIME { wYear: 2026, wMonth: 12, wDay: 17, wDayOfWeek: 4, wHour: 16, wMinute: 42, ..Default::default() });
        app.state.pins = Some(["explorer.exe", "regedit.exe", "notepad.exe", r"System32\mspaint.exe", r"System32\control.exe"].map(|f| format!(r"C:\Windows\{f}")).into());
        app.load_pins(&g, 1.0);
        app.set_windows(&g, 1.0, &[(HWND(1 as _), r"C:\Windows\regedit.exe".into()), (HWND(2 as _), r"C:\Windows\explorer.exe".into())], HWND(1 as _));
        app.status = Status { volume: Some(60), online: true, battery: None, saver: false };
        (app.cpu, app.ram) = (31.0, 58.0);
        app.set_song(&g, Some(Song { title: "Night drive".into(), artist: "Glimt".into(), playing: true, cover: vec![], source: "Music".into(), time: None }));
        (app.open, app.pill) = (1.0, app.closed_pill());
        app.menu = vec![("\u{E718}", "Fäst i dockan".into(), Action::Pin(true)), ("\u{E713}", "Inställningar".into(), Action::Settings), ("\u{E711}", "Stäng Paint".into(), Action::CloseProgram)];
        let files = ["explorer.exe", "regedit.exe", r"System32\cmd.exe", r"System32\mmc.exe", r"System32\control.exe", r"System32\charmap.exe", "notepad.exe", r"System32\mstsc.exe"];
        let programs: Vec<Program> = ["Blender", "Brave", "Calculator", "Discord", "Excel", "Figma", "Roblox", "Spotify", "Steam", "Word"].iter().enumerate().map(|(i, n)| Program { name: n.to_string(), target: format!("test:{i}"), icon: sys::icon(&format!(r"C:\Windows\{}", files[i % 8]), BIG as i32).ok(), folder: None, tool: false }).collect();
        app.find(&g, &programs);
        app.tab = page::COLOUR;
        for wide in [0, 1] {
            app.state.wide = wide;
            app.room = 1600.0;
            for look in 0..LOOKS.len() {
                app.state.look = look;
                g.origin = (0.0, 0.0);
                let mut picture = g.canvas(1600, 900, 1.0, |g| g.picture(&wall, rect(0.0, 0.0, 1600.0, 900.0), 0.0, 1.0), |_, pixels| Ok(pixels.to_vec())).unwrap();
                let (dock, start) = (app.size(Kind::Dock), app.size(Kind::Search));
                let parts = [
                    (Kind::Island, 800.0 - app.size(Kind::Island).0 / 2.0, 0.0), (Kind::Computer, 1340.0, 30.0), (Kind::Month, 1340.0, 240.0), (Kind::Menu, 1310.0, 470.0),
                    (Kind::Settings, 640.0, 70.0), (Kind::Search, -6.0, 846.0 - start.1), (Kind::Dock, if wide > 0 { -SIDE } else { 800.0 - dock.0 / 2.0 }, 900.0 - dock.1),
                ];
                for (kind, x, y) in parts {
                    g.origin = (x, y);
                    let size = app.size(kind);
                    let (w, h) = (size.0 as usize, size.1 as usize);
                    let part = g.canvas(w as i32, h as i32, 1.0, |g| _ = app.paint(g, kind), |_, pixels| Ok(pixels.to_vec())).unwrap();
                    for (row, col) in (0..h).flat_map(|r| (0..w).map(move |c| (r, c))) {
                        let (px, py) = (col as isize + x as isize, row as isize + y as isize);
                        if px < 0 || py < 0 || px >= SIZE.0 as isize || py >= SIZE.1 as isize {
                            continue;
                        }
                        let (from, to) = ((row * w + col) * 4, (py as usize * SIZE.0 + px as usize) * 4);
                        let rest = 255 - part[from + 3] as u32;
                        (0..4).for_each(|i| picture[to + i] = (part[from + i] as u32 + picture[to + i] as u32 * rest / 255).min(255) as u8);
                    }
                }
                save_png(&g.images, &format!("glimt-ihop-{wide}-{look:02}.png"), 1600, 900, &picture).unwrap();
            }
        }
    }

    /// How long every style takes to draw, on a screen of 2560 pixels. A frame of a fast one lasts four milliseconds.
    #[test]
    #[ignore = "only for looking at, run it with --release"]
    fn styles_are_quick() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.screen = (2560.0, 1440.0);
        g.load_wallpaper(&sys::wallpaper_path());
        let mut app = App::new(State::new(), sys::now());
        app.room = 2560.0;
        app.state.pins = Some(["explorer.exe", "regedit.exe", "notepad.exe"].map(|f| format!(r"C:\Windows\{f}")).into());
        app.load_pins(&g, 1.0);
        app.state.lights = std::env::var("GLIMT_LAMPOR").is_ok();
        for look in 0..LOOKS.len() {
            app.state.look = look;
            let time = |app: &App, kind: Kind| {
                let (w, h) = app.size(kind);
                let began = Instant::now();
                (0..5).for_each(|_| g.canvas(w as i32, h as i32, 1.0, |g| _ = app.paint(g, kind), |_, _| Ok(())).unwrap());
                began.elapsed().as_secs_f32() * 200.0
            };
            app.state.wide = 0;
            let floating = time(&app, Kind::Dock);
            app.state.wide = 1;
            let wide = time(&app, Kind::Dock);
            app.tab = page::ICONS;
            let settings = time(&app, Kind::Settings);
            println!("{:>14}: floating {floating:5.1} ms, taskbar {wide:5.1} ms, settings {settings:5.1} ms", LOOKS[look].name);
        }
        (app.state.look, app.tab) = (0, page::LOOK);
        let (w, h) = app.size(Kind::Settings);
        let began = Instant::now();
        g.canvas(w as i32, h as i32, 1.0, |g| _ = app.paint(g, Kind::Settings), |_, _| Ok(())).unwrap();
        println!("all the styles in the settings: {:?}", began.elapsed());
    }

    #[test]
    fn the_friend_has_a_place_of_its_own_in_the_dock() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.light = WHITE;
        let mut app = App::new(State::new(), sys::now());
        app.state.hidden.insert(Kind::Island.name().into());
        app.state.pins = Some(["explorer.exe", "regedit.exe", "notepad.exe", "write.exe", "explorer.exe", "regedit.exe", "notepad.exe", "write.exe"].map(|f| format!(r"C:\Windows\{f}")).into());
        app.load_pins(&g, 1.0);
        app.status.battery = Some((100, true));
        app.state.dock_song = true;
        app.set_song(&g, Some(Song { title: "En låt".into(), artist: "Någon".into(), playing: true, cover: vec![], source: "Chrome".into(), time: None }));
        let (buddy, mut longer) = (Kind::Buddy.name(), 0);
        for (i, look) in LOOKS.iter().enumerate() {
            app.state.look = i;
            for (edge, wide, long) in [(0, 0, 0), (0, 1, 0), (0, 2, 0), (1, 0, 0), (1, 2, 0), (2, 0, 0), (3, 0, 0), (0, 0, 60)] {
                (app.state.place, app.state.wide, app.state.long) = (crate::logic::place_at(edge, 1), wide, long);
                for room in [380.0, 460.0, 540.0, 720.0, 900.0, 1100.0, 1422.0] {
                    app.room = room;
                    app.state.perch = false;
                    let without = app.size(Kind::Dock);
                    let at = |r: Rect| if edge >= 2 { r.bottom } else { r.right };
                    let last = |app: &App| {
                        let (w, h) = app.size(Kind::Dock);
                        let mut hits = vec![];
                        g.canvas(w.ceil() as i32, h.ceil() as i32, 1.0, |g| hits = app.paint(g, Kind::Dock), |_, _| Ok(())).unwrap();
                        (hits.iter().map(|hit| at(hit.0)).fold(0.0, f32::max), if edge >= 2 { h - 6.0 } else { w - SIDE - 6.0 })
                    };
                    // Some rooms hold less than the dock needs even without the friend.
                    let fitted = { let (last, end) = last(&app); last <= end + 0.01 };
                    (app.state.perch, _) = (true, app.state.hidden.insert(buddy.into()));
                    assert_eq!(app.size(Kind::Dock), without, "a hidden friend takes no room");
                    app.state.hidden.remove(buddy);
                    let (w, h) = app.size(Kind::Dock);
                    if edge < 2 && wide == 0 && long == 0 && app.field() == FIELD && app.shown_items().len() == app.items.len() {
                        assert!((w - without.0 - STEP).abs() < 0.01 && h == without.1, "{} {room}: {w} {}", look.name, without.0);
                        longer += 1;
                    }
                    let (last, end) = last(&app);
                    // Narrower than any screen's dock, with one program and search as a button, nothing is left to give way:
                    // the friend then stands on the last symbol, but still on the glass.
                    let most = if room < 540.0 { end } else { end - STEP };
                    assert!(!fitted || last <= most + 0.01, "{} at {edge} {wide} {long} {room}: {last} {end}", look.name);
                    let (from, depth) = (if edge >= 2 { app.dock_left() } else { app.dock_top() }, look.depth());
                    for zoom in [0.85, 1.0, 1.2, 1.5, 1.8] {
                        let ((x, y), [left, top, right, bottom]) = (app.perch_at(), app.figure(zoom));
                        let (left, top, right, bottom) = (x + left, y + top, x + right, y + bottom);
                        let ((a, b), (c, d)) = if edge >= 2 { ((left, right), (top, bottom)) } else { ((top, bottom), (left, right)) };
                        let slack = if edge >= 2 && look.shape == Shape::Slim { 0.51 } else { 0.01 };
                        assert!(a >= from - slack && b <= from + depth + slack, "{} at {edge}, {zoom}: {a} {b} in {from} {depth}", look.name);
                        assert!(c >= end - STEP - 0.01 && d <= end + 0.01, "{} at {edge}, {zoom}: {c} {d} at {end}", look.name);
                    }
                }
            }
        }
        assert!(longer > 0);
        // Waking it takes nothing from under the pointer, or it would fall asleep and wake again and again.
        app.state = State { perch: true, ..State::new() };
        app.state.hidden.remove(buddy);
        for zoom in [0.85_f32, 1.2, 1.8] {
            let (w, h) = app.size(Kind::Buddy);
            let shot = |app: &App| g.canvas((w * zoom).ceil() as i32, (h * zoom).ceil() as i32, zoom, |g| _ = app.paint(g, Kind::Buddy), |_, pixels| Ok(pixels.to_vec())).unwrap();
            app.pointer = None;
            let asleep = shot(&app);
            app.pointer = Some((Kind::Buddy, 30.0, 25.0));
            assert!(asleep.iter().zip(shot(&app)).skip(3).step_by(4).all(|(before, after)| *before == 0 || after > 0), "{zoom}");
        }
    }

    /// The dock with the friend in it, as it is put together on the screen: glimt-docka-kompis-*.png, the far end of the dock.
    #[test]
    #[ignore = "only for looking at"]
    fn the_friend_in_the_dock_pictures() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        g.load_wallpaper(&sys::wallpaper_path());
        g.light = WHITE;
        let mut app = App::new(State::new(), sys::now());
        app.state.pins = Some(["explorer.exe", "regedit.exe", "notepad.exe"].map(|f| format!(r"C:\Windows\{f}")).into());
        app.load_pins(&g, 1.0);
        app.status.battery = Some((80, false));
        app.state.hidden.remove(Kind::Buddy.name());
        app.state.perch = true;
        app.room = 720.0;
        let paint = |g: &Gfx, app: &App, kind: Kind, zoom: f32| {
            let (w, h) = app.size(kind);
            let size = ((w * zoom).ceil() as usize, (h * zoom).ceil() as usize);
            (g.canvas(size.0 as i32, size.1 as i32, zoom, |g| _ = app.paint(g, kind), |_, pixels| Ok(pixels.to_vec())).unwrap(), size)
        };
        let over = |to: &mut [u8], wide: usize, from: &[u8], size: (usize, usize), at: (i32, i32), cut: (i32, i32)| {
            for y in 0..size.1 {
                for x in 0..size.0 {
                    let (tx, ty) = (at.0 + x as i32 - cut.0, at.1 + y as i32 - cut.1);
                    if tx < 0 || ty < 0 || tx as usize >= wide || ty as usize * wide + tx as usize >= to.len() / 4 {
                        continue;
                    }
                    let (s, d) = (4 * (y * size.0 + x), 4 * (ty as usize * wide + tx as usize));
                    let alpha = from[s + 3] as u32;
                    for c in 0..4 {
                        to[d + c] = (from[s + c] as u32 + to[d + c] as u32 * (255 - alpha) / 255).min(255) as u8;
                    }
                }
            }
        };
        let looks = [(0, 0), (crate::look::named("Windows 95").unwrap(), 0), (crate::look::named("Squircle").unwrap(), 0), (crate::look::named("Slim").unwrap(), 0), (0, 2)];
        // Asleep, typing, Codex running commands, thinking at the end of its walk, woken by the pointer.
        let out = |over, dizzy| Some(Tossed { over, dizzy });
        // And out of the dock: in the hand, upside down in the air and dizzy. The pictures show them where it stands.
        let states: [(usize, usize, &str, u32, bool, Option<Tossed>); 9] = [(1, 0, "{} använder verktyg", 9, false, None), (0, 0, "", 0, false, None), (1, 0, "{} skriver kod", 3, false, None), (0, 1, "{} kör kommandon", 7, false, None), (1, 0, "{} tänker", 35, false, None), (0, 0, "", 8, true, None),
            (1, 0, "{} skriver kod", 8, false, out(false, false)), (0, 0, "", 8, false, out(true, false)), (0, 0, "", 5, false, out(false, true))];
        for zoom in [1.2_f32, 1.0] {
            let (tile_w, tile_h) = ((150.0 * zoom) as usize, (100.0 * zoom) as usize);
            let (wide, high) = (tile_w * states.len(), tile_h * looks.len());
            let mut sheet = [90_u8, 70, 60, 255].repeat(wide * high);
            for (row, (look, edge)) in looks.into_iter().enumerate() {
                (app.state.look, app.state.place) = (look, crate::logic::place_at(edge, 1));
                for (column, (claude, codex, doing, dance, woken, tossed)) in states.into_iter().enumerate() {
                    (app.work, app.tossed) = (Work { claude, codex, doing }, tossed);
                    (app.dance, app.pointer) = (dance, woken.then_some((Kind::Buddy, 30.0, 20.0)));
                    let (dock, size) = paint(&g, &app, Kind::Dock, zoom);
                    let (friend, small) = paint(&g, &app, Kind::Buddy, zoom);
                    let at = ((app.perch_at().0 * zoom).round() as i32, (app.perch_at().1 * zoom).round() as i32);
                    let cut = if edge >= 2 {
                        (0, size.1 as i32 - tile_h as i32)
                    } else {
                        (size.0 as i32 - tile_w as i32 + (8.0 * zoom) as i32, size.1 as i32 - tile_h as i32 + (8.0 * zoom) as i32)
                    };
                    let mut tile = [90_u8, 70, 60, 255].repeat(tile_w * tile_h);
                    over(&mut tile, tile_w, &dock, size, (0, 0), cut);
                    over(&mut tile, tile_w, &friend, small, at, cut);
                    over(&mut sheet, wide, &tile, (tile_w, tile_h), ((column * tile_w) as i32, (row * tile_h) as i32), (0, 0));
                }
            }
            let name = (zoom * 10.0) as u32;
            save_png(&g.images, &format!("glimt-docka-kompis-{name}.png"), wide as u32, high as u32, &sheet).unwrap();
            // The same, four times as large with every pixel kept, to see how sharp it is.
            let large: Vec<u8> = (0..high * 4).flat_map(|y| (0..wide * 4).map(move |x| (x / 4, y / 4))).flat_map(|(x, y)| sheet[4 * (y * wide + x)..][..4].to_vec()).collect();
            save_png(&g.images, &format!("glimt-docka-kompis-{name}-stor.png"), wide as u32 * 4, high as u32 * 4, &large).unwrap();
        }
    }

    /// The row in the settings in every language: glimt-ikoner-*.png.
    #[test]
    #[ignore = "only for looking at, it changes the language of every test"]
    fn the_friends_row_in_every_language() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        g.light = WHITE;
        g.load_wallpaper(&sys::wallpaper_path());
        let mut app = App::new(State::new(), sys::now());
        app.room = 1600.0;
        app.state.pins = Some(["explorer.exe", "regedit.exe", "notepad.exe"].map(|f| format!(r"C:\Windows\{f}")).into());
        app.load_pins(&g, 1.0);
        (app.state.perch, app.tab) = (true, page::ICONS);
        app.state.hidden.remove(Kind::Buddy.name());
        for language in 0..4 {
            lang::choose(language);
            let (w, h) = app.size(Kind::Settings);
            g.canvas(w as i32, h as i32, 1.0, |g| _ = app.paint(g, Kind::Settings), |_, pixels| save_png(&g.images, &format!("glimt-ikoner-{language}.png"), w as u32, h as u32, pixels)).unwrap();
        }
        lang::choose(0);
    }

    #[test]
    fn dock_controls_fit_every_style() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.light = WHITE;
        let mut app = App::new(State::new(), sys::now());
        app.state.hidden.insert(Kind::Island.name().into());
        app.state.pins = Some(["explorer.exe", "regedit.exe", "notepad.exe"].map(|f| format!(r"C:\Windows\{f}")).into());
        app.load_pins(&g, 1.0);
        app.status.battery = Some((100, true));
        app.items[0].windows.push(HWND(1 as _));
        app.front = HWND(1 as _);
        for (i, look, friend) in LOOKS.iter().enumerate().flat_map(|(i, look)| [(i, look, false), (i, look, true)]) {
            app.state.look = i;
            // With the friend in the dock as well, which has its place after the last symbol.
            app.state.perch = friend;
            app.state.hidden.remove(Kind::Buddy.name());
            for (edge, wide, room) in [(0, 0, 720.0), (0, 1, 1422.22), (0, 2, 550.0), (1, 2, 900.0), (2, 0, 540.0), (3, 0, 720.0)] {
                app.state.place = crate::logic::place_at(edge, 1);
                app.state.wide = wide;
                app.room = room;
                let (w, h) = app.size(Kind::Dock);
                if look.shape == Shape::Slim {
                    let depth = if edge >= 2 { w - NAME } else { h - DOCK_TOP - if wide == 0 { AIR } else { 0.0 } };
                    assert_eq!(depth, 32.0);
                }
                for scale in [0.85, 1.25, 1.5] {
                    let (width, height) = ((w * scale).ceil() as i32, (h * scale).ceil() as i32);
                    let mut hits = vec![];
                    let at = |r: Rect| if edge < 2 { (r.left, r.right) } else { (r.top, r.bottom) };
                    let pixels = g.canvas(width, height, scale, |g| hits = app.paint(g, Kind::Dock), |_, bytes| Ok(bytes.to_vec())).unwrap();
                    assert!(hits.iter().any(|h| matches!(h.1, Action::Item(_))));
                    assert!(hits.windows(2).all(|p| at(p[0].0).1 <= at(p[1].0).0 + 0.01), "{} at {edge}", look.name);
                    let place = if friend { STEP } else { 0.0 };
                    assert!(at(hits.last().unwrap().0).1 <= if edge < 2 { w - SIDE - place } else { h - place }, "{}", look.name);
                    let alpha = |x: f32, y: f32| pixels[4 * ((y * scale) as usize * width as usize + (x * scale) as usize) + 3];
                    if edge == 0 && wide == 1 && (look.is_airy() || look.parts == Parts::Loose) {
                        for y in 1..22 {
                            assert_eq!(alpha(w * 0.5, DOCK_TOP + y as f32), 0, "strip behind {}", look.name);
                        }
                    }
                    if look.tiles == Tile::Bubble && edge == 0 {
                        for (r, action) in &hits {
                            let a = alpha((r.left + r.right) / 2.0, DOCK_TOP + 12.0);
                            if matches!(action, Action::Search | Action::Item(_)) {
                                assert!(a > 120, "missing bubble for {action:?} in {} at {scale}: {a}", look.name);
                            } else if look.parts == Parts::Loose {
                                assert!(alpha(r.left + 5.0, DOCK_TOP + 13.0) <= 2, "tray bubble for {action:?}");
                            }
                        }
                    }
                }
            }
        }
    }

    // A black desktop with a soft arc of light crossing the controls. Both the
    // unbroken reflection and the bend at each lens are visible in this render.
    #[test]
    fn mac_glass_on_dark() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        let mut state = State::new();
        state.switch_mac();
        let mut app = App::new(state, sys::now());
        app.quick = true;
        app.control_open = true;
        app.outside = Some(Report { wifi: Some(true), bluetooth: Some(true), ..Default::default() });
        app.tweaks[0] = true;
        app.bright = Some(0.58);
        app.set_sounds(&g, 1., vec![Sound { program: MASTER.into(), level: 0.68, muted: false }]);
        app.set_song(&g, Some(Song {
            title: "Blue Hour".into(), artist: "Glimt".into(), playing: true,
            cover: include_bytes!("../bilder/rymden.jpg").to_vec(), source: "Music".into(), time: None,
        }));
        let (w,h) = app.size(Kind::Mixer);
        g.screen = (w,h);
        g.bends = true;
        let (width,height) = g.small_screen();
        let mut image = Picture { width, height, pixels: vec![0; (width*height*4) as usize] };
        for (i,p) in image.pixels.chunks_exact_mut(4).enumerate() {
            let x = (i as u32 % width) as f32 * w / width as f32;
            let y = (i as u32 / width) as f32 * h / height as f32;
            let distance = (x - 52.).hypot(y - 269.) - 142.;
            let intensity = (1. + 80. * (-(distance/49.).powi(2)).exp()
                + 50. * (-(distance/7.).powi(2)).exp()) * (1.-y/h*0.46);
            let v = intensity as u8;
            p.copy_from_slice(&[v+v/9, v, v, 255]);
        }
        let background = g.bitmap(&image).unwrap();
        g.set_wallpaper(Some(image));
        let (width,height) = ((w*2.) as i32,(h*2.) as i32);
        g.canvas(width,height,2.,|g| {
            g.picture(&background, rect(0.,0.,w,h), 0., 1.);
            let hits = app.paint(g, Kind::Mixer);
            assert!(hits.iter().any(|h|h.1 == Action::Bright));
        }, |_,pixels| save_png(&g.images,"glimt-mac-dark.png",width as u32,height as u32,pixels)).unwrap();
    }

    #[test]
    fn mac_layout_and_program_list() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.light = WHITE;
        g.screen = (1440., 900.);
        let preview=std::env::var("GLIMT_PREVIEW_FILE").unwrap_or_else(|_|"bilder/teal.bmp".into());
        let mut state = State::new();
        state.look = 16;
        state.wide = 2;
        state.play = 6;
        state.windows_start = true;
        state.hidden.insert(Kind::Island.name().into());
        state.switch_mac();
        let mut app = App::new(State::parse(&state.to_text()), sys::now());
        assert!(app.state.mac());
        assert!(!app.state.windows_start);
        g.bends = true;
        g.load_wallpaper(&preview);
        assert_eq!((app.state.wide, app.state.play, app.state.flight), (0, 3, 1));
        app.room = 1200.;
        // Only what every Windows has, so that the pictures are the same on every computer.
        let pins = [r"C:\Windows\explorer.exe", r"C:\Windows\System32\notepad.exe", r"C:\Windows\System32\control.exe", r"C:\Windows\System32\taskmgr.exe", r"C:\Windows\regedit.exe", r"C:\Windows\System32\cmd.exe"];
        app.state.pins = Some(pins.map(String::from).to_vec());
        app.load_pins(&g, 2.22);
        let programs: Vec<_> = ["About Java", "Brave", "Blender", "Claude", "ChatGPT", "Cursor", "Discord", "Google Chrome", "FigCraft", "Liner", "Registry Editor"].into_iter().map(|name| Program { name: name.into(), target: name.into(), icon: None, folder: None, tool: name.contains("Java") || name.contains("Editor") }).collect();
        app.find(&g, &programs);
        assert_eq!(app.search.results.len() - app.search.pins, 9, "all of them, also those in the dock");
        // Every letter begins on a row of its own.
        let letters: String = app.search.lines.iter().filter_map(|l| l.letter).collect();
        assert_eq!((letters.as_str(), app.search.lines.len()), ("BCDFGL", 6));
        // What only is a tool is found by the beginning of its name, and never among the apps.
        let mut names = |query: &str| {
            app.search.query = query.into();
            app.find(&g, &programs);
            app.search.results.iter().map(|r| r.name.clone()).collect::<Vec<_>>()
        };
        assert!(names("regi")[0] == "Registry Editor" && names("editor")[0] == "Registry Editor" && !names("ed").contains(&"Registry Editor".to_string()));
        assert!(!names("java").iter().any(|n| n.contains("web") || n.contains("files")));
        let mut plain = App::new(State::new(), sys::now());
        plain.search.query = "ed".into();
        plain.find(&g, &programs);
        assert!(plain.search.results.iter().any(|r| r.name == "Registry Editor"), "Start of the ordinary styles finds them by any part of the name");
        // Neither files nor the web are searched, so there can be nothing at all.
        assert!(names("qwzx").is_empty());
        let (w, h) = app.size(Kind::Search);
        let hits = g.canvas(w as i32, h as i32, 1.0, |g| _ = app.paint(g, Kind::Search), |_, p| save_png(&g.images, "glimt-mac-inget.png", w as u32, h as u32, p)).map(|_| app.search.results.len()).unwrap();
        assert_eq!(hits, 0);
        app.search.query.clear();
        app.find(&g, &programs);
        let draw = |app: &App, kind: Kind, name: &str| {
            let (w,h) = app.size(kind);
            let mut hits = vec![];
            g.canvas(w.ceil() as i32, h.ceil() as i32, 1.0, |g| hits = app.paint(g,kind), |_,pixels| save_png(&g.images,&format!("glimt-mac-{name}.png"),w.ceil() as u32,h.ceil() as u32,pixels)).unwrap();
            hits
        };
        app.status.battery = Some((87,false));
        app.status.online = true;
        app.tweaks[0] = true;
        for width in [700., 1024., 1440.] {
            app.desktop_size.0 = width;
            let bar = draw(&app,Kind::Island,"bar");
            for action in [Action::MacMenu(0), Action::MacWifi, Action::Quick, Action::Spotlight, Action::Notices, Action::Tray, Action::Mixer, Action::MacOpen("ms-settings:powersleep")] {
                assert!(bar.iter().any(|h| h.1 == action));
            }
            for (i,(r,_)) in bar.iter().enumerate() {
                assert!(r.left >= 0. && r.right <= width && bar[i+1..].iter().all(|(s,_)| s.left >= r.right-0.01 || s.right <= r.left+0.01));
            }
        }
        let dock = draw(&app,Kind::Dock,"dock");
        assert!(dock.iter().any(|h| h.1 == Action::Finder));
        assert!(dock.iter().any(|h| h.1 == Action::Bin));
        for i in 0..8 {
            for name in [None, Some("Brave")] {
                let menu = mac_menu(i, name);
                assert!(menu.len() > 1 || i == 7, "{i}");
                assert!(menu.first().is_some_and(|m| m.2 != Action::Line) && menu.last().is_some_and(|m| m.2 != Action::Line));
                assert!(menu.windows(2).all(|m| m[0].2 != Action::Line || m[1].2 != Action::Line));
                // What belongs to a program is only there when one is in front.
                assert!(name.is_some() || !menu.iter().any(|m| matches!(m.2, Action::MacKeys(..) | Action::MacWindow(_) | Action::CloseProgram)), "{i}");
            }
        }
        // How loud it has just become hangs under the bar, and leaves no trace.
        app.status.volume = Some(45);
        app.peek = Some(Peek { notice: Some(Notice::own(t("Ljud"), "45%".into())), icon: None.into(), until: Instant::now() + Duration::from_secs(60), battery: None, card: false });
        assert!(app.volume_told() == Some(45) && app.size(Kind::Island).1 > 80.0);
        draw(&app, Kind::Island, "ljud");
        app.peek = None;
        assert!(app.volume_told().is_none() && app.size(Kind::Island).1 == 30.0);
        app.state.mac_status = 0;
        let minimal = draw(&app, Kind::Island, "minimal");
        assert!(minimal.iter().any(|h|h.1 == Action::Quick));
        assert!(!minimal.iter().any(|h| matches!(h.1, Action::MacWifi | Action::Spotlight | Action::Tray | Action::Mixer)));
        app.state.mac_status = 63;
        app.tab = page::ISLAND;
        let bar_settings = draw(&app, Kind::Settings, "menubar");
        assert_eq!(bar_settings.iter().filter(|h| matches!(h.1, Action::Set(Setting::MacStatus(_)))).count(), 6);
        assert!(bar_settings.iter().any(|h| h.1 == Action::MacEditControls));
        app.tab = page::WALLPAPER;
        app.gallery = 0;
        app.scenes = wallpaper::PICTURES.iter().filter_map(|picture| g.bitmap(&g.picture_from_bytes(picture, 376, 212).ok()?).ok()).collect();
        let sheet = g.picture_from_bytes(wallpaper::STILL_SHEET, wallpaper::SHEET_SIZE.0, wallpaper::SHEET_SIZE.1).unwrap();
        app.stills = (0..wallpaper::stills().len()).map(|i| g.bitmap(&sheet.part((i % wallpaper::SHEET) as u32 * 240, (i / wallpaper::SHEET) as u32 * 135, 240, 135)).unwrap()).collect();
        let gallery = draw(&app, Kind::Settings, "wallpaper");
        assert!(gallery.iter().any(|h| h.1 == Action::Set(Setting::AddPictures)));
        assert!(gallery.iter().all(|(r,_)| r.bottom <= app.size(Kind::Settings).1));
        app.tab = page::COLOUR;
        draw(&app,Kind::Settings,"settings");
        // Everything that is not for everyone lies behind one list, and every page there leads back to it.
        for tab in 0..page::COUNT {
            app.tab = tab;
            let hits = draw(&app,Kind::Settings,&format!("sida-{tab}"));
            assert_eq!(hits.iter().filter(|h|h.1==Action::Set(Setting::Mac)).count(),1,"{tab}");
            let deeper = tab == page::DISCORD;
            assert_eq!(hits.iter().filter(|h|h.1==Action::Set(Setting::Tab(page::ADVANCED))).count(),1+deeper as usize,"{tab}");
            assert!(hits.iter().all(|(r,_)|r.bottom<=app.size(Kind::Settings).1 && r.right<=app.size(Kind::Settings).0),"{tab}");
        }
        app.tab = page::COLOUR;
        draw(&app,Kind::Search,"apps");
        app.search.spotlight = true;
        app.find(&g, &programs);
        assert!(app.search.results.is_empty());
        draw(&app,Kind::Search,"spotlight");
        app.quick = true;
        app.set_sounds(&g,1.,vec![Sound { program: MASTER.into(), level:0.62, muted:false }]);
        app.bright = Some(0.68);
        app.control_open = true;
        app.outside=Some(Report {wifi:Some(true),bluetooth:Some(true),..Default::default()});
        let control = draw(&app,Kind::Mixer,"control");
        for a in [Action::Level(0),Action::Bright,Action::MacEdit(None),Action::Page(Some(Page::Devices)),Action::Bluetooth,
            Action::Wifi,Action::Page(Some(Page::Networks)),Action::FocusToggle,Action::Screen,Action::MacOpen("ms-settings:crossdevice"),Action::Mute(0)] {
            assert!(control.iter().any(|h|h.1==a));
        }
        assert!(!dock.iter().any(|h| matches!(h.1,Action::Search|Action::Item(0))));
        assert_eq!(app.state.icon_look,0);
        // Night light and recording are among those that the user can add.
        app.state.mac_tools=15;
        let all=draw(&app,Kind::Mixer,"all");
        assert!([Action::MacRecord,Action::Set(Setting::Night(2))].iter().all(|a|all.iter().any(|h|h.1==*a)));
        app.state.mac_tools=0;
        app.mac_edit=true;
        let editor=draw(&app,Kind::Mixer,"edit");
        assert_eq!(editor.iter().filter(|h|matches!(h.1,Action::MacEdit(Some(_)))).count(),4);
        app.mac_edit=false;
        app.set_song(&g,Some(Song {
            title:"Blue Hour".into(), artist:"Glimt".into(),playing:true,
            cover:include_bytes!("../bilder/rymden.jpg").to_vec(),source:"Music".into(),
            time:Some(crate::media::Time{at:22.,length:173.,seen:Instant::now()})
        }));
        let music=draw(&app,Kind::Music,"music");
        assert!(music.iter().any(|h|h.1==Action::Seek));
        let (w,h)=(1160.,680.);
        app.desktop_size=(w,h);
        g.screen=(w,h);
        g.load_wallpaper(&preview);
        let wallpaper=g.bitmap(&g.picture_from_file(&preview,1740,1020).unwrap()).unwrap();
        // Exercise the same per-surface screen coordinates as the Windows compositor.
        let dock_scale=1.48;
        let dock=app.size(Kind::Dock);
        let behind=g.backdrop.clone().unwrap();
        for (surface,kind) in [Kind::Dock,Kind::Mixer].into_iter().enumerate() {
            g.put_behind(&crate::glass::sample_desktop(&behind,surface,(1740,1020),[0,0,1740,1020],crate::glass::softness(kind, false)));
        }
        g.canvas(1740,1020,1.5,|g| {
            g.picture(&wallpaper,rect(0.,0.,w,h),0.,1.);
            let show=|k,x,y,s| {
                g.surface.set(match k { Kind::Dock=>Some(0),Kind::Island=>None,_=>Some(1) });
                g.smaller(x,y,s,|| {app.paint(g,k);});
                g.surface.set(None);
            };
            show(Kind::Island,0.,0.,1.);
            show(Kind::Mixer,w-app.size(Kind::Mixer).0+10.,26.,1.);
            show(Kind::Music,197.,168.,1.15);
            show(Kind::Dock,(w-dock.0*dock_scale)*0.5,h-dock.1*dock_scale,dock_scale);
        },|_,pixels| save_png(&g.images,"glimt-mac-desktop.png",1740,1020,pixels)).unwrap();
        // Close to the card, where the edge of the hill goes through its corner.
        g.origin=(300.,20.);
        g.surface.set(Some(1));
        g.put_behind(&crate::glass::sample_desktop(&behind,1,(w as i32*3,h as i32*3),[600,0,2400,1300],crate::glass::softness(Kind::Music, false)));
        g.canvas(1500,1125,3.,|g| {
            g.smaller(-300.,-20.,1.,|| g.picture(&wallpaper,rect(0.,0.,w,h),0.,1.));
            g.smaller(85.,75.,1.,|| {app.paint(g,Kind::Music);});
        },|_,pixels| save_png(&g.images,"glimt-mac-kort.png",1500,1125,pixels)).unwrap();
        g.surface.set(None);
        g.origin=(242.5,519.);
        g.canvas(1350,322,2.,|g| {
            g.smaller(-242.5,-519.,1.,|| {
                g.picture(&wallpaper,rect(0.,0.,w,h),0.,1.);
            });
            g.smaller((675.-dock.0*dock_scale)*0.5,161.-dock.1*dock_scale,dock_scale,|| {app.paint(g,Kind::Dock);});
        },|_,pixels| save_png(&g.images,"glimt-mac-closeup.png",1350,322,pixels)).unwrap();
        g.origin=(0.,0.);
        let draw = |app:&App,kind,name:&str| {
            let (w,h)=app.size(kind);
            g.canvas(w.ceil() as i32,h.ceil() as i32,1.,|g|{app.paint(g,kind);},|_,pixels|save_png(&g.images,&format!("glimt-mac-{name}.png"),w.ceil() as u32,h.ceil() as u32,pixels)).unwrap();
        };
        app.state.switch_mac();
        assert_eq!((app.state.look,app.state.wide,app.state.play), (16,2,6));
        assert!(app.state.hidden.contains(Kind::Island.name()));
        assert!(app.state.windows_start);
        app.tab = page::WALLPAPER;
        app.gallery = 2;
        app.classics = (0..crate::pictures::CLASSICS.len()).map(|i| g.bitmap(&g.picture_from_bytes(&crate::pictures::classic_bytes(i)?,376,212).ok()?).ok()).collect();
        assert!(app.classics[0].is_some()); // the other is read from Windows, if it is there
        draw(&app,Kind::Settings,"classic");
    }

    /// What a new picture behind the glass costs on this computer. Run it with --release.
    #[test]
    #[ignore]
    fn live_glass_is_quick() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        (g.light, g.bends) = ([1.0; 3], true);
        let mut state = State::new();
        state.switch_mac();
        let mut app = App::new(state, sys::now());
        (app.room, app.quick, app.control_open, app.bright) = (1200., true, true, Some(0.5));
        app.load_pins(&g, 2.22);
        let (screen, zoom) = ((2560, 1440), 1.25);
        g.screen = (2560. / zoom, 1440. / zoom);
        g.load_wallpaper("bilder/rymden.jpg");
        for kind in [Kind::Dock, Kind::Mixer, Kind::Music, Kind::Search] {
            let size = app.size(kind);
            g.origin = (200., 300.);
            let at = [250, 375, 250 + (size.0 * zoom) as i32, 375 + (size.1 * zoom) as i32];
            let behind = g.backdrop.clone().unwrap();
            let (mut made, mut painted) = (Duration::ZERO, Duration::ZERO);
            for _ in 0..40 {
                let began = Instant::now();
                let piece = crate::glass::sample_desktop(&behind, 0, screen, at, crate::glass::softness(kind, false));
                made += began.elapsed();
                let began = Instant::now();
                g.put_behind(&piece);
                g.surface.set(Some(0));
                g.canvas((size.0 * zoom) as i32, (size.1 * zoom) as i32, zoom, |g| _ = app.paint(g, kind), |_, _| Ok(())).unwrap();
                painted += began.elapsed();
            }
            println!("{kind:?}: {:.1} ms to make, {:.1} ms to paint", made.as_secs_f32() * 25., painted.as_secs_f32() * 25.);
        }
    }

    /// The dock as it is on this computer: its programs, its wallpaper and the chosen glass.
    #[test]
    #[ignore]
    fn my_dock() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let file = std::path::Path::new(&std::env::var("USERPROFILE").unwrap()).join(r".glimt\state.txt");
        let mut state = State::parse(&std::fs::read_to_string(file).unwrap());
        if !state.mac() { state.switch_mac(); }
        if let Some(n) = std::env::var("GLIMT_GLAS").ok().and_then(|n| n.parse().ok()) { state.glass = n; }
        let mut g = Gfx::new().unwrap();
        (g.light, g.bends, g.tint) = ([1.0; 3], true, TINTS[state.glass]);
        let (screen, zoom) = ((2560, 1440), 1.25 * 1.24 * state.dock as f32 / 100.0);
        g.screen = (screen.0 as f32 / zoom, screen.1 as f32 / zoom);
        g.load_wallpaper(&sys::wallpaper_path());
        let mut app = App::new(state, sys::now());
        app.room = 1200.;
        app.load_pins(&g, zoom * 1.2);
        let size = app.size(Kind::Dock);
        let (w, h) = ((size.0 * zoom) as i32, (size.1 * zoom) as i32);
        let at = [(screen.0 - w) / 2, screen.1 - h, (screen.0 + w) / 2, screen.1];
        g.put_behind(&crate::glass::sample_desktop(&g.backdrop.clone().unwrap(), 0, screen, at, crate::glass::softness(Kind::Dock, app.state.glass == 0)));
        g.surface.set(Some(0));
        g.origin = (at[0] as f32 / zoom, at[1] as f32 / zoom);
        let layer = g.canvas(w, h, zoom, |g| _ = app.paint(g, Kind::Dock), |_, p| Ok(Picture { width: w as u32, height: h as u32, pixels: p.to_vec() })).unwrap();
        g.surface.set(None);
        let layer = g.bitmap(&layer).unwrap();
        let whole = g.bitmap(&g.picture_from_file(&sys::wallpaper_path(), screen.0 as u32, screen.1 as u32).unwrap()).unwrap();
        g.canvas(w + 160, h + 60, 1., |g| {
            g.picture(&whole, rect(80. - at[0] as f32, 60. - at[1] as f32, screen.0 as f32, screen.1 as f32), 0., 1.);
            g.picture(&layer, rect(80., 60., w as f32, h as f32), 0., 1.);
        }, |_, p| save_png(&g.images, "glimt-min-docka.png", (w + 160) as u32, (h + 60) as u32, p)).unwrap();
    }

    /// Moments of a window on its way into the dock, as the genie does it.
    #[test]
    fn the_genie_in_moments() {
        use windows::Win32::Foundation::RECT;
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let g = Gfx::new().unwrap();
        let (large, icon) = (RECT { left: 40, top: 20, right: 400, bottom: 250 }, RECT { left: 260, top: 300, right: 290, bottom: 330 });
        let window = g.canvas(360, 230, 1., |g| {
            g.fill(rect(0., 0., 360., 230.), 0., tone([0.95; 3], 1.));
            g.fill(rect(0., 0., 360., 26.), 0., tone([0.80, 0.82, 0.86], 1.));
            for i in 0..7 { g.fill(rect(20., 44. + 26. * i as f32, 320. - 30. * (i % 3) as f32, 10.), 3., tone([0.25, 0.45, 0.85], 1.)); }
        }, |_, p| g.bitmap(&Picture { width: 360, height: 230, pixels: p.to_vec() })).unwrap();
        let moments = [0.0, 0.15, 0.3, 0.45, 0.6, 0.75, 0.88];
        g.canvas(440 * 4, 350 * 2, 1., |g| for (n, t) in moments.iter().enumerate() {
            let (x, y) = ((n % 4) as f32 * 440., (n / 4) as f32 * 350.);
            g.fill(rect(x, y, 436., 346.), 0., tone([0.08, 0.16, 0.30], 1.));
            g.fill(rect(x + 150., y + 296., 190., 38.), 12., white(0.22));
            for (part, place, clear) in shell::flight_out(1, 96, large, icon, 1. - t) {
                let to = rect(x + place.left as f32, y + place.top as f32, (place.right - place.left) as f32, (place.bottom - place.top) as f32);
                let (fx, fy) = ((to.right - to.left) / 360., (to.bottom - to.top) / (part.bottom - part.top).max(1) as f32);
                g.clipped(to, || g.picture(&window, rect(to.left, to.top - part.top as f32 * fy, 360. * fx, 230. * fy), 0., clear));
            }
        }, |_, p| save_png(&g.images, "glimt-mac-genie.png", 440 * 4, 350 * 2, p)).unwrap();
    }

    /// The icon of a program that starts bounces, and lies down again when its window has come.
    #[test]
    fn an_icon_bounces_until_its_window_comes() {
        let mut state = State::new();
        state.switch_mac();
        let mut app = App::new(state, sys::now());
        let item = |launch: &str| Item { pending: None, icon: None, big: None, launch: launch.into(), program: launch.into(), name: launch.into(), pinned: true, windows: vec![], lift: Spring::default(), play: Spring::default(), hop: 0.0 };
        app.items = vec![item("a"), item("b")];
        assert!(!app.bounce_on());
        app.bounce = Some(("b".into(), Instant::now() - Duration::from_millis(320)));
        assert!(app.bounce_on() && app.items[1].hop > 20.0 && app.items[0].hop == 0.0);
        app.items[1].windows.push(HWND(1 as _));
        assert!(app.bounce_on() && app.items[1].hop > 20.0, "never stops in the air");
        app.bounce = Some(("b".into(), Instant::now() - Duration::from_millis(1270)));
        assert!(app.bounce_on() && app.items[1].hop == 0.0 && app.bounce.is_none());
        // Nothing comes, and it gives up.
        app.items[1].windows.clear();
        app.bounce = Some(("b".into(), Instant::now() - Duration::from_secs(13)));
        app.items[1].hop = 5.0;
        assert!(app.bounce_on() && app.bounce.is_none());
        app.bounce = Some(("gone".into(), Instant::now()));
        assert!(app.bounce_on() && app.bounce.is_none());
    }

    /// The dock on a black desktop with a streak of light, and on a blue one with sharp shapes, with only the wallpaper behind it.
    #[test]
    fn the_dock_is_nearly_clear() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        (g.light, g.bends) = ([1.0; 3], true);
        let mut state = State::new();
        state.switch_mac();
        let mut app = App::new(state, sys::now());
        app.room = 1200.;
        let pins = [r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe", r"C:\Program Files\Google\Chrome\Application\chrome.exe", r"C:\Windows\System32\notepad.exe", r"C:\Windows\System32\cmd.exe", r"C:\Windows\System32\taskmgr.exe", r"C:\Windows\regedit.exe", r"C:\Windows\System32\mspaint.exe"];
        app.state.pins = Some(pins.iter().filter(|s| std::path::Path::new(**s).exists()).map(|s| s.to_string()).collect());
        app.load_pins(&g, 2.22);
        app.items[1].windows.push(HWND(1 as _));
        let dock = app.size(Kind::Dock);
        let (w, h, zoom) = (dock.0 + 60., 130., 2.);
        let pixels = |n: f32| (n * zoom) as i32;
        g.screen = (w, h);
        for (name, blue) in [("svart", false), ("bla", true)] {
            let scene = |g: &Gfx| {
                g.fill(rect(0., 0., w, h), 0., if blue { tone([0.02, 0.24, 0.34], 1.) } else { tone([0.; 3], 1.) });
                if blue {
                    for i in 0..4 {
                        let x = 60. + 130. * i as f32;
                        g.sheen(rect(x, 20. + 14. * i as f32, 90., 150.), 34., tone([0.72, 0.87, 0.93], 1.), tone([0.05, 0.40, 0.55], 1.), false);
                    }
                    g.shape(&[(0., 96.), (w, 60.), (w, 66.), (0., 104.)], tone([0.01, 0.05, 0.08], 1.), tone([0.01, 0.05, 0.08], 1.), false);
                } else {
                    g.shape(&[(0., 40.), (140., 96.), (190., 130.), (170., 130.), (130., 100.), (0., 60.)], tone([0.55; 3], 1.), tone([0.25; 3], 1.), false);
                }
            };
            let (wide, high) = g.small_screen();
            let picture = g.canvas(wide as i32, high as i32, wide as f32 / w, scene, |_, p| Ok(Picture { width: wide, height: high, pixels: p.to_vec() })).unwrap();
            g.set_wallpaper(Some(picture));
            // As the running dock gets it.
            let at = [pixels(30.), pixels(h - dock.1), pixels(30. + dock.0), pixels(h)];
            let at_screen = at;
            g.put_behind(&crate::glass::sample_desktop(&g.backdrop.clone().unwrap(), 0, (pixels(w), pixels(h)), at, crate::glass::softness(Kind::Dock, false)));
            g.surface.set(Some(0));
            g.origin = (30., h - dock.1);
            app.pointer = None;
            let paint = |app: &App| g.canvas(pixels(dock.0), pixels(dock.1), zoom, |g| _ = app.paint(g, Kind::Dock), |_, p| Ok(Picture { width: pixels(dock.0) as u32, height: pixels(dock.1) as u32, pixels: p.to_vec() })).unwrap();
            let plain = paint(&app);
            app.pointer = app.room.is_finite().then_some((Kind::Dock, SIDE + 6. + STEP * 2.5, DOCK_TOP + 20.));
            let layer = g.bitmap(&paint(&app)).unwrap();
            g.surface.set(None);
            // Between two apps, where the desktop is black: as light at the top as at the bottom, and hardly there.
            let at = |y: f32| plain.pixels[(pixels(DOCK_TOP + y) * pixels(dock.0) + pixels(SIDE + 6. + STEP * 6.)) as usize * 4 + 1] as i32;
            let (top, middle, bottom) = (at(12.), at(22.), at(32.));
            assert!(blue || (0..=24).contains(&middle) && (top - bottom).abs() <= 5, "{name}: {top} {middle} {bottom}");
            if !blue {
                // Whichever glass is chosen, black stays black.
                app.pointer = None;
                g.surface.set(Some(0));
                for tint in TINTS {
                    g.tint = tint;
                    g.put_behind(&crate::glass::sample_desktop(&g.backdrop.clone().unwrap(), 0, (pixels(w), pixels(h)), at_screen, crate::glass::softness(Kind::Dock, tint < 1.)));
                    let glass = g.canvas(pixels(dock.0), pixels(dock.1), zoom, |g| _ = app.paint(g, Kind::Dock), |_, p| Ok(Picture { width: pixels(dock.0) as u32, height: pixels(dock.1) as u32, pixels: p.to_vec() })).unwrap();
                    let light = glass.pixels[(pixels(DOCK_TOP + 22.) * pixels(dock.0) + pixels(SIDE + 6. + STEP * 6.)) as usize * 4 + 1];
                    // The clearest one has a thin veil of its own, or it would not be seen at all.
                    assert!(light <= if tint < 1. { 22 } else { 6 }, "grey {light} with {tint}");
                }
                g.tint = 1.0;
                g.surface.set(None);
            }
            g.canvas(pixels(w), pixels(h), zoom, |g| {
                scene(g);
                g.picture(&layer, rect(30., h - dock.1, dock.0, dock.1), 0., 1.);
            }, |_, p| save_png(&g.images, &format!("glimt-mac-docka-{name}.png"), pixels(w) as u32, pixels(h) as u32, p)).unwrap();
        }
    }

    /// Spotlight, a menu and the notifications over a page with words, dark and bright.
    #[test]
    fn panels_are_clear_glass() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.light = [1.0; 3];
        g.bends = true;
        let mut state = State::new();
        state.switch_mac();
        let mut app = App::new(state, sys::now());
        let (w, h, zoom) = (1180., 620., 1.5);
        let pixels = |n: f32| (n * zoom) as i32;
        app.desktop_size = (w, h);
        app.caret = true;
        app.menu = mac_menu(3, Some("Brave"));
        g.screen = (w, h);
        g.load_wallpaper("bilder/rymden.jpg");
        for (name, back, ink) in [("dark", 0.07, 0.95), ("light", 1.0, 0.08), ("mellan", 0.45, 0.95)] {
            let page = |g: &Gfx| {
                g.fill(rect(0., 0., w, h), 0., tone([back; 3], 1.));
                for i in 0..5 { g.text("Liquid Glass", rect(30. + 500. * (i % 2) as f32, 10. + 118. * i as f32, 620., 110.), 84., 700, Align::Left, tone([ink; 3], 1.)); }
                g.fill(rect(760., 330., 150., 150.), 75., tone([0.95, 0.25, 0.3], 1.));
                g.fill(rect(40., 420., 260., 110.), 12., tone([0.1, 0.5, 0.95], 1.));
            };
            let window = g.canvas(pixels(w) / 2, pixels(h) / 2, zoom / crate::glass::FINE as f32, page, |_, p| Ok(Picture { width: (pixels(w) / 2) as u32, height: (pixels(h) / 2) as u32, pixels: p.to_vec() })).unwrap();
            let mut layers = vec![];
            for (kind, x, y, found) in [(Kind::Search, 10., 0., 0), (Kind::Search, 10., 96., 4), (Kind::Menu, 790., 0., 0), (Kind::Notices, 300., 395., 0)] {
                app.search = Search { spotlight: true, ..Default::default() };
                for (name, path) in [("Notepad", r"C:\Windows\System32\notepad.exe"), ("Task Manager", r"C:\Windows\System32\taskmgr.exe"), ("Registry Editor", r"C:\Windows\regedit.exe"), ("Command Prompt", r"C:\Windows\System32\cmd.exe")].into_iter().take(found) {
                    app.search.query = "note".into();
                    app.search.results.push(Found { name: name.into(), target: path.into(), icon: app.icon(&g, path, 48.), symbol: "" });
                }
                app.outside = Some(Report { allowed: true, notices: vec![], ..Default::default() });
                app.pointer = (kind == Kind::Menu).then_some((kind, SIDE + 60., TOP + 6. + 28. * 1.5));
                let size = app.size(kind);
                let at = [pixels(x), pixels(y), pixels(x + size.0), pixels(y + size.1)];
                let copy = Picture { pixels: window.pixels.clone(), ..window };
                let piece = crate::glass::sample_fine(&g.backdrop.clone().unwrap(), 0, (pixels(w), pixels(h)), at, copy, [0, 0, pixels(w) / 2 * 2, pixels(h) / 2 * 2], crate::glass::softness(kind, false));
                g.keep_behind(&[]);
                g.put_behind(&piece);
                g.surface.set(Some(0));
                assert_eq!(g.day(), (name == "light") as u8 as f32, "{name}");
                g.origin = (x, y);
                let mut hits = vec![];
                let layer = g.canvas(pixels(size.0), pixels(size.1), zoom, |g| hits = app.paint(g, kind), |_, p| Ok(Picture { width: pixels(size.0) as u32, height: pixels(size.1) as u32, pixels: p.to_vec() })).unwrap();
                assert!(hits.iter().all(|(r, _)| r.left >= 0. && r.top >= 0. && r.right <= size.0 && r.bottom <= size.1), "{kind:?}");
                assert_eq!(hits.iter().filter(|hit| matches!(hit.1, Action::Result(_))).count(), found);
                layers.push((g.bitmap(&layer).unwrap(), rect(x, y, size.0, size.1)));
                g.surface.set(None);
            }
            g.origin = (0., 0.);
            g.canvas(pixels(w), pixels(h), zoom, |g| {
                page(g);
                layers.iter().for_each(|(layer, r)| g.picture(layer, *r, 0., 1.));
            }, |_, p| save_png(&g.images, &format!("glimt-mac-paneler-{name}.png"), pixels(w) as u32, pixels(h) as u32, p)).unwrap();
            g.keep_behind(&[]);
        }
    }

    /// A black window with large white words behind the dock, half of it, as somebody would pull one there.
    #[test]
    fn words_are_seen_through_the_dock() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.bends = true;
        let mut state = State::new();
        state.switch_mac();
        state.no_festive = true; // no snow in front of the words
        let mut app = App::new(state, sys::now());
        app.room = 1200.;
        app.state.pins = Some([r"C:\Windows\explorer.exe", r"C:\Windows\System32\notepad.exe", r"C:\Windows\System32\cmd.exe", r"C:\Windows\System32\taskmgr.exe", r"C:\Windows\regedit.exe"].map(String::from).to_vec());
        app.load_pins(&g, 2.22);
        for (name, zoom, back, ink) in [("dark", 1.5, 0.0, 1.0), ("light", 1.5, 1.0, 0.0), ("100", 1.0, 0.0, 1.0), ("125", 1.25, 0.0, 1.0), ("200", 2.0, 0.0, 1.0), ("klart", 2.0, 0.0, 1.0)] {
            let clear = name == "klart";
            g.tint = TINTS[!clear as usize];
            let dock = app.size(Kind::Dock);
            let (w, h) = (dock.0 + 120., 240.);
            let pixels = |n: f32| (n * zoom) as i32;
            g.screen = (w, h);
            g.load_wallpaper("bilder/rymden.jpg");
            assert!(g.backdrop.is_some());
            let words = |g: &Gfx| {
                g.fill(rect(0., 0., w * 0.8, h), 0., tone([back; 3], 1.));
                g.text("Glimt", rect(0., 122., w * 0.8, 120.), 84., 700, Align::Center, tone([ink; 3], 1.));
            };
            let half = crate::glass::FINE as f32;
            let window = g.canvas(pixels(w * 0.8) / 2, pixels(h) / 2, zoom / half, words, |_, p| Ok(Picture { width: (pixels(w * 0.8) / 2) as u32, height: (pixels(h) / 2) as u32, pixels: p.to_vec() })).unwrap();
            let at = [pixels(60.), pixels(h - dock.1), pixels(60. + dock.0), pixels(h)];
            let place = [0, 0, pixels(w * 0.8) / 2 * 2, pixels(h) / 2 * 2];
            let piece = crate::glass::sample_fine(&g.backdrop.clone().unwrap(), 0, (pixels(w), pixels(h)), at, window, place, crate::glass::softness(Kind::Dock, clear));
            g.put_behind(&piece);
            let wallpaper = g.bitmap(&g.picture_from_file("bilder/rymden.jpg", pixels(w) as u32, pixels(h) as u32).unwrap()).unwrap();
            g.surface.set(Some(0));
            g.origin = (60., h - dock.1);
            app.pointer = None;
            // The dock is made on a canvas of its own and laid over the rest, just as Windows does it.
            let layer = g.canvas(pixels(dock.0), pixels(dock.1), zoom, |g| _ = app.paint(g, Kind::Dock), |_, p| Ok(Picture { width: pixels(dock.0) as u32, height: pixels(dock.1) as u32, pixels: p.to_vec() })).unwrap();
            let layer = g.bitmap(&layer).unwrap();
            g.surface.set(None);
            g.canvas(pixels(w), pixels(h), zoom, |g| {
                g.picture(&wallpaper, rect(0., 0., w, h), 0., 1.);
                words(g);
                g.picture(&layer, rect(60., h - dock.1, dock.0, dock.1), 0., 1.);
            }, |_, p| {
                let light = |x: f32, y: f32| p[((y * zoom) as usize * pixels(w) as usize + (x * zoom) as usize) * 4 + 1] as i32;
                // Between two icons near the lower edge the words are seen, but softer than they are.
                let row: Vec<i32> = (112..(w * 0.75) as i32).map(|x| light(x as f32, h - dock.1 + DOCK_TOP + 4.)).collect();
                assert!(row.iter().max().unwrap() - row.iter().min().unwrap() > 60, "{name}: nothing of the words {row:?}");
                let (at, step) = row.windows(2).map(|p| (p[0] - p[1]).abs()).enumerate().max_by_key(|s| s.1).unwrap();
                save_png(&g.images, &format!("glimt-mac-lins-{name}.png"), pixels(w) as u32, pixels(h) as u32, p)?;
// The words end above the lower edge of the dock, so what lies there is only the window.
                let low: Vec<i32> = (112..(w * 0.75) as i32).map(|x| light(x as f32, h - AIR - 3.)).collect();
                let wrong = low.iter().map(|l| if back == 0. { *l } else { 255 - *l }).max().unwrap();
                assert!(wrong < 130, "{name}: the lower edge shows the words, {wrong}");
                if clear {
                    // As in the picture it is made after: the words are light and nearly sharp, and black is only a little lighter.
                    let (most, least) = (*row.iter().max().unwrap(), *row.iter().min().unwrap());
                    println!("white {most}, black {least}, step {step}");
                    assert!((190..=225).contains(&most) && (8..=30).contains(&least) && step > 60, "white {most}, black {least}, step {step}");
                }
                assert!(clear || step < 110, "{name}: a hard edge of {step} at {}", at + 112);
                save_png(&g.images, &format!("glimt-mac-lins-{name}.png"), pixels(w) as u32, pixels(h) as u32, p)
            }).unwrap();
            g.keep_behind(&[]);
        }
    }

    /// The shortcuts in the menus are written with the signs on the keys of a Mac.
    #[test]
    fn shortcuts_are_written_as_on_a_mac() {
        for (windows, mac) in [("Ctrl++", "⌘+"), ("Ctrl+-", "⌘−"), ("Ctrl+0", "⌘0"), ("Ctrl+Shift+N", "⇧⌘N"), ("Ctrl+Alt+T", "⌥⌘T"), ("Alt+F4", "⌥F4"), ("Alt+Space", "⌥Space"), ("F11", "F11"), ("", "")] {
            assert_eq!(mac::keys(windows), mac);
        }
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.light = [1.0; 3];
        let mut state = State::new();
        state.switch_mac();
        let mut app = App::new(state, sys::now());
        g.load_wallpaper("bilder/rymden.jpg");
        for (index, name) in [(1, "app"), (3, "redigera"), (4, "visa")] {
            app.menu = mac_menu(index, Some("Brave"));
            let (w, h) = app.size(Kind::Menu);
            g.canvas((w * 2.) as i32, (h * 2.) as i32, 2., |g| {
                g.fill(rect(0., 0., w, h), 0., tone([0.22, 0.12, 0.30], 1.));
                app.paint(g, Kind::Menu);
            }, |_, p| save_png(&g.images, &format!("glimt-mac-tangenter-{name}.png"), (w * 2.) as u32, (h * 2.) as u32, p)).unwrap();
        }
    }

    /// The windows of a program over the dock, in the macOS layout and over a page with words.
    #[test]
    fn windows_over_the_dock_are_on_glass() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        assert!(rises(3) > 8.0 && rises(4) == 0.0);
        let mut g = Gfx::new().unwrap();
        (g.light, g.bends) = ([1.0; 3], true);
        for (name, mac) in [("mac", true), ("dator", false)] {
            let mut state = State::new();
            if mac { state.switch_mac(); } else { state.wear_look(look::named("Liquid Glass").unwrap()); state.bring_glass_dock(); }
            let mut app = App::new(state, sys::now());
            app.windows = vec![(HWND(91 as _), "Roblox".into())];
            app.windows_wide = vec![picture_wide((1920, 1080))];
            let zoom = 1.5;
            let size = app.size(Kind::Windows);
            let (w, h) = (size.0 + 120., size.1 + 40.);
            let pixels = |n: f32| (n * zoom) as i32;
            g.screen = (w, h);
            g.load_wallpaper("bilder/rymden.jpg");
            let page = |g: &Gfx| {
                g.fill(rect(0., 0., w, h), 0., tone([0.10, 0.28, 0.24], 1.));
                g.fill(rect(0., 0., w * 0.5, 90.), 0., tone([0.42, 0.40, 0.46], 1.));
                g.text("Safe Zone Disabled", rect(6., 70., w, 60.), 40., 600, Align::Left, tone([1.; 3], 1.));
            };
            let window = g.canvas(pixels(w) / 2, pixels(h) / 2, zoom / 2., page, |_, p| Ok(Picture { width: (pixels(w) / 2) as u32, height: (pixels(h) / 2) as u32, pixels: p.to_vec() })).unwrap();
            let at = [pixels(60.), pixels(20.), pixels(60. + size.0), pixels(20. + size.1)];
            g.keep_behind(&[]);
            g.put_behind(&crate::glass::sample_fine(&g.backdrop.clone().unwrap(), 0, (pixels(w), pixels(h)), at, window, [0, 0, pixels(w) / 2 * 2, pixels(h) / 2 * 2], crate::glass::softness(Kind::Windows, false)));
            g.surface.set(Some(0));
            g.origin = (60., 20.);
            let layer = g.canvas(pixels(size.0), pixels(size.1), zoom, |g| _ = app.paint(g, Kind::Windows), |_, p| Ok(Picture { width: pixels(size.0) as u32, height: pixels(size.1) as u32, pixels: p.to_vec() })).unwrap();
            let layer = g.bitmap(&layer).unwrap();
            g.surface.set(None);
            let r = app.picture_place(0);
            // As close to the edge on the left as on the right and below.
            assert!((r.left - SIDE, size.0 - SIDE - r.right, size.1 - SIDE - r.bottom) == (PICTURE_EDGE, PICTURE_EDGE, PICTURE_EDGE));
            let shot = g.bitmap(&g.picture_from_bytes(crate::wallpaper::PICTURES[2], 376, 212).unwrap()).unwrap();
            g.canvas(pixels(w), pixels(h), zoom, |g| {
                page(g);
                g.picture(&layer, rect(60., 20., size.0, size.1), 0., 1.);
                g.picture(&shot, rect(60. + r.left, 20. + r.top, r.right - r.left, r.bottom - r.top), 8., 1.); // Windows puts it there
            }, |_, p| save_png(&g.images, &format!("glimt-fonster-glas-{name}.png"), pixels(w) as u32, pixels(h) as u32, p)).unwrap();
        }
    }

    /// The Liquid Glass style is the same lens without the macOS layout, as a dock by itself and as a bar from edge to edge.
    #[test]
    fn the_windows_dock_is_a_lens_too() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut state = State::parse("look Bare\n");
        let glass = look::named("Liquid Glass").unwrap();
        state.wear_look(glass);
        assert!(!state.liquid() && !state.sees());
        state.bring_glass_dock();
        assert!(state.liquid() && state.sees() && !state.through && !state.mac() && !state.mac_pointer());
        let again = State::parse(&state.to_text());
        assert!(again.liquid() && again.liquid_before == state.liquid_before && again.to_text() == state.to_text());
        assert!((again.dock, again.wide, again.play, again.flight, again.icon_look) == (120, 0, 3, 1, 0));
        // Saved with a desktop, and the style that comes after it gets back what was there before.
        assert!(state.worn(None).split('\t').any(|line| line == "glass_dock"));
        state.wear_look(look::BARE);
        assert!(state.liquid_before.is_none() && !state.worn(None).contains("glass_dock"));
        (state.through, state.dock, state.wide, state.play, state.icon_look, state.lights) = (true, 85, 2, 6, 3, true);
        let before = state.to_text();
        state.wear_look(glass);
        state.bring_glass_dock();
        assert!((state.dock, state.wide, state.play, state.lights, state.through) == (120, 0, 3, false, true));
        state.wear_look(look::BARE);
        assert_eq!(state.to_text(), before);
        // There and back through the Mac layout nothing is lost.
        let mut state = State::parse("look Liquid Glass\n");
        let before = state.to_text();
        state.switch_mac();
        assert!(state.mac_pointer() && state.sees() && State::parse(&state.to_text()).mac());
        // Turned off where it is on from the start, it stays off there and nowhere else.
        state.no_through = true;
        assert!(!state.sees() && !State::parse(&state.to_text()).sees());
        state.no_through = false;
        state.switch_mac();
        assert_eq!(state.to_text(), before);
        state.bring_glass_dock();

        let mut g = Gfx::new().unwrap();
        g.bends = true;
        let mut app = App::new(state, sys::now());
        app.state.pins = Some([r"C:\Windows\explorer.exe", r"C:\Windows\System32\notepad.exe", r"C:\Windows\System32\cmd.exe", r"C:\Windows\System32\taskmgr.exe", r"C:\Windows\regedit.exe"].map(String::from).to_vec());
        app.load_pins(&g, 2.);
        for (name, wide, back, ink) in [("svart", 0, 0.0, 1.0), ("vit", 0, 1.0, 0.0), ("bred", 1, 0.0, 1.0)] {
            let zoom = 1.5;
            app.state.wide = wide;
            app.room = 1100.;
            let dock = app.size(Kind::Dock);
            let (w, h) = (dock.0 + 80., 220.);
            let pixels = |n: f32| (n * zoom) as i32;
            g.screen = (w, h);
            g.load_wallpaper("bilder/rymden.jpg");
            let page = |g: &Gfx| {
                g.fill(rect(0., 0., w * 0.75, h), 0., tone([back; 3], 1.));
                for i in 0..4 { g.text("Glimt", rect(20. + 420. * i as f32, 104., 420., 110.), 84., 700, Align::Left, tone([ink; 3], 1.)); }
            };
            let window = g.canvas(pixels(w * 0.75) / 2, pixels(h) / 2, zoom / 2., page, |_, p| Ok(Picture { width: (pixels(w * 0.75) / 2) as u32, height: (pixels(h) / 2) as u32, pixels: p.to_vec() })).unwrap();
            let at = [pixels(40.), pixels(h - dock.1), pixels(40. + dock.0), pixels(h)];
            g.keep_behind(&[]);
            g.put_behind(&crate::glass::sample_fine(&g.backdrop.clone().unwrap(), 0, (pixels(w), pixels(h)), at, window, [0, 0, pixels(w * 0.75) / 2 * 2, pixels(h) / 2 * 2], crate::glass::softness(Kind::Dock, false)));
            g.surface.set(Some(0));
            g.origin = (40., h - dock.1);
            let layer = g.canvas(pixels(dock.0), pixels(dock.1), zoom, |g| _ = app.paint(g, Kind::Dock), |_, p| Ok(Picture { width: pixels(dock.0) as u32, height: pixels(dock.1) as u32, pixels: p.to_vec() })).unwrap();
            assert!(!g.orders.take().is_empty() && !g.light_shadow.get());
            // The same as in the macOS layout: no Start, no search and no symbols, but the settings, the downloads and the trash.
            app.pointer = None;
            // All of the glass shows what lies behind it, so nothing of the desktop comes through beside the picture.
            let middle = (pixels(DOCK_TOP + 6.) * pixels(dock.0) + pixels(dock.0 / 2.)) as usize * 4;
            assert_eq!(layer.pixels[middle + 3], 255, "{name}");
            let layer = g.bitmap(&layer).unwrap();
            g.surface.set(None);
            let wallpaper = g.bitmap(&g.picture_from_file("bilder/rymden.jpg", pixels(w) as u32, pixels(h) as u32).unwrap()).unwrap();
            g.canvas(pixels(w), pixels(h), zoom, |g| {
                g.picture(&wallpaper, rect(0., 0., w, h), 0., 1.);
                page(g);
                g.picture(&layer, rect(40., h - dock.1, dock.0, dock.1), 0., 1.);
            }, |_, p| save_png(&g.images, &format!("glimt-lins-dator-{name}.png"), pixels(w) as u32, pixels(h) as u32, p)).unwrap();
        }
    }

    /// GLIMT_PREVIEW_FILE=picture draws the desktop of the glass style over it, with headphones that have just been connected, for the page on GitHub.
    #[test]
    #[ignore = "only for looking at"]
    fn the_glass_desktop() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        (g.light, g.bends) = (WHITE, true);
        let file = std::env::var("GLIMT_PREVIEW_FILE").unwrap_or_else(|_| "bilder/hajen.jpg".into());
        let (w, h, zoom) = (1160.0, 680.0, 1.5);
        let pixels = |n: f32| (n * zoom) as i32;
        let mut state = State::new();
        state.wear_look(look::named("Liquid Glass").unwrap());
        state.bring_glass_dock();
        state.no_festive = true;
        state.pins = Some([r"C:\Windows\explorer.exe", r"C:\Windows\System32\notepad.exe", r"C:\Windows\System32\control.exe", r"C:\Windows\System32\taskmgr.exe", r"C:\Windows\regedit.exe", r"C:\Windows\System32\cmd.exe"].map(String::from).to_vec());
        let mut app = App::new(state, sys::now());
        (app.room, app.desktop_size) = (w - 40.0, (w, h));
        app.load_pins(&g, 2.22);
        app.items[1].windows.push(HWND(1 as _));
        let mut device = crate::net::made_up().devices.unwrap().remove(0);
        device.name = t("Hörlurar").into();
        let mut notice = Notice::own("Bluetooth", device.name.clone());
        notice.text = t("Ansluten").into();
        app.peek = Some(Peek { notice: Some(notice), icon: None.into(), until: Instant::now() + Duration::from_secs(60), battery: device.battery, card: true });
        app.buds = Some(buds::Card { device, since: Instant::now() - Duration::from_secs(5) });
        (app.open, app.grow) = (1.0, 1.0);
        app.pill = app.open_pill();
        g.screen = (w, h);
        g.load_wallpaper(&file);
        let wallpaper = g.bitmap(&g.picture_from_file(&file, pixels(w) as u32, pixels(h) as u32).unwrap()).unwrap();
        let whole = [0, 0, pixels(w), pixels(h)];
        g.put_behind(&crate::glass::sample_desktop(&g.backdrop.clone().unwrap(), 0, (whole[2], whole[3]), whole, crate::glass::softness(Kind::Dock, false)));
        let (island, dock, size) = (app.size(Kind::Island), app.size(Kind::Dock), 1.24);
        g.canvas(whole[2], whole[3], zoom, |g| {
            g.picture(&wallpaper, rect(0.0, 0.0, w, h), 0.0, 1.0);
            g.smaller((w - island.0) / 2.0, 6.0, 1.0, || _ = app.paint(g, Kind::Island));
            g.surface.set(Some(0));
            g.smaller((w - dock.0 * size) / 2.0, h - dock.1 * size, size, || _ = app.paint(g, Kind::Dock));
            g.surface.set(None);
        }, |_, p| save_png(&g.images, "glimt-glas-skrivbord.png", whole[2] as u32, whole[3] as u32, p)).unwrap();
    }

    /// Pictures of the user's own are shown instead of the drawn icons, come and go with their files, and fit whatever size the dock has.
    #[test]
    fn own_pictures_replace_the_drawn_icons() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let g = Gfx::new().unwrap();
        let folder = std::env::temp_dir().join(format!("glimt-ikoner-{}", std::process::id()));
        let mut own = mac_icons::Own::default();
        assert!(!own.read(&g, &folder, 1.) && !own.read(&g, &folder, 1.), "no folder");
        let shown = |own: &mac_icons::Own, icon: usize, scale: f32| {
            let size = (STEP * scale) as i32;
            g.canvas(size, size, scale, |g| own.draw(g, rect(0., 0., STEP, STEP), icon), |_, p| Ok(p.to_vec())).unwrap()
        };
        let middle = |p: &[u8], scale: f32| { let size = (STEP * scale) as usize; let i = (size / 2 * size + size / 2) * 4; [p[i], p[i + 1], p[i + 2], p[i + 3]] };
        let drawn: Vec<_> = (0..7).map(|icon| shown(&own, icon, 2.)).collect();
        assert_ne!(drawn[mac_icons::TRASH], drawn[mac_icons::FULL_TRASH]);
        std::fs::create_dir_all(&folder).unwrap();
        // Wider than it is high, which must not make it narrower or cut it.
        let red: Vec<u8> = [0, 0, 255, 255].repeat(300 * 200);
        save_png(&g.images, folder.join("trash.png").to_str().unwrap(), 300, 200, &red).unwrap();
        for scale in [1., 1.5, 2.] {
            assert!(own.read(&g, &folder, scale) && !own.read(&g, &folder, scale), "only once for every size");
            for icon in [mac_icons::TRASH, mac_icons::FULL_TRASH] {
                let p = shown(&own, icon, scale);
                assert_eq!(middle(&p, scale), [0, 0, 255, 255], "one picture is enough for both");
                let rows = p.chunks_exact((STEP * scale) as usize * 4).filter(|row| row.chunks_exact(4).any(|c| c[3] > 128)).count() as f32;
                assert!((rows - 20. * scale).abs() <= 2., "{rows} at {scale}");
            }
        }
        assert_eq!(shown(&own, mac_icons::SETTINGS, 2.), drawn[mac_icons::SETTINGS]);
        std::fs::write(folder.join("settings.png"), "no picture").unwrap();
        own.read(&g, &folder, 2.);
        assert_eq!(shown(&own, mac_icons::SETTINGS, 2.), drawn[mac_icons::SETTINGS], "a broken file leaves the drawn one");
        save_png(&g.images, folder.join("downloads.png").to_str().unwrap(), 1, 1, &[0, 0, 255, 255]).unwrap();
        assert!(own.read(&g, &folder, 2.), "a picture of one single dot");
        assert_eq!(middle(&shown(&own, mac_icons::DOWNLOADS, 2.), 2.), [0, 0, 255, 255]);
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(own.read(&g, &folder, 2.));
        assert_eq!(shown(&own, mac_icons::TRASH, 2.), drawn[mac_icons::TRASH]);
    }

    /// The icons at the end of the dock on a light, a dark and two coloured grounds, once as large as in the dock and once large.
    #[test]
    fn the_icons_of_the_dock() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let g = Gfx::new().unwrap();
        for (name, scale) in [("liten", 1.5), ("stor", 8.)] {
            let (w, h) = (7. * STEP, 4. * STEP);
            g.canvas((w * scale) as i32, (h * scale) as i32, scale, |g| {
                for (n, ground) in [[0.93, 0.94, 0.96], [0.09, 0.09, 0.11], [0.45, 0.26, 0.62], [0.72, 0.55, 0.16]].into_iter().enumerate() {
                    let y = n as f32 * STEP;
                    g.fill(rect(0., y, w, STEP), 0., tone(ground, 1.));
                    for icon in 0..7 {
                        mac_icons::Own::default().draw(g, rect(icon as f32 * STEP, y, STEP, STEP), icon);
                    }
                }
            }, |_, p| save_png(&g.images, &format!("glimt-ikoner-{name}.png"), (w * scale) as u32, (h * scale) as u32, p)).unwrap();
        }
    }

    /// Between Finder or Start and the quick settings, which only one of them has, not a pixel is different between the dock of the macOS layout and that of the style in Windows.
    #[test]
    fn the_windows_dock_is_that_of_macos_without_finder() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let zoom = 2.;
        let mut docks = vec![];
        for mac in [true, false] {
            let mut g = Gfx::new().unwrap();
            (g.light, g.bends) = ([1.0; 3], true);
            let mut state = State::new();
            if mac { state.switch_mac(); } else { state.wear_look(look::named("Liquid Glass").unwrap()); state.bring_glass_dock(); }
            state.no_festive = true; // the snow drifts by the width of the dock
            let mut app = App::new(state, sys::now());
            app.room = 1200.;
            app.state.pins = Some([r"C:\Windows\System32\notepad.exe", r"C:\Windows\System32\cmd.exe", r"C:\Windows\System32\taskmgr.exe", r"C:\Windows\regedit.exe"].map(String::from).to_vec());
            app.load_pins(&g, zoom);
            app.items[1].windows.push(HWND(1 as _));
            app.bin_full = true;
            let (w, h) = app.size(Kind::Dock);
            g.screen = (1280., 720.);
            g.set_wallpaper(Some(Picture { width: 960, height: 540, pixels: [120, 70, 40, 255].repeat(960 * 540) }));
            let at = [400, 600, 400 + (w * zoom) as i32, 600 + (h * zoom) as i32];
            g.put_behind(&crate::glass::sample_desktop(&g.backdrop.clone().unwrap(), 0, (2560, 1440), at, crate::glass::softness(Kind::Dock, false)));
            g.surface.set(Some(0));
            g.origin = (200., 300.);
            // The pointer is at the last app but one, so an icon has grown and its name shows.
            app.pointer = Some((Kind::Dock, w - if mac { 0. } else { STEP } - SIDE - 6. - STEP * 4.5 - 8., DOCK_TOP + 20.));
            let (wide, high) = ((w * zoom) as i32, (h * zoom) as i32);
            let mut hits = vec![];
            let pixels = g.canvas(wide, high, zoom, |g| hits = app.paint(g, Kind::Dock), |_, p| Ok(p.to_vec())).unwrap();
            save_png(&g.images, if mac { "glimt-docka-mac.png" } else { "glimt-docka-dator.png" }, wide as u32, high as u32, &pixels).unwrap();
            docks.push((wide as usize, high as usize, pixels, hits));
        }
        let [mac, windows] = &docks[..] else { panic!() };
        assert_eq!((windows.0 - mac.0, mac.1), ((STEP * zoom) as usize, windows.1), "only wider, by the quick settings");
        assert!(mac.3[0].1 == Action::Finder && windows.3[0].1 == Action::Search && windows.3.last().unwrap().1 == Action::Quick);
        let between = |d: &(usize, usize, Vec<u8>, Hits), end: usize| d.3[1..d.3.len() - end].iter().map(|h| h.1).collect::<Vec<_>>();
        assert_eq!(between(windows, 1), between(mac, 0));
        // From the first app as far as the round corner on the right of the narrower one.
        let (from, to) = (((SIDE + 6. + STEP) * zoom) as usize, mac.0 - ((SIDE + 24.) * zoom) as usize);
        for y in 0..mac.1 {
            let line = |d: &(usize, usize, Vec<u8>, Hits)| d.2[(y * d.0 + from) * 4..(y * d.0 + to) * 4].to_vec();
            assert!(line(mac).iter().zip(line(windows)).all(|(a, b)| a.abs_diff(b) <= 3), "line {y}");
        }
    }

    /// The glass dock has Start first and the quick settings last, over a light and a dark picture and at both sizes of dot.
    #[test]
    fn the_glass_dock_has_its_ends() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let glass = |bin: bool, mac: bool| {
            let mut state = State::new();
            if mac { state.switch_mac(); } else { state.wear_look(look::named("Liquid Glass").unwrap()); state.bring_glass_dock(); }
            state.no_bin = !bin;
            App::new(state, sys::now())
        };
        for (name, ground) in [("ljus", [232, 234, 238]), ("mork", [34, 24, 22])] {
            for scale in [1.0, 2.0] {
                let mut g = Gfx::new().unwrap();
                (g.light, g.bends, g.screen) = ([1.0; 3], true, (1280.0, 720.0));
                let mut app = glass(true, false);
                app.room = 1200.0;
                app.state.pins = Some([r"C:\Windows\System32\notepad.exe", r"C:\Windows\System32\cmd.exe", r"C:\Windows\regedit.exe"].map(String::from).to_vec());
                app.load_pins(&g, scale);
                let (w, h) = app.size(Kind::Dock);
                let [blue, green, red] = ground;
                g.set_wallpaper(Some(Picture { width: 960, height: 540, pixels: [blue, green, red, 255].repeat(960 * 540) }));
                let at = [400, 600, 400 + (w * scale) as i32, 600 + (h * scale) as i32];
                g.put_behind(&crate::glass::sample_desktop(&g.backdrop.clone().unwrap(), 0, (2560, 1440), at, crate::glass::softness(Kind::Dock, false)));
                g.surface.set(Some(0));
                g.origin = (200.0, 300.0);
                let mut hits = vec![];
                let (wide, high) = ((w * scale) as u32, (h * scale) as u32);
                g.canvas(wide as i32, high as i32, scale, |g| {
                    g.fill(rect(0.0, 0.0, w, h), 0.0, tone([red as f32 / 255.0, green as f32 / 255.0, blue as f32 / 255.0], 1.0));
                    hits = app.paint(g, Kind::Dock);
                }, |_, p| save_png(&g.images, &format!("glimt-glasdocka-andar-{name}-{scale}.png"), wide, high, p)).unwrap();
                let (first, last) = (hits[0], *hits.last().unwrap());
                assert!(first.1 == Action::Search && last.1 == Action::Quick, "{:?}", hits.iter().map(|h| h.1).collect::<Vec<_>>());
                assert!([first.0, last.0].iter().all(|r| (r.right - r.left - STEP).abs() < 0.01));
                assert!((last.0.right - (w - SIDE - 6.0)).abs() < 1.0, "it ends where the glass does: {} {w}", last.0.right);
            }
        }
        assert_eq!(glass(true, false).dock_width() - glass(false, false).dock_width(), STEP);
        let mac = glass(true, true);
        assert_eq!(glass(true, false).dock_width() - mac.dock_width(), STEP, "Start stands where Finder does, and only the quick settings are more");

        // What has no tile is in the quick settings, four of them when a program is in the background.
        let mut g = Gfx::new().unwrap();
        g.light = WHITE;
        g.hears.set(true);
        let mut app = glass(true, false);
        app.quick = true;
        app.tray = vec![Small { key: (0, 0), tip: "Program".into(), picture: None }];
        for (language, tongue) in ["en", "sv", "de", "es"].into_iter().enumerate() {
            crate::lang::choose(language);
            let (w, h) = app.size(Kind::Mixer);
            let mut hits = vec![];
            g.canvas(w as i32, h as i32, 1.0, |g| hits = app.paint(g, Kind::Mixer), |_, p| save_png(&g.images, &format!("glimt-snabbval-mer-{tongue}.png"), w as u32, h as u32, p)).unwrap();
            for action in [Action::Mixer, Action::Notices, Action::Tray, Action::Toolbox] {
                assert!(hits.iter().any(|h| h.1 == action), "{action:?}");
            }
            let bad = g.bad_texts.take();
            assert!(bad.is_empty(), "{tongue}: {bad:?}");
        }
        crate::lang::choose(0);
    }

    #[test]
    fn a_dock_of_any_length() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.light = WHITE;
        let mut app = App::new(State::new(), sys::now());
        app.state.pins = Some(["explorer.exe", "regedit.exe", "notepad.exe"].map(|f| format!(r"C:\Windows\{f}")).into());
        app.load_pins(&g, 1.0);
        app.follow_row(false);
        app.room = 900.0;
        app.status.battery = Some((100, true));
        let near = |a: f32, b: f32| (a - b).abs() < 0.01;
        let short = app.fixed_width() + app.row_width();
        assert!(app.dock_width() == short && !app.long(), "nothing is pulled out from the start");
        app.state.long = 100;
        assert!(near(app.dock_width(), app.room - 4.0), "the whole edge");
        app.state.long = 50;
        assert!(near(app.dock_width(), short + (app.room - 4.0 - short) / 2.0), "halfway");
        // Where Start begins, the apps end and the first and last symbol stand, for each position along the edge.
        let paint = |app: &App, g: &Gfx| {
            let (w, h) = app.size(Kind::Dock);
            let mut hits = vec![];
            g.canvas(w.ceil() as i32, h.ceil() as i32, 1.0, |g| hits = app.paint(g, Kind::Dock), |_, _| Ok(())).unwrap();
            hits
        };
        for long in [50, 100] {
            for along in 0..3 {
                (app.state.long, app.state.place) = (long, crate::logic::place_at(0, along));
                let hits = paint(&app, &g);
                let apps: Vec<Rect> = hits.iter().filter(|h| matches!(h.1, Action::Item(_))).map(|h| h.0).collect();
                assert!(apps.len() == 3 && apps.iter().all(|r| near(r.right - r.left, STEP)), "the icons are as they are");
                assert!(apps.windows(2).all(|p| near(p[0].right, p[1].left)), "and never pulled apart");
                let (w, start, end) = (app.size(Kind::Dock).0, hits[0].0.left, apps[2].right);
                let symbols = hits.iter().find(|h| h.1 == Action::Toolbox).unwrap().0.left;
                assert!(near(hits.last().unwrap().0.right, w - SIDE - 6.0), "the symbols are at the end of the glass");
                match along {
                    0 => assert!(near(start, SIDE + 6.0)),
                    // In the middle of the dock, unless the symbols are in the way, as in the wide one.
                    1 => {
                        let (centred, next) = ((w - (end - start)) / 2.0, symbols - app.gap() - (end - start));
                        assert!((start - centred.min(next)).abs() <= 1.0 && (long < 100 || centred < next), "{start} {centred} {next}");
                    }
                    _ => assert!((symbols - end - app.gap()).abs() <= 1.0, "{end} {symbols}"),
                }
            }
        }
        // Wide and standing docks have their own length.
        for (edge, wide) in [(0, 1), (1, 2), (2, 0), (3, 0)] {
            (app.state.place, app.state.wide, app.state.long) = (crate::logic::place_at(edge, 1), wide, 0);
            let plain = app.size(Kind::Dock);
            app.state.long = 100;
            assert!(!app.long() && app.size(Kind::Dock) == plain, "{edge} {wide}");
        }
        // Three lengths under each other on a screen of 900, which is the lighter ground.
        (app.state.place, app.state.wide) = (crate::logic::place_at(0, 1), 0);
        let across = app.room + 2.0 * SIDE + 16.0;
        let row = |app: &App, g: &mut Gfx, sheet: &mut Vec<u8>| {
            let w = app.size(Kind::Dock).0;
            let off = (across - w) / 2.0;
            g.offset = (off.round(), 8.0 - DOCK_TOP);
            let screen = rect((across - app.room) / 2.0 - off.round(), 0.0, app.room, 100.0);
            g.canvas(across as i32, 64, 1.0, |g| {
                g.fill(rect(-off.round(), 0.0, across, 100.0), 0.0, Color { r: 0.1, g: 0.1, b: 0.1, a: 1.0 });
                g.fill(screen, 0.0, Color { r: 0.45, g: 0.62, b: 0.66, a: 1.0 });
                _ = app.paint(g, Kind::Dock);
            }, |_, pixels| { sheet.extend_from_slice(pixels); Ok(()) }).unwrap();
            g.offset = (0.0, 0.0);
        };
        let mut sheet = vec![];
        for long in [0, 50, 100] {
            app.state.long = long;
            row(&app, &mut g, &mut sheet);
        }
        save_png(&g.images, "glimt-docka-langd.png", across as u32, 64 * 3, &sheet).unwrap();
        // Every style, under each other in two columns.
        app.state.long = 60;
        let rows = LOOKS.len().div_ceil(2);
        let mut sheet = vec![];
        for look in 0..LOOKS.len() {
            app.state.look = look;
            row(&app, &mut g, &mut sheet);
            assert!(near(app.dock_width(), { let short = app.fixed_width() + app.row_width(); short + (app.room - 4.0 - short) * 0.6 }), "{}", LOOKS[look].name);
        }
        let (wide, half) = (across as usize * 4, across as usize * 4 * 64 * rows);
        sheet.resize(2 * half, 0);
        let both: Vec<u8> = (0..64 * rows).flat_map(|y| [&sheet[y * wide..(y + 1) * wide], &sheet[half + y * wide..half + (y + 1) * wide]].concat()).collect();
        save_png(&g.images, "glimt-docka-langd-stilar.png", across as u32 * 2, 64 * rows as u32, &both).unwrap();
        // A program that leaves a dock at the whole edge does not change its length, and without any it is as long.
        (app.state.look, app.state.long) = (0, 100);
        let whole = app.dock_width();
        app.state.away.insert(app.items[1].program.clone());
        assert!(app.follow_row(true) && app.row_moves());
        while app.move_row(0.016) {
            assert!(near(app.dock_width(), whole));
        }
        assert!(near(app.dock_width(), whole));
        app.state.no_apps = true;
        app.follow_row(false);
        assert!(near(app.dock_width(), whole) && paint(&app, &g).iter().all(|h| !matches!(h.1, Action::Item(_))));
        // A screen too small for the dock as it is leaves it alone.
        app.room = 200.0;
        assert!(app.dock_width() == app.fixed_width() + app.row_width());
    }

    #[test]
    fn the_length_of_the_dock_has_its_row() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.light = WHITE;
        let mut app = App::new(State::new(), sys::now());
        app.room = 1600.0;
        app.tab = page::DOCK;
        // The lengths that the page offers. The page with them still fits in the panel.
        let tracked = |app: &App| {
            let (w, h) = app.size(Kind::Settings);
            let mut hits = vec![];
            g.canvas(w as i32, h as i32, 1.0, |g| hits = app.paint(g, Kind::Settings), |_, pixels| save_png(&g.images, "glimt-installningar-langd.png", w as u32, h as u32, pixels)).unwrap();
            assert!(hits.iter().all(|h| h.0.bottom <= TOP + SETTINGS.1 - if h.1 == Action::Set(Setting::Mac) { 8.0 } else { 14.0 }), "everything lies in the panel");
            let full = hits.iter().find(|h| h.1 == Action::Set(Setting::FullDock)).unwrap().0;
            assert!((full.top + full.bottom + SETTING) / 2.0 <= TOP + SETTINGS.1 - 14.0, "the plate of the last row too");
            hits.iter().any(|h| h.1 == Action::Slide(Slider::Long))
        };
        for (edge, wide) in [(0, 1), (0, 2), (2, 0), (3, 0)] {
            (app.state.place, app.state.wide) = (crate::logic::place_at(edge, 1), wide);
            assert!(!tracked(&app), "{edge} {wide}");
        }
        (app.state.place, app.state.wide) = (crate::logic::place_at(1, 1), 0);
        assert!(tracked(&app), "also at the top");
        (app.state.place, app.state.long) = (0, 35);
        assert!(tracked(&app) && [0.0, 0.35, 1.0].map(|part| Slider::Long.at(part)) == [0, 35, 100]);
        assert!(app.changed_on_page().contains(&Setting::Long(0)));
        assert!(app.back_from(Setting::Long(80)).is_some_and(|back| back.settings == [Setting::Long(35)]) && app.back_from(Setting::Long(35)).is_none());
    }

    #[test]
    fn print_screen_has_its_row() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.light = WHITE;
        let mut app = App::new(State::new(), sys::now());
        app.tab = page::WINDOWS;
        let (w, h) = app.size(Kind::Settings);
        let mut hits = vec![];
        g.canvas(w as i32, h as i32, 1.0, |g| hits = app.paint(g, Kind::Settings), |_, pixels| save_png(&g.images, "glimt-installningar-klipp.png", w as u32, h as u32, pixels)).unwrap();
        let row = hits.iter().find(|h| h.1 == Action::Set(Setting::SnipKey)).expect("the switch is on the page").0;
        assert!(row.bottom <= h - SIDE, "inside the panel");
    }

    #[test]
    fn throwing_windows_has_its_row() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.light = WHITE;
        let mut app = App::new(State::new(), sys::now());
        app.tab = page::WINDOWS;
        // Inside the panel, and it says when it cannot work.
        for (still, detail) in [(true, "Kräver att animationer är på"), (false, "Släpp det i farten, så glider det vidare och stannar mjukt")] {
            app.state.still = still;
            app.seen_rows.borrow_mut().clear();
            let (w, h) = app.size(Kind::Settings);
            let mut hits = vec![];
            g.canvas(w as i32, h as i32, 1.0, |g| hits = app.paint(g, Kind::Settings), |_, pixels| save_png(&g.images, "glimt-installningar-kasta.png", w as u32, h as u32, pixels)).unwrap();
            assert!(hits.iter().any(|h| h.1 == Action::Set(Setting::Throw)) && hits.iter().all(|h| h.0.bottom <= TOP + SETTINGS.1 - if h.1 == Action::Set(Setting::Mac) { 8.0 } else { 14.0 }));
            if still || sys::animations_on() {
                assert!(app.seen_rows.borrow().iter().any(|row| row.1 == t("Kasta fönster") && row.2 == t(detail)));
            }
        }
        assert!(app.back_from(Setting::Throw).is_some_and(|back| back.settings == [Setting::Throw]));
    }

    #[test]
    fn shelf_and_hotbar_hover() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let g = Gfx::new().unwrap();
        let mut app = App::new(State::new(), sys::now());
        app.room = 1200.0;
        app.state.hidden.insert(Kind::Island.name().into());
        app.state.wide = 1;
        app.state.look = look::named("Shelf").unwrap();
        let (w, h) = app.size(Kind::Dock);
        let render = |app: &App| {
            let mut hits = vec![];
            let pixels = g.canvas(w as i32, h as i32, 1.0, |g| hits = app.paint(g, Kind::Dock), |_, bytes| Ok(bytes.to_vec())).unwrap();
            (pixels, hits)
        };
        let alpha = |bytes: &[u8], x: f32, y: f32| bytes[4 * (y as usize * w as usize + x as usize) + 3];
        let (idle, hits) = render(&app);
        let (start, field, clock) = (hits[0].0, hits[1].0, hits.last().unwrap().0);
        let glass = alpha(&idle, field.right - 28.0, DOCK_TOP + 14.0);
        assert!((5..100).contains(&glass), "search opacity {glass}");
        assert!(alpha(&idle, clock.left + 6.0, DOCK_TOP + 10.0) <= 2);
        app.start_lift = Spring::resting(1.0);
        let (lifted, _) = render(&app);
        let region = |bytes: &[u8], r: Rect| (0..h as usize).flat_map(|y| {
            let row = y * w as usize;
            bytes[4 * (row + r.left as usize)..4 * (row + r.right as usize)].iter().copied()
        }).collect::<Vec<_>>();
        assert!(region(&lifted, start) != region(&idle, start));
        assert!(region(&lifted, field) == region(&idle, field));

        app.state.look = look::named("Hotbar").unwrap();
        let (idle, hits) = render(&app);
        let quick = hits.iter().find(|h| h.1 == Action::Quick).unwrap().0;
        app.pointer = Some((Kind::Dock, quick.left + 12.0, quick.top + 13.0));
        let (hover, _) = render(&app);
        let corner = |bytes: &[u8]| alpha(bytes, quick.left + 3.0, quick.top + 2.0);
        assert!(corner(&hover) > corner(&idle));
        // Its name shows above it, unless a panel lies there.
        let (name, side) = ((quick.left + quick.right) / 2.0, rect(0.0, -200.0, 40.0, 220.0));
        assert!(alpha(&hover, name, 17.0) > 200);
        app.over_dock = vec![side];
        assert!(alpha(&render(&app).0, name, 17.0) > 200, "one further away hides nothing");
        app.over_dock.push(rect(quick.left - 100.0, -200.0, 300.0, 220.0));
        assert_eq!(alpha(&render(&app).0, name, 17.0), 0);
        app.over_dock.clear();
        app.state.no_hover = true;
        assert_eq!(corner(&render(&app).0), corner(&idle));
    }

    /// The dock from edge to edge in every style, and over a white page.
    #[test]
    #[ignore = "only for looking at"]
    fn wide_looks() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        g.load_wallpaper(&sys::wallpaper_path());
        let mut app = App::new(State::new(), sys::now());
        g.light = WHITE;
        app.room = 1600.0;
        app.state.pins = Some(["explorer.exe", "regedit.exe", "notepad.exe"].map(|f| format!(r"C:\Windows\{f}")).into());
        app.load_pins(&g, 1.0);
        let draw = |app: &App, g: &Gfx, kind: Kind, file: &str| {
            let (w, h) = app.size(kind);
            g.canvas(w as i32, h as i32, 1.0, |g| _ = app.paint(g, kind), |_, pixels| save_png(&g.images, file, w as u32, h as u32, pixels)).unwrap();
        };
        app.state.hidden.insert(Kind::Island.name().into());
        app.items[0].windows.push(HWND(1 as _));
        app.front = HWND(1 as _);
        app.items[2].windows.push(HWND(2 as _));
        for wide in [1, 2] {
            app.state.wide = wide;
            for look in 0..LOOKS.len() {
                app.state.look = look;
                draw(&app, &g, Kind::Dock, &format!("glimt-bred-{wide}-{look}.png"));
            }
        }
        // A white page with words and pictures, made up, behind the left part of the glass.
        (app.state.wide, app.state.through, app.covered) = (0, true, true);
        let (mut page, colors) = (Picture { width: 100, height: 110, pixels: vec![255; 100 * 110 * 4] }, [[240, 120, 20], [30, 30, 220], [40, 180, 40], [20, 20, 20]]);
        for (i, pixel) in page.pixels.chunks_mut(4).enumerate() {
            let (x, y) = (i % 100, i / 100);
            if y % 4 == 0 && x % 23 > 3 || y % 30 > 18 && x > 50 {
                pixel[..3].copy_from_slice(&colors[if y % 4 == 0 && x < 51 { 3 } else { (x / 12 + y / 30) % 4 }]);
            }
        }
        for look in 0..LOOKS.len() {
            (app.state.look, g.bends) = (look, LOOKS[look].bends());
            let (w, h) = g.small_screen();
            g.set_wallpaper(g.picture_from_bytes(crate::wallpaper::PICTURES[4], w, h).ok());
            for (kind, name) in [(Kind::Dock, "docka"), (Kind::Mixer, "ljud")] {
                let (w, h) = app.size(kind);
                g.origin = ((1600.0 - w) / 2.0, 900.0 - h);
                let place = [g.origin.0 as i32, g.origin.1 as i32, (g.origin.0 + w) as i32, 900];
                for piece in crate::glass::sample(&g.backdrop.clone().unwrap(), (1600, 900), place, &page, [0, 0, 830, 900]) {
                    g.put_behind(&piece);
                }
                draw(&app, &g, kind, &format!("glimt-glas-{name}-{look}.png"));
            }
        }
    }

    /// Programs that are not on this computer, in the order of their names, with icons of Windows.
    fn sorted_programs(list: &[(&str, Option<Folder>)]) -> Vec<Program> {
        let files = ["explorer.exe", "regedit.exe", r"System32\cmd.exe", r"System32\mmc.exe", r"System32\control.exe", r"System32\charmap.exe", "notepad.exe", r"System32\mstsc.exe"];
        let icons: Vec<Option<Picture>> = files.iter().map(|f| sys::icon(&format!(r"C:\Windows\{f}"), BIG as i32).ok()).collect();
        let mut programs: Vec<Program> = list.iter().enumerate().map(|(i, (name, folder))| {
            let icon = icons[i % 8].as_ref().map(|p| Picture { width: p.width, height: p.height, pixels: p.pixels.clone() });
            Program { name: name.to_string(), target: format!(r"shell:AppsFolder\{name}"), icon, folder: *folder, tool: false }
        }).collect();
        programs.sort_by_key(|p| p.name.to_lowercase());
        programs
    }

    /// Twenty programs: three in each of six folders, two that make no folder and two in none.
    const SORTED: [(&str, Option<Folder>); 22] = {
        use Folder::*;
        [("Steam", Some(Games)), ("Roblox", Some(Games)), ("Minecraft", Some(Games)), ("Word", Some(Office)), ("Excel", Some(Office)), ("PowerPoint", Some(Office)), ("Google Chrome", Some(Web)), ("Discord", Some(Web)), ("Opera", Some(Web)), ("Spotify", Some(Media)), ("VLC", Some(Media)), ("iTunes", Some(Media)), ("WinRAR", Some(Tools)), ("Proton VPN", Some(Tools)), ("Voicemod", Some(Tools)), ("Calculator", Some(Windows)), ("Notepad", Some(Windows)), ("Settings", Some(Windows)), ("Blender", Some(Create)), ("Figma", Some(Create)), ("Comfy", None), ("3uTools", None)]
    };

    #[test]
    fn start_sorts_the_programs_into_folders() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let g = Gfx::new().unwrap();
        let mut app = App::new(State::new(), sys::now());
        let programs = sorted_programs(&SORTED);
        let tiles = |app: &App| app.search.folders.iter().map(|f| (f.id.clone(), f.members.len())).collect::<Vec<_>>();
        let named = |app: &App, id: &str| app.search.folders.iter().find(|f| f.id == id).map_or(vec![], |f| f.members.iter().map(|i| app.search.results[*i].name.clone()).collect::<Vec<_>>());

        // The list alone is what Start was before, and so is a Start with too little to sort.
        app.state.start_list = true;
        app.find(&g, &programs);
        let plain = (app.search.lines.clone(), app.search.results.len());
        assert!(app.search.folders.is_empty() && plain.1 == 22 && plain.0.iter().all(|l| l.high == LINE_HIGH && l.head.is_none()));
        app.state.start_list = false;
        let few = sorted_programs(&SORTED[..5]); // three games, two office
        app.find(&g, &few);
        assert!(app.search.folders.is_empty() && app.search.results.len() == 5 && app.search.lines.iter().all(|l| l.head.is_none()), "one folder is no folders");

        app.find(&g, &programs);
        let all = ["games", "office", "web", "media", "tools", "windows"].map(|id| (id.to_string(), 3));
        assert_eq!(tiles(&app), all, "a folder of two is not shown, and what fits nowhere is in none");
        assert_eq!(app.search.results.len(), 6 + 22);
        assert_eq!(app.search.results[0].target, "glimt-folder:games");
        assert!(app.search.lines[0].head.is_some() && app.search.lines[1].high == TILE && app.search.lines[2].head.is_some());
        let (lines, results) = (app.search.lines.clone(), app.search.results.iter().map(|r| r.target.clone()).collect::<Vec<_>>());
        app.find(&g, &programs);
        assert!(lines == app.search.lines && results.iter().eq(app.search.results.iter().map(|r| &r.target)), "found twice, the same twice");

        // The most used first in its folder.
        app.state.use_program("Word", 1);
        app.find(&g, &programs);
        assert_eq!(named(&app, "office"), ["Word", "Excel", "PowerPoint"]);

        // Down over the headings, through the list to its last line, and back to the top.
        app.choose(1, 0);
        assert!(app.search.chosen >= 6, "from the folders on into the list");
        (0..99).for_each(|_| app.choose(1, 0));
        assert!(app.search.chosen >= app.search.lines.last().unwrap().first && app.search.scroll == app.last_scroll() && app.last_scroll() > 0);
        let high: f32 = app.search.lines[app.last_scroll()..].iter().map(|l| l.high).sum();
        assert!(high <= 26.0 + 9.0 * LINE_HIGH, "the last line shows whole: {high}");
        (0..99).for_each(|_| app.choose(-1, 0));
        assert_eq!((app.search.chosen, app.search.scroll), (0, 0), "with the heading in view");
        assert!(app.scroll(2) && app.search.lines[app.search.scroll].head.is_some(), "one notch of the wheel puts the list on top");
        app.scroll(-99);

        // An open folder keeps the arrows to itself.
        app.choose(0, 1);
        let tile = app.search.chosen;
        app.open_folder(Some("office".into()));
        assert_eq!(app.search.results[app.search.chosen].name, "Word");
        assert!(app.on_top());
        app.choose(0, 9);
        assert_eq!(app.search.results[app.search.chosen].name, "PowerPoint");
        app.choose(1, 0);
        assert_eq!(app.search.results[app.search.chosen].name, "PowerPoint", "one row only");
        app.open_folder(None);
        assert_eq!((app.search.chosen, app.search.open.is_none()), (tile, true));
        app.open_folder(Some("web".into()));
        app.search.query = "w".into();
        app.find(&g, &programs);
        assert!(app.search.open.is_none(), "typing closes it");
        app.search.query.clear();

        // Where the user put a program wins, and shows however few there are.
        app.state.put("blender", "Blender", Some("office"), true);
        app.state.put("figma", "Figma", Some("none"), true);
        app.state.put("comfy", "Comfy", Some("code"), true);
        app.find(&g, &programs);
        assert_eq!(named(&app, "office").len(), 4);
        assert_eq!(named(&app, "code"), ["Comfy"]);
        assert!(named(&app, "create").is_empty());
        // After an update that moved a program it is known by its name, if only one has that.
        app.state.own = vec![("office".into(), r"c:\old\3utools.exe".into(), "3uTools".into())];
        app.find(&g, &programs);
        assert!(named(&app, "office").contains(&"3uTools".to_string()));
        let mut twins = sorted_programs(&SORTED);
        twins.insert(0, Program { name: "3uTools".into(), target: r"shell:AppsFolder\another".into(), icon: None, folder: None, tool: false });
        app.find(&g, &twins);
        assert!(!named(&app, "office").contains(&"3uTools".to_string()), "nobody knows which of the two it was");
        app.state.put("3utools", "3uTools", None, true);
        assert!(app.state.own.is_empty());

        // A folder that the user took something out of stays, and so does the row of them.
        app.state.put("steam", "Steam", Some("none"), true);
        app.find(&g, &sorted_programs(&SORTED[..6]));
        assert_eq!(tiles(&app), [("games".to_string(), 2), ("office".to_string(), 3)]);
        app.find(&g, &sorted_programs(&SORTED[1..8]));
        assert!(app.search.folders.is_empty(), "with nothing of the user's listed, two games are no folder");
        app.state.own.clear();

        // More than four rows are scrolled to.
        let many: Vec<String> = (0..40).map(|i| format!("Game {i:02}")).collect();
        let mut list: Vec<(&str, Option<Folder>)> = many.iter().map(|n| (n.as_str(), Some(Folder::Games))).collect();
        list.extend_from_slice(&SORTED[3..6]);
        list.extend_from_slice(&SORTED[6..9]);
        app.find(&g, &sorted_programs(&list));
        app.open_folder(Some("games".into()));
        (0..9).for_each(|_| app.choose(1, 0));
        assert_eq!((app.search.results[app.search.chosen].name.as_str(), app.search.inner), ("Game 35", 2));
        assert!(!app.scroll_folder(1) && app.scroll_folder(-9) && app.search.inner == 0);
    }

    /// Start with folders in every style and language, and in the states that there are. Every text has room, and the pictures are for looking at.
    #[test]
    fn folders_have_room() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        g.load_wallpaper(&sys::wallpaper_path());
        g.set_hour(16.7);
        g.origin = (400.0, 200.0);
        g.light = WHITE;
        g.hears.set(true);
        let mut app = App::new(State::new(), sys::now());
        app.state.pins = Some(["regedit.exe", r"System32\charmap.exe", "notepad.exe"].map(|f| format!(r"C:\Windows\{f}")).into());
        app.load_pins(&g, 1.0);
        let mut bad = vec![];
        let mut draw = |app: &App, g: &Gfx, file: &str| {
            let (w, h) = app.size(Kind::Search);
            let mut hits = vec![];
            g.canvas(w as i32, h as i32, 1.0, |g| hits = app.paint(g, Kind::Search), |_, pixels| save_png(&g.images, file, w as u32, h as u32, pixels)).unwrap();
            bad.extend(g.bad_texts.take().into_iter().map(|text| format!("{file} {text}")));
            assert!(hits.iter().all(|(r, _)| r.left >= 0.0 && r.top >= 0.0 && r.right <= w && r.bottom <= h), "everything fits in {file}");
            hits
        };
        let programs = sorted_programs(&SORTED);
        let said = std::cell::RefCell::new(vec![]);
        let draw_menu = |app: &App, g: &Gfx, file: &str| {
            let (w, h) = app.size(Kind::Menu);
            g.canvas(w as i32, h as i32, 1.0, |g| _ = app.paint(g, Kind::Menu), |_, pixels| save_png(&g.images, file, w as u32, h as u32, pixels)).unwrap();
            said.borrow_mut().extend(g.bad_texts.take().into_iter().map(|text| format!("{file} {text}")));
        };
        for (i, look) in LOOKS.iter().enumerate() {
            app.state.look = i;
            app.find(&g, &programs);
            let hits = draw(&app, &g, &format!("glimt-mappar-som-{}.png", look.name));
            assert_eq!(hits.iter().filter(|h| matches!(h.1, Action::Result(n) if app.search.results[n].target.starts_with(FOLDER))).count(), 6);
            app.open_folder(Some("web".into()));
            let hits = draw(&app, &g, &format!("glimt-mapp-oppen-som-{}.png", look.name));
            assert!(hits.iter().any(|h| h.1 == Action::CloseFolder) && hits.iter().any(|h| h.1 == Action::Sheet) && !hits.iter().any(|h| matches!(h.1, Action::Letter(_))), "nothing behind the folder is pressed");
            app.open_folder(None);
            app.search.closing = None;
        }
        (app.state.look, app.state.corners) = (look::named("Windows 95").unwrap(), 0);
        app.find(&g, &programs);
        draw(&app, &g, "glimt-mappar-95-raka.png");
        app.open_folder(Some("games".into()));
        draw(&app, &g, "glimt-mapp-oppen-95-raka.png");
        app.open_folder(None);
        app.search.closing = None;
        (app.state.look, app.state.corners) = (0, 1);

        // Every folder there is, which takes two rows with one of the user's choices, and one of 40 programs.
        let many: Vec<String> = (0..40).map(|i| format!("Game {i:02}")).collect();
        let mut two: Vec<(&str, Option<Folder>)> = many.iter().map(|n| (n.as_str(), Some(Folder::Games))).collect();
        two.extend_from_slice(&SORTED[3..]);
        two.extend([("Visual Studio Code", Some(Folder::Code)), ("Git Bash", Some(Folder::Code)), ("Terminal", Some(Folder::Code)), ("Canva", Some(Folder::Create))]);
        let two = sorted_programs(&two);
        for (language, name) in ["en", "sv", "de", "es"].into_iter().enumerate() {
            lang::choose(language);
            app.find(&g, &two);
            assert_eq!(app.search.folders.len(), 8);
            assert_eq!(app.search.lines.iter().filter(|l| l.high == TILE).count(), 1, "eight folders stand in one row");
            let pinned = draw(&app, &g, &format!("glimt-mappar-{name}.png")).iter().filter(|h| matches!(h.1, Action::Result(n) if n < app.search.pins)).map(|h| h.0.bottom).fold(0.0, f32::max);
            app.open_folder(Some("games".into()));
            app.scroll_folder(1);
            let hits = draw(&app, &g, &format!("glimt-mapp-oppen-40-{name}.png"));
            assert_eq!(hits.iter().filter(|h| matches!(h.1, Action::Result(_))).count(), 28, "four rows of seven");
            assert!(pinned > 0.0 && hits.iter().any(|h| h.1 == Action::Sheet && h.0.top > pinned), "the sheet leaves the pinned names whole");
            app.open_folder(None);
            app.search.closing = None;
        }
        lang::choose(0);

        // Half way out of its tile, and half way back.
        app.find(&g, &programs);
        app.open_folder(Some("office".into()));
        app.search.unfold = Spring::resting(0.35);
        draw(&app, &g, "glimt-mapp-vaxer.png");
        app.search.unfold = Spring::resting(0.8);
        draw(&app, &g, "glimt-mapp-vaxer-mer.png");
        app.open_folder(None);
        app.search.unfold = Spring::resting(0.5);
        draw(&app, &g, "glimt-mapp-stanger.png");
        g.hears.set(false);
        g.canvas(800, 800, 1.0, |g| assert!(app.grid(g, &mut vec![], rect(0.0, 0.0, 700.0, 700.0)).is_some(), "it shrinks back into its tile"), |_, _| Ok(())).unwrap();
        g.hears.set(true);
        app.search.closing = None;

        // Eight across with right angles and the letters of Windows 95.
        (app.state.look, app.state.corners) = (look::named("Windows 95").unwrap(), 0);
        for (language, name) in ["en", "sv", "de", "es"].into_iter().enumerate() {
            lang::choose(language);
            app.find(&g, &two);
            draw(&app, &g, &format!("glimt-mappar-atta-95-{name}.png"));
        }
        lang::choose(0);
        (app.state.look, app.state.corners) = (0, 1);

        // Nine take two rows: a folder opened from the second, and then scrolled to the second row and the list below.
        app.state.folders = vec![("u1".into(), "Skola och jobb".into())];
        app.state.put("comfy", "Comfy", Some("u1"), true);
        app.find(&g, &two);
        assert_eq!((app.search.folders.len(), app.search.lines.iter().filter(|l| l.high == TILE).count()), (9, 2));
        app.open_folder(Some("windows".into()));
        draw(&app, &g, "glimt-mapp-oppen-andra-raden.png");
        app.open_folder(None);
        app.search.closing = None;
        app.find(&g, &two);
        app.scroll(2);
        draw(&app, &g, "glimt-mappar-rullad.png");
        app.state.folders.clear();
        app.state.own.clear();

        // A program carried over a folder, a folder of the user's own, and the field where one is named, also with a name that is not taken.
        for (language, name) in ["en", "sv", "de", "es"].into_iter().enumerate() {
            lang::choose(language);
            app.state.folders = vec![("u1".into(), "Skola och jobb".into())];
            app.state.put("comfy", "Comfy", Some("u1"), true);
            app.find(&g, &programs);
            app.search.scroll = 0;
            assert_eq!(app.search.folders.iter().map(|f| f.id.as_str()).rev().take(2).collect::<Vec<_>>(), ["windows", "u1"], "the user's own stand before Windows");
            app.pointer = None;
            let tile = draw(&app, &g, &format!("glimt-mappar-egen-{name}.png")).iter().find(|h| matches!(h.1, Action::Result(n) if app.search.results[n].target == "glimt-folder:games")).unwrap().0;
            app.search.carried = Some(r"shell:AppsFolder\3uTools".into());
            app.pointer = Some((Kind::Search, (tile.left + tile.right) / 2.0 + 8.0, tile.top + 26.0));
            draw(&app, &g, &format!("glimt-mappar-dras-{name}.png"));
            (app.search.carried, app.pointer) = (None, None);
            for (text, bad, file) in [("", false, "namn"), ("Windows", true, "namn-fel")] {
                app.search.naming = Some(Naming { text: text.into(), of: None, programs: vec!["a".into()], bad });
                draw(&app, &g, &format!("glimt-mapp-{file}-{name}.png"));
            }
            app.search.naming = None;
            // The longest menu of folders, with the longest name a folder of the user's own can have.
            let mut menu: Vec<(&'static str, String, Action)> = Folder::ALL.iter().map(|f| ("\u{E8B7}", f.name().to_string(), Action::MoveTo(0))).collect();
            menu.push(("\u{E8B7}", "Skolarbete och projekt".into(), Action::MoveTo(0)));
            menu.push(("\u{E712}", t("Fler mappar…").into(), Action::MoveMenu(10)));
            menu.push(("\u{E8F4}", t("Ny mapp…").into(), Action::NewFolder));
            menu.push(("\u{E711}", t("Ingen mapp").into(), Action::MoveTo(0)));
            menu.push(("\u{E72C}", t("Låt den sortera sig själv").into(), Action::MoveTo(0)));
            app.menu = menu;
            draw_menu(&app, &g, &format!("glimt-mapp-meny-{name}.png"));
            app.menu = vec![("\u{E8AC}", t("Byt namn…").into(), Action::RenameFolder), ("\u{E74D}", t("Ta bort mappen").into(), Action::RemoveFolder), ("\u{E8DE}", t("Flytta till mapp…").into(), Action::MoveMenu(0))];
            draw_menu(&app, &g, &format!("glimt-mapp-meny-egen-{name}.png"));
        }
        lang::choose(0);
        app.state.folders.clear();
        app.state.own.clear();

        // With almost no programs Start is the list, and so it is before they are read.
        app.find(&g, &sorted_programs(&SORTED[..5]));
        app.search.scroll = 0; // as when Start opens
        assert!(app.search.folders.is_empty());
        draw(&app, &g, "glimt-mappar-fa.png");
        app.find(&g, &[]);
        draw(&app, &g, "glimt-mappar-inte-lasta.png");
        bad.extend(said.take());
        assert_eq!(bad, [""; 0]);
    }

    /// What painting Start costs, in thousandths of a second: the list alone, with folders, and with one on its way out of its tile.
    #[test]
    #[ignore = "only measures"]
    fn what_a_folder_costs() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        g.load_wallpaper(&sys::wallpaper_path());
        let mut app = App::new(State::new(), sys::now());
        let programs = sorted_programs(&SORTED);
        for (name, list, open) in [("the list alone", true, None), ("with folders", false, None), ("a folder half out", false, Some(0.5)), ("a folder open", false, Some(1.0))] {
            app.state.start_list = list;
            app.find(&g, &programs);
            if let Some(out) = open {
                app.open_folder(Some("web".into()));
                app.search.unfold = Spring::resting(out);
            }
            let (w, h) = app.size(Kind::Search);
            let mut times: Vec<f32> = (0..40).map(|_| {
                let mut took = 0.0;
                g.canvas(w as i32, h as i32, 1.0, |g| {
                    let began = std::time::Instant::now();
                    _ = app.paint(g, Kind::Search);
                    took = began.elapsed().as_secs_f32() * 1000.0;
                }, |_, _| Ok(())).unwrap();
                took
            }).collect();
            times.sort_by(f32::total_cmp);
            println!("{name}: {:.2} ms, at most {:.2} ms", times[20], times[39]);
            app.open_folder(None);
        }
    }

    /// What whole pictures of the parts cost, from the first line to the pixels that Windows gets.
    #[test]
    #[ignore = "only measures"]
    fn what_a_panel_costs() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        g.load_wallpaper(&sys::wallpaper_path());
        let mut app = App::new(State::new(), sys::now());
        app.load_pins(&g, 1.0);
        app.find(&g, &sorted_programs(&SORTED));
        (app.quick, app.has_mic) = (true, true);
        for scale in [1.0, 1.5, 2.0] {
            for kind in [Kind::Island, Kind::Dock, Kind::Clock, Kind::Mixer, Kind::Search, Kind::Settings] {
                let size = app.size(kind);
                let (w, h) = ((size.0 * scale) as i32, (size.1 * scale) as i32);
                let mut times: Vec<f32> = (0..200).map(|_| {
                    let began = std::time::Instant::now();
                    g.canvas(w, h, scale, |g| _ = app.paint(g, kind), |_, _| Ok(())).unwrap();
                    began.elapsed().as_secs_f32() * 1000.0
                }).collect();
                times.sort_by(f32::total_cmp);
                println!("{kind:?} {w} x {h}: {:.2} ms, 9 of 10 within {:.2}, at most {:.2}", times[100], times[180], times[199]);
            }
        }
    }

    /// The bar of the snip with each tool lit and each tile pointed, drawn as it is shown. Gives back the texts that had no room.
    fn snip_bars(app: &App, g: &Gfx, file: &str) -> Vec<String> {
        use crate::snip::{BAR, Bar, Tile, Tool};
        let (wide, high) = (BAR.0 as i32, BAR.1 as i32);
        let mut bad = vec![];
        for (lit, drawing) in [(Tool::Copy, false), (Tool::Save, false), (Tool::Pin, false), (Tool::Text, false), (Tool::Colour, false), (Tool::Copy, true), (Tool::Save, true)] {
            for pointed in [None, Some(Tile::Tool(Tool::Copy)), Some(Tile::Tool(Tool::Save)), Some(Tile::Tool(Tool::Pin)), Some(Tile::Tool(Tool::Text)), Some(Tile::Tool(Tool::Colour)), Some(Tile::All), Some(Tile::Close), Some(Tile::Pen), Some(Tile::Undo), Some(Tile::Done)] {
                let mut hits = vec![];
                g.canvas(wide, high, 1.0, |g| hits = app.snip_bar(g, &Bar { lit, pen: drawing, drawing, strokes: drawing as usize * 2, key: true, pointed }), |_, pixels| save_png(&g.images, file, wide as u32, high as u32, pixels)).unwrap();
                assert!(hits.iter().all(|(r, _)| r.left >= SIDE && r.top >= TOP && r.right <= BAR.0 - SIDE && r.bottom <= TOP + crate::snip::SHEET), "{file}");
                assert_eq!(hits.len(), if lit == Tool::Colour || drawing { if drawing { 6 } else { 7 } } else { 8 });
                bad.extend(g.bad_texts.take().into_iter().map(|text| format!("{file} {text}")));
            }
        }
        bad
    }

    /// The bar in all the styles, side by side on a middle grey, to look at.
    #[test]
    fn the_snip_bar_wears_every_style() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        g.load_wallpaper(&sys::wallpaper_path());
        g.light = [0.55, 0.78, 1.0];
        let mut app = App::new(State::new(), sys::now());
        let (wide, high) = (snip::BAR.0 as i32, snip::BAR.1 as i32);
        let rows = look::LOOKS.len().div_ceil(2) as i32;
        g.canvas(2 * wide, rows * high, 1.0, |g| {
            g.fill(rect(0.0, 0.0, (2 * wide) as f32, (rows * high) as f32), 0.0, Color { r: 0.45, g: 0.47, b: 0.5, a: 1.0 });
            for i in 0..look::LOOKS.len() {
                app.state.look = i;
                g.smaller((i as i32 % 2 * wide) as f32, (i as i32 / 2 * high) as f32, 1.0, || _ = app.snip_bar(g, &snip::Bar { lit: snip::Tool::Copy, pen: false, drawing: false, strokes: 0, key: false, pointed: Some(snip::Tile::Tool(snip::Tool::Save)) }));
            }
        }, |_, pixels| save_png(&g.images, "glimt-klipp-stilar.png", (2 * wide) as u32, (rows * high) as u32, pixels)).unwrap();
        g.hears.set(true);
        for i in 0..look::LOOKS.len() {
            app.state.look = i;
            assert_eq!(snip_bars(&app, &g, "glimt-klipp-stil.png"), Vec::<String>::new(), "style {i}");
        }
    }

    fn made_up_sounds() -> Vec<Sound> {
        [MASTER, r"C:\x\Spotify.exe", r"C:\x\Counter-Strike 2.exe", r"C:\x\Discord.exe", SYSTEM_SOUNDS].into_iter().map(|p| Sound { program: p.into(), level: 0.6, muted: p.ends_with("Discord.exe") }).collect()
    }

    fn made_up_speakers() -> Vec<Speaker> {
        ["Speakers (Realtek(R) Audio)", "Headphones (WH-1000XM4 Stereo)"].into_iter().enumerate().map(|(i, name)| Speaker { name: name.into(), id: name.into(), used: i == 0 }).collect()
    }

    /// One has the headphones, one has something that is away.
    fn made_up_routes() -> Vec<Route> {
        [(r"C:\x\Spotify.exe", "gone", "LG Monitor (HDMI)"), (r"C:\x\Counter-Strike 2.exe", "Headphones (WH-1000XM4 Stereo)", "Headphones")].into_iter().map(|(program, id, name)| Route { program: program.into(), id: id.into(), name: name.into() }).collect()
    }

    /// No text is cut or lies on another one in any language, where the words are not the same.
    #[test]
    fn every_language_has_room() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        g.load_wallpaper(&sys::wallpaper_path());
        g.light = WHITE;
        g.hears.set(true);
        let mut app = App::new(State::new(), sys::now());
        app.room = 1600.0;
        let bad = std::cell::RefCell::new(vec![]);
        let draw = |app: &App, g: &Gfx, kind: Kind, file: &str| {
            let (w, h) = app.size(kind);
            g.canvas(w as i32, h as i32, 1.0, |g| _ = app.paint(g, kind), |_, pixels| save_png(&g.images, file, w as u32, h as u32, pixels)).unwrap();
            bad.borrow_mut().extend(g.bad_texts.take().into_iter().map(|text| format!("{file} {text}")));
        };
        (app.state.night, app.state.long, app.state.clips) = (1, 35, true);
        app.quick = true;
        app.set_sounds(&g, 1.0, vec![Sound { program: MASTER.into(), level: 0.9, muted: false }]);
        (app.layouts, app.layout) = (vec![(1, "English (United Kingdom) · Svenska".into(), "EN-GB".into()), (2, "English (United States) · Svenska".into(), "EN-US".into())], 2);
        app.outside = Some(Report { wifi: Some(true), bluetooth: Some(true), allowed: true, notices: vec![] });
        app.bright = Some(0.9);
        app.has_mic = true;
        for (language, name) in ["en", "sv", "de", "es"].into_iter().enumerate() {
            lang::choose(language);
            // The microphones off: the tile, and the open island with a song and without, also while somebody listens.
            let was = (app.open, app.pill, app.mic.clone(), app.song.take());
            (app.mic_off, app.open) = (true, 1.0);
            draw(&app, &g, Kind::Mixer, &format!("glimt-snabbval-mik-av-{name}.png"));
            for (i, (mic, song)) in [(None, false), (Some("Audacity"), false), (None, true), (Some("Audacity"), true)].into_iter().enumerate() {
                app.mic = mic.map(|m| (m.into(), false));
                app.song = song.then(|| Song { title: "Creep".into(), artist: "Radiohead".into(), playing: true, cover: vec![], source: "x".into(), time: None });
                app.pill = app.open_pill();
                draw(&app, &g, Kind::Island, &format!("glimt-o-mik-av-{name}-{i}.png"));
            }
            (app.mic_off, app.open, app.pill, app.mic, app.song) = (false, was.0, was.1, was.2, was.3);
            app.awake = Some((Some(0), "15:30".into()));
            draw(&app, &g, Kind::Mixer, &format!("glimt-snabbval-vaken-{name}.png"));
            app.awake = None;
            // The headphones card, and the line when they leave.
            let was = (app.open, app.grow, app.pill);
            let device = crate::net::made_up().devices.unwrap().remove(0);
            for (connected, grow, file) in [(true, 1.0, "kort"), (false, 0.0, "rad")] {
                let mut notice = Notice::own("Bluetooth", device.name.clone());
                notice.text = t(if connected { "Ansluten" } else { "Frånkopplad" }).into();
                app.peek = Some(Peek { notice: Some(notice), icon: None.into(), until: Instant::now(), battery: None, card: connected });
                let mut now = device.clone();
                now.connected = connected;
                app.buds = Some(buds::Card { device: now, since: Instant::now() - Duration::from_secs(5) });
                (app.open, app.grow) = (1.0, grow);
                app.pill = app.open_pill();
                draw(&app, &g, Kind::Island, &format!("glimt-o-lurar-sprak-{name}-{file}.png"));
            }
            (app.peek, app.buds, app.open, app.grow, app.pill) = (None, None, was.0, was.1, was.2);
            for step in 0..GUIDE {
                app.guide = Some(step);
                draw(&app, &g, Kind::Settings, &format!("glimt-guide-{name}-{step}.png"));
            }
            app.guide = None;
            for tab in 0..page::COUNT {
                app.tab = tab;
                draw(&app, &g, Kind::Settings, &format!("glimt-installningar-{name}-{tab}.png"));
            }
            draw(&app, &g, Kind::Mixer, &format!("glimt-snabbval-{name}.png"));
            app.nearby = crate::net::made_up();
            for page in [Page::Devices, Page::New, Page::Networks] {
                app.page = Some(page);
                draw(&app, &g, Kind::Mixer, &format!("glimt-{page:?}-{name}.png"));
            }
            app.page = None;
            // The sound panel: programs with a loudspeaker of their own, one of them away, and the list of one.
            {
                (app.quick, app.speakers, app.routes) = (false, made_up_speakers(), Some(made_up_routes()));
                app.set_sounds(&g, 1.0, made_up_sounds());
                draw(&app, &g, Kind::Mixer, &format!("glimt-ljud-{name}.png"));
                app.routing = Some(r"C:\x\Spotify.exe".into());
                draw(&app, &g, Kind::Mixer, &format!("glimt-ljud-{name}-valj.png"));
                (app.quick, app.speakers, app.routes, app.routing) = (true, vec![], None, None);
                app.set_sounds(&g, 1.0, vec![Sound { program: MASTER.into(), level: 0.9, muted: false }]);
            }
            for kind in Kind::ASKED_FOR {
                draw(&app, &g, kind, &format!("glimt-widget-{kind:?}-{name}.png"));
            }
            // What has been copied: off, nothing yet, nothing that fits, nothing pinned and a long list.
            app.tools.tab = toolbox::Tab::Copied;
            for (state, on, clips, find, kind) in [("-av", false, 0, "", 0), ("-tom", true, 0, "", 0), ("-inget", true, 2, "x", 0), ("-fasta", true, 2, "", 3), ("-inga-bilder", true, 2, "", 2), ("-manga", true, 20, "", 0)] {
                (app.state.clips, app.clips, app.tools.find, app.tools.kind) = (on, (0..clips).map(|i| shell::Clip::Text(format!("Kopia {i}"))).collect(), find.into(), kind);
                draw(&app, &g, Kind::Toolbox, &format!("glimt-verktyg-Copied{state}-{name}.png"));
            }
            (app.state.clips, app.clips, app.tools.kind) = (true, vec![], 0);
            (app.tools.memory, app.tools.up, app.disks) = (((31 << 30) + (900 << 20), 128 << 30), 99 * 86_400 + 23 * 3600, ['C', 'D', 'E'].map(|letter| (letter, 0.5, 999 << 30)).into());
            // The tasks: the fullest foot, the full list and the two states without rows.
            app.tools.tab = toolbox::Tab::Todo;
            for (state, todo, file, unsaved) in [("-full", 100, toolbox::File::Ready, true), ("-nagra", 3, toolbox::File::Ready, false), ("-tom", 0, toolbox::File::Ready, false), ("-trasig", 0, toolbox::File::Broken, false)] {
                (app.tools.todo, app.tools.todo_file, app.tools.unsaved) = ((0..todo).map(|i| (i > 1, format!("Sak {i}"))).collect(), file, unsaved);
                app.tools.chosen = (todo > 0).then_some(1);
                draw(&app, &g, Kind::Toolbox, &format!("glimt-verktyg-Todo{state}-{name}.png"));
            }
            (app.tools.todo, app.tools.chosen) = (vec![], None);
            for tab in toolbox::Tab::ALL {
                app.tools.tab = *tab;
                app.timer = (language % 2 == 0).then(|| Timer { until: Instant::now() + Duration::from_secs(754), total: Duration::from_secs(1500), work: true, pause: false });
                draw(&app, &g, Kind::Toolbox, &format!("glimt-verktyg-{tab:?}-{name}.png"));
            }
            app.timer = None;
        }
        // The cleaner in the longest words: its fullest tabs and its longest question.
        for (language, name) in [(1, "sv"), (2, "de"), (3, "es")] {
            lang::choose(language);
            app.clean = Clean { rows: made_up_cleaner(&["adid"], &["app Microsoft.BingSports", "app Microsoft.ZuneVideo", "start Spotify"]), ..Default::default() };
            for tab in 0..CLEAN_TABS.len() {
                app.clean.tab = tab as u8;
                app.clean.ticked = app.level_set(1);
                draw(&app, &g, Kind::Clean, &format!("glimt-rensa-{name}-{tab}.png"));
            }
            let (title, text) = longest_question();
            app.ask = Some(Ask { title, text, yes: t("Rensa valda"), other: "" });
            assert!(app.size(Kind::Ask).1 <= 620.0, "{name} {}", app.size(Kind::Ask).1);
            draw(&app, &g, Kind::Ask, &format!("glimt-rensa-{name}-fraga.png"));
        }
        // The longest message there can be, with everything that can go wrong at once.
        lang::choose(2);
        let longest = |word: fn(&(&'static str, &'static str, &'static str, u8, &'static str)) -> &'static str| UNWANTED.iter().map(|a| t(word(a))).max_by_key(|n| n.chars().count()).unwrap().to_string();
        let failed = [(longest(|a| a.1), "Die Bereitstellung ist mit einem unbekannten Fehler fehlgeschlagen.".to_string()), (String::new(), String::new())];
        let refused = [t("Grafikkortets färdigbyggda grafik").to_string(), String::new()];
        let message = clean::summary(98, 14 << 30, true, Some(false), &failed, &refused, false, true);
        for (style, look) in [("", 0), ("95-", look::named("Windows 95").unwrap())] {
            app.state.look = look;
            app.clean = Clean { rows: made_up_cleaner(&[], &[]), message: message.clone(), ..Default::default() };
            draw(&app, &g, Kind::Clean, &format!("glimt-rensa-{style}de-langst.png"));
        }
        for (language, name) in ["en", "sv", "de", "es"].into_iter().enumerate() {
            lang::choose(language);
            app.state.look = 0;
            bad.borrow_mut().extend(snip_bars(&app, &g, &format!("glimt-klipp-balk-{name}.png")));
        }
        lang::choose(0);
        // With the pen lit, pointing at Copy says what really happens.
        g.canvas(crate::snip::BAR.0 as i32, crate::snip::BAR.1 as i32, 1.0, |g| _ = app.snip_bar(g, &snip::Bar { lit: snip::Tool::Copy, pen: true, drawing: false, strokes: 0, key: false, pointed: Some(snip::Tile::Tool(snip::Tool::Copy)) }), |_, pixels| save_png(&g.images, "glimt-klipp-balk-penna.png", crate::snip::BAR.0 as u32, crate::snip::BAR.1 as u32, pixels)).unwrap();
        let (wide, high) = (crate::snip::BAR.0 as u32, crate::snip::BAR.1 as u32);
        g.canvas(wide as i32, high as i32, 1.0, |g| _ = app.snip_bar(g, &snip::Bar { lit: snip::Tool::Copy, pen: true, drawing: true, strokes: 2, key: false, pointed: None }), |_, pixels| save_png(&g.images, "glimt-klipp-balk-ritar.png", wide, high, pixels)).unwrap();
        app.state.switch_mac();
        for (language, name) in [(1, "sv"), (2, "de"), (3, "es")] {
            lang::choose(language);
            for tab in [page::DOCK, page::COLOUR, page::MOTION, page::SCREEN, page::WALLPAPER, page::PARTS] {
                app.tab = tab;
                draw(&app, &g, Kind::Settings, &format!("glimt-settings-{name}-{tab:02}.png"));
            }
        }
        assert_eq!(*bad.borrow(), [""; 0]);
        lang::choose(1);
    }

    /// Every setting has one place in each layout, however the pages are arranged, and can be found by the words that people use.
    #[test]
    fn every_setting_has_one_place() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        for mac in [true, false] {
            let mut state = State::new();
            if mac {
                state.switch_mac();
                g.light = WHITE;
            }
            (state.night, state.wallpaper, state.paused) = (1, SCENES[3].into(), true);
            [Kind::World, Kind::Countdown, Kind::Trail].iter().for_each(|kind| _ = state.hidden.remove(kind.name()));
            state.pins = Some(vec![r"C:\Windows\explorer.exe".into()]);
            let mut app = App::new(state, sys::now());
            app.load_pins(&g, 1.0);
            (app.lock_back, app.mac_boot) = (true, None);
            app.scenes = wallpaper::PICTURES.iter().map(|p| g.bitmap(&g.picture_from_bytes(p, 376, 212).unwrap()).unwrap()).collect();
            app.pictures = vec![("Semester".into(), app.scenes.first().cloned())];
            app.classics = vec![app.scenes.first().cloned()];
            app.state.presets = vec![("Nu".into(), app.worn())];
            let (w, h) = app.size(Kind::Settings);
            let mut places: std::collections::BTreeMap<String, Vec<String>> = Default::default();
            // Each list is open once, so that what is in it is seen too.
            for (page, menu, dark) in all_pages().flat_map(|page| (0..=MENU_ALT).map(move |menu| (page, menu, menu == 0))) {
                match page {
                    Setting::Gallery(gallery) => (app.tab, app.gallery) = (page::WALLPAPER, gallery),
                    Setting::OwnReady(own) => (app.tab, app.own_ready) = (page::READY, own == 1),
                    Setting::Tab(tab) => app.tab = tab,
                    _ => unreachable!(),
                }
                app.list_open = menu;
                let mut hits = vec![];
                let file = format!("glimt-settings-{}{:02}-{}.png", if mac { "" } else { "windows-" }, app.tab, app.gallery * (app.tab == page::WALLPAPER) as usize + app.own_ready as usize * (app.tab == page::READY) as usize);
                g.canvas(w as i32, h as i32, 1.0, |g| hits = app.paint(g, Kind::Settings), |_, pixels| if dark { save_png(&g.images, &file, w as u32, h as u32, pixels) } else { Ok(()) }).unwrap();
                for (r, action) in hits {
                    assert!(r.left >= 0.0 && r.right <= w && r.bottom <= TOP + SETTINGS.1 - 8.0, "{action:?} is outside of {page:?} with list {menu}, macOS {mac}: {}", r.bottom);
                    let name = format!("{action:?}").replace("Set(", "");
                    let name = name.split(['(', ')']).next().unwrap().to_string();
                    let seen = places.entry(name).or_default();
                    let page = format!("{page:?}");
                    if !seen.contains(&page) { seen.push(page) }
                }
            }
            const EVERYWHERE: &str = "AltTab AltLook Throw SnipKey Friend Colour Glass Tweak StyleAll Theme Corners Night NightStrength Panels Pointer Screen PairWallpaper Classic Wallpaper Kinds Adjust AddPictures Picture DropPicture Picker MatchStyle Change Sound Volume Wheel Effects Ads SpotifyWeb Mixer Wide Aside Edge Along Dock FullDock Look DockSong Bin Apps App Lights Festive IconLook Behind Glance Part Clock City Countdown ClearTrail PauseTrail LockAll DesktopIcons Mouse Notices Boxes Still Pace Opening Flight Play Tap Tuck Language Start AutoUpdate WindowsKey Guide WhatsNew Quit RemoveGlimt Taskbar Tiles Clean Installed OpenText OwnLock LockPart TryLock LockPicture Through Clips Work Watch Ready Surprise Preset SavePreset OpenPreset NamePreset DropPreset SharePreset";
            for name in EVERYWHERE.split(' ').chain(if mac { "MacStatus MacEditControls" } else { "Field News Quiet GameIsland GameLoad Unfold StartView" }.split(' ')) {
                // The three that are dragged go by another name.
                let pages = if ["Dock", "Panels", "Volume"].contains(&name) { places.get("Slide") } else { places.get(name) };
                let pages = pages.unwrap_or_else(|| panic!("{name} is nowhere, macOS: {mac}"));
                let several = match name {
                    "Dock" | "Panels" | "Volume" => 3,
                    "Part" => 2, // the menu bar is a part too
                    _ => 1,
                };
                assert!(pages.len() == several, "{name} is at {pages:?}");
            }
            // The tests draw in English.
            let pages = |app: &mut App, word: &str| { app.finding = word.into(); app.found_settings().into_iter().map(|f| f.0).collect::<Vec<_>>() };
            for (word, page) in [("what's new", page::GENERAL), ("dock size", page::DOCK), ("transparent", page::COLOUR), ("dark mode", page::COLOUR), ("startup", page::GENERAL), ("uninstall", page::GENERAL), ("cursor", page::SCREEN), ("blue light", page::SCREEN), ("zoom", page::SCREEN),
                ("magnification", page::MOTION), ("auto hide", page::MOTION), ("speaker", page::SOUND), ("slideshow", page::CHANGE), ("snap", page::WINDOWS), ("switch windows", page::WINDOWS), ("clipboard", page::ADVANCED), ("lock screen", page::LOCK), ("taskbar", page::DOCK), ("christmas", page::ICONS)] {
                assert!(pages(&mut app, word).contains(&Setting::Tab(page)), "{word}: {:?}", app.found_settings());
            }
            assert_eq!(pages(&mut app, "match windows").first(), Some(&Setting::Gallery(2)), "also what is on the second page of a part");
            app.finding = "size".into();
            g.canvas(w as i32, h as i32, 1.0, |g| _ = app.paint(g, Kind::Settings), |_, pixels| save_png(&g.images, if mac { "glimt-settings-search.png" } else { "glimt-settings-windows-search.png" }, w as u32, h as u32, pixels)).unwrap();
            app.finding.clear();
            (app.tab, app.list_open, app.state.glass, app.state.dock, app.sought) = (page::DOCK, 0, 0, 133, t("Dockans storlek").into());
            g.canvas(w as i32, h as i32, 1.0, |g| _ = app.paint(g, Kind::Settings), |_, pixels| save_png(&g.images, if mac { "glimt-settings-found.png" } else { "glimt-settings-windows-found.png" }, w as u32, h as u32, pixels)).unwrap();
        }
    }

    #[test]
    fn a_line_gives_every_size_in_between() {
        for which in [Slider::Dock, Slider::Panels] {
            let (low, high) = which.range();
            let all: std::collections::BTreeSet<usize> = (0..=1000).map(|i| which.at(i as f32 / 1000.0)).collect();
            assert_eq!((all.first(), all.last(), which.at(-1.0), which.at(2.0)), (Some(&low), Some(&high), low, high));
            assert_eq!(all.len(), high - low + 1 - 4, "all but those that become the usual size");
        }
        assert_eq!([0.0, 0.52, 1.0].map(|part| Slider::Volume.at(part)), [0, 5, 10]);
    }

    #[test]
    fn panels() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        g.load_wallpaper(&sys::wallpaper_path());
        g.set_hour(16.7);
        g.origin = (400.0, 200.0);
        let mut app = App::new(State::new(), sys::now());
        app.now.wHour = 16;
        g.hears.set(true);
        let bad = std::cell::RefCell::new(vec![]);
        let draw = |app: &App, g: &Gfx, kind: Kind, file: &str| {
            let (w, h) = app.size(kind);
            let mut hits = vec![];
            g.canvas(w as i32, h as i32, 1.0, |g| hits = app.paint(g, kind), |_, pixels| save_png(&g.images, file, w as u32, h as u32, pixels)).unwrap();
            bad.borrow_mut().extend(g.bad_texts.take().into_iter().map(|text| format!("{file} {text}")));
            assert!(hits.iter().all(|(r, _)| r.left >= 0.0 && r.top >= 0.0 && r.right <= w && r.bottom <= h), "everything fits in {file}");
            // The first one at a place answers, so what lies wholly under an earlier one could never be pressed.
            for (i, (r, action)) in hits.iter().enumerate() {
                let over = hits[..i].iter().find(|(o, other)| other != action && o.left <= r.left && o.top <= r.top && o.right >= r.right && o.bottom >= r.bottom);
                assert!(over.is_none(), "{file}: {action:?} lies under {over:?}");
            }
            hits.into_iter().map(|h| h.1).collect::<Vec<_>>()
        };

        assert_eq!(snip_bars(&app, &g, "glimt-klipp-balk.png"), Vec::<String>::new());

        // Start: eight pins and twenty programs.
        let files = ["explorer.exe", "regedit.exe", r"System32\cmd.exe", r"System32\mmc.exe", r"System32\control.exe", r"System32\charmap.exe", "notepad.exe", r"System32\mstsc.exe"];
        app.state.pins = Some(files.map(|f| format!(r"C:\Windows\{f}")).into());
        app.load_pins(&g, 1.0);
        const NAMES: [&str; 20] = ["Steam", "Discord", "Word", "Spotify", "Google Chrome", "Visual Studio Code", "Roblox", "Excel", "Blender", "WinRAR", "Riot Client", "Opera GX Browser", "PowerPoint", "Python 3.12", "iTunes", "Settings", "Epic Games Launcher", "Proton VPN", "OBS Studio", "Calculator"];
        // Each its own address, as on a real computer: the icons are kept by it.
        let programs: Vec<Program> = (0..20).map(|i| Program { name: NAMES[i].into(), target: format!("test:{i}"), icon: sys::icon(&format!(r"C:\Windows\{}", files[i % 8]), BIG as i32).ok(), folder: None, tool: false }).collect();
        app.find(&g, &programs);
        assert_eq!((app.search.pins, app.search.results.len()), (8, 28));
        // From A to Z, with a line for every letter that there is, and up to three programs beside each other.
        let letters: String = app.search.lines.iter().filter_map(|l| l.letter).collect();
        let mut wanted: Vec<char> = NAMES.iter().map(|n| n.chars().next().unwrap().to_ascii_uppercase()).collect();
        (wanted.sort(), wanted.dedup());
        assert!(letters.chars().eq(wanted), "{letters}");
        app.choose(1, 0);
        assert_eq!(app.search.chosen, COLUMNS, "straight down");
        app.choose(1, 0);
        assert_eq!((app.search.chosen, app.search.scroll), (8, 0), "on to all programs");
        (0..99).for_each(|_| app.choose(1, 0));
        assert!(app.search.chosen == app.search.lines.last().unwrap().first && app.search.scroll == app.last_scroll() && app.last_scroll() > 0, "the last row is in view");
        (0..99).for_each(|_| app.choose(-1, 0));
        assert_eq!((app.search.chosen, app.search.scroll), (0, 0), "and back, with the first letter in view");
        assert!(app.scroll(1) && app.scroll(-1) && !app.scroll(-1) && app.scroll(99) && !app.scroll(1));
        let hits = draw(&app, &g, Kind::Search, "glimt-start-sist.png");
        assert!(hits.contains(&Action::Result(27)) && hits.iter().filter(|h| matches!(h, Action::Letter(_))).count() == letters.len());
        app.scroll(-99);
        let mut found = vec![];
        let (w, h) = app.size(Kind::Search);
        g.canvas(w as i32, h as i32, 1.0, |g| found = app.paint(g, Kind::Search), |_, pixels| save_png(&g.images, "glimt-start.png", w as u32, h as u32, pixels)).unwrap();
        let top = |action: Action| found.iter().find(|h| h.1 == action).map(|h| (h.0.top, h.0.bottom)).unwrap();
        assert!(top(Action::Settings) == top(Action::PowerMenu) && top(Action::Settings).0 == TOP + 14.0, "both are beside the search field");
        app.search.chosen = 0;
        // What has been copied is not listed in Start any more: the command opens the page of the tools.
        let query = std::mem::take(&mut app.search.query);
        app.search.query = "urklipp".into();
        app.find(&g, &programs);
        assert!(app.search.results.iter().any(|r| r.target == "do:tools:copied"));
        app.search.query = query.clone();
        app.state.clips = false;
        // Commands leave the first result of a search for a program as it was, and a whole word comes before the programs.
        for program in &programs {
            app.search.query = program.name.clone();
            app.find(&g, &programs);
            // "Settings" has the settings of Windows first, as before.
            let first = &app.search.results[0].target;
            assert!(*first == program.target || first.starts_with(WINDOWS_SETTINGS), "{}: {first}", program.name);
        }
        app.search.query = "nattljus".into();
        app.find(&g, &programs);
        assert_eq!(app.search.results[0].target, "do:night");
        let games = [Program { name: "Helldivers 2".into(), target: "test:hell".into(), icon: None, folder: None, tool: false }];
        app.search.query = "hell".into();
        app.find(&g, &games);
        assert_eq!([app.search.results[0].target.as_str(), app.search.results[1].target.as_str()], ["test:hell", "do:light"]);
        // The program that was meant comes first also when the word is not the first of its name, but not when it is only inside a word.
        let shop = ["Adobe Lightroom", "Clock"].map(|name| Program { name: name.into(), target: format!("test:{name}"), icon: None, folder: None, tool: false });
        for (query, first, second) in [("light", "test:Adobe Lightroom", "do:light"), ("lock", "do:lock", "test:Clock")] {
            app.search.query = query.into();
            app.find(&g, &shop);
            assert_eq!([app.search.results[0].target.as_str(), app.search.results[1].target.as_str()], [first, second]);
        }
        // A word that is only begun never comes before the search for files.
        app.search.query = "sur".into();
        app.find(&g, &[]);
        assert!(app.search.results[0].target.starts_with("search-ms:") && app.search.results.iter().any(|r| r.target == "do:surprise"));
        // What was scrolled in a list of results does not move the programs from A to Z.
        app.search.query = "?".into();
        app.find(&g, &programs);
        assert!(app.scroll(5));
        app.search.query.clear();
        app.find(&g, &programs);
        assert_eq!(app.search.scroll, 0);
        app.state.modes = vec![crate::logic::Mode { name: "jobb".into(), volume: Some(40), programs: vec!["a".into(), "b".into()] }];
        app.search.query = "?".into();
        app.find(&g, &programs);
        let all = app.search.results.len();
        app.choose(0, all as isize);
        assert!(all > ROWS && app.search.chosen == all - 1 && app.search.scroll == all - ROWS, "the list follows the choice");
        app.choose(0, -(all as isize));
        assert!(app.search.scroll == 0 && app.scroll(2) && app.scroll(-9) && app.search.scroll == 0);
        let hits = draw(&app, &g, Kind::Search, "glimt-start-kommandon.png");
        assert!(hits.contains(&Action::Result(0)) && !hits.contains(&Action::Result(ROWS)));
        (app.state.modes, app.search.query) = (vec![], query);
        app.find(&g, &programs);

        app.scenes = crate::wallpaper::PICTURES.iter().map(|p| g.bitmap(&g.picture_from_bytes(p, 376, 212).unwrap()).unwrap()).collect();
        for (tab, name) in ["fardiga", "farg", "bakgrund", "ljud", "docka", "stil", "ikoner", "on", "delar", "allmant", "windows", "klocka", "rorelse", "avancerat", "byta", "discord", "skrivbord", "notiser", "skarm", "las"].into_iter().enumerate() {
            app.tab = tab;
            app.tweaks[0] = true;
            app.state.away.extend(app.items.get(1).map(|i| i.program.clone()));
            let hits = draw(&app, &g, Kind::Settings, &format!("glimt-installningar-{name}.png"));
            assert!(hits.contains(&Action::Close(Kind::Settings)) && hits.len() > 9, "{name}");
            app.state.corners = 0;
            draw(&app, &g, Kind::Settings, &format!("glimt-installningar-{name}-raka.png"));
            app.state.corners = 1;
        }
        assert!((0..page::COUNT).all(|page| PARTS.iter().filter(|part| part.pages.iter().any(|p| p.0 == page)).count() == 1), "every page has its place in the list");
        app.state.away.clear();
        // The rows that only show when something is chosen.
        (app.tab, app.state.night, app.adjusting, app.state.wallpaper) = (page::SCREEN, 1, true, crate::wallpaper::SCENES[3].into());
        draw(&app, &g, Kind::Settings, "glimt-installningar-nattljus.png");
        app.tab = page::WALLPAPER;
        app.state.scene_looks.insert(app.state.wallpaper.clone(), [2, 0, 4, 1, 1]);
        let hits = draw(&app, &g, Kind::Settings, "glimt-installningar-justera.png");
        assert!(hits.contains(&Action::Set(Setting::SceneLook(2, 5))) && hits.contains(&Action::Set(Setting::SceneLook(3, 0))) && hits.contains(&Action::Set(Setting::SceneLook(4, 0))));
        (app.state.night, app.adjusting, app.state.wallpaper) = (0, false, String::new());
        app.state.scene_looks.clear();
        // Every page has been drawn, so every row can be found.
        app.finding = "recycle bin".into(); // the pictures are drawn in English
        let found = app.found_settings();
        assert!(found.iter().any(|f| f.0 == Setting::Tab(page::ICONS)), "{found:?}");
        app.finding = "taskbar".into();
        assert!(app.found_settings().iter().any(|f| f.0 == Setting::Tab(page::DOCK)), "the pictures can be found too");
        app.finding = "dock".into();
        let hits = draw(&app, &g, Kind::Settings, "glimt-installningar-sok.png");
        assert!(hits.contains(&Action::Set(Setting::Found(0))) && hits.contains(&Action::Set(Setting::Find)));
        app.finding = "xyzzy".into();
        assert!(app.found_settings().is_empty());
        app.finding.clear();
        // The list of the ways to move, and the advanced settings, open, in the style of the dock.
        (app.tab, app.list_open, app.state.play, app.preview.0) = (page::MOTION, MENU_PLAY, 7, Spring::resting(1.0));
        app.preview.1 = Spring::resting(0.12);
        let hits = draw(&app, &g, Kind::Settings, "glimt-installningar-rorelser.png");
        assert_eq!(hits.iter().filter(|h| matches!(h, Action::Set(Setting::Play(_)))).count(), PLAYS);
        for (menu, name) in [(MENU_ICONS, "ikonlook"), (MENU_TAP, "klick")] {
            (app.tab, app.list_open) = (if menu == MENU_TAP { page::MOTION } else { page::ICONS }, menu);
            app.preview.2 = 0.5;
            let hits = draw(&app, &g, Kind::Settings, &format!("glimt-installningar-{name}.png"));
            assert!(hits.contains(&Action::Set(if menu == MENU_TAP { Setting::Tap(4) } else { Setting::IconLook(5) })));
        }
        (app.list_open, app.state.play) = (0, 0);
        // The ways out of the island, and nine moments of each.
        (app.tab, app.list_open, app.state.play, app.state.unfold, app.preview.2) = (page::ISLAND, MENU_UNFOLD, 0, 1, 0.5);
        let hits = draw(&app, &g, Kind::Settings, "glimt-installningar-ur-on.png");
        assert_eq!(hits.iter().filter(|h| matches!(h, Action::Set(Setting::Unfold(_)))).count(), crate::shell::UNFOLDS.len());
        let moments = [0.08, 0.16, 0.25, 0.35, 0.48, 0.62, 0.8, 1.0, 1.5];
        let count = crate::shell::UNFOLDS.len();
        g.canvas(200 * moments.len() as i32, 113 * count as i32, 1.0, |g| for unfold in 0..count {
            app.state.unfold = unfold;
            let long = crate::shell::flight_time(crate::shell::UNFOLDS[unfold], app.state.pace);
            for (i, t) in moments.iter().enumerate() {
                app.unfold_picture(g, rect(i as f32 * 200.0 + 2.0, unfold as f32 * 113.0 + 2.0, 196.0, 110.0), 0.3 + long * t);
            }
        }, |_, pixels| save_png(&g.images, "glimt-ut-ur-on.png", 200 * moments.len() as u32, 113 * count as u32, pixels)).unwrap();
        // The ways the dock hides: in the settings, and moments of the real one in each.
        app.small_dock = g.canvas(460, 160, 2.0, |g| app.paint_small_dock(g), |_, pixels| g.bitmap(&Picture { width: 460, height: 160, pixels: pixels.to_vec() })).ok().map(|dock| (dock, 2.0));
        (app.tab, app.list_open, app.state.unfold, app.preview.0) = (page::MOTION, MENU_TUCK, 0, Spring::resting(0.6));
        let hits = draw(&app, &g, Kind::Settings, "glimt-installningar-gomma.png");
        assert_eq!(hits.iter().filter(|h| matches!(h, Action::Set(Setting::Tuck(_)))).count(), TUCKS);
        // The looks of Alt+Tab, in the list and moment by moment.
        (app.tab, app.list_open, app.state.alt_look, app.preview.2) = (page::WINDOWS, MENU_ALT, 1, 0.2);
        let hits = draw(&app, &g, Kind::Settings, "glimt-installningar-alttab.png");
        assert_eq!(hits.iter().filter(|h| matches!(h, Action::Set(Setting::AltLook(_)))).count(), crate::stage::LOOKS);
        g.canvas(5 * 328, 4 * 186, 1.0, |g| for look in 0..crate::stage::LOOKS {
            for (i, seconds) in [0.0, 0.2, 0.5, 0.73, 1.1].into_iter().enumerate() {
                app.alt_picture(g, rect(i as f32 * 328.0 + 4.0, look as f32 * 186.0 + 4.0, 320.0, 180.0), look, seconds);
            }
        }, |_, pixels| save_png(&g.images, "glimt-alt-val.png", 5 * 328, 4 * 186, pixels)).unwrap();
        app.state.alt_look = 0;
        let (w, h) = app.size(Kind::Dock);
        let dock = g.canvas(w as i32, h as i32, 1.0, |g| _ = app.paint(g, Kind::Dock), |_, pixels| g.bitmap(&Picture { width: w as u32, height: h as u32, pixels: pixels.to_vec() })).unwrap();
        let moments = [0.95, 0.85, 0.7, 0.55, 0.4, 0.25, 0.1];
        g.canvas(w as i32 * TUCKS as i32 / 2, (h as i32 + 6) * 7, 1.0, |g| for way in 0..TUCKS {
            for (i, t) in moments.iter().enumerate() {
                let place = rect(way as f32 * w / 2.0, i as f32 * (h + 6.0), w / 2.0 - 4.0, h);
                g.fill(place, 0.0, hex(0x5a6e82));
                g.clipped(place, || g.smaller(place.left, place.top + h / 2.0, 0.49, || g.pieces(&dock, 1.0, tuck_pieces(way, 0, (w, h), (SIDE, w - SIDE), app.look().depth() + 18.0, *t))));
            }
        }, |_, pixels| save_png(&g.images, "glimt-gomma.png", (w as i32 * TUCKS as i32 / 2) as u32, ((h as i32 + 6) * 7) as u32, pixels)).unwrap();
        (app.list_open, app.small_dock) = (0, None);
        // Start and the settings in the style of the dock, for every style that has one for them.
        for (i, look) in LOOKS.iter().enumerate() {
            (app.state.look, app.tab) = (i, page::COLOUR);
            let hits = draw(&app, &g, Kind::Settings, &format!("glimt-installningar-som-{}.png", look.name));
            assert!(hits.contains(&Action::Set(Setting::Colour(COLOURS.len() + MORE.len()))) && hits.contains(&Action::Set(Setting::StyleAll)));
            draw(&app, &g, Kind::Search, &format!("glimt-start-som-{}.png", look.name));
            draw(&app, &g, Kind::Computer, &format!("glimt-dator-som-{}.png", look.name));
        }
        app.state.look = 0;
        // With the way back there is one more card, and all of them fit.
        (app.tab, app.own_ready, app.state.mine) = (page::READY, false, "Krom|2|0|Wood|3".into());
        let (w, h) = app.size(Kind::Settings);
        let mut hits = vec![];
        g.canvas(w as i32, h as i32, 1.0, |g| hits = app.paint(g, Kind::Settings), |_, pixels| save_png(&g.images, "glimt-installningar-teman-tillbaka.png", w as u32, h as u32, pixels)).unwrap();
        assert!(hits.iter().any(|hit| hit.1 == Action::Set(Setting::Ready(READY.len())) && hit.0.bottom < h - 8.0));
        app.state.mine.clear();
        // Saved desktops: one that is worn, one whose name is being written, and one with a picture that is gone.
        (app.tab, app.own_ready, app.state.presets) = (page::READY, true, vec![]);
        assert!(draw(&app, &g, Kind::Settings, "glimt-installningar-sparade-tomt.png").contains(&Action::Set(Setting::SavePreset)));
        let evening = State { wallpaper: "Sakura".into(), look: 3, ..State::new() };
        app.state.presets = vec![("Nu".into(), app.worn()), ("Kväll med te".into(), evening.worn(None)), ("Semester".into(), State::new().worn(Some("borta")))];
        app.naming = Some((1, false));
        let hits = draw(&app, &g, Kind::Settings, "glimt-installningar-sparade.png");
        assert!([Setting::Preset(2), Setting::NamePreset(1), Setting::DropPreset(0), Setting::SharePreset(1), Setting::SavePreset, Setting::OpenPreset].iter().all(|s| hits.contains(&Action::Set(*s))));
        let one = app.state.presets[1].clone();
        app.state.presets.resize(PRESETS, one);
        assert!(!draw(&app, &g, Kind::Settings, "glimt-installningar-sparade-fullt.png").contains(&Action::Set(Setting::SavePreset)));
        (app.own_ready, app.naming) = (false, None);
        // More of the user's own pictures than there is room for, one that cannot be read, and then none at all.
        (app.tab, app.gallery, app.row, app.picture_now, app.picture_before) = (page::WALLPAPER, 1, 0, Some(1), Some(app.scenes.get(3).cloned()));
        app.pictures = (0..60).map(|i| (format!("Semester {i}{}", if i % 4 == 1 { ".mp4" } else { "" }), app.scenes.get((i * 5) % 23).cloned())).collect();
        let hits = draw(&app, &g, Kind::Settings, "glimt-installningar-egna.png");
        assert!(hits.contains(&Action::Set(Setting::Picture(0))) && hits.contains(&Action::Set(Setting::DropPicture(0))) && !hits.contains(&Action::Set(Setting::Picture(60))));
        assert!(app.scroll_page(9) && !app.scroll_page(1));
        assert!(draw(&app, &g, Kind::Settings, "glimt-installningar-egna-sist.png").contains(&Action::Set(Setting::Picture(60))));
        (app.pictures, app.picture_before) = (vec![], None);
        assert!(app.scroll_page(0));
        draw(&app, &g, Kind::Settings, "glimt-installningar-egna-tomt.png");
        // The stills, the last live wallpapers and the last styles.
        let sheet = g.picture_from_bytes(wallpaper::STILL_SHEET, wallpaper::SHEET_SIZE.0, wallpaper::SHEET_SIZE.1).unwrap();
        assert_eq!(wallpaper::stills().len().div_ceil(wallpaper::SHEET) as u32 * 135, wallpaper::SHEET_SIZE.1, "draw the sheet again with GLIMT_LOOK empty");
        assert!(wallpaper::STILLS.iter().all(|many| *many <= 8), "stills() shows at most eight of a family");
        app.load_stills(&g);
        app.scenes.clear();
        app.load_scenes(&g);
        assert!(app.stills.len() == wallpaper::stills().len() && app.scene_hues.len() == SCENES.len() && sheet.width == wallpaper::SHEET_SIZE.0);
        for (scene, colour) in [("Röd skog", "Röda"), ("Lava", "Orange och gula"), ("Bladverk", "Gröna"), ("Rymden", "Blå"), ("Sakura", "Lila och rosa"), ("Flytande guld", "Orange och gula"), ("Djungel", "Gröna"), ("Hajen", "Blå")] {
            let found = wallpaper::main_hue(&app.scene_hues[SCENES.iter().position(|s| *s == scene).unwrap()]);
            assert_eq!(wallpaper::COLOURS[found].0, colour, "{scene}");
        }
        // All of them fit at once, the stills as one for each family, and the one that is on shows its other colours.
        (app.gallery, app.still_now, app.row) = (0, Some(3), 0);
        let family = wallpaper::stills()[3].0;
        let hits = draw(&app, &g, Kind::Settings, "glimt-installningar-stilla.png");
        assert!((1..=SCENES.len()).all(|i| hits.contains(&Action::Set(Setting::Wallpaper(i)))), "every live wallpaper is in view");
        assert_eq!(hits.iter().filter(|h| matches!(h, Action::Set(Setting::StillPicture(_)))).count(), STILLS.len() + STILLS[family]);
        assert!(!hits.contains(&Action::Set(Setting::Scroll(true))) && (0..wallpaper::KINDS.len()).all(|i| hits.contains(&Action::Set(Setting::Kinds(i)))));
        assert!((1..wallpaper::KINDS.len()).all(|kind| wallpaper::motifs(kind).len() > 3), "no kind is almost empty");
        for kind in 0..wallpaper::KINDS.len() {
            app.kinds = kind;
            // Pointing at one shows it large before it is chosen.
            app.pointer = Some((Kind::Settings, 500.0, 330.0));
            draw(&app, &g, Kind::Settings, &format!("glimt-installningar-slag-{kind}.png"));
        }
        // By colour: only those, in every kind something, and a family shows the picture that has it.
        for (kind, colour) in (0..wallpaper::KINDS.len()).flat_map(|k| (0..wallpaper::COLOURS.len()).map(move |c| (k, c))) {
            (app.kinds, app.colour) = (kind, Some(colour));
            assert!(!app.motifs_shown().is_empty(), "{kind} {colour}");
        }
        (app.kinds, app.colour, app.row, app.pointer) = (0, Some(0), 0, None);
        let red = app.motifs_shown();
        assert!(red.len() < wallpaper::motifs(0).len() && red.iter().all(|m| app.hues_of(*m).iter().any(|(_, h)| wallpaper::main_hue(h) == 0)));
        let hits = draw(&app, &g, Kind::Settings, "glimt-farg.png");
        assert!((0..wallpaper::COLOURS.len()).all(|c| hits.contains(&Action::Set(Setting::Hue(c)))));
        for motif in red {
            let Motif::Still(family) = motif else { continue };
            assert!(wallpaper::main_hue(&app.still_hues[app.card_still(family)]) == 0 && hits.contains(&Action::Set(Setting::StillPicture(app.card_still(family)))));
        }
        for (name, look, language, colour) in [("95", LOOKS.iter().position(|l| l.name == "Windows 95").unwrap(), 0, 3), ("tyska", 0, 2, 1)] {
            (app.state.look, app.state.language, app.colour) = (look, language, Some(colour));
            crate::lang::choose(language);
            app.pointer = Some((Kind::Settings, 500.0, 330.0));
            draw(&app, &g, Kind::Settings, &format!("glimt-farg-{name}.png"));
        }
        (app.state.look, app.state.language, app.colour, app.pointer) = (0, 0, None, None);
        crate::lang::choose(0);
        (app.kinds, app.pointer) = (0, None);
        assert!(App::still_named(":4-0").is_some() && App::still_named("4-0").is_none() && App::still_named(":99-0").is_none());
        let worn = app.worn();
        assert_eq!(State::from_worn(&worn).1.and_then(App::still_named), Some(3), "a saved desktop remembers its still");
        app.still_now = None;
        app.row = 0;

        // The widgets that came later, first without anything to show.
        app.desktop_read = true;
        for kind in Kind::ASKED_FOR {
            draw(&app, &g, kind, &format!("glimt-widget-{kind:?}-tom.png"));
        }
        app.look_up_often(&g, 30.0, &programs);
        assert!(app.often.is_empty(), "nothing has been used");
        app.state.used = (0..12).map(|i| (NAMES[i].to_lowercase(), (1, i as u32))).collect();
        app.look_up_often(&g, 30.0, &programs);
        assert!(app.often.len() == OFTEN && app.often[0].name == NAMES[11], "the most used comes first");
        assert!(app.often.iter().all(|f| f.icon.is_none()), "nothing waits for the icons");
        assert!(app.take_late(&g).contains(&Kind::Often) && app.often.iter().all(|f| f.icon.is_some()) && app.take_late(&g).is_empty());
        app.disks = vec![('C', 0.41, 611 << 30), ('D', 0.96, 1400 << 30)];
        (app.cpu, app.ram) = (31.0, 58.0);
        app.loads = (0..LOADS).map(|i| (20.0 + 18.0 * (i as f32 * 0.4).sin() + (i * 7 % 13) as f32, 55.0 + (i / 20) as f32)).collect();
        app.photo = app.scenes.get(10).cloned();
        app.set_song(&g, Some(Song { title: "En ganska lång låttitel".into(), artist: "Artisten".into(), playing: true, cover: vec![], source: "Chrome".into(), time: Some(crate::media::Time { at: 63.0, seen: Instant::now(), length: 201.0 }) }));
        for kind in Kind::ASKED_FOR {
            draw(&app, &g, kind, &format!("glimt-widget-{kind:?}.png"));
        }
        assert!(draw(&app, &g, Kind::Music, "glimt-widget-Music.png").contains(&Action::Media(Command::Toggle)));
        app.set_song(&g, None);

        app.wave = (0..2 * WAVE).map(|i| ((i as f32 * 0.7).sin() * 0.5 + 0.5) * 0.6).collect();
        for clock in 1..=CLOCKS {
            app.state.clock = clock;
            draw(&app, &g, Kind::Clock, &format!("glimt-klocka-{clock}.png"));
        }
        app.menu = vec![("\u{E711}", "Stäng Google Chrome".into(), Action::CloseProgram), ("\u{E718}", "Fäst i dockan".into(), Action::Pin(true)), ("\u{E713}", "Inställningar".into(), Action::Settings), ("\u{E7E8}", "Avsluta Glimt".into(), Action::Quit)];
        draw(&app, &g, Kind::Menu, "glimt-meny.png");
        // In the middle of a puff and of another program on its way in, in other places and styles.
        let (plain, gone) = ((app.state.place, app.state.wide, app.state.look), app.items[1].program.clone());
        for (file, edge, wide, look) in [("sidan", 2, 0, 0), ("hoger", 3, 0, 1), ("bred", 0, 2, 0), ("stil3", 0, 0, 3), ("stil5", 0, 0, 5), ("hylla", 0, 0, LOOKS.iter().position(|look| look.shape == Shape::Shelf).unwrap())] {
            (app.state.place, app.state.wide, app.state.look) = (crate::logic::place_at(edge, 1), wide, look);
            app.follow_row(false);
            app.state.away.insert(gone.clone());
            app.follow_row(true);
            (0..9).for_each(|_| _ = app.move_row(0.016));
            assert!(app.row_moves());
            draw(&app, &g, Kind::Dock, &format!("glimt-puff-{file}.png"));
            app.state.away.remove(&gone);
        }
        (app.state.place, app.state.wide, app.state.look) = plain;
        app.follow_row(false);
        // The ring of wallpapers: the slices go round clockwise from the top, and the middle picks nothing.
        assert_eq!((ring_slice(0.0, -200.0), ring_slice(173.0, -100.0), ring_slice(20.0, 200.0), ring_slice(-173.0, -100.0), ring_slice(20.0, 30.0)), (Some(0), Some(1), Some(3), Some(6), None));
        assert!((0..RING).all(|slice| ring_scenes(slice).len() > 3), "every slice has wallpapers to turn through");
        let (menu, pointer) = (std::mem::take(&mut app.menu), app.pointer);
        app.ring = Some(Ring { shown: [0, 2, 0, 1, 0, 0, 0] });
        app.pointer = Some((Kind::Menu, SIDE + RING_SIZE / 2.0 + 160.0, TOP + RING_SIZE / 2.0 - 90.0));
        assert_eq!(app.ring_pointed(), Some(1));
        assert_eq!(app.ring_scene(1), Some(ring_scenes(1)[2]));
        assert_eq!(draw(&app, &g, Kind::Menu, "glimt-ring.png"), [Action::RingPick]);
        // The row of them: at rest, on its way, and in a light style.
        let look = app.state.look;
        (app.ring, app.strip, app.pointer) = (None, Some(Strip::new(Some(2))), None);
        let all = app.strip.as_ref().unwrap().order.clone();
        assert!((0..SCENES.len()).all(|scene| all.iter().filter(|s| **s == scene).count() == 1), "each is there once");
        assert_eq!(app.strip.as_ref().unwrap().scene(app.strip.as_ref().unwrap().chosen), 2);
        for (file, by, look) in [("stilla", 0.0, look), ("rullar", 0.45, look), ("ljus", 0.0, LOOKS.iter().position(|l| l.name == "Soft").unwrap())] {
            app.state.look = look;
            let strip = app.strip.as_mut().unwrap();
            strip.at = Spring::resting(strip.chosen as f32 - by);
            let hits = draw(&app, &g, Kind::Menu, &format!("glimt-bildrad-{file}.png"));
            assert!(hits[0] == Action::StripKeep && hits.iter().filter(|h| matches!(h, Action::StripTo(_))).count() >= 4);
        }
        app.state.look = look;
        for (picker, name) in PICKERS.iter().enumerate().skip(2) {
            app.state.picker = picker;
            for (file, by) in [("stilla", 0.0), ("rullar", 0.45)] {
                let strip = app.strip.as_mut().unwrap();
                strip.at = Spring::resting(strip.chosen as f32 - by);
                let hits = draw(&app, &g, Kind::Menu, &format!("glimt-byte-{picker}-{file}.png"));
                assert!(hits[0] == Action::StripKeep && hits.iter().filter(|h| matches!(h, Action::StripTo(_))).count() >= 4, "{name}");
            }
        }
        // The words are light on their dark plates, also in a style with dark ones.
        let all_same = std::mem::replace(&mut app.state.style_all, true);
        app.state.look = LOOKS.iter().position(|l| l.name == "Soft").unwrap();
        for picker in [0, 2, 3, 4] {
            app.state.picker = picker;
            let strip = if picker == 0 { app.ring = Some(Ring { shown: [0; RING] }); app.strip.take() } else { None };
            let (wide, high) = app.size(Kind::Menu);
            let words = if picker == 0 { rect(wide / 2.0 - 60.0, TOP + RING_SIZE / 2.0 - 10.0, 120.0, 20.0) } else { rect(wide / 2.0 - 170.0, TOP + stage(picker).1 - 44.0, 340.0, 38.0) };
            let light = g.canvas(wide as i32, high as i32, 1.0, |g| _ = app.paint(g, Kind::Menu), |_, pixels| {
                Ok((words.top as usize..words.bottom as usize).flat_map(|y| (words.left as usize..words.right as usize).map(move |x| (y * wide as usize + x) * 4)).filter(|i| pixels[*i..*i + 3].iter().all(|c| *c > 150)).count())
            }).unwrap();
            assert!(light > 60, "picker {picker}: {light}");
            (app.ring, app.strip) = (None, strip.or(app.strip.take()));
        }
        draw(&app, &g, Kind::Menu, "glimt-byte-ljus.png");
        (app.state.look, app.state.style_all) = (look, all_same);
        app.state.picker = 0;
        (app.ring, app.strip, app.menu, app.pointer) = (None, None, menu, pointer);
        app.ask = Some(Ask { title: "Stänga av datorn?".into(), text: "Program med osparat arbete får fråga först.".into(), yes: t("Stäng av"), other: "" });
        assert!(draw(&app, &g, Kind::Ask, "glimt-fraga.png") == [Action::No, Action::Yes], "the careful answer first");

        app.ask = Some(Ask { title: "Spara ändringarna i Inköp.txt?".into(), text: "Annars försvinner det du har skrivit sedan du sparade senast.".into(), yes: t("Spara"), other: t("Spara inte") });
        assert!(draw(&app, &g, Kind::Ask, "glimt-spara.png") == [Action::No, Action::Yes, Action::Other]);
        draw(&app, &g, Kind::Notices, "glimt-aviseringar.png");
        let notice = Notice::made_up;
        app.outside = Some(Report { wifi: Some(true), bluetooth: Some(false), allowed: true, notices: vec![notice("Discord", "Exempelserver", "Det här är en påhittad avisering", "nu"), notice("Kalender", "Möte", "Börjar om en kvart", "12 min")] });
        draw(&app, &g, Kind::Notices, "glimt-aviseringar.png");
        app.set_sounds(&g, 1.0, vec![Sound { program: MASTER.into(), level: 0.6, muted: false }]);
        assert!(draw(&app, &g, Kind::Mixer, "glimt-ljud-ensamt.png").contains(&Action::Close(Kind::Mixer)), "the sound panel can always be closed");
        app.quick = true;
        (app.layouts, app.layout) = (vec![(1, "English (United Kingdom) · Svenska".into(), "EN-GB".into()), (2, "English (United States) · Svenska".into(), "EN-US".into())], 2);
        let hits = draw(&app, &g, Kind::Mixer, "glimt-snabbval.png");
        assert!(hits.len() >= 3 && hits.contains(&Action::Close(Kind::Mixer)), "the radios are in a panel of their own");
        assert!(hits.contains(&Action::Keyboard(true)) && hits.contains(&Action::Mixer) && !hits.contains(&Action::Bright), "a screen that does not answer has no bar");
        // Everything at once, and as little as there can be.
        let all = (app.state.look, app.bright.replace(0.35), app.timer.take(), app.song.take(), app.state.night);
        app.set_song(&g, Some(Song { title: "En ganska lång låttitel som inte får plats".into(), artist: "Artisten".into(), playing: true, cover: vec![], source: "Chrome".into(), time: None }));
        for look in 0..LOOKS.len() {
            (app.state.look, app.state.night) = (look, look % 3);
            let hits = draw(&app, &g, Kind::Mixer, &format!("glimt-center-{look}.png"));
            assert!([Action::Bright, Action::Level(0), Action::Mute(0), Action::Media(Command::Toggle), Action::Snip(snip::Tool::Copy), Action::Snip(snip::Tool::Text), Action::Power(Power::Off)].iter().all(|a| hits.contains(a)));
        }
        app.state.look = all.0;
        app.timer = Some(Timer { until: Instant::now() + Duration::from_secs(754), total: Duration::from_secs(900), work: false, pause: false });
        app.song = None;
        (app.bright, app.layouts) = (None, vec![]);
        let channels = std::mem::take(&mut app.mixer);
        let hits = draw(&app, &g, Kind::Mixer, "glimt-center-litet.png");
        assert!(!hits.contains(&Action::Timer(0)) && !hits.contains(&Action::Level(0)) && !hits.contains(&Action::Timer(5)), "the timer is in the tools");
        (app.mixer, app.bright, app.timer, app.song, app.state.night) = (channels, all.1, all.2, all.3, all.4);
        app.layouts = vec![(1, "English (United Kingdom) · Svenska".into(), "EN-GB".into())];
        assert!(!draw(&app, &g, Kind::Mixer, "glimt-snabbval-ett-sprak.png").contains(&Action::Keyboard(true)), "with one language the tile leads to the settings");
        app.layouts.clear();
        app.quick = false;
        app.nearby = crate::net::made_up();
        let page = |app: &mut App, page, file| {
            app.page = Some(page);
            draw(app, &g, Kind::Mixer, file)
        };
        assert!(!page(&mut app, Page::Devices, "glimt-bluetooth.png").contains(&Action::Device(1)), "the radio is off");
        app.outside.as_mut().unwrap().bluetooth = Some(true);
        let hits = page(&mut app, Page::Devices, "glimt-bluetooth.png");
        assert!(hits.contains(&Action::Device(1)) && !hits.contains(&Action::Device(2)), "only things with sound can be connected from here");
        assert!(hits.contains(&Action::Forget(2)) && hits.contains(&Action::Page(Some(Page::New))) && hits.contains(&Action::More), "all of it can be done here, and Windows is one click away");
        let hits = page(&mut app, Page::New, "glimt-para.png");
        assert!(hits.contains(&Action::Pair(1)) && hits.contains(&Action::Page(Some(Page::Devices))) && !hits.iter().any(|h| matches!(h, Action::Forget(_))));
        let hits = page(&mut app, Page::Networks, "glimt-internet.png");
        assert!(hits.contains(&Action::Forget(0)) && !hits.contains(&Action::Forget(1)), "only what is remembered can be forgotten");
        assert!(hits.contains(&Action::Network(2)) && !hits.contains(&Action::Network(3)), "a company network goes to Windows");
        app.joining = app.nearby.networks.as_ref().map(|n| (n[1].clone(), "kort".into()));
        assert!(!page(&mut app, Page::Networks, "glimt-losenord.png").contains(&Action::Join(true)), "too short");
        app.joining.as_mut().unwrap().1 = "långt nog".into();
        assert!(page(&mut app, Page::Networks, "glimt-losenord.png").contains(&Action::Join(true)));
        app.joining = None;
        app.nearby = Nearby { hidden: true, networks: Some(vec![]), cable: true, ..Default::default() };
        assert!(page(&mut app, Page::Networks, "glimt-internet-dolt.png").contains(&Action::AllowPlace));
        app.page = None;

        // The sound panel with programs that have a loudspeaker of their own, and the list of one, in the usual style and in others.
        {
            app.quick = false;
            let before = (std::mem::take(&mut app.mixer), app.state.look, app.state.corners);
            (app.speakers, app.routes) = (made_up_speakers(), Some(made_up_routes()));
            app.set_sounds(&g, 1.0, made_up_sounds());
            for (style, look, corners) in [("", before.1, before.2), ("-95", look::named("Windows 95").unwrap(), before.2), ("-kant", before.1, 0)] {
                (app.state.look, app.state.corners) = (look, corners);
                for (file, routing) in [("", None), ("-valj", Some(r"C:\x\Spotify.exe".to_string()))] {
                    app.routing = routing;
                    draw(&app, &g, Kind::Mixer, &format!("glimt-ljud-prog{file}{style}.png"));
                }
            }
            (app.mixer, app.state.look, app.state.corners) = before;
            (app.speakers, app.routes, app.routing) = (vec![], None, None);
            // The tile of the microphone, on and off.
            (app.quick, app.has_mic) = (true, true);
            for (name, look, off) in [("", before.1, false), ("-av", before.1, true), ("-av-95", look::named("Windows 95").unwrap(), true), ("-av-ljus", 5, true)] {
                (app.state.look, app.mic_off) = (look, off);
                let hits = draw(&app, &g, Kind::Mixer, &format!("glimt-center-mik{name}.png"));
                assert!(hits.contains(&Action::Mic));
            }
            for (name, look, awake) in [("", before.1, Some((Some(0), "15:30".to_string()))), ("-pa", before.1, Some((None, String::new()))), ("-95", look::named("Windows 95").unwrap(), Some((Some(0), "15:30".to_string()))), ("-ljus", 5, Some((None, String::new())))] {
                (app.state.look, app.awake, app.mic_off) = (look, awake, name == "-95");
                let next = if app.awake.as_ref().is_some_and(|a| a.0.is_some()) { Some(0) } else { None };
                assert!(draw(&app, &g, Kind::Mixer, &format!("glimt-center-vaken{name}.png")).contains(&Action::Awake(next)));
            }
            app.awake = None;
            (app.state.look, app.mic_off, app.has_mic, app.quick) = (before.1, false, false, true);
            assert!(draw(&app, &g, Kind::Mixer, "glimt-center-utan-mik.png").contains(&Action::Awake(Some(60))), "it has the row for itself");
            app.quick = false;
            assert!(!draw(&app, &g, Kind::Mixer, "glimt-ljud-utan-mik.png").contains(&Action::Mic));
        }

        app.splash = Some(Splash { icon: app.icon(&g, r"C:\Windows\regedit.exe", 72.0).into(), name: "Registereditorn".into(), from: (0.0, 0.0), t: Spring::resting(1.0), since: Instant::now(), front: HWND::default() });
        draw(&app, &g, Kind::Splash, "glimt-oppnar.png");
        app.state.opening = 2;
        draw(&app, &g, Kind::Splash, "glimt-oppnar-ruta.png");
        app.state.opening = 0;

        app.set_windows(&g, 1.0, &[(HWND(7 as _), r"C:\Windows\explorer.exe".into())], HWND(7 as _));
        app.work = Work { claude: 1, codex: 0, doing: "{} skriver kod" };
        for (doing, step, file) in [("{} skriver kod", 3, "glimt-kompis-0.png"), ("{} tänker", 25, "glimt-kompis-5.png"), ("{} kör kommandon", 7, "glimt-kompis-11.png"), ("{} läser filer", 30, "glimt-kompis-las.png"), ("{} använder verktyg", 9, "glimt-kompis-dans.png")] {
            (app.work, app.dance) = (Work { claude: 1, codex: 0, doing }, step);
            draw(&app, &g, Kind::Buddy, file);
        }
        app.work = Work { claude: 0, codex: 2, doing: "{} kör kommandon" };
        draw(&app, &g, Kind::Buddy, "glimt-kompis-codex.png");
        for (day, file) in [(17, "glimt-widget-Moon-17.png"), (24, "glimt-widget-Moon-24.png"), (8, "glimt-widget-Moon-8.png")] {
            app.now = SYSTEMTIME { wYear: 2026, wMonth: 12, wDay: day, wHour: 20, ..app.now };
            draw(&app, &g, Kind::Moon, file);
        }
        app.state.countdown = (6, 20);
        draw(&app, &g, Kind::Countdown, "glimt-widget-Countdown-juni.png");
        let (day, _) = app.day_and_minute();
        app.state.trail = Trail::new(day);
        app.state.trail.apps = vec![r"C:\Windows\explorer.exe".into(), r"C:\Windows\System32\notepad.exe".into(), r"C:\Windows\System32\Taskmgr.exe".into()];
        for path in app.state.trail.apps.clone() {
            let icon = app.icon(&g, &path, 18.0);
            app.small_icons.insert(path, icon);
        }
        app.looks = [(r"C:\Windows\explorer.exe", "Utforskaren", 0x3b9cff), (r"C:\Windows\System32\notepad.exe", "Anteckningar", 0xf4c430), (r"C:\Windows\System32\Taskmgr.exe", "Aktivitetshanteraren", 0x1ed760)].iter().map(|(p, n, c)| (p.to_string(), (n.to_string(), hex(*c)))).collect();
        app.state.trail.minutes[480..700].fill(1);
        app.state.trail.minutes[700..790].fill(2);
        app.state.trail.minutes[790..820].fill(3);
        draw(&app, &g, Kind::Screen, "glimt-widget-Screen.png");
        app.hogs = [("chrome", 23.4, 2900, true), ("Code", 8.1, 1300, true), ("MsMpEng", 4.0, 300, false), ("steamwebhelper", 1.2, 700, true), ("Spotify", 0.4, 400, true)].iter().map(|(n, c, r, w)| shell::Hog { name: n.to_string(), cpu: *c, ram: r << 20, ids: vec![], path: if *n == "chrome" { r"C:\Windows\explorer.exe".into() } else { String::new() }, windowed: *w }).collect();
        (app.pointer, app.poked) = (Some((Kind::Hogs, 300.0, 80.0)), None);
        draw(&app, &g, Kind::Hogs, "glimt-widget-Hogs.png");
        app.wave = (0..2 * WAVE).map(|i| ((i as f32 * 0.7).sin() * 0.5 + 0.5) * 0.6).collect();
        draw(&app, &g, Kind::Wave, "glimt-widget-Wave.png");
        // Boxes on the desktop: apps, a full one with a way to the rest, and an empty one.
        let found = |name: &str, path: &str| Found { name: name.into(), target: path.into(), icon: g.bitmap(&sys::icon(path, 32).unwrap()).ok(), symbol: "\u{E7C3}" };
        app.boxes[0] = [("Utforskaren", r"C:\Windows\explorer.exe"), ("Anteckningar", r"C:\Windows\System32\notepad.exe"), ("Aktivitetshanteraren", r"C:\Windows\System32\Taskmgr.exe"), ("Kontrollpanelen", r"C:\Windows\System32\control.exe"), ("Registret", r"C:\Windows\regedit.exe")].map(|(n, p)| found(n, p)).into();
        (app.pointer, app.poked) = (Some((Kind::Box(0), 60.0, 60.0)), None);
        assert_eq!(draw(&app, &g, Kind::Box(0), "glimt-widget-Box-0.png").len(), 5);
        app.boxes[2] = (0..20).map(|i| found(&format!("Rapport {i}.pdf"), r"C:\Windows\System32\notepad.exe")).collect();
        let hits = draw(&app, &g, Kind::Box(2), "glimt-widget-Box-2.png");
        assert!(hits.len() == BOXED && hits.last() == Some(&Action::DesktopFolder), "the last place leads to the rest");
        assert!(draw(&app, &g, Kind::Box(1), "glimt-widget-Box-1.png").is_empty());
        for look in 1..WIDGET_LOOKS.len() {
            app.state.widget_looks.insert(Kind::Box(0).name().into(), look);
            draw(&app, &g, Kind::Box(0), &format!("glimt-widget-Box-0-look{look}.png"));
        }
        app.state.widget_looks.clear();
        app.pointer = None;
        app.timer = Some(Timer { until: Instant::now() + Duration::from_secs(14 * 60 + 32), total: Duration::from_secs(25 * 60), work: true, pause: false });
        app.pointer = None;
        draw(&app, &g, Kind::Island, "glimt-on-timer.png");
        app.timer = None;
        app.work = Work::default();
        (app.pointer, app.poked) = (Some((Kind::Buddy, 100.0, 100.0)), Some(Instant::now()));
        draw(&app, &g, Kind::Buddy, "glimt-kompis-vaken.png");
        (app.pointer, app.poked) = (None, None);
        app.work = Work { claude: 1, codex: 0, doing: "{} skriver kod" };
        for (open, file) in [(0.0, "glimt-o.png"), (1.0, "glimt-o-oppen.png")] {
            (app.open, app.pill, app.beat) = (open, app.closed_pill(), 2);
            draw(&app, &g, Kind::Island, file);
        }
        let song = |source: &str| Song { title: "En ganska lång låttitel".into(), artist: "Artisten".into(), playing: true, cover: vec![], source: source.into(), time: Some(crate::media::Time { at: 63.0, seen: Instant::now(), length: 201.0 }) };
        app.set_song(&g, Some(song("Chrome")));
        let before = (app.pointer, app.room);
        app.tray = (0..12).map(|i| Small { key: (i, 0), tip: format!("Program {i}"), picture: sys::icon(&format!(r"C:\Windows\{}", files[i % 8]), TRAY_ICON as i32).ok().and_then(|p| g.bitmap(&p).ok()) }).collect();
        app.pointer = Some((Kind::Tray, 100.0, 80.0));
        assert_eq!(draw(&app, &g, Kind::Tray, "glimt-bakgrundsprogram.png").len(), 12);
        (app.search.power, app.searching, app.pointer) = (true, true, None);
        assert_eq!(draw(&app, &g, Kind::Search, "glimt-start-meny.png")[0], Action::Power(Power::Lock), "the choices are in front of the programs");
        (app.search.power, app.pointer) = (false, before.0);
        (app.state.place, app.room, app.pointer) = (2, 720.0, Some((Kind::Dock, 20.0, 130.0)));
        let hits = draw(&app, &g, Kind::Dock, "glimt-docka-sidan.png");
        assert!(hits.len() >= 5 && app.size(Kind::Dock).1 == 720.0);
        app.state.dock_song = true;
        assert_eq!(draw(&app, &g, Kind::Dock, "glimt-docka-sidan.png").len(), hits.len(), "no song in a narrow dock");
        (app.state.place, app.pointer) = (7, Some((Kind::Dock, NAME + 20.0, 130.0)));
        app.state.look = LOOKS.iter().position(|l| l.name == "Squircle").unwrap();
        assert_eq!(draw(&app, &g, Kind::Dock, "glimt-docka-hoger.png").len(), hits.len());
        let was = (app.state.place, app.state.look);
        app.state.lights = true;
        for (name, place, look) in [("", 0, 0), ("-uppe", 4, 0), ("-95", 0, LOOKS.iter().position(|l| l.name == "Windows 95").unwrap()), ("-jul", 0, LOOKS.iter().position(|l| l.name == "Aurora").unwrap()), ("-vanster", 2, 0), ("-hoger", 7, 0)] {
            (app.state.place, app.state.look) = (place, look);
            draw(&app, &g, Kind::Dock, &format!("glimt-ljusslinga{name}.png"));
        }
        // Every style with its lamps, and nothing of them where the dock itself is clear: that would catch clicks.
        app.state.place = 0;
        let (w, h) = app.size(Kind::Dock);
        let mut sheet = vec![];
        for look in 0..LOOKS.len() {
            app.state.look = look;
            let mut clear = |lights: bool| {
                app.state.lights = lights;
                let mut found = vec![];
                g.canvas(w as i32, h as i32, 1.0, |g| _ = app.paint(g, Kind::Dock), |_, pixels| {
                    if lights { sheet.extend_from_slice(pixels) }
                    Ok(found = pixels.chunks(4).map(|p| p[3]).collect::<Vec<u8>>())
                }).unwrap();
                found
            };
            let (without, with) = (clear(false), clear(true));
            let rows = DOCK_TOP as usize * w as usize;
            assert!(without[..rows] == with[..rows], "{} has no lamp over its edge", LOOKS[look].name);
        }
        save_png(&g.images, "glimt-ljusslinga-alla.png", w as u32, h as u32 * LOOKS.len() as u32, &sheet).unwrap();
        ((app.state.place, app.state.look), app.state.lights) = (was, false);
        app.state.no_tiles = true;
        assert_eq!(draw(&app, &g, Kind::Dock, "glimt-docka-hoger-utan-rutor.png").len(), hits.len());
        (app.state.no_tiles, app.state.look, app.state.dock_song) = (false, 0, false);
        (app.state.place, app.room, app.pointer) = (4, 1600.0, Some((Kind::Dock, 260.0, 20.0)));
        assert_eq!(draw(&app, &g, Kind::Dock, "glimt-docka-uppe.png").len(), hits.len(), "the same buttons at the top");
        // Every click effect a moment after a click on the second app.
        let (mut top, (w, h)) = (vec![], app.size(Kind::Dock));
        g.canvas(w as i32, h as i32, 1.0, |g| top = app.paint(g, Kind::Dock), |_, _| Ok(())).unwrap();
        let (area, item) = top.iter().filter_map(|h| if let Action::Item(i) = h.1 { Some((h.0, i)) } else { None }).nth(1).unwrap();
        let (x, y) = ((area.left + area.right) / 2.0, (area.top + area.bottom) / 2.0);
        for tap in 1..crate::logic::TAPS {
            (app.state.tap, app.pointer) = (tap, Some((Kind::Dock, x, y)));
            app.tap = Some(Tap { x, y, item: Some(item), t: 0.3 });
            assert_eq!(draw(&app, &g, Kind::Dock, &format!("glimt-klick-{tap}.png")).len(), hits.len());
        }
        // Glass on a light style, where white would not show.
        (app.state.look, app.state.tap) = (LOOKS.iter().position(|l| l.name == "Soft").unwrap(), 1);
        draw(&app, &g, Kind::Dock, "glimt-klick-glas-ljus.png");
        (app.state.look, app.state.tap) = (LOOKS.iter().position(|l| l.name == "Brutal").unwrap(), SPOT);
        draw(&app, &g, Kind::Dock, "glimt-klick-ljus-maximal.png");
        // The Discord watch, with a stranger and Discord itself.
        let (tab, look) = (app.tab, app.state.look);
        (app.tab, app.state.look, app.watch_on) = (page::DISCORD, 0, true);
        app.readers = vec![
            Reader { program: r"C:\Users\a\Downloads\FreeNitro.exe".into(), time: "2026-12-17T18:30:00.1234567Z".into(), count: 3, discord: false },
            Reader { program: r"C:\Users\a\AppData\Local\Discord\app-1.0.9200\Discord.exe".into(), time: "2026-12-17T18:31:00.1234567Z".into(), count: 41, discord: true },
        ];
        assert_eq!(app.readers[0].name(), "FreeNitro.exe");
        assert!(app.readers[0].when().ends_with(":30"), "{}", app.readers[0].when());
        let shown = draw(&app, &g, Kind::Settings, "glimt-discord-vakt.png");
        assert!(shown.iter().any(|h| matches!(h, Action::Set(Setting::Watch))));
        app.finding = "nitro".into();
        assert!(app.found_settings().is_empty(), "the programs are no settings");
        app.finding.clear();
        (app.tab, app.state.look, app.watch_on, app.readers) = (tab, look, false, vec![]);
        app.state.look = look;
        (app.state.tap, app.tap) = (0, None);
        // From edge to edge like the taskbar of Windows: Start, search and the apps at the left or in the middle, and the symbols at the right.
        for (wide, file) in [(1, "glimt-bred-vanster.png"), (2, "glimt-bred-mitten.png")] {
            app.state.wide = wide;
            assert_eq!(app.size(Kind::Dock).0, app.room + 2.0 * SIDE);
            assert_eq!(draw(&app, &g, Kind::Dock, file).len(), hits.len(), "the same buttons in {file}");
            let mut found = vec![];
            g.canvas(app.size(Kind::Dock).0 as i32, h as i32, 1.0, |g| found = app.paint(g, Kind::Dock), |_, _| Ok(())).unwrap();
            let (wide_dock, screen) = (app.size(Kind::Dock).0, app.room);
            let at = |wanted: &dyn Fn(Action) -> bool| found.iter().filter(|h| wanted(h.1)).map(|h| h.0).collect::<Vec<_>>();
            let (search, apps, bell) = (at(&|a| a == Action::Search), at(&|a| matches!(a, Action::Item(_))), at(&|a| a == Action::Notices));
            assert!(search.iter().all(|s| apps.iter().all(|a| s.right <= a.left)), "Start and search are left of the apps");
            assert!(bell[0].right > wide_dock - SIDE - 60.0 && apps.iter().all(|a| a.right < screen * 0.75), "the symbols are at the right end");
            assert_eq!(search[0].left < SIDE + 10.0, app.state.wide == 1);
            assert!(found.iter().all(|h| h.0.top == 0.0), "a pointer at the edge of the screen is at a button");
        }
        app.state.hidden.insert(Kind::Island.name().into());
        assert_eq!(draw(&app, &g, Kind::Dock, "glimt-bred-klocka.png").len(), hits.len() + 1, "the time, when no island tells it");
        app.state.look = look::BARE;
        assert!(app.look().is_airy() && app.look().ink[0] == 1.0);
        app.state.hidden.remove(Kind::Island.name());
        (app.state.wide, app.state.look) = (0, look::BARE);
        assert_eq!(draw(&app, &g, Kind::Dock, "glimt-docka-utan-bakgrund.png").len(), hits.len());
        (app.state.look, app.state.dock_song, app.pointer) = (0, true, None);
        (app.state.place, app.room) = (1, 1600.0);
        app.cover_color = Some(tone([0.85, 0.35, 0.25], 1.0));
        let with_song = draw(&app, &g, Kind::Dock, "glimt-docka-musik.png");
        assert!(with_song.len() == hits.len() + 3 && with_song.contains(&Action::Media(Command::Next)));
        app.state.dock_song = false;
        let width = app.size(Kind::Dock).0;
        assert!(hits.len() == draw(&app, &g, Kind::Dock, "glimt-docka.png").len() && width > 300.0, "the same buttons in every place");
        (app.state.place, app.pointer, app.room) = (0, None, 900.0);
        // Every style under each other, the lower half with thick icons.
        app.searching = false;
        g.light = WHITE;
        let (w, h) = (app.room + 2.0 * SIDE, app.size(Kind::Dock).1);
        let rows = LOOKS.len().div_ceil(2);
        let mut sheet = vec![];
        for look in 0..LOOKS.len() {
            app.state.look = look;
            if look == rows {
                app.state.icon_look = 1;
                app.load_pins(&g, 1.0);
                app.set_windows(&g, 1.0, &[(HWND(7 as _), r"C:\Windows\explorer.exe".into())], HWND(7 as _));
            }
            let mut hits = vec![];
            g.offset = (0.0, 8.0 - DOCK_TOP);
            g.canvas(w as i32, 64, 1.0, |g| { g.fill(rect(0.0, 0.0, w, h + 40.0), 0.0, Color { r: 0.45, g: 0.62, b: 0.66, a: 1.0 }); hits = app.paint(g, Kind::Dock); }, |_, pixels| { sheet.extend_from_slice(pixels); Ok(()) }).unwrap();
            g.offset = (0.0, 0.0);
            assert!(hits.len() > 5, "{} has every button", LOOKS[look].name);
        }
        let (wide, half) = (w as usize * 4, w as usize * 4 * 64 * rows);
        sheet.resize(2 * half, 0);
        let both: Vec<u8> = (0..64 * rows).flat_map(|y| [&sheet[y * wide..(y + 1) * wide], &sheet[half + y * wide..half + (y + 1) * wide]].concat()).collect();
        save_png(&g.images, "glimt-stilar.png", w as u32 * 2, 64 * rows as u32, &both).unwrap();
        let mut sheet = vec![];
        app.open = 1.0;
        app.pill = app.closed_pill();
        let (w, h) = app.size(Kind::Island);
        for look in 0..LOOKS.len() {
            app.state.look = look;
            g.canvas(w as i32, h as i32, 1.0, |g| { g.fill(rect(0.0, 0.0, w, h), 0.0, Color { r: 0.45, g: 0.62, b: 0.66, a: 1.0 }); _ = app.paint(g, Kind::Island); }, |_, pixels| { sheet.extend_from_slice(pixels); Ok(()) }).unwrap();
        }
        save_png(&g.images, "glimt-on-stilar.png", w as u32, h as u32 * LOOKS.len() as u32, &sheet).unwrap();
        app.open = 0.0;
        for (place, room) in [(2, 700.0), (7, 700.0), (4, 900.0)] {
            (app.state.place, app.room) = (place, room);
            let (w, h) = app.size(Kind::Dock);
            for wide in [0, 1] {
                app.state.wide = wide;
                for look in 0..LOOKS.len() {
                    app.state.look = look;
                    let mut hits = vec![];
                    g.canvas(w as i32, h as i32, 1.0, |g| hits = app.paint(g, Kind::Dock), |_, _| Ok(())).unwrap();
                    assert!(hits.len() > 5);
                }
            }
        }
        (app.state.place, app.state.wide) = (0, 0);
        (app.state.look, app.state.icon_look, app.pointer, app.room) = (0, 0, before.0, before.1);
        (app.player, app.grow, app.open) = (true, 1.0, 1.0);
        let hits = draw(&app, &g, Kind::Island, "glimt-o-spelare.png");
        // The played part is a wave while the song plays, here at two moments of it.
        for (name, ripple, look) in [("", 0.0, 0), ("-sen", 3.0, 0), ("-95", 0.0, LOOKS.iter().position(|l| l.name == "Windows 95").unwrap()), ("-ljus", 0.0, 5)] {
            (app.swell, app.ripple, app.state.look) = (1.0, ripple, look);
            assert_eq!(draw(&app, &g, Kind::Island, &format!("glimt-o-vag{name}.png")), hits, "clicked and pulled as before");
            draw(&app, &g, Kind::Music, &format!("glimt-musik-vag{name}.png"));
        }
        (app.swell, app.state.look) = (0.0, 0);
        assert!([Action::Source, Action::Seek, Action::Media(Command::Toggle)].iter().all(|a| hits.contains(a)));
        // Windows of a program over the dock, one of them in front and one pointed at.
        (app.windows, app.pointer) = (vec![(app.front, "Anteckningar – Handla till helgen.txt".into()), (HWND(91 as _), "Glimt på GitHub och ett namn som är alldeles för långt".into())], Some((Kind::Windows, 330.0, 80.0)));
        let shown = draw(&app, &g, Kind::Windows, "glimt-fonster.png");
        assert!(shown.contains(&Action::Window(0)) && shown.contains(&Action::Window(1)) && shown.contains(&Action::CloseWindow(1)) && !shown.contains(&Action::CloseWindow(0)));
        (app.windows, app.pointer) = (vec![], None);
        // Each picture is as wide as its window, and the panel is no larger than they need.
        app.windows = vec![(HWND(91 as _), "Bred".into()), (HWND(92 as _), "Hög".into())];
        app.windows_wide = [(2560, 1080), (600, 900)].map(picture_wide).to_vec();
        let (first, last) = (app.picture_place(0), app.picture_place(1));
        assert!(first.right + PICTURE_GAP == last.left && first.right - first.left > last.right - last.left && last.right + PICTURE_EDGE + SIDE == app.size(Kind::Windows).0);
        draw(&app, &g, Kind::Windows, "glimt-fonster-olika.png");
        (app.windows, app.windows_wide) = (vec![], vec![]);
        // The program that plays is in front, so there is nothing to open.
        let (before, program) = (app.song.clone(), std::path::Path::new(&app.items.iter().find(|i| i.windows.contains(&app.front)).unwrap().program).file_stem().unwrap().to_string_lossy().into_owned());
        app.song.as_mut().unwrap().source = program;
        let hits = draw(&app, &g, Kind::Island, "glimt-o-spelare-framme.png");
        assert!(!hits.contains(&Action::Source) && hits.contains(&Action::Media(Command::Toggle)));
        app.song = before;
        (app.player, app.grow) = (false, 0.0);
        app.set_song(&g, None);
        (app.state.game_load, app.game, app.cpu, app.gpu, app.ram) = (true, true, 23.0, 87.0, 100.0);
        app.pill = app.closed_pill();
        app.open = 0.0;
        draw(&app, &g, Kind::Island, "glimt-o-belastning.png");
        app.game = false;
        let file = |path: &str| Shelved { path: path.into(), name: path.rsplit('\\').next().unwrap().into(), picture: sys::preview(path, 52).and_then(|p| g.bitmap(&p)).ok() };
        app.shelf = vec![file(&path_of("bilder\\sakura.jpg")), file(&path_of("README.md")), file(&path_of("src"))];
        assert!(app.shelf.iter().all(|f| f.picture.is_some()));
        app.pill = app.closed_pill();
        assert_eq!(draw(&app, &g, Kind::Island, "glimt-o-hylla-liten.png"), [Action::Shelf, Action::Days]);
        (app.open, app.shelf_open, app.grow) = (1.0, true, 1.0);
        let hits = draw(&app, &g, Kind::Island, "glimt-o-hylla.png");
        assert_eq!(hits, [Action::ShelfClear, Action::ShelfAll, Action::ShelfItem(0), Action::ShelfItem(1), Action::ShelfItem(2)]);
        app.shelf.extend((0..6).map(|_| file(r"C:\Windows\regedit.exe")));
        assert_eq!(draw(&app, &g, Kind::Island, "glimt-o-hylla-full.png").len(), 7, "five and a number");
        app.dropping = true;
        assert!(draw(&app, &g, Kind::Island, "glimt-o-slapp.png").is_empty());
        (app.dropping, app.shelf, app.shelf_open, app.grow) = (false, vec![], false, 0.0);
        app.open = 1.0;
        assert_eq!(draw(&app, &g, Kind::Island, "glimt-o-tyst.png"), [Action::Days], "no buttons without anything to play");
        // A program on the microphone: its name at first, then only the dot, and the whole sentence when the island is open.
        for (name, look, told, open) in [("ny", 0, true, 0.0), ("punkt", 0, false, 0.0), ("oppen", 0, false, 1.0), ("ljus", 5, true, 0.0), ("95", LOOKS.iter().position(|l| l.name == "Windows 95").unwrap(), true, 0.0)] {
            (app.mic, app.state.look, app.open) = (Some(("Audacity".into(), told)), look, open);
            app.pill = app.closed_pill();
            draw(&app, &g, Kind::Island, &format!("glimt-o-mik-{name}.png"));
        }
        // The microphones off: the red sign closed, the sentence open.
        for (name, look, open, mic) in [("av", 0, 0.0, None), ("av-oppen", 0, 1.0, None), ("av-lyssnar", 0, 0.0, Some(true)), ("av-95", LOOKS.iter().position(|l| l.name == "Windows 95").unwrap(), 0.0, None), ("av-ljus", 5, 0.0, None), ("av-ljus-oppen", 5, 1.0, Some(false))] {
            (app.mic_off, app.mic, app.state.look, app.open) = (true, mic.map(|told| ("Audacity".into(), told)), look, open);
            app.pill = if open > 0.0 { app.open_pill() } else { app.closed_pill() };
            draw(&app, &g, Kind::Island, &format!("glimt-o-mik-{name}.png"));
        }
        app.mic_off = false;
        // The cup of a computer that is kept awake, alone and with the microphone's sign, and beside the load.
        for (name, look, off, mic) in [("vaken", 0, false, None), ("vaken-mik", 0, true, None), ("vaken-lyssnar", 0, false, Some(true)), ("vaken-mik-95", LOOKS.iter().position(|l| l.name == "Windows 95").unwrap(), true, None), ("vaken-mik-ljus", 5, true, None)] {
            (app.awake, app.mic_off, app.mic, app.state.look, app.open) = (Some((None, String::new())), off, mic.map(|told| ("Audacity".into(), told)), look, 0.0);
            app.pill = app.closed_pill();
            draw(&app, &g, Kind::Island, &format!("glimt-o-{name}.png"));
        }
        // All of it at once: a countdown, someone at work, the cup and the red sign.
        let before = (app.timer.take(), app.work);
        app.timer = Some(Timer { until: Instant::now() + Duration::from_secs(754), total: Duration::from_secs(900), work: false, pause: false });
        for (name, look, game) in [("alla", 0, false), ("alla-spel", 0, true), ("alla-ljus", 5, false)] {
            (app.work.claude, app.awake, app.mic_off, app.mic, app.state.look, app.open, app.game) = (1, Some((None, String::new())), true, None, look, 0.0, game);
            app.pill = app.closed_pill();
            draw(&app, &g, Kind::Island, &format!("glimt-o-tecken-{name}.png"));
        }
        (app.timer, app.work, app.game) = (before.0, before.1, false);
        (app.awake, app.mic_off, app.mic, app.state.look, app.open) = (None, false, None, 0, 1.0);
        // Nothing of what the island otherwise says is lost meanwhile.
        (app.mic, app.state.look, app.open, app.song) = (Some(("Audacity".into(), false)), 0, 1.0, Some(Song { title: "Everything In Its Right Place".into(), artist: "Radiohead".into(), playing: true, cover: vec![], source: "x".into(), time: None }));
        draw(&app, &g, Kind::Island, "glimt-o-mik-lat.png");
        app.song = None;
        (app.mic, app.state.look, app.open) = (None, 0, 1.0);
        app.pill = app.closed_pill();
        // The calendar, also in a month that needs six rows.
        let before = (app.open, app.grow, app.state.look);
        (app.days, app.open) = (true, 1.0);
        for (file, grow, turned, look) in [("nu", 1.0, 0, 0), ("halv", 0.6, 0, 0), ("sex", 1.0, 8, 0), ("ljus", 1.0, -1, 5)] {
            (app.grow, app.turned, app.state.look) = (grow, turned, look);
            assert!(draw(&app, &g, Kind::Island, &format!("glimt-o-kalender-{file}.png")).contains(&Action::Turn(1)));
        }
        (app.days, app.turned, (app.open, app.grow, app.state.look)) = (false, 0, before);
        // A call: closed, with the load of the computer, open, and with the microphone off.
        let call = |since: u64| crate::calls::Call { program: r"C:\nowhere\Discord.exe".into(), name: "Discord".into(), since: Instant::now() - std::time::Duration::from_secs(since), device: String::new() };
        app.talk = Some(Talk { call: call(754), icon: app.icon(&g, r"C:\Windows\regedit.exe", 52.0).into(), muted: false, level: 0.5, until: Instant::now() });
        for (file, game, seconds, look) in [("stangd", false, 754, 0), ("spel", true, 3847, 0), ("ljus", false, 37850, LOOKS.iter().position(|l| l.name == "Soft").unwrap())] {
            (app.open, app.grow, app.game, app.state.look) = (0.0, 0.0, game, look);
            app.talk.as_mut().unwrap().call = call(seconds);
            app.pill = app.closed_pill();
            assert_eq!(draw(&app, &g, Kind::Island, &format!("glimt-o-samtal-{file}.png")), [Action::Days]);
        }
        app.game = false;
        app.pill = app.closed_pill();
        for (file, grow, muted, look) in [("oppen", TOLD, false, 0), ("halv", TOLD * 0.6, false, 0), ("tyst", TOLD, true, 0), ("oppen-ljus", TOLD, false, LOOKS.iter().position(|l| l.name == "Soft").unwrap()), ("tyst-ljus", TOLD, true, LOOKS.iter().position(|l| l.name == "Soft").unwrap())] {
            (app.open, app.grow, app.state.look) = (1.0, grow, look);
            app.talk.as_mut().unwrap().muted = muted;
            let hits = draw(&app, &g, Kind::Island, &format!("glimt-o-samtal-{file}.png"));
            assert!(grow < TOLD || hits == [Action::CallOpen, Action::CallMic, Action::Days], "{hits:?}");
        }
        (app.talk, (app.open, app.grow, app.state.look)) = (None, before);
        let mut ringing = notice("WhatsApp", "Sara", "Inkommande samtal", "nu");
        ringing.target = r"shell:AppsFolder\WhatsApp".into();
        app.peek = Some(Peek { notice: Some(ringing), icon: app.icon(&g, r"C:\Windows\regedit.exe", 46.0).into(), until: Instant::now(), battery: None, card: true });
        app.grow = TOLD;
        draw(&app, &g, Kind::Island, "glimt-o-samtal-ringer.png");
        app.grow = 0.0;
        app.peek = Some(Peek { notice: Some({ let mut own = Notice::own("Bluetooth", "Mina hörlurar".into()); own.text = t("Ansluten").into(); own }), icon: None.into(), until: Instant::now(), battery: Some(Battery { left: Some(82), right: Some(64), whole: None }), card: false });
        draw(&app, &g, Kind::Island, "glimt-o-batteri.png");
        let volume = app.status.volume.replace(96);
        app.peek = Some(Peek { notice: Some(Notice::own(t("Ljud"), "Volym 96%".into())), icon: None.into(), until: Instant::now(), battery: None, card: false });
        draw(&app, &g, Kind::Island, "glimt-o-volym.png");
        app.status.volume = volume;
        let mut told = notice("Discord", "Sara", "Ska vi spela ikväll? Jag är hemma vid åtta och har bjudit in de andra också, så säg till om du hinner", "nu");
        told.target = r"shell:AppsFolder\Discord".into();
        app.peek = Some(Peek { notice: Some(told), icon: app.icon(&g, r"C:\Windows\regedit.exe", 46.0).into(), until: Instant::now(), battery: None, card: true });
        app.grow = TOLD;
        let shown = draw(&app, &g, Kind::Island, "glimt-o-notis-stor.png");
        assert!(shown == [Action::PeekAway, Action::Peek], "a cross, and the rest opens it");
        // In other styles the plate and the cross have the corners of the style.
        let look = app.state.look;
        for name in ["Windows 95", "Squircle", "Cyber", "Bare", "Line"] {
            app.state.look = LOOKS.iter().position(|l| l.name == name).unwrap();
            assert_eq!(draw(&app, &g, Kind::Island, &format!("glimt-o-notis-stor-{name}.png")), shown, "{name}");
        }
        // Whatever is chosen for the panels, which the island does not follow. Without a plate there is a ring instead.
        for (name, radius, ring) in [("Windows 95", 0.0, false), ("Cyber", 0.0, false), ("Squircle", 9.0, false), ("Bubbles", 9.0, false)] {
            app.state.look = LOOKS.iter().position(|l| l.name == name).unwrap();
            for (style_all, corners) in [(true, 0), (true, 1), (true, 2), (false, 0), (false, 1), (false, 2)] {
                (app.state.style_all, app.state.corners) = (style_all, corners);
                assert_eq!((app.button_radius(Kind::Island), !app.island_has_edge()), (radius, ring), "{name} {style_all} {corners}");
            }
        }
        (app.state.style_all, app.state.corners, app.state.look) = (true, 1, look);
        app.grow = 0.0;
        app.peek = Some(Peek { notice: Some(notice("Discord", "Sara", "Ska vi spela ikväll? Jag är hemma vid åtta", "nu")), icon: app.icon(&g, r"C:\Windows\regedit.exe", 24.0).into(), until: Instant::now(), battery: None, card: false });
        let hits = draw(&app, &g, Kind::Island, "glimt-o-notis.png");
        assert!(hits[0] == Action::Peek && !hits.iter().any(|a| matches!(a, Action::Media(_))), "the words need the room");
        assert_eq!(*crate::lang::SWEDISH_SHOWN.lock().unwrap(), [""; 0], "drawn in Swedish although English is chosen");
        // The tools: every page as it is, with right corners in two ways, and in a light style.
        let was = (app.state.look, app.state.corners, app.timer.take(), std::mem::take(&mut app.note));
        for (style, look, corners) in [("", 0, was.1), ("-95", look::named("Windows 95").unwrap(), was.1), ("-kant", 0, 0), ("-ljus", 5, was.1)] {
            (app.state.look, app.state.corners) = (look, corners);
            let page = |app: &mut App, tab, state: &str| {
                app.tools.tab = tab;
                draw(app, &g, Kind::Toolbox, &format!("glimt-verktyg-{tab:?}{state}{style}.png"))
            };
            let clips = (app.state.clips, std::mem::take(&mut app.clips), std::mem::take(&mut app.pinned_clips));
            app.state.clips = false;
            assert!(page(&mut app, toolbox::Tab::Copied, "-av").contains(&Action::Set(Setting::Clips)));
            app.state.clips = true;
            assert!(!page(&mut app, toolbox::Tab::Copied, "-tom").contains(&Action::ForgetClips));
            let text = |text: &str| shell::Clip::Text(text.into());
            // A whole screen and a picture smaller than its place, both with 0 as the fourth byte.
            let shot = |wide: i32, high: i32| {
                let mut dib = vec![0u8; 40 + wide as usize * high as usize * 4];
                for (at, value) in [(0, 40), (4, wide), (8, high), (12, 1 | 32 << 16)] {
                    dib[at..at + 4].copy_from_slice(&value.to_le_bytes());
                }
                for (i, pixel) in dib[40..].chunks_exact_mut(4).enumerate() {
                    let (x, y) = (i % wide as usize, i / wide as usize);
                    pixel[..3].copy_from_slice(&[(x * 255 / wide as usize) as u8, (y * 255 / high as usize) as u8, 180]);
                }
                shell::Clip::Shot(std::sync::Arc::new(shell::Shot::new(dib).unwrap()))
            };
            app.clips = vec![text("Hej\r\n  på dig"), shot(2560, 1440), shot(40, 30), text("https://github.com/aminadim54-maker/glimt/en/adress/som/inte/har/ett/enda/mellanslag/och/fortsatter"), text(&format!("En lång text {}", "sedan, ".repeat(40)))];
            app.clips.extend((0..9).map(|i| text(&format!("Kopia {i}"))));
            app.tools.thumbs = app.clips.iter().filter_map(|clip| match clip {
                shell::Clip::Shot(shot) => Some((shot.key, g.bitmap(&shot.small).unwrap())),
                _ => None,
            }).collect();
            app.pinned_clips = vec!["Min adress: Storgatan 1".into()];
            app.tools.chosen = Some(1);
            let hits = page(&mut app, toolbox::Tab::Copied, "");
            assert!(hits.contains(&Action::PinClip(0)) && hits.contains(&Action::Clip(5)) && !hits.contains(&Action::Clip(6)) && hits.contains(&Action::ForgetClips));
            (app.tools.find, app.caret, app.tools.chosen) = ("finns inte".into(), true, None);
            page(&mut app, toolbox::Tab::Copied, "-inget");
            (app.tools.find, app.tools.kind, app.caret) = (String::new(), 2, false);
            let hits = page(&mut app, toolbox::Tab::Copied, "-bilder");
            assert!(hits.contains(&Action::Clip(1)) && !hits.contains(&Action::Clip(2)) && !hits.iter().any(|a| matches!(a, Action::PinClip(_))));
            app.clips.retain(|clip| matches!(clip, shell::Clip::Text(_)));
            page(&mut app, toolbox::Tab::Copied, "-inga-bilder");
            app.tools.kind = 3;
            app.pinned_clips.clear();
            page(&mut app, toolbox::Tab::Copied, "-fasta");
            app.tools.thumbs.clear();
            (app.tools.kind, app.state.clips, app.clips, app.pinned_clips) = (0, clips.0, clips.1, clips.2);
            let was_system = (app.cpu, app.gpu, std::mem::take(&mut app.disks));
            (app.cpu, app.gpu, app.tools.memory, app.tools.up) = (100.0, 87.0, ((31 << 30) + (900 << 20), 32 << 30), 273_600);
            app.disks = vec![('C', 0.41, 611 << 30), ('D', 0.96, 1400 << 30), ('E', 0.0, 2000 << 30), ('F', 0.5, 1 << 30)];
            page(&mut app, toolbox::Tab::System, "");
            (app.tools.no_gpu, app.tools.memory, app.tools.up, app.disks) = (true, (4 << 30, 16 << 30), 40, vec![]);
            page(&mut app, toolbox::Tab::System, "-utan");
            (app.cpu, app.gpu, app.disks, app.tools.no_gpu) = (was_system.0, was_system.1, was_system.2, false);
            app.tools.todo_file = toolbox::File::Ready;
            assert!(page(&mut app, toolbox::Tab::Todo, "-tom").iter().all(|a| !matches!(a, Action::Todo(_))));
            app.tools.todo = (0..200).map(|i| (i > 4, if i == 1 { "En lång text som inte får plats på raden hur man än vänder och vrider på den, och den bara fortsätter".to_string() } else { format!("Sak {}", i + 1) })).collect();
            app.tools.todo[3].0 = true;
            app.tools.todo.sort_by_key(|task| task.0);
            (app.tools.chosen, app.caret, app.tools.entry) = (Some(1), true, "Något nytt som är så långt att fältet inte räcker till för hela raden utan visar slutet".into());
            let hits = page(&mut app, toolbox::Tab::Todo, "");
            assert!(hits.contains(&Action::TodoUp(1)) && hits.contains(&Action::TodoDrop(1)) && hits.contains(&Action::TodoClear) && !hits.contains(&Action::Todo(8)));
            (app.tools.chosen, app.tools.entry, app.tools.unsaved, app.tools.scroll) = (None, String::new(), true, 192);
            page(&mut app, toolbox::Tab::Todo, "-sist");
            // A list of 200 written by hand is shown whole, though no more can be added here.
            let hand = std::mem::replace(&mut app.tools.todo, (1..=200).map(|i| (i > 196, format!("Sak {i}"))).collect());
            (app.tools.unsaved, app.tools.scroll, app.tools.entry) = (false, 192, "Köp bröd".into());
            assert!(page(&mut app, toolbox::Tab::Todo, "-tvahundra").contains(&Action::Todo(199)));
            app.tools.entry.clear();
            app.tools.todo = hand;
            app.tools.todo_file = toolbox::File::Broken;
            assert!(page(&mut app, toolbox::Tab::Todo, "-trasig").contains(&Action::TodoFile));
            (app.tools.todo, app.tools.todo_file, app.tools.unsaved, app.tools.scroll, app.caret) = (vec![], toolbox::File::Ready, false, 0, false);
            assert!(page(&mut app, toolbox::Tab::Timer, "").contains(&Action::Timer(POMODORO)));
            app.timer = Some(Timer { until: Instant::now() + Duration::from_secs(35_999), total: Duration::from_secs(36_000), work: false, pause: false });
            assert!(page(&mut app, toolbox::Tab::Timer, "-gar").contains(&Action::Timer(0)));
            app.timer = Some(Timer { until: Instant::now() + Duration::from_secs(272), total: Duration::from_secs(300), work: false, pause: true });
            page(&mut app, toolbox::Tab::Timer, "-paus");
            app.timer = None;
            app.tools.noted = true;
            assert!(page(&mut app, toolbox::Tab::Note, "-tom").contains(&Action::OpenNote));
            app.note = "En lång text som står på lappen.\nMjölk, bröd och ägg.\n".repeat(30);
            page(&mut app, toolbox::Tab::Note, "");
            app.note.clear();
        }
        (app.state.look, app.state.corners, app.timer, app.note) = was;
        // Names of programs, songs and files end with dots where there is no room. The calendar is caught halfway open, and the choices of the power button lie on the list.
        let named = ["Windows Explorer", "Windows Command", "Windows Control", "Microsoft Management", "En lång text", "En ganska lång", "sedan, sedan", "https://github.com/aminadim54-maker/glimt/en", "Everything In", "Anteckningar", "Aktivitetshanteraren", "Kontrollpanelen", "Rapport ", "Glimt på GitHub"];
        bad.borrow_mut().retain(|text| !named.iter().any(|name| text.contains(&format!(" cut: {name}"))) && !text.contains("-halv.png") && !text.contains("glimt-start-meny.png"));
        assert_eq!(*bad.borrow(), [""; 0], "cut or on another text");
    }

    /// A made-up computer with plenty to clean.
    fn made_up_cleaner(before: &[&str], cleaned: &[&str]) -> Vec<Row> {
        let apps = [0, 1, 2, 3, 4, 5, 6, 8].into_iter().chain((0..UNWANTED.len()).filter(|&i| ["Microsoft.BingNews", "Microsoft.BingWeather", "king.com.CandyCrushSaga", "Microsoft.Copilot", "Microsoft.GetHelp", "Microsoft.OutlookForWindows", "Microsoft.MSPaint", "MSTeams"].contains(&UNWANTED[i].0)));
        let apps = apps.map(|order| clean::App { order, package: UNWANTED[order].0.into(), full_name: UNWANTED[order].0.into(), display: String::new() }).collect();
        let program = |value: &str, file: &str, on| clean::Program { value: value.into(), name: value.into(), file: file.into(), on };
        let seen = clean::Seen {
            apps,
            programs: vec![program("OneDrive", "OneDrive.exe", true), program("Steam", "steam.exe", true), program("Spotify", "Spotify.exe", false)],
            junk: [350 << 20, 12 << 20, 3 << 29],
            starts: None,
            hiber: Some(13 << 30),
            copilot: true,
            facts: clean::Facts { build: 26100, records: true, ..Default::default() },
        };
        let set = |keys: &[&str]| keys.iter().map(|k| k.to_string()).collect();
        clean::rows(r"Software\GlimtTestNothing\", &seen, &set(before), &set(cleaned))
    }

    /// Every app there is beside all else: no question can be longer.
    fn longest_question() -> (String, String) {
        let mut here: Vec<Row> = made_up_cleaner(&[], &[]).into_iter().filter(|r| r.what != What::Link && !r.done).collect();
        here.extend(UNWANTED.iter().enumerate().filter(|a| a.1.4.is_empty()).map(|(order, a)| Row { group: 0, level: 1, order, what: What::App(a.0.into()), key: String::new(), name: t(a.1).into(), detail: String::new(), done: false, ours: false, bytes: 0 }));
        clean::question(&here)
    }

    #[test]
    fn clean_panel_picture() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        g.load_wallpaper(&sys::wallpaper_path());
        g.set_hour(16.7);
        g.origin = (400.0, 100.0);
        let mut app = App::new(State::new(), sys::now());
        let draw = |app: &App, g: &Gfx, kind: Kind, file: &str| {
            let (w, h) = app.size(kind);
            let mut hits = vec![];
            g.canvas(w as i32, h as i32, 1.0, |g| hits = app.paint(g, kind), |_, pixels| save_png(&g.images, file, w as u32, h as u32, pixels)).unwrap();
            assert!(hits.iter().all(|(r, _)| r.left >= 0.0 && r.top >= 0.0 && r.right <= w && r.bottom <= h), "{file}");
            hits.into_iter().map(|h| h.1).collect::<Vec<_>>()
        };
        for (style, look) in [("", 0), ("95-", look::named("Windows 95").unwrap())] {
            app.state.look = look;
            let file = |name: &str| format!("glimt-rensa-{style}{name}.png");
            let draw = |app: &App, name: &str| draw(app, &g, Kind::Clean, &file(name));
            app.clean = Clean { busy: true, ..Default::default() };
            assert_eq!(draw(&app, "tittar"), [Action::Close(Kind::Clean)]);
            app.clean = Clean { rows: made_up_cleaner(&["adid", "typing"], &["app Microsoft.BingSports", "app Microsoft.ZuneVideo", "start Spotify"]), ..Default::default() };
            for (tab, name) in CLEAN_TABS.iter().enumerate() {
                app.clean.tab = tab as u8;
                let hits = draw(&app, &format!("flik-{tab}"));
                assert!(!hits.contains(&Action::CleanNow), "{name}: nothing is ticked from the start");
            }
            // Rensat: Ångra and Hämta, and nothing to tick.
            app.clean.tab = tab::DONE;
            let hits = draw(&app, "rensat");
            assert!(hits.contains(&Action::BackAll) && hits.iter().any(|a| matches!(a, Action::Back(_))) && !hits.iter().any(|a| matches!(a, Action::Tick(_))));

            // Rekommenderat ticks nothing that needs an administrator or deletes files; Max never ticks by hand or a start-up program.
            app.clean.tab = 0;
            for level in [0, 1] {
                let set = app.level_set(level);
                assert!(!set.is_empty());
                for &i in &set {
                    let row = &app.clean.rows[i];
                    assert!(row.level <= level && !row.done && !row.admin() && !matches!(row.what, What::Start(_) | What::Link), "{}", row.name);
                    assert!(level == 1 || row.what != What::Junk);
                }
            }
            app.clean.ticked = app.level_set(1);
            assert!(draw(&app, "max").contains(&Action::CleanNow));
            app.clean.tab = tab::JUNK;
            app.clean.ticked.extend((0..app.clean.rows.len()).filter(|&i| app.clean.rows[i].group == tab::JUNK && app.clean.rows[i].what != What::Link));
            draw(&app, "valda-skrap");
            app.clean.busy = true;
            assert_eq!(draw(&app, "arbetar"), [Action::Close(Kind::Clean)], "nothing can be changed while it works");
            app.clean.asking = true;
            draw(&app, "fragar");
            (app.clean.busy, app.clean.asking, app.clean.ticked) = (false, false, Default::default());
            (app.clean.tab, app.clean.message) = (tab::APPS, format!("{} {}", fill("{} rensade.", 9), t("En del syns först när du loggat ut och in.")));
            draw(&app, "klart");
            (app.clean.message, app.clean.back) = (String::new(), ["Nyheter", "Stoppa reklam och tips", "OneDrive", "Skype", "Väder"].map(|n| t(n).to_string()).to_vec());
            draw(&app, "tillbaka");
            app.clean = Clean { rows: app.clean.rows.iter().filter(|r| r.what == What::Link).cloned().collect(), ..Default::default() };
            draw(&app, "tom");
            app.clean.tab = tab::DONE;
            draw(&app, "tom-rensat");
        }

        // The wheel stops at both ends, and the ticks stay on their rows.
        app.state.look = 0;
        app.clean = Clean { rows: made_up_cleaner(&[], &[]), ..Default::default() };
        let apps = app.clean.rows.iter().filter(|r| r.group == tab::APPS && r.what != What::Link).count();
        assert!(apps + 1 > 10 && !app.scroll_clean(-1));
        app.clean.ticked.insert(0);
        assert!(app.scroll_clean(100) && app.clean.scroll == apps + 1 - 10 && !app.scroll_clean(1));
        draw(&app, &g, Kind::Clean, "glimt-rensa-rullad.png");
        assert_eq!(app.clean.ticked, [0].into());

        // The longest questions fit on a screen of 1920 x 1080 at 150 %.
        let (title, text) = longest_question();
        app.ask = Some(Ask { title: title.clone(), text: text.clone(), yes: t("Rensa valda"), other: "" });
        assert!(app.size(Kind::Ask).1 <= 620.0, "{}", app.size(Kind::Ask).1);
        assert!(draw(&app, &g, Kind::Ask, "glimt-rensa-fraga.png") == [Action::No, Action::Yes]);
        app.state.look = look::named("Windows 95").unwrap();
        draw(&app, &g, Kind::Ask, "glimt-rensa-95-fraga.png");
        app.state.look = 0;
        app.ask = Some(Ask { title: t("Ta bort Glimt?").into(), text: ["Aktivitetsfältet, temat, låsskärmen och inställningarna du ändrat i Windows blir som förut.\n\nDina val och anteckningen på skrivbordet hamnar i papperskorgen. Till sist visas Glimt.exe i Utforskaren, så att du kan slänga den.", "Appar du har rensat kommer inte tillbaka av sig själva: hämta dem först under Rensat, de som går att hämta.", "Viloläget förblir avstängt."].map(t).join("\n\n"), yes: t("Ta bort"), other: "" });
        draw(&app, &g, Kind::Ask, "glimt-rensa-tabort-glimt.png");
    }

    #[test]
    fn mixer_keeps_its_order_and_its_levels() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        g.load_wallpaper(&sys::wallpaper_path());
        g.set_hour(16.7);
        g.origin = (900.0, 500.0);
        let mut app = App::new(State::new(), sys::now());
        let sound = |program: &str, level: f32, muted| Sound { program: program.into(), level, muted };
        let sounds = vec![sound(SYSTEM_SOUNDS, 1.0, false), sound(r"C:\Windows\regedit.exe", 0.35, false), sound(r"C:\Windows\explorer.exe", 0.6, true), sound(MASTER, 0.72, false)];
        assert!(app.set_sounds(&g, 1.0, sounds.clone()));
        assert!(!app.set_sounds(&g, 1.0, sounds), "nothing new, nothing to redraw");
        assert_eq!((app.mixer[0].sound.level, app.mixer[3].name.as_str()), (0.72, "System sounds"));
        let low = app.size(Kind::Mixer).1;
        let speaker = |name: &str, used| Speaker { name: name.into(), id: name.into(), used };
        app.speakers = vec![speaker("LG Monitor (HDMI)", false)];
        assert_eq!(app.size(Kind::Mixer).1, low, "a single one is no choice");
        app.speakers.push(speaker("Buds (Stereo)", true));
        let (w, h) = app.size(Kind::Mixer);
        let mut hits = vec![];
        g.canvas(w as i32, h as i32, 1.0, |g| hits = app.paint(g, Kind::Mixer), |_, pixels| save_png(&g.images, "glimt-ljud.png", w as u32, h as u32, pixels)).unwrap();
        assert!(hits.iter().any(|h| h.1 == Action::Speaker(0)) && hits.iter().any(|h| h.1 == Action::Speaker(1)));
        // One with a loudspeaker of its own, and one whose own is away.
        let draw = |app: &App, g: &Gfx, file: &str| {
            let (w, h) = app.size(Kind::Mixer);
            let mut hits = vec![];
            g.canvas(w as i32, h as i32, 1.0, |g| hits = app.paint(g, Kind::Mixer), |_, pixels| save_png(&g.images, file, w as u32, h as u32, pixels)).unwrap();
            hits.into_iter().map(|h| h.1).collect::<Vec<_>>()
        };
        assert!(!hits.iter().any(|h| matches!(h.1, Action::Route(_))), "a Windows without such a choice shows none");
        let route = |program: &str, id: &str, name: &str| Route { program: program.into(), id: id.into(), name: name.into() };
        app.routes = Some(vec![route(r"C:\Windows\regedit.exe", "LG Monitor (HDMI)", "LG Monitor (HDMI)"), route(r"C:\Windows\explorer.exe", "gone", "Headphones (WH-1000XM4 Hands-Free AG Audio)")]);
        let explorer = app.mixer.iter().position(|c| c.sound.program.ends_with("explorer.exe")).unwrap();
        let pressed = draw(&app, &g, "glimt-ljud-egen.png");
        assert_eq!(pressed.iter().filter(|h| matches!(h, Action::Route(_))).count(), 2, "not all sound and not Windows' own");
        let closed = app.size(Kind::Mixer).1;
        app.routing = Some(app.mixer[explorer].sound.program.clone());
        assert_eq!(app.size(Kind::Mixer).1, closed + 2.0 * SPEAKER, "the computer's own and the one that is away");
        let pressed = draw(&app, &g, "glimt-ljud-valj.png");
        assert!([Action::RouteTo(0), Action::RouteTo(1), Action::RouteTo(2), Action::Route(explorer)].iter().all(|a| pressed.contains(a)));
        assert!(!pressed.iter().any(|h| matches!(h, Action::Speaker(_) | Action::RouteTo(3))), "the one that is away cannot be pressed");
        app.speakers.truncate(1);
        let pressed = draw(&app, &g, "glimt-ljud-en-hogtalare.png");
        assert!(pressed.contains(&Action::RouteTo(0)) && !pressed.contains(&Action::RouteTo(2)), "a choice can be taken back also when only one is there");
        (app.routing, app.routes) = (None, Some(vec![]));
        assert!(!draw(&app, &g, "glimt-ljud-en-hogtalare-ingen.png").iter().any(|h| matches!(h, Action::Route(_) | Action::RouteTo(_))), "with one there is nothing to choose");

        // Nine programs and five loudspeakers on a screen of 1280 x 720: the panel stays on it, and the wheel reaches every row.
        app.speakers = (0..5).map(|i| speaker(["Speakers (Realtek(R) Audio)", "LG Monitor (HDMI)", "Headphones (WH-1000XM4 Stereo)", "Buds (Stereo)", "Digital Output"][i], i == 0)).collect();
        let nine: Vec<Sound> = [MASTER.to_string(), SYSTEM_SOUNDS.into()].into_iter().chain((1..=8).map(|i| format!(r"C:\x\Program {i}.exe"))).map(|p| sound(&p, 0.5, false)).collect();
        app.set_sounds(&g, 1.0, nine);
        assert!(app.routing.is_none(), "a program that is gone takes its list with it");
        for (room, routing) in [(630.0, false), (630.0, true), (678.0, false)] {
            app.mixer_room = room;
            app.routing = routing.then(|| r"C:\x\Program 1.exe".into());
            app.mixer_scroll = 0;
            let mut reached = BTreeSet::new();
            loop {
                assert!(app.size(Kind::Mixer).1 <= room, "{} in {room}", app.size(Kind::Mixer).1);
                reached.extend(draw(&app, &g, "glimt-ljud-lag.png").into_iter().filter_map(|a| if let Action::Level(i) = a { Some(i) } else { None }));
                if !app.scroll_mixer(2) {
                    break;
                }
            }
            assert_eq!(reached.len(), 10, "{room}");
        }
        (app.mixer_room, app.mixer_scroll) = (f32::MAX, 0);
        assert_eq!(app.channels_shown(), (0, CHANNELS));
        let slider = hits.iter().find(|h| h.1 == Action::Level(0)).unwrap().0;
        assert_eq!([level_at(&slider, -50.0), level_at(&slider, (slider.left + slider.right) / 2.0), level_at(&slider, 9999.0)], [0.0, 0.5, 1.0]);
    }

    #[test]
    fn the_widgets_page_has_room_for_all_its_rows() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let g = Gfx::new().unwrap();
        let mut app = App::new(State::new(), sys::now());
        app.tab = page::PARTS;
        app.state.hidden.clear(); // every widget that brings a row of its own
        let (w, h) = app.size(Kind::Settings);
        let mut hits = vec![];
        g.canvas(w as i32, h as i32, 1.0, |g| hits = app.paint(g, Kind::Settings), |_, pixels| save_png(&g.images, "glimt-installningar-delar-alla.png", w as u32, h as u32, pixels)).unwrap();
        // The last row has a line of words under it.
        let last = hits.iter().find(|hit| hit.1 == Action::Set(Setting::PauseTrail)).unwrap().0;
        assert!((last.top + last.bottom + SETTING) / 2.0 + 25.0 <= TOP + SETTINGS.1 - 8.0, "{}", last.bottom);
    }

    #[test]
    fn every_hit_lies_inside_its_window() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let g = Gfx::new().unwrap();
        let mut app = App::new(State::new(), sys::now());
        app.load_pins(&g, 1.0);
        app.open = 1.0;
        app.clean.rows = made_up_cleaner(&[], &[]);
        app.clean.ticked.insert(0);
        for kind in Kind::ALL {
            let (w, h) = app.size(kind);
            let mut hits = vec![];
            g.canvas(w as i32, h as i32, 1.0, |g| hits = app.paint(g, kind), |_, _| Ok(())).unwrap();
            assert!(hits.iter().all(|(r, _)| r.left >= 0.0 && r.top >= 0.0 && r.right <= w && r.bottom <= h), "{kind:?}");
        }
    }
}
