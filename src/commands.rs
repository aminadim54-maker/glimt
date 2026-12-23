//! Commands and modes in Start. A result has the address "do:" and what to do; `find` says which to show and `Glimt::command` does it.

use std::time::Duration;

use windows::Win32::Foundation::HWND;

use crate::lang::{fill, t};
use crate::logic::{self, MODE_NAME, MODE_PROGRAMS, MODES, Mode};
use crate::settings::{self, Power};
use crate::view::{self, Action, Item, Kind, Setting};
use crate::{After, Glimt, SoundOrder, media, shell};

pub const DO: &str = "do:";

/// What `find` looks among, besides the commands that are always there.
pub struct Known<'a> {
    /// In the order of `lang::LANGUAGES`, which is also that of the first four words below.
    pub language: usize,
    pub modes: &'a [Mode],
    pub desktops: &'a [(String, String)],
    /// How many programs a mode saved now would have.
    pub open: usize,
}

#[derive(Debug)]
pub struct Hit {
    /// Before the programs, because the whole of it was written. The others come after them.
    pub first: bool,
    /// Words alone, which can also be the beginning of a program's name: those programs go before it.
    pub gives_way: bool,
    pub name: String,
    pub target: String,
    pub symbol: &'static str,
}

/// What to do, the words for it (first English, Swedish, German and Spanish), the name, the symbol and whether only a whole word finds it.
const COMMANDS: &[(&str, &str, &str, &str, bool)] = &[
    ("dark", "dark|mörkt|dunkel|oscuro|dark mode|mörkt läge|dunkelmodus|modo oscuro", "Mörkt läge", "\u{E793}", false),
    ("light", "light|ljust|hell|claro|light mode|ljust läge|hellmodus|modo claro", "Ljust läge", "\u{E706}", false),
    ("night", "night light|nattljus|nachtlicht|luz nocturna", "Nattljus", "\u{F08C}", false),
    ("lock", "lock|lås|sperren|bloquear", "Lås", "\u{E72E}", true),
    ("sleep", "sleep|vila|energie sparen|suspender|standby", "Vila", "\u{E708}", true),
    ("restart", "restart|starta om|neu starten|reiniciar|neustart", "Starta om", "\u{E72C}", true),
    ("off", "shut down|stäng av|herunterfahren|apagar|shutdown", "Stäng av", "\u{E7E8}", true),
    ("timer:0", "timer stop|stoppa timern|timer stopp|parar temporizador|stop timer|temporizador stop", "Stoppa timern", "\u{E71A}", false),
    ("pomodoro", "pomodoro|pomodoro|pomodoro|pomodoro", "Pomodoro 25 + 5", "\u{E823}", false),
    ("mute", "mute|ljud av|ton aus|silenciar|stumm", "Stäng av ljudet", "\u{E74F}", false),
    ("unmute", "unmute|ljud på|ton an|activar sonido", "Sätt på ljudet", "\u{E767}", false),
    ("next", "next song|nästa låt|nächstes lied|siguiente canción|next|nästa|nächstes|siguiente", "Nästa låt", "\u{E893}", false),
    ("previous", "previous song|förra låten|vorheriges lied|canción anterior|previous|förra|föregående|vorheriges|anterior", "Förra låten", "\u{E892}", false),
    ("play", "play|spela|abspielen|reproducir|pause|pausa|paus", "Spela eller pausa", "\u{E768}", false),
    ("text", "text from screen|text från skärmen|text vom bildschirm|texto de la pantalla|read text|läs text", "Text från skärmen…", "\u{E8C8}", false),
    ("snip", "snip|skärmklipp|ausschnitt|recorte|screenshot|skärmbild|captura", "Skärmklipp…", "\u{E8C6}", false),
    ("snipkey", "snip key|klipptangent|ausschnitt-taste|tecla de recorte|print screen|prtsc|druck|impr pant", "Print Screen öppnar Glimts skärmklipp", "\u{E8C6}", false),
    ("surprise", "surprise me|överraska mig|überrasch mich|sorpréndeme", "Överraska mig", "\u{E8B1}", false),
    ("pin", "pin window|fäst fönster|fenster anheften|fijar ventana|pin|håll överst", "Håll överst i litet format", "\u{E718}", false),
    ("altab", "alt tab|alt tab|alt tab|alt tab|alt+tab|alttab", "Glimts Alt+Tab", "\u{E7C4}", false),
    ("altlook:0", "alt tab grid|alt tab rutnät|alt tab raster|alt tab cuadrícula", "Alt+Tab: Rutnät", "\u{E7C4}", false),
    ("altlook:1", "alt tab orbit|alt tab omlopp|alt tab umlauf|alt tab órbita", "Alt+Tab: Omlopp", "\u{E7C4}", false),
    ("altlook:2", "alt tab fan|alt tab solfjäder|alt tab fächer|alt tab abanico", "Alt+Tab: Solfjäder", "\u{E7C4}", false),
    ("altlook:3", "alt tab cascade|alt tab kaskad|alt tab kaskade|alt tab cascada", "Alt+Tab: Kaskad", "\u{E7C4}", false),
    ("clean", "clean up|rensa|aufräumen|limpiar|clean|debloat|rensa windows", "Rensa Windows", "\u{E74D}", false),
    ("micoff", "microphone off|mikrofon av|mikrofon aus|micrófono apagado|mic off|mik av", "Stäng av mikrofonen", "\u{EC54}", false),
    ("micon", "microphone on|mikrofon på|mikrofon an|micrófono encendido|mic on|mik på", "Sätt på mikrofonen", "\u{E720}", false),
    ("awake", "keep awake|håll vaken|wach halten|mantener activo|awake|vaken", "Håll vaken", "\u{EC32}", false),
    ("rest", "stop keep awake|sluta hålla vaken|nicht mehr wach halten|no mantener activo|awake stop|vaken stopp", "Sluta hålla vaken", "\u{EC32}", false),
    ("tools", "tools|verktyg|werkzeuge|herramientas", "Verktyg", "\u{E90F}", false),
    ("tools:copied", "clipboard|urklipp|zwischenablage|portapapeles|copied|kopierat|kopiert|copiado", "Kopierat", "\u{E77F}", false),
    ("tools:todo", "to do|att göra|aufgaben|tareas|todo|tasks|uppgifter", "Att göra", "\u{E9D5}", false),
    ("tools:timer", "timer|timer|timer|temporizador", "Timer", "\u{E916}", true),
    ("tools:note", "note|anteckning|notiz|nota|notes|anteckningar", "Anteckning", "\u{E70B}", false),
    ("tools:system", "system|system|system|sistema", "System", "\u{E9D9}", false),
    ("licences", "licences|licenser|lizenzen|licencias|licenses", "Licenser", "\u{E8A5}", false),
    // Only in the list of all commands, see `find`: these need a number or a name.
    ("", "commands|kommandon|befehle|comandos|?", "", "", true),
];
const LIST: &str = COMMANDS[COMMANDS.len() - 1].1;
// The same order, with | between: these are words to type and not texts to translate.
const TIMER: &str = "timer|timer|timer|temporizador";
const VOLUME: &str = "volume|volym|lautstärke|volumen";
const MODE: &str = "mode|läge|modus|modo";
const SAVE: &str = "save mode|spara läge|modus speichern|guardar modo";
const DELETE: &str = "delete mode|ta bort läge|modus löschen|borrar modo|eliminar modo";

fn word(words: &str, language: usize) -> &str {
    words.split('|').nth(language).unwrap_or_default()
}

/// The words after `start`, or None if the query does not begin with those words.
fn after(words: &[&str], start: &str) -> Option<String> {
    let start: Vec<&str> = start.split(' ').collect();
    (words.len() > start.len() && start.iter().zip(words).all(|(a, b)| b.to_lowercase() == *a)).then(|| words[start.len()..].join(" "))
}

fn apps(count: usize) -> String {
    if count == 1 { t("1 app").into() } else { fill("{} appar", count) }
}

fn mode_hit(mode: &Mode) -> Hit {
    Hit { first: true, gives_way: false, name: format!("{} · {}", fill("Läge: {}", &mode.name), apps(mode.programs.len())), target: format!("{DO}mode:{}", mode.name), symbol: "\u{E8FD}" }
}

/// A result that only writes something in Start, to be finished by hand. Nothing at all with an empty word.
fn write_hit(name: String, word: &str, symbol: &'static str) -> Hit {
    Hit { first: true, gives_way: false, name, target: format!("{DO}type:{word}"), symbol }
}

/// The commands, themes, desktops and modes that fit what is written in Start.
pub fn find(query: &str, known: &Known) -> Vec<Hit> {
    let words: Vec<&str> = query.split_whitespace().collect();
    let typed = words.join(" ").to_lowercase();
    let language = known.language.min(3);
    let mut found = vec![];
    let hit = |first, name: String, id: String, symbol| Hit { first, gives_way: false, name, target: format!("{DO}{id}"), symbol };
    let words_alone = |first, name: String, id: String, symbol| Hit { gives_way: true, ..hit(first, name, id, symbol) };
    let save_hint = || write_hit(fill("Skriv {} och ett namn för att spara ett läge", word(SAVE, language)), &format!("{} ", word(SAVE, language)), "\u{E74E}");
    if LIST.split('|').any(|w| w == typed) {
        for (id, words, name, symbol, _) in &COMMANDS[..COMMANDS.len() - 1] {
            found.push(hit(true, format!("{}  ·  {}", t(name), word(words, language)), (*id).into(), *symbol));
        }
        let timer = format!("{} 10", word(TIMER, language));
        found.push(write_hit(format!("{}  ·  {timer}", fill("Timer {} min", 10)), &timer, "\u{E916}"));
        let volume = format!("{} 40", word(VOLUME, language));
        found.push(write_hit(format!("{}  ·  {volume}", fill("Volym {}%", 40)), &volume, "\u{E767}"));
        found.extend(known.modes.iter().map(mode_hit));
        found.push(save_hint());
        return found;
    }
    // A number after its word.
    if let Some((first, number)) = typed.split_once(' ') {
        let number = number.strip_suffix('%').unwrap_or(number).trim_end();
        if let Some(number) = number.parse::<u16>().ok().filter(|_| number.bytes().all(|b| b.is_ascii_digit())) {
            if TIMER.split('|').any(|w| w == first) && (1..=600).contains(&number) {
                found.push(hit(true, fill("Timer {} min", number), format!("timer:{number}"), "\u{E916}"));
            }
            if VOLUME.split('|').any(|w| w == first) && number <= 100 {
                found.push(hit(true, fill("Volym {}%", number), format!("volume:{number}"), "\u{E767}"));
            }
        }
    }
    let begins = typed.chars().count() >= 3;
    let fits = |words: &str, whole_only: bool| {
        if words.split('|').any(|w| w == typed) { Some(true) } else { (begins && !whole_only && words.split('|').any(|w| w.starts_with(&typed))).then_some(false) }
    };
    for (id, words, name, symbol, whole_only) in &COMMANDS[..COMMANDS.len() - 1] {
        if let Some(first) = fits(words, *whole_only) {
            found.push(words_alone(first, t(name).into(), (*id).into(), *symbol));
        }
    }
    for (i, (name, ..)) in logic::READY.iter().enumerate() {
        if let Some(first) = fits(&t(name).to_lowercase(), false) {
            found.push(words_alone(first, fill("Tema: {}", t(name)), format!("theme:{i}"), "\u{E790}"));
        }
    }
    for (i, (name, _)) in known.desktops.iter().enumerate() {
        if let Some(first) = fits(&name.to_lowercase(), false) {
            found.push(words_alone(first, fill("Skrivbord: {}", name), format!("desktop:{i}"), "\u{E771}"));
        }
    }
    // Modes, by their name alone or after the word for one.
    if MODE.split('|').any(|w| w == typed) {
        found.extend(known.modes.iter().map(mode_hit));
        if known.modes.is_empty() {
            found.push(save_hint());
        }
    }
    let named = |mode: &&Mode| {
        let name = mode.name.to_lowercase();
        name == typed || MODE.split('|').any(|word| typed.strip_prefix(word).and_then(|rest| rest.strip_prefix(' ')) == Some(&name))
    };
    found.extend(known.modes.iter().filter(named).map(mode_hit));
    if let Some(name) = SAVE.split('|').find_map(|start| after(&words, start)) {
        let name: String = name.chars().filter(|c| !c.is_control()).take(MODE_NAME).collect::<String>().trim_end().into();
        let old = known.modes.iter().find(|m| m.name.to_lowercase() == name.to_lowercase());
        if old.is_none() && known.modes.len() >= MODES {
            found.push(write_hit(fill("Det finns redan {} lägen. Ta bort ett först", MODES), "", "\u{E74E}"));
        } else {
            let open = known.open.min(MODE_PROGRAMS);
            let saved = if open == 1 { t("1 app och volymen").to_string() } else { fill("{} appar och volymen", open) };
            found.push(hit(true, format!("{}: {saved}", fill("Spara läget {}", &name)), format!("save:{name}"), "\u{E74E}"));
        }
    }
    if let Some(name) = DELETE.split('|').find_map(|start| after(&words, start))
        && let Some(mode) = known.modes.iter().find(|m| m.name.to_lowercase() == name.to_lowercase())
    {
        found.push(hit(true, fill("Ta bort läget {}", &mode.name), format!("drop:{}", mode.name), "\u{E74D}"));
    }
    found
}

/// The programs that have windows open and can be started again, and are not Glimt.
pub fn savable(items: &[Item]) -> Vec<String> {
    let own = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    items.iter()
        .filter(|i| !i.windows.is_empty() && (i.launch.contains(r":\") || i.launch.starts_with("shell:")) && !i.launch.chars().any(char::is_control) && !view::same_program(&i.program, &own))
        .map(|i| i.launch.clone())
        .take(MODE_PROGRAMS)
        .collect()
}

impl Glimt {
    /// Carries out the result in Start whose address is "do:" and this.
    pub(crate) fn command(&mut self, what: &str) -> After {
        let (what, rest) = what.split_once(':').unwrap_or((what, ""));
        if what == "type" {
            if !rest.is_empty() {
                self.app.search.query = rest.into();
                self.stale(Kind::Dock); // its field shows the same words
                self.search();
            }
            return After::Nothing;
        }
        let front = self.last_front;
        let back = self.dismiss(Kind::Search);
        if what == "tools" {
            return self.open_tools(crate::toolbox::Tab::from_id(rest));
        }
        self.draw();
        let number: usize = rest.parse().unwrap_or(0);
        match what {
            "clean" => return self.show_cleaner(),
            // Asked now: the switch in the settings is only up to date while they are open.
            "dark" if !cfg!(test) => {
                if !settings::is_on(settings::REAL, &logic::TWEAKS[0]) {
                    self.set(Setting::Tweak(0));
                }
            }
            // Both parts of it, for somebody who had only one of them dark.
            "light" if !cfg!(test) => {
                _ = settings::turn_off(settings::REAL, &logic::TWEAKS[0], None);
                settings::announce();
                self.app.state.before.remove(logic::TWEAKS[0].id);
                self.unsaved = true;
                self.save();
            }
            // By what shows now: the automatic one is off during the day.
            "night" => {
                let now = crate::sys::now();
                let warm = logic::night_warmth(self.app.state.night, 0, now.wHour as f32 + now.wMinute as f32 / 60.0) > 0.0;
                self.carry_out(Action::Set(Setting::Night(if warm { 0 } else { 2 })));
            }
            "lock" => return self.carry_out(Action::Power(Power::Lock)),
            "sleep" => return self.carry_out(Action::Power(Power::Sleep)),
            "restart" => return self.carry_out(Action::Power(Power::Restart)),
            "off" => return self.carry_out(Action::Power(Power::Off)),
            "micoff" | "micon" if !self.app.has_mic => self.mic_said(t("Ingen mikrofon hittades")),
            "micoff" | "micon" => {
                let off = what == "micoff";
                if self.app.mic_off == off {
                    self.mic_said(if off { t("Mikrofonen är av") } else { t("Mikrofonen är på") }); // it was so already
                }
                self.mic_switch(off, false);
            }
            "awake" | "rest" => _ = self.carry_out(Action::Awake((what == "awake").then_some(0))),
            "timer" => _ = self.carry_out(Action::Timer(number.min(600) as u16)),
            "pomodoro" => _ = self.carry_out(Action::Timer(view::POMODORO)),
            "volume" => {
                let percent = number.min(100) as u8;
                self.order_volume(SoundOrder::Volume(percent), percent);
            }
            "mute" | "unmute" => {
                let silent = what == "mute";
                self.order_volume(SoundOrder::Mute(Some(silent)), if silent { 0 } else { 50 });
            }
            "next" | "previous" | "play" => {
                if !cfg!(test) {
                    let command = match what { "next" => media::Command::Next, "previous" => media::Command::Previous, _ => media::Command::Toggle };
                    self.carry_out(Action::Media(command));
                }
            }
            "text" => return self.carry_out(Action::Snip(crate::snip::Tool::Text)),
            "snip" => return self.carry_out(Action::Snip(crate::snip::Tool::Copy)),
            "surprise" | "theme" | "desktop" => {
                // Only while the settings are open is it known which pictures there are, and both the look and the way back from it need that.
                let closed = !self.surface(Kind::Settings).visible;
                if closed {
                    self.load_pictures();
                }
                self.carry_out(Action::Set(match what { "theme" => Setting::Ready(number), "desktop" => Setting::Preset(number), _ => Setting::Surprise }));
                if closed {
                    self.forget(Kind::Settings);
                }
            }
            "altab" => {
                _ = self.set(Setting::AltTab);
                self.peek(Some(settings::Notice::own("Alt+Tab", crate::switch::state_line(self.app.state.alt_tab).into())));
                self.stale(Kind::Island);
                self.draw();
            }
            "snipkey" => {
                _ = self.set(Setting::SnipKey);
                let now = if self.app.state.snip_key { t("Print Screen öppnar Glimts skärmklipp") } else { t("Print Screen öppnar Windows eget") };
                self.peek(Some(settings::Notice::own("Glimt", now.into())));
                self.stale(Kind::Island);
                self.draw();
            }
            "altlook" => {
                _ = self.set(Setting::AltLook(number as usize));
                self.peek(Some(settings::Notice::own("Alt+Tab", t(crate::stage::NAMES[self.app.state.alt_look]).into())));
                self.stale(Kind::Island);
                self.draw();
            }
            // What Glimt is built with asks to be named in every copy, and most have only the program.
            "licences" => {
                let file = self.folder.join("licences.txt");
                if std::fs::write(&file, include_str!("../THIRD-PARTY.txt")).is_ok() {
                    return After::OpenNote(file, None);
                }
            }
            // The keyboard goes back only to a window that is still there to take it.
            "pin" => return After::Pin(front, matches!(back, After::Show(_)).then_some(front)),
            "save" => {
                // As when an app is pinned: the folder of one from the Store moves with every version, so its name in Start is kept.
                let mut programs = savable(&self.app.items);
                for program in &mut programs {
                    let known = self.programs.lock().unwrap();
                    let mut same = known.iter().filter(|p| p.target != *program && view::same_program(&p.target, program));
                    if let (Some(one), None) = (same.next(), same.next()) {
                        *program = one.target.clone();
                    }
                }
                let mode = Mode { name: rest.into(), volume: self.app.status.volume, programs };
                let modes = &mut self.app.state.modes;
                match modes.iter().position(|m| m.name.to_lowercase() == rest.to_lowercase()) {
                    Some(i) => modes[i] = mode,
                    None if modes.len() < MODES => modes.push(mode),
                    None => return back,
                }
                self.unsaved = true;
                self.save();
                self.peek(Some(settings::Notice::own(t("Läge"), fill("Läget {} är sparat", rest))));
                if let Some(peek) = &mut self.app.peek {
                    peek.until = std::time::Instant::now() + Duration::from_secs(3);
                }
                self.stale(Kind::Island);
                self.draw();
            }
            "drop" => {
                self.app.state.modes.retain(|m| m.name != rest);
                self.unsaved = true;
                self.save();
            }
            "mode" => {
                let Some(mode) = self.app.state.modes.iter().find(|m| m.name == rest).cloned() else { return back };
                if let Some(percent) = mode.volume {
                    // Silent is muted, so that the old level is still there behind it.
                    self.order_volume(if percent == 0 { SoundOrder::Mute(Some(true)) } else { SoundOrder::Volume(percent) }, percent);
                }
                let closed: Vec<String> = mode.programs.into_iter().filter(|p| self.app.open_window(p).is_none()).collect();
                if !closed.is_empty() {
                    return After::LaunchAll(closed);
                }
            }
            _ => {}
        }
        back
    }
}

/// Where `Glimt::command` leaves the pinning of a window to be done: it makes windows of its own, which must not happen inside a message.
pub fn pin(window: HWND, back: Option<HWND>) {
    crate::pin::open(window);
    if let Some(back) = back {
        shell::show_window(back);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The four that are not in the text only help while Glimt is built.
    #[test]
    fn everything_that_is_built_in_is_named() {
        let text = include_str!("../THIRD-PARTY.txt");
        for part in include_str!("../Cargo.lock").lines().filter_map(|line| line.strip_prefix("name = \"")?.strip_suffix('"')) {
            assert!(["glimt", "proc-macro2", "quote", "syn", "unicode-ident"].contains(&part) || part.starts_with("windows") || text.contains(part), "whose is {part}? Say so in THIRD-PARTY.txt");
        }
        for whose in ["Microsoft Corporation", "The Rust Project Developers", "David Hoskins", "Unicode, Inc", "NASA"] {
            assert!(text.contains(whose), "{whose}");
        }
    }

    fn targets(query: &str, known: &Known) -> Vec<(bool, String)> {
        find(query, known).into_iter().map(|h| (h.first, h.target)).collect()
    }

    #[test]
    fn commands_are_found_by_their_words() {
        let modes = [Mode { name: "Jobb".into(), volume: Some(30), programs: vec!["a".into()] }];
        let desktops = [("Semester".to_string(), String::new())];
        let known = Known { language: 1, modes: &modes, desktops: &desktops, open: 5 };
        let only = |query: &str, id: &str| assert_eq!(targets(query, &known), [(true, format!("do:{id}"))], "{query}");
        for (query, id) in [
            ("  MÖRKT ", "dark"), ("dark   mode", "dark"), ("claro", "light"), ("nattljus", "night"), ("lås", "lock"), ("neu starten", "restart"), ("shut down", "off"),
            ("timer 10", "timer:10"), ("temporizador  600", "timer:600"), ("timer stop", "timer:0"), ("Verktyg", "tools"), ("herramientas", "tools"), ("notiz", "tools:note"), ("att göra", "tools:todo"), ("urklipp", "tools:copied"), ("sistema", "tools:system"), ("portapapeles", "tools:copied"), ("tareas", "tools:todo"), ("volume 40", "volume:40"), ("håll vaken", "awake"), ("sluta hålla vaken", "rest"), ("mikrofon av", "micoff"), ("micrófono encendido", "micon"), ("volym 0 %", "volume:0"), ("lautstärke 100%", "volume:100"),
            ("überrasch mich", "surprise"), ("debloat", "clean"), ("Rensa", "clean"), ("clean", "clean"), ("semester", "desktop:0"), ("jobb", "mode:Jobb"), ("läge jobb", "mode:Jobb"), ("modo JOBB", "mode:Jobb"),
            ("spara läge Kväll med te", "save:Kväll med te"), ("save mode jobb", "save:jobb"), ("ta bort läge jobb", "drop:Jobb"), ("delete mode JOBB", "drop:Jobb"), ("alt tab orbit", "altlook:1"),
        ] {
            only(query, id);
        }
        for query in ["timer 0", "timer 601", "volume 101", "volume -1", "volume +4", "ta bort läge job", "delete mode", "lo", "shut", "resta", "loc", "firefox", ""] {
            assert!(find(query, &known).iter().all(|h| !h.first && !["do:lock", "do:off", "do:restart", "do:sleep"].contains(&h.target.as_str())), "{query}: {:?}", targets(query, &known));
        }
        assert_eq!(targets("nat", &known), [(false, "do:night".to_string())]);
        assert!(targets("na", &known).is_empty());
        assert!(targets("modus", &known) == [(true, "do:mode:Jobb".to_string())]);
        assert!(targets("läge", &Known { modes: &[], ..known })[0].1.starts_with("do:type:spara läge "));
        for query in ["?", "commands", "Kommandon", "befehle", "comandos"] {
            let all = targets(query, &known);
            assert!(all.iter().any(|h| h.1 == "do:off") && all.iter().any(|h| h.1 == "do:mode:Jobb") && all.iter().all(|h| h.0 && !h.1.starts_with("do:theme") && !h.1.starts_with("do:desktop")), "{all:?}");
        }
        let full: Vec<Mode> = (0..MODES).map(|i| Mode { name: i.to_string(), volume: None, programs: vec![] }).collect();
        assert_eq!(targets("save mode ny", &Known { modes: &full, ..known })[0].1, "do:type:");
        assert_eq!(targets("save mode 3", &Known { modes: &full, ..known })[0].1, "do:save:3");
    }

    #[test]
    fn the_snip_and_its_key_are_found() {
        let known = Known { language: 0, modes: &[], desktops: &[], open: 0 };
        for query in ["snip", "skärmklipp", "ausschnitt", "recorte"] {
            assert!(find(query, &known).iter().any(|hit| hit.target.ends_with("do:snip")), "{query}");
        }
        assert!(find("print screen", &known).iter().any(|hit| hit.target.ends_with("do:snipkey")));
    }

    #[test]
    fn every_command_has_a_name_in_every_language() {
        for (_, words, name, ..) in &COMMANDS[..COMMANDS.len() - 1] {
            assert!(words.split('|').count() >= 4 && include_str!("words.tsv").lines().any(|l| l.split('\t').next() == Some(*name)), "{name}");
        }
    }
}
