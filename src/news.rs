//! The page that opens by itself once after an update, and shows the big new things with one button each.

use std::time::Duration;

use crate::draw::*;
use crate::lang::{fill, t};
use crate::logic::{self, State};
#[cfg(test)]
use crate::logic::WHITE;
use crate::look;
use crate::view::{Action, App, Hits, Kind, Setting, buds, hex, screen_picture};
use crate::wallpaper::SCENES;
use crate::{After, Glimt, behind, net, snip, sys};
use windows::Win32::UI::WindowsAndMessaging::{HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos};

/// Raised when the page has something new to show. It is not the program's version: most updates have nothing for it.
pub const EDITION: u32 = 1;

/// The Mac style and the glass dock as they look, at twice the size they have on the page.
const PICTURES: [(&[u8], u32, u32); 2] = [(include_bytes!("../bilder/mac.jpg"), 762, 447), (include_bytes!("../bilder/glas.jpg"), 520, 232)];

/// Run once at every start, on what was read. True if there is something new to save.
/// No release before this one wrote `seen`, so 0 with a file there means an older Glimt, and that one also gets the glass dock as it now is.
pub fn arrive(state: &mut State, existed: bool) -> bool {
    if state.seen >= EDITION {
        return false;
    }
    if existed {
        state.news = true;
        if state.seen == 0 {
            state.bring_glass_dock();
        }
    }
    state.seen = EDITION;
    true
}

fn wears_clock_with_depth(state: &State) -> bool {
    behind::wanted(state, &state.wallpaper)
}

impl Glimt {
    /// Opens the page that is owed once somebody is there and nothing is in the way. An update often comes when nobody is, and a page that
    /// opened then could be gone before it was seen.
    pub(crate) fn news_due(&mut self) {
        // Never over a game or a film, also on another screen, and never on top of the welcome or anything else that is open.
        if !self.app.state.news || self.full_screen || self.app.game || sys::fills_its_screen(self.last_front) || self.began.elapsed() < Duration::from_secs(2) || !cfg!(test) && sys::away()
            || Kind::ALL.into_iter().any(|kind| (kind == Kind::Settings || kind.is_popup()) && self.surface(kind).visible) {
            return;
        }
        let own_front = self.own_front;
        self.app.news = Some((0, 0, 0)); // so that it is what the window opens with, see `read_tweaks`
        let After::Focus(window) = self.act(Action::SettingsAt(None)) else {
            self.app.news = None;
            return;
        };
        _ = self.act(Action::Set(Setting::WhatsNew(1)));
        // On top, but without the keyboard: what somebody is writing in another program must not press a button here.
        self.own_front = own_front;
        for layer in [HWND_TOPMOST, HWND_NOTOPMOST] {
            _ = unsafe { SetWindowPos(window, Some(layer), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
        }
    }

    /// The buttons of the page that are its own, see `Setting::WhatsNew`.
    pub(crate) fn news_set(&mut self, button: u8) -> After {
        match button {
            0 => return self.act(Action::Close(Kind::Settings)),
            1 => {
                // Written down before it shows, so that it does not come back after a crash.
                if std::mem::take(&mut self.app.state.news) {
                    self.save_now();
                }
                // In the Mac style one's own style lies aside.
                let own = self.app.state.mac_before.as_ref().map(|before| State::parse(&before.replace('\t', "\n")).look);
                let scene = self.saved_scene().map_or(0, |i| i + 1);
                (self.app.guide, self.app.news) = (None, Some((own.unwrap_or(self.app.state.look), self.app.state.clock, scene)));
                self.arrange();
            }
            2 => {
                let state = &mut self.app.state;
                if state.liquid() { state.leave_glass_dock() } else { state.bring_glass_dock() }
                self.unsaved = true;
                self.save();
                self.redock();
            }
            3 => {
                let name = t("Exempel: hörlurar").into();
                self.tell_of(net::Device { name, connected: true, sound: true, battery: Some(EXAMPLE), shape: buds::Shape::Buds, container: Default::default(), ids: vec![] });
            }
            _ => {
                let shark = SCENES.iter().position(|name| *name == "Hajen").map_or(0, |i| i + 1);
                let (_, clock, scene) = self.app.news.unwrap_or((0, 1, shark));
                // The last style of the clock is the one that lies behind the shark or the mountains. The shark goes with it when it came with it.
                let (clock, scene) = if button == 4 {
                    (logic::CLOCKS, (!behind::fits(&self.app.state.wallpaper)).then_some(shark))
                } else {
                    (if clock == logic::CLOCKS { 1 } else { clock }, (self.app.state.wallpaper == "Hajen" && scene != shark).then_some(scene))
                };
                self.set(Setting::Clock(clock));
                if let Some(scene) = scene {
                    self.dressing = true; // a clock was asked for, so the style stays though it may follow the wallpaper
                    self.set(Setting::Wallpaper(scene));
                    self.dressing = false;
                }
            }
        }
        After::Nothing
    }
}

/// The battery of headphones that are not there.
const EXAMPLE: net::Battery = net::Battery { left: Some(82), right: Some(64), whole: None };

impl App {
    /// The page inside the settings' window: a large card for the Mac style, one for the glass, four smaller ones under them.
    pub(crate) fn news_panel(&self, g: &Gfx) -> Hits {
        let r = self.card(g, Kind::Settings);
        let (wide, state, mut hits) = (r.right - r.left, &self.state, vec![]);
        g.text(&fill("Glimt {}", env!("CARGO_PKG_VERSION")), rect(r.left, r.top, 120.0, 18.0), 12.0, 400, Align::Left, white(0.5));
        g.text(t("Det här är nytt"), rect(r.left, r.top + 20.0, wide, 40.0), 30.0, 700, Align::Center, white(1.0));
        g.text(t("Prova direkt. Allt går att ångra."), rect(r.left, r.top + 60.0, wide, 22.0), 14.0, 400, Align::Center, white(0.75));

        let plate = |place: Rect, on: bool| {
            g.fill(place, self.corner(14.0), white(if self.pointed(Kind::Settings, &place) { 0.10 } else { 0.05 }));
            if on {
                g.outline(rect(place.left + 1.0, place.top + 1.0, place.right - place.left - 2.0, place.bottom - place.top - 2.0), self.corner(13.0), tone(g.light, 1.0), 2.0);
            }
        };
        // Pictures keep their own colours, whatever the style makes of white.
        let picture = |paint: &dyn Fn()| g.plain(None, g.corners.get(), paint);
        let real = |i: usize, area: Rect| {
            let (bytes, w, h) = PICTURES[i];
            match self.news_pictures[i].get_or_init(|| g.bitmap(&g.picture_from_bytes(bytes, w, h).ok()?).ok()) {
                Some(bitmap) => g.cut_out(bitmap, area, self.corner(10.0), 1.0),
                None => g.fill(area, self.corner(10.0), white(0.08)),
            }
        };
        let words = |text: &str, area: Rect, size: f32| g.text(text, area, size, 400, Align::Page, white(0.75));

        // The Mac style, with a real picture of it.
        let (top, small) = (r.top + 96.0, (wide - 24.0) / 3.0);
        let hero = rect(r.left, top, wide - small - 12.0, 250.0);
        plate(hero, state.mac());
        let shot = rect(hero.left + 13.0, hero.top + 13.0, 381.0, 224.0);
        real(0, shot);
        let (x, column) = (shot.right + 13.0, hero.right - shot.right - 26.0);
        g.text(t("Mac-stil"), rect(x, hero.top + 16.0, column, 30.0), 22.0, 700, Align::Left, white(1.0));
        words(t("Menyrad, docka av glas, kontrollcenter och Spotlight. Fönster sugs ner i dockan."), rect(x, hero.top + 56.0, column, 142.0), 12.5);
        self.button(g, Kind::Settings, &mut hits, rect(x, hero.bottom - 45.0, column, 32.0), if state.mac() { t("Tillbaka till Glimt") } else { t("Prova Mac-stilen") }, state.mac(), Some(Action::Set(Setting::Mac)));

        // The glass. The way back is to the style that was worn when the page opened, and so with the clock below.
        let glass = rect(hero.right + 12.0, top, small, 250.0);
        let liquid = look::named("Liquid Glass").unwrap_or(0);
        let glassy = !state.mac() && state.liquid();
        plate(glass, glassy);
        real(1, rect(glass.left + 10.0, glass.top + 10.0, small - 20.0, 116.0));
        g.text("Liquid Glass", rect(glass.left + 12.0, glass.top + 132.0, small - 24.0, 22.0), 15.5, 600, Align::Left, white(0.97));
        words(t("Glas som böjer det som ligger bakom, live. Tar cirka 80 MB minne."), rect(glass.left + 12.0, glass.top + 156.0, small - 24.0, 50.0), 12.0);
        let saved = self.news.map_or(liquid, |news| news.0);
        let (text, action) = if state.mac() {
            (t("Ingår i Mac-stilen"), None)
        } else if !state.has_liquid_look() {
            (t("Prova Liquid Glass"), Some(Setting::Look(liquid)))
        } else if !state.liquid() {
            (t("Prova glasdockan"), Some(Setting::WhatsNew(2)))
        } else {
            (t("Byt tillbaka"), Some(if saved != liquid { Setting::Look(saved) } else { Setting::WhatsNew(2) }))
        };
        self.button(g, Kind::Settings, &mut hits, rect(glass.left + 10.0, glass.bottom - 42.0, small - 20.0, 32.0), text, glassy, action.map(Action::Set));

        // Four smaller ones, down to the foot.
        let (below, foot) = (hero.bottom + 12.0, r.bottom - 42.0);
        let one = (wide - 36.0) / 4.0;
        let place = |i: usize| rect(r.left + i as f32 * (one + 12.0), below, one, foot - 12.0 - below);
        let shot = |place: Rect| rect(place.left + 9.0, place.top + 9.0, one - 18.0, 130.0);
        // The name and the detail, and where the button goes.
        let small_card = |i: usize, name: &str, detail: &str| {
            let place = place(i);
            g.text(name, rect(place.left + 11.0, place.top + 147.0, one - 20.0, 22.0), 14.5, 600, Align::Left, white(0.97));
            words(detail, rect(place.left + 11.0, place.top + 172.0, one - 20.0, 33.0), 11.5);
            rect(place.left + 9.0, place.bottom - 41.0, one - 18.0, 32.0)
        };

        // Headphones: what the island shows when they are connected.
        let headphones = place(0);
        plate(headphones, false);
        let art = shot(headphones);
        picture(&|| {
            g.sheen(art, self.corner(10.0), hex(0x2b3a5c), hex(0x8fa4c8), false);
            buds::sample(g, rect(art.left + 10.0, art.top + 32.0, art.right - art.left - 20.0, 88.0), EXAMPLE);
        });
        let chip = rect(art.right - 74.0, art.top + 8.0, 66.0, 18.0);
        picture(&|| {
            g.fill(chip, 9.0, white(0.22));
            g.text(t("Exempel"), chip, 10.5, 600, Align::Center, white(1.0));
        });
        let (text, setting) = if !state.hidden.contains(Kind::Island.name()) {
            (t("Visa ett exempel"), Setting::WhatsNew(3))
        } else {
            (if state.mac() { t("Visa menyraden") } else { t("Visa ön") }, Setting::Part(Kind::Island)) // the card has nowhere to come
        };
        let area = small_card(0, t("Hörlurar"), t("Batteriet visas när de ansluts"));
        self.button(g, Kind::Settings, &mut hits, area, text, false, Some(Action::Set(setting)));

        // The clock with depth.
        let clock = place(1);
        let on = wears_clock_with_depth(state);
        plate(clock, on);
        g.depth_card(shot(clock), self.corner(10.0));
        let area = small_card(1, t("Klocka med djup"), t("Tiden ligger bakom hajen eller bergen"));
        self.button(g, Kind::Settings, &mut hits, area, if on { t("Byt tillbaka") } else { t("Prova") }, on, Some(Action::Set(Setting::WhatsNew(if on { 5 } else { 4 }))));

        // Alt+Tab, as the settings show it.
        let tabbing = place(2);
        let on = state.alt_tab && state.alt_look > 0;
        plate(tabbing, on);
        let art = shot(tabbing);
        picture(&|| self.alt_picture(g, art, state.alt_look.max(1), self.preview.2));
        let area = small_card(2, t("Alt+Tab i 3D"), t("Fönstren står på en scen när du byter"));
        let action = if on { Setting::AltTab } else { Setting::AltLook(state.alt_look.max(1)) };
        self.button(g, Kind::Settings, &mut hits, area, if on { t("Slå av") } else { t("Slå på") }, on, Some(Action::Set(action)));

        // The snip tool: a small screen with a part of it marked.
        let snipping = place(3);
        plate(snipping, false);
        let art = shot(snipping);
        picture(&|| {
            screen_picture(g, art, 0, 1);
            g.fill(art, self.corner(6.0), tone([0.0; 3], 0.35));
            let (x, y) = ((art.left + art.right) / 2.0, (art.top + art.bottom) / 2.0);
            let marked = rect(x - 58.0, y - 34.0, 116.0, 62.0);
            g.fill(marked, 0.0, white(0.14));
            g.outline(marked, 0.0, white(1.0), 1.5);
            for (x, y) in [(marked.left, marked.top), (marked.right, marked.top), (marked.left, marked.bottom), (marked.right, marked.bottom)] {
                g.fill(rect(x - 3.0, y - 3.0, 6.0, 6.0), 0.0, white(1.0));
            }
        });
        let area = small_card(3, t("Skärmklipp"), t("Klipp, spara, fäst överst eller läs text"));
        self.button(g, Kind::Settings, &mut hits, area, t("Klipp nu"), false, Some(Action::Snip(snip::Tool::Copy)));

        // The foot: what can be taken back, and the way out.
        if self.undo.is_empty() {
            g.text(t("Finns under Inställningar, Allmänt"), rect(r.left, foot, 500.0, 38.0), 12.5, 400, Align::Left, white(0.6));
        } else {
            self.button(g, Kind::Settings, &mut hits, rect(r.left, foot, 130.0, 38.0), t("Ångra"), false, Some(Action::Set(Setting::Undo)));
        }
        self.button(g, Kind::Settings, &mut hits, rect(r.right - 136.0, foot, 136.0, 38.0), t("Klar"), true, Some(Action::Set(Setting::WhatsNew(0))));
        hits
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    /// The page in three styles and every language, new and after things have been tried: nothing is cut or lies on anything else.
    #[test]
    fn the_page_about_what_is_new_fits() {
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut g = Gfx::new().unwrap();
        g.screen = (1600.0, 900.0);
        g.load_wallpaper("bilder/rymden.jpg");
        g.light = WHITE;
        g.hears.set(true);
        let mut bad = vec![];
        for (style, name) in [("Liquid Glass", "glas"), ("Windows 95", "95"), ("", "mac")] {
            for tried in [false, true] {
                for (language, tongue) in ["en", "sv", "de", "es"].into_iter().enumerate() {
                    lang::choose(language);
                    let mut state = State::new();
                    if style.is_empty() {
                        state.switch_mac();
                    } else {
                        state.wear_look(look::named(style).unwrap());
                        state.bring_glass_dock();
                    }
                    if tried {
                        if style.is_empty() {
                            state.alt_tab = true;
                            state.alt_look = 1;
                        } else {
                            state.leave_glass_dock();
                            if name == "95" {
                                state.hidden.insert(Kind::Island.name().into());
                            } else {
                                state.wear_look(0);
                            }
                        }
                        (state.clock, state.wallpaper) = (logic::CLOCKS, "Hajen".into());
                    }
                    let mut app = App::new(state, sys::now());
                    app.load_scenes(&g);
                    app.news = Some((0, 1, 0));
                    if tried {
                        app.undo.push(crate::view::Back { settings: vec![], worn: None });
                    }
                    let (w, h) = app.size(Kind::Settings);
                    let file = format!("glimt-nytt-{name}-{tongue}{}.png", if tried { "-provad" } else { "" });
                    let mut hits = vec![];
                    g.canvas(w as i32, h as i32, 1.0, |g| hits = app.paint(g, Kind::Settings), |_, pixels| save_png(&g.images, &file, w as u32, h as u32, pixels)).unwrap();
                    bad.extend(g.bad_texts.take().into_iter().map(|text| format!("{file} {text}")));
                    // Every button is inside the page, and the way out is always there.
                    assert!(hits.iter().all(|(r, _)| r.left >= 0.0 && r.right <= w && r.bottom <= h) && hits.iter().any(|h| h.1 == Action::Set(Setting::WhatsNew(0))), "{file}");
                    assert_eq!(hits.iter().any(|h| h.1 == Action::Set(Setting::Undo)), tried, "{file}");
                    assert_eq!(hits.iter().any(|h| h.1 == Action::Set(Setting::WhatsNew(4))), !tried, "{file}");
                }
            }
        }
        lang::choose(0);
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn the_page_is_owed_once_and_only_after_an_update() {
        // A new user gets the welcome instead.
        let mut new = State::new();
        assert!(arrive(&mut new, false) && !new.news && new.seen == EDITION && !new.liquid());
        // One who had the Liquid Glass style before there was such a number also gets its dock, and can have the old one back.
        let mut old = State::parse("look Liquid Glass\ndock 90\n");
        assert!(arrive(&mut old, true) && old.news && old.liquid() && old.dock == 120);
        let text = old.to_text();
        assert!(text.contains("seen 1\n") && text.contains("news\n") && State::parse(&text).to_text() == text, "{text}");
        old.leave_glass_dock();
        assert!(old.dock == 90 && !arrive(&mut old, true) && !old.liquid(), "only once");
        // A later page is owed to one who has seen this one, without the dock.
        let mut seen = State::parse("look Liquid Glass\nseen 1\n");
        assert!(!arrive(&mut seen, true) && !seen.news && !seen.liquid());
        let mut newer = State::parse("seen 9\n");
        assert!(!arrive(&mut newer, true) && newer.seen == 9 && !newer.news);
        // Neither goes with a desktop, nor into what the Mac style puts aside.
        let mut state = State::new();
        arrive(&mut state, true);
        state.switch_mac();
        let lines = format!("{}\t{}", state.worn(None), state.mac_before.clone().unwrap_or_default());
        assert!(!lines.split('\t').any(|line| line == "news" || line.starts_with("seen")), "{lines}");
        assert!(State::new().to_text().lines().all(|line| line != "news" && !line.starts_with("seen")));
    }
}
