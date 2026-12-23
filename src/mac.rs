//! Windows-backed controls for the optional macOS layout.
use super::*;

fn tile(r: Rect, d: f32) -> Rect {
    rect((r.left+r.right-d)*0.5, (r.top+r.bottom-d)*0.5-1.0, d, d)
}

pub(super) fn explorer(item: &Item) -> bool {
    [&item.program,&item.launch].iter().any(|path| path.rsplit(['/', '\\']).next().is_some_and(|p| p.eq_ignore_ascii_case("explorer.exe") || p.eq_ignore_ascii_case("Microsoft.Windows.Explorer") || p.eq_ignore_ascii_case("File Explorer.lnk")))
}

pub(super) fn app_tile(g: &Gfx, r: Rect, icon: &ID2D1Bitmap) {
    // The icon itself is the tile, see `Gfx::fitted`. Nothing lies behind it.
    g.icon(icon,tile(r,(r.right-r.left)*1.15));
}

pub(super) fn running(g:&Gfx,area:Rect,edge:usize,dark:bool) {
    let (cx,cy) = ((area.left+area.right)*0.5,(area.top+area.bottom)*0.5);
    let (x,y) = match edge {
        1=>(cx,area.top-0.3),2=>(area.left-0.3,cy),3=>(area.right+0.3,cy),_=>(cx,area.bottom+0.3)
    };
    g.fill(rect(x-1.25,y-1.25,2.5,2.5),1.25,if dark { tone([0.025,0.045,0.075],0.92) } else { bright(0.92) });
}

/// The name of what the pointer is at, in a light bubble that points at it from `r`.
pub(super) fn bubble(g: &Gfx, r: Rect, middle: f32, down: bool, name: &str) {
    let face = Color { r: 0.90, g: 0.925, b: 0.94, a: 0.90 };
    g.floating.set(false);
    g.fill(r, 9., face);
    let y = if down { r.bottom - 0.3 } else { r.top + 0.3 };
    let tip = if down { y + 5. } else { y - 5. };
    g.shape(&[(middle-6.,y),(middle+6.,y),(middle,tip)], face, face, false);
    g.text(name, rect(r.left+8.,r.top,r.right-r.left-16.,r.bottom-r.top), 12., 500, Align::Center, tone([0.08,0.09,0.11],1.));
}

pub(super) fn transport(g:&Gfx,r:Rect,command:Command,playing:bool,compact:bool,alpha:f32) {
    let (x,y) = ((r.left+r.right)*0.5,(r.top+r.bottom)*0.5);
    let c = white(alpha);
    let triangle = |x:f32,width:f32,h:f32| g.shape(&[(x,y-h),(x+width,y),(x,y+h)],c,c,false);
    match command {
        Command::Toggle if playing => {
            for dx in [-5.7,1.7] { g.fill(rect(x+dx,y-7.,4.,14.),1.,c); }
        }
        Command::Toggle => triangle(x-5.,12.,7.5),
        Command::Next | Command::Previous => {
            let d = if matches!(command,Command::Next) {1.} else {-1.};
            if compact {
                triangle(x-8.*d,8.5*d,5.5);
                triangle(x-0.2*d,8.5*d,5.5);
            } else {
                triangle(x-6.*d,10.5*d,6.6);
                g.fill(rect(x+5.25*d-1.65,y-6.5,3.3,13.),1.,c);
            }
        }
        _ => {}
    }
}

impl App {
    pub(super) fn mac_music(&self,g:&Gfx) -> Hits {
        let mut hits = vec![];
        let r = |x,y,w,h|rect(SIDE+x,TOP+y,w,h);
        let full = r(0.,0.,276.,194.);
        g.control_glass(full,38.,self.pointer.filter(|p| p.0 == Kind::Music).map(|p| (p.1,p.2)), false);
        g.floating.set(true);
        let cover = r(22.,21.,64.,64.);
        if let Some(bitmap) = &self.cover {g.picture(bitmap,cover,21.,1.);}
        else {
            g.fill(cover,21.,white(0.19));
            g.symbol("\u{E8D6}",cover,25.,white(1.));
        }
        let song = self.song.as_ref();
        g.text(song.map_or(t("Spelas inte"),|s|&s.title),r(100.,29.,158.,24.),16.,600,Align::Left,white(1.));
        if let Some(s)=song {
            g.text(&s.artist,r(100.,54.,158.,21.),14.,400,Align::Left,white(0.87));
            hits.push((r(20.,18.,236.,70.),Action::Source));
        }
        let bar = r(28.,124.,220.,18.);
        let y = bar.top+9.;
        if let Some((now,length)) = self.place_in_song() {
            let time = |s:f32| format!("{}:{:02}",s as u32/60,s as u32%60);
            g.text(&time(now),r(29.,104.,85.,18.),12.,500,Align::Left,white(0.93));
            let left = format!("−{}",time(length-now));
            let w = g.width(&left,12.,500)+3.;
            g.text(&left,r(248.-w,104.,w,18.),12.,500,Align::Left,white(0.93));
            self.song_bar(g,Kind::Music,&bar,y,now/length,&white,white(1.));
            g.fill(rect(bar.left+220.*now/length-4.,y-4.,8.,8.),4.,white(1.));
            hits.push((bar,Action::Seek));
        } else {g.fill(r(28.,130.,220.,4.),2.,white(0.26));}
        for (i,action) in [Action::Media(Command::Seek(0.)), Action::Media(Command::Previous),
            Action::Media(Command::Toggle), Action::Media(Command::Next),Action::Source].into_iter().enumerate() {
            let area = r(22.+49.*i as f32,143.,36.,36.);
            if self.pointed(Kind::Music,&area) {g.fill(area,18.,white(0.14));}
            match action {
                Action::Media(Command::Seek(_)) => g.symbol("\u{E72C}",area,16.,white(0.98)),
                Action::Media(cmd) => transport(g,area,cmd,song.is_some_and(|s|s.playing),false,1.),
                _ => g.symbol("\u{E8A7}",area,16.,white(0.98)),
            }
            hits.push((area,action));
        }
        hits
    }

    pub(super) fn mac_bar(&self, g: &Gfx) -> Hits {
        let width = self.desktop_size.0;
        let bar = rect(0.,0.,width,30.);
        g.keep(bar);
        // Keep the desktop visible right up to the edge, with shade only behind text.
        g.sheen(bar,0.,tone([0.025,0.03,0.05],0.19),tone([0.025,0.03,0.05],0.01),false);
        g.floating.set(true);
        let mut hits = vec![];
        let mut hint = String::new();
        let mut add = |x, w, action| {
            let r = rect(x,1.,w,28.);
            if action==Action::Quick && self.control_open {
                g.fill(rect(x+1.,3.,w-2.,24.),12.,white(0.25));
            }
            if self.pointed(Kind::Island,&r) {
                g.fill(r,10.,white(0.16));
                hint = match action {
                    Action::MacWifi => t("Nätverk och internet").into(),
                    Action::Tray => t("Program i bakgrunden").into(),
                    Action::Quick => t("Kontrollcenter").into(),
                    Action::Mixer => t("Ljud").into(),
                    Action::Spotlight => "Spotlight".into(),
                    Action::Notices => t("Aviseringar").into(),
                    Action::MacOpen(_) => format!("{}  {}%",t("Batteri"),self.status.battery.map_or(0, |p|p.0)),
                    _ => String::new(),
                };
            }
            hits.push((r,action));
            r
        };
        add(6.,34.,Action::MacMenu(0));
        // There is no island here, so in December the emblem moves down a little and wears the hat.
        if super::festive::on(&self.now, &self.state) {
            g.emblem(rect(14.,8.,18.,18.));
            super::festive::hat(g, 19., 10., 0.66);
        } else {
            g.emblem(rect(14.,5.,18.,18.));
        }
        let n = self.now;
        let day: String = capitalised(WEEKDAYS[n.wDayOfWeek as usize%7]).chars().take(3).collect();
        let month: String = capitalised(MONTHS[(n.wMonth as usize+11)%12]).chars().take(3).collect();
        let shown = |n:u8| self.state.mac_status & (1<<n) != 0;
        let clock = if shown(5) {format!("{day} {month} {}  {}:{:02}",n.wDay,n.wHour,n.wMinute)}
            else {format!("{}:{:02}",n.wHour,n.wMinute)};
        let clock = match &self.timer {
            Some(timer) => {
                let left = timer.until.saturating_duration_since(std::time::Instant::now()).as_secs();
                format!("{}:{:02}  {clock}", left / 60, left % 60)
            }
            None => clock,
        };
        let w = g.width(&clock,12.5,600)+20.;
        let mut right = width-w-5.;
        g.text(&clock,add(right,w,Action::Notices),12.5,600,Align::Center,white(1.));
        for (symbol,action) in [("",Action::Tray),("",Action::Quick),("\u{E721}",Action::Spotlight),(if self.status.online {"\u{E701}"} else {"\u{E783}"},Action::MacWifi)] {
            if matches!(action,Action::Tray) && !shown(4) || action==Action::Spotlight && !shown(3) || action==Action::MacWifi && !shown(0) {continue;}
            if right < 152. { break; }
            let w=if action==Action::Quick {42.} else {31.};
            right -= w;
            let slot = add(right,w,action);
            let cx=right+w*0.5;
            if action == Action::Tray {
                let orb = rect(cx-7.,8.,14.,14.);
                g.sheen(orb,7.,tone([1.,0.38,0.17],1.),tone([0.29,0.24,0.98],1.),false);
                g.glow_in(orb,7.,(cx+3.,18.),7.,tone([0.12,0.94,1.],1.));
                for j in -1..=1 {
                    g.fill(rect(cx+3.45*j as f32-1.,14.,2.,2.),1.,white(1.));
                }
            } else if action == Action::Quick {
                for (y,dx) in [(8.8,1.45),(15.8,7.95)] {
                    g.outline(rect(cx-6.,y,12.,5.),2.5,white(1.),1.25);
                    g.fill(rect(cx-6.+dx,y+1.15,2.7,2.7),1.35,white(1.));
                }
            } else { g.symbol(symbol,slot,14.,white(1.)); }
        }
        if let Some((level,charging)) = self.status.battery && shown(2) && right>240. {
            right-=42.;
            add(right,42.,Action::MacOpen("ms-settings:powersleep"));
            g.outline(rect(right+8.,9.5,23.,11.),3.,white(0.85),1.);
            g.fill(rect(right+32.,13.,2.,4.),1.,white(0.85));
            g.fill(rect(right+9.5,11.,20.*level.min(100) as f32/100.,8.),1.5,if charging {tone([0.4,1.,0.6],1.)} else {white(1.)});
        }
        if shown(1) && right>240. {
            right-=30.;
            g.symbol("\u{E767}",add(right,30.,Action::Mixer),13.,white(1.));
        }
        // A program that listens to the microphone, by name at first and then only as a dot.
        if let Some((name, told)) = &self.mic && right>240. {
            let w = if *told {g.width(name,12.,600).min(94.)+26.} else {20.};
            right-=w;
            g.fill(rect(right+6.,11.,8.,8.),4.,hex(MIC));
            if *told { g.text(name,rect(right+18.,1.,w-20.,28.),12.,600,Align::Left,white(1.)); }
        }
        let active = if self.prefs.active {t("Systeminställningar")} else { self.mac_app().map_or(t("Filhanteraren"),|i|i.name.as_str()) };
        let mut x = 40.;
        for (i,name) in [active,t("Arkiv"),t("Redigera"),t("Visning"),t("Gå"),t("Fönstermeny"),t("Hjälp")].into_iter().enumerate() {
            let weight = if i == 0 { 700 } else { 500 };
            let w = g.width(name,13.,weight).min(142.)+21.;
            if x+w > right-6. { break; }
            g.text(name,add(x,w,Action::MacMenu(i+1)),13.,weight,Align::Center,white(1.));
            x+=w;
        }
        // The menu bar has no island, so what Glimt has to say is written here.
        if hint.is_empty() && let Some(n) = self.peek.as_ref().filter(|p| p.until > std::time::Instant::now() && self.buds_shown().is_none() && self.volume_told().is_none()).and_then(|p| p.notice.as_ref()) {
            hint = if n.text.is_empty() { n.title.clone() } else { format!("{}: {}", n.title, n.text) };
        }
        if !hint.is_empty() {
            let w = (g.width(&hint,12.,600)+22.).min(right-x-12.);
            if w > 60. {
                let r = rect(right-w-6.,3.,w,24.);
                g.fill(r,12.,tone([0.05,0.07,0.12],0.58));
                g.text(&hint,r,12.,600,Align::Center,white(1.));
            }
        }
        self.buds_mac(g, &mut hits);
        if let Some(level) = self.volume_told() {
            // In the middle, because a maximised window has its buttons at the right.
            let r = rect((width - 260.) / 2., 38., 260., 44.);
            g.control_glass(r, 22., None, false);
            // A shade of its own: the glass of the bar cannot know that a white window lies behind it.
            g.fill(r, 22., tone([0.05, 0.07, 0.12], 0.68));
            g.symbol(speaker_symbol(Some(level)), rect(r.left + 10., r.top, 30., 44.), 15., white(1.));
            let line = rect(r.left + 48., r.top + 19.5, 152., 5.);
            g.fill(line, 2.5, white(0.24));
            if level > 0 { g.fill(Rect { right: line.left + (152. * level.min(100) as f32 / 100.).max(5.), ..line }, 2.5, white(1.)); }
            g.text(&format!("{level}%"), rect(line.right + 2., r.top, 44., 44.), 12.5, 600, Align::Right, white(0.92));
        }
        hits
    }

    /// The volume, while the menu bar tells what it has just become.
    pub(super) fn volume_told(&self) -> Option<u8> {
        self.peek.as_ref().filter(|p| p.until > std::time::Instant::now())?.notice.as_ref().filter(|n| n.app == t("Ljud"))?;
        self.status.volume
    }
}

/// Rows of programs in the Apps view that show at once, how high they are, and the icons in them.
pub(super) const APP_LINES: usize = 4;
pub(super) const APP_HIGH: f32 = 96.;
const APP_ICON: f32 = 48.;

impl App {
    /// The program in front, when the menus are about it and not about Finder.
    pub fn mac_app(&self) -> Option<&Item> {
        if self.prefs.active { return None; }
        self.items.iter().find(|i| !explorer(i) && i.windows.contains(&self.last))
    }

    /// The file manager when it has windows. It is not among the apps in the dock, because Finder is there already.
    pub fn finder(&self) -> Option<usize> {
        self.items.iter().position(|i| explorer(i) && !i.windows.is_empty())
    }

    /// How high the Apps view is, from the top of the card.
    pub(super) fn mac_apps_high(&self) -> f32 {
        64. + if self.search.pins > 0 { 26. + APP_HIGH + 10. } else { 0. } + 26. + APP_LINES as f32 * APP_HIGH + 12.
    }

    /// The Apps view of macOS: the apps in the dock first, and then all of them from A to Z, as large icons.
    pub(super) fn mac_apps(&self, g: &Gfx, hits: &mut Hits, r: Rect) {
        let search = &self.search;
        // The letters stand on the left of their apps, and at the right side to go to one of them.
        const LETTER: f32 = 24.;
        const INDEX: f32 = 20.;
        let (left, wide) = (r.left - 6. + LETTER, (r.right - r.left + 14. - LETTER - INDEX) / COLUMNS as f32);
        let mut y = r.top + 50.;
        let title = |text: &str, y: f32| g.text(text, rect(r.left + 2., y, 400., 20.), 12.5, 600, Align::Left, white(0.72));
        let line = |y: f32| g.fill(rect(r.left - 2., y, r.right - r.left + 4., 0.8), 0., white(0.16));
        let mut tile = |i: usize, column: usize, y: f32| {
            let Some(found) = search.results.get(i) else { return };
            let place = rect(left + column as f32 * wide + 3., y + 2., wide - 6., APP_HIGH - 4.);
            if i == search.chosen || self.pointed(Kind::Search, &place) {
                g.fill(place, 16., white(if i == search.chosen { 0.15 } else { 0.09 }));
            }
            let icon = rect((place.left + place.right - APP_ICON) / 2., place.top + 9., APP_ICON, APP_ICON);
            match &found.icon {
                Some(picture) => g.icon(picture, icon),
                None => g.symbol(found.symbol, icon, 28., white(0.6)),
            }
            g.text(&found.name, rect(place.left + 3., place.top + 64., place.right - place.left - 6., 20.), 11.8, 500, Align::Center, white(0.97));
            hits.push((place, Action::Result(i)));
        };
        line(y - 8.);
        if search.pins > 0 {
            title(t("I dockan"), y);
            (0..search.pins).for_each(|i| tile(i, i, y + 22.));
            y += 26. + APP_HIGH + 10.;
            line(y - 8.);
        }
        title(t("Alla program"), y);
        for (n, row) in search.lines.iter().skip(search.scroll).take(APP_LINES).enumerate() {
            let top = y + 22. + n as f32 * APP_HIGH;
            (0..row.count).for_each(|column| tile(row.first + column, column, top));
            if let Some(letter) = row.letter {
                g.text(&letter.to_string(), rect(r.left - 4., top + 22., LETTER, 24.), 17., 700, Align::Center, white(0.92));
            }
        }
        // Every letter there is. The one that is at the top now is the brightest, and a click goes to one of them.
        let letters: Vec<(usize, char)> = search.lines.iter().enumerate().filter_map(|(i, line)| Some((i, line.letter?))).collect();
        let all = APP_LINES as f32 * APP_HIGH - 8.;
        let high = (all / letters.len().max(1) as f32).min(18.);
        let here = letters.iter().rposition(|l| l.0 <= search.scroll).unwrap_or(0);
        for (n, (line, letter)) in letters.iter().enumerate() {
            let place = rect(r.right - INDEX + 10., y + 24. + (all - high * letters.len() as f32) / 2. + n as f32 * high, INDEX, high);
            let on = self.pointed(Kind::Search, &place);
            if on { g.fill(place, 6., white(0.16)); }
            g.text(&letter.to_string(), place, 10.5, if n == here { 700 } else { 500 }, Align::Center, white(if on || n == here { 1. } else { 0.55 }));
            hits.push((place, Action::Letter(*line)));
        }
    }
}

/// How a shortcut is written on a Mac: with the signs that are on its keys, in the order that Apple has them, and nothing between them.
/// The key that does on a Mac what Ctrl does in Windows is ⌘.
pub(super) fn keys(text: &str) -> String {
    let (mut rest, mut signs) = (text, vec![]);
    while let Some((at, sign, more)) = [("Alt+", 1, '⌥'), ("Shift+", 2, '⇧'), ("Ctrl+", 3, '⌘')].iter().find_map(|(name, at, sign)| Some((*at, *sign, rest.strip_prefix(name)?))) {
        signs.push((at, sign));
        rest = more;
    }
    signs.sort();
    let key = if rest == "-" { "−" } else { rest };
    signs.into_iter().map(|s| s.1).chain(key.chars()).collect()
}

type Entry = (&'static str, String, Action);

fn line() -> Entry { ("", String::new(), Action::Line) }

/// The menus along the top, from the apple to Help. They are those that macOS has, about the program in front when there is one
/// and about Finder otherwise. What a program has in menus of its own cannot be known, so its keys are pressed instead.
pub fn mac_menu(index: usize, app: Option<&str>) -> Vec<Entry> {
    const CTRL: u8 = 1;
    let item = |symbol: &'static str, name: &str, action: Action| -> Entry { (symbol, name.into(), action) };
    let key = |symbol: &'static str, name: &str, keys: &str, key: u8, with: u8| -> Entry { (symbol, format!("{name}\t{keys}"), Action::MacKeys(key as u16, with)) };
    match (index, app) {
        (0, _) => vec![
            item("\u{E946}", t("Om den här datorn"), Action::MacOpen("ms-settings:about")), line(),
            item("\u{E713}", t("Systeminställningar"), Action::SettingsAt(None)), line(),
            item("\u{E711}", t("Tvinga avsluta…"), Action::MacOpen("taskmgr.exe")), line(),
            item("\u{E708}", t("Vila"), Action::Power(Power::Sleep)),
            item("\u{E72C}", t("Starta om"), Action::Power(Power::Restart)),
            item("\u{E7E8}", t("Stäng av"), Action::Power(Power::Off)), line(),
            item("\u{E72E}", t("Lås skärmen"), Action::Power(Power::Lock)),
        ],
        (1, Some(app)) => vec![
            item("\u{E8B7}", t("Visa i Utforskaren"), Action::Reveal), line(),
            item("\u{ED1A}", &fill("Göm {}", app), Action::MacWindow(1)), line(),
            (("\u{E711}"), format!("{}\tAlt+F4", fill("Avsluta {}", app)), Action::CloseProgram),
        ],
        (1, None) => vec![
            item("\u{E713}", t("Inställningar"), Action::SettingsAt(None)), line(),
            item("\u{E74D}", t("Töm papperskorgen"), Action::EmptyBin), line(),
            item("\u{E7E8}", t("Avsluta Glimt"), Action::Quit),
        ],
        (2, Some(_)) => vec![
            key("\u{E78B}", t("Nytt fönster"), "Ctrl+N", b'N', CTRL),
            key("\u{E8E5}", t("Öppna…"), "Ctrl+O", b'O', CTRL), line(),
            key("\u{E74E}", t("Spara"), "Ctrl+S", b'S', CTRL),
            key("\u{E749}", t("Skriv ut…"), "Ctrl+P", b'P', CTRL), line(),
            item("\u{E711}", t("Stäng fönstret"), Action::MacWindow(0)),
        ],
        (2, None) => vec![
            item("\u{E78B}", t("Nytt utforskarfönster"), Action::MacOpen("explorer.exe")), line(),
            (("\u{E721}"), format!("{}\tAlt+Space", t("Sök")), Action::Spotlight),
        ],
        (3, Some(_)) => vec![
            key("\u{E7A7}", t("Ångra"), "Ctrl+Z", b'Z', CTRL),
            key("\u{E7A6}", t("Gör om"), "Ctrl+Y", b'Y', CTRL), line(),
            key("\u{E8C6}", t("Klipp ut"), "Ctrl+X", b'X', CTRL),
            key("\u{E8C8}", t("Kopiera"), "Ctrl+C", b'C', CTRL),
            key("\u{E77F}", t("Klistra in"), "Ctrl+V", b'V', CTRL),
            key("\u{E8B3}", t("Markera allt"), "Ctrl+A", b'A', CTRL), line(),
            key("\u{E721}", t("Sök"), "Ctrl+F", b'F', CTRL),
        ],
        (3, None) => vec![
            item("\u{E77F}", t("Visa urklipp"), Action::Tool(crate::toolbox::Tab::Copied)),
            item("\u{F2B7}", t("Språk och tangentbord"), Action::Keyboard(false)),
        ],
        // The keys for plus, minus, 0 and F11.
        (4, Some(_)) => vec![
            key("\u{E8A3}", t("Zooma in"), "Ctrl++", 0xBB, CTRL),
            key("\u{E71F}", t("Zooma ut"), "Ctrl+-", 0xBD, CTRL),
            key("\u{E9A6}", t("Verklig storlek"), "Ctrl+0", b'0', CTRL), line(),
            key("\u{E740}", t("Helskärm"), "F11", 0x7A, 0),
        ],
        (4, None) => vec![
            item("\u{E790}", t("Utseende"), Action::SettingsAt(Some(page::COLOUR))),
            item("\u{E91B}", t("Skrivbordsbild"), Action::SettingsAt(Some(page::WALLPAPER))),
            item("\u{ECA5}", t("Redigera widgetar"), Action::SettingsAt(Some(page::PARTS))), line(),
            item("\u{E7F4}", t("Bildskärmens inställningar"), Action::Screen),
        ],
        (5, _) => vec![
            item("\u{E71D}", t("Appar"), Action::Search),
            item("\u{E8A5}", t("Dokument"), Action::MacOpen("shell:Personal")),
            item("\u{E7F4}", t("Skrivbord"), Action::DesktopFolder),
            item("\u{E896}", t("Hämtade filer"), Action::MacOpen("shell:Downloads")),
            item("\u{EB9F}", t("Bilder"), Action::MacOpen("shell:My Pictures")), line(),
            item("\u{E977}", t("Den här datorn"), Action::MacOpen("shell:MyComputerFolder")),
            item("\u{E74D}", t("Papperskorg"), Action::Bin),
        ],
        (6, Some(_)) => vec![
            item("\u{E738}", t("Minimera"), Action::MacWindow(1)),
            item("\u{E922}", t("Zooma"), Action::MacWindow(2)), line(),
            item("\u{E90C}", t("Till vänster halva"), Action::Half(true)),
            item("\u{E90D}", t("Till höger halva"), Action::Half(false)),
            item("\u{E718}", t("Håll överst i litet format"), Action::PinWindow),
        ],
        (6, None) => vec![
            item("\u{E9E9}", t("Kontrollcenter"), Action::Quick),
            item("\u{EA8F}", t("Aviseringar"), Action::Notices), line(),
            item("\u{E75B}", t("Dockans inställningar"), Action::SettingsAt(Some(page::DOCK))),
        ],
        _ => vec![
            item("\u{E897}", t("Hjälp för Glimt"), Action::MacOpen("https://github.com/aminadim54-maker/glimt")),
            item("\u{E9CE}", t("Hjälp för Windows"), Action::MacOpen("https://support.microsoft.com/windows")),
        ],
    }
}

/// What a right click on an app in the dock gives.
pub fn dock_menu(item: &Item, own_icon: bool) -> Vec<Entry> {
    let mut menu: Vec<Entry> = vec![
        if item.pinned { ("\u{E77A}", t("Ta bort från dockan").into(), Action::Pin(false)) } else { ("\u{E718}", t("Behåll i dockan").into(), Action::Pin(true)) },
        ("\u{E8B7}", t("Visa i Utforskaren").into(), Action::Reveal),
        ("\u{E70F}", t("Byt ikon…").into(), Action::Icon(true)),
    ];
    if own_icon { menu.push(("\u{E7A7}", t("Ta tillbaka ikonen").into(), Action::Icon(false))); }
    if !item.windows.is_empty() {
        menu.extend([
            line(), ("\u{E90C}", t("Till vänster halva").into(), Action::Half(true)), ("\u{E90D}", t("Till höger halva").into(), Action::Half(false)),
            ("\u{E718}", t("Håll överst i litet format").into(), Action::PinWindow),
            line(), ("\u{E738}", t("Minimera").into(), Action::MacWindow(1)), ("\u{E711}", fill("Avsluta {}", &item.name), Action::CloseProgram),
        ]);
    }
    menu
}

/// The same for the dock beside its apps, for Finder, the trash and the menu bar.
pub fn part_menu(kind: Kind, action: Option<Action>, hides: bool) -> Vec<Entry> {
    match action {
        Some(Action::Bin) => vec![("\u{E8B7}", t("Öppna").into(), Action::Bin), line(), ("\u{E74D}", t("Töm papperskorgen").into(), Action::EmptyBin)],
        Some(Action::Finder) => mac_menu(5, None),
        _ if kind == Kind::Dock => vec![
            if hides { ("\u{E7B3}", t("Visa dockan alltid").into(), Action::Set(Setting::Aside(2))) } else { ("\u{ED1A}", t("Göm dockan automatiskt").into(), Action::Set(Setting::Aside(0))) },
            line(), ("\u{E713}", t("Dockans inställningar").into(), Action::SettingsAt(Some(page::DOCK))), ("\u{E7E8}", t("Avsluta Glimt").into(), Action::Quit),
        ],
        _ => vec![("\u{E713}", t("Menyradens inställningar").into(), Action::SettingsAt(Some(page::ISLAND)))],
    }
}
