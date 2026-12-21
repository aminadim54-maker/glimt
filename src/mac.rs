//! Windows-backed controls for the optional macOS layout.
use super::*;

pub(super) fn apple(g: &Gfx, cx: f32, cy: f32, size: f32) {
    let shape = |points: &[(f32, f32)]| {
        let p: Vec<_> = points.iter().map(|(x,y)| (cx + (x-12.0)*size/24.0, cy + (y-12.0)*size/24.0)).collect();
        g.shape(&p, white(1.0), white(0.97), false);
    };
    shape(&[(12.,6.5),(12.3,4.6),(13.2,3.),(15.,1.4),(17.4,0.6),(17.,2.8),(16.,4.5),(14.6,5.8)]);
    shape(&[(12.,7.7),(15.8,6.4),(18.,6.5),(20.,7.3),(21.3,8.7),(19.5,10.3),(18.7,12.1),(18.9,14.4),(20.,16.),(22.,17.3),(20.8,20.),(18.9,22.6),(17.6,23.5),(16.,23.5),(13.3,22.5),(11.4,22.5),(8.6,23.6),(7.,23.3),(5.4,21.8),(3.5,18.9),(2.3,15.2),(2.3,12.),(3.1,9.5),(4.9,7.5),(7.2,6.5),(9.,6.6)]);
}

fn tile(r: Rect, d: f32) -> Rect {
    rect((r.left+r.right-d)*0.5, (r.top+r.bottom-d)*0.5-1.0, d, d)
}

pub(super) fn app_tile(g: &Gfx, r: Rect) -> Rect {
    let d = r.right-r.left;
    let back = tile(r,d*1.08);
    g.sheen(back,d*0.25,white(0.46),white(0.14),false);
    g.outline(back,d*0.25,white(0.45),0.8);
    tile(r,d*0.88)
}

pub(super) fn finder(g: &Gfx, area: Rect) {
    let r = tile(area, 30.0);
    let (x,y) = (r.left,r.top);
    g.sheen(r, 7.0, tone([0.27,0.87,1.0],1.0), tone([0.0,0.46,0.97],1.0), false);
    let side = [(16.,0.),(23.,0.),(27.,1.),(29.,3.),(30.,7.),(30.,23.),(29.,27.),(26.,29.),(23.,30.),(17.,30.),(15.,23.),(15.,16.),(11.,16.),(13.,6.)];
    g.shape(&side.map(|(u,v)| (x+u,y+v)), white(1.0), tone([0.78,0.91,1.0],1.0), false);
    for a in [7.,22.] { g.fill(rect(x+a,y+8.,1.6,4.2),0.8,INK); }
    for i in 0..32 {
        let t = i as f32/31.;
        g.fill(rect(x+6.+17.*t,y+19.+12.*t*(1.-t),1.4,1.5),0.7,INK);
    }
}

pub(super) fn launcher(g: &Gfx, area: Rect) {
    let r = tile(area,30.0);
    g.sheen(r,7.0,white(1.0),white(0.83),false);
    for (i,c) in [[0.98,0.32,0.3],[1.,0.67,0.1],[0.2,0.8,0.35],[0.1,0.55,0.98],[0.43,0.26,0.95],[1.,0.3,0.52],[0.,0.76,0.82],[0.5,0.57,0.68],[0.15,0.45,0.95]].into_iter().enumerate() {
        g.fill(rect(r.left+4.+(i%3) as f32*8.,r.top+4.+(i/3) as f32*8.,6.,6.),1.8,tone(c,1.0));
    }
}

pub(super) fn utility(g: &Gfx, area: Rect, symbol: &str, i: usize) {
    let r = tile(area, 29.);
    let c = [[0.53,0.58,0.65],[0.17,0.65,0.96],[0.77,0.81,0.87]][i];
    if i == 1 { g.fill(rect(r.left, r.top+1., 14., 7.), 3., tone(c,1.)); }
    let face = if i == 1 { Rect { top: r.top+4., ..r } } else { r };
    g.sheen(face, if i == 1 { 4. } else { 7. }, if i == 1 { tone([0.54,0.85,1.],1.) } else { white(0.95) }, tone(c,1.),false);
    g.symbol(symbol, face, if i == 0 { 22. } else { 16. }, if i == 1 { white(0.95) } else { tone([0.19,0.24,0.31],0.94) });
}

pub(super) fn sidebar(g: &Gfx, r: Rect, hits: &mut Hits, panels: usize) {
    g.fill(rect(r.left-12.,r.top-8.,194.,r.bottom-r.top+16.),16.,white(0.08));
    for (i,c) in [[1.,0.36,0.33],[1.,0.75,0.18],[0.15,0.79,0.25]].into_iter().enumerate() {
        let dot = rect(r.left+6.+i as f32*21.,r.top+6.,13.,13.);
        g.fill(dot,6.5,tone(c,1.));
        hits.push((dot,[Action::Close(Kind::Settings),Action::Close(Kind::Settings),Action::Set(Setting::Panels(if panels==2 {1} else {2}))][i]));
    }
}

pub(super) fn badge(g: &Gfx, row: Rect, i: usize, symbol: &str) {
    let color = [[0.15,0.5,1.],[0.63,0.33,0.97],[0.05,0.71,0.66],[0.09,0.57,0.96],[0.46,0.51,0.59],[0.94,0.45,0.17]][i];
    let b = rect(row.left+9.,row.top+13.,26.,26.);
    g.fill(b,6.,tone(color,1.));
    g.symbol(symbol,b,15.,white(1.));
}

impl App {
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
            if self.pointed(Kind::Island,&r) {
                g.fill(r,6.,white(0.18));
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
        apple(g,23.,14.,16.);
        let n = self.now;
        let day: String = capitalised(WEEKDAYS[n.wDayOfWeek as usize%7]).chars().take(3).collect();
        let month: String = capitalised(MONTHS[(n.wMonth as usize+11)%12]).chars().take(3).collect();
        let clock = format!("{day} {month} {}   {:02}:{:02}",n.wDay,n.wHour,n.wMinute);
        let w = g.width(&clock,12.5,600)+20.;
        let mut right = width-w-5.;
        g.text(&clock,add(right,w,Action::Notices),12.5,600,Align::Center,white(1.));
        for (symbol,action) in [("\u{E9E9}",Action::Quick),("\u{E721}",Action::Spotlight),(if self.status.online {"\u{E701}"} else {"\u{E783}"},Action::MacWifi),("\u{E767}",Action::Mixer),("\u{E70E}",Action::Tray)] {
            if right < 200. { break; }
            right -= 32.;
            let slot = add(right,32.,action);
            if action == Action::Tray {
                // Three dots in a lozenge for background utilities.
                g.outline(rect(right+6.,8.5,20.,13.),6.5,white(0.96),1.35);
                for dx in [10.,15.,20.] { g.fill(rect(right+dx,14.,2.,2.),1.,white(1.)); }
            } else if action == Action::Quick {
                for (y,dx) in [(8.,1.),(15.5,9.)] {
                    g.fill(rect(right+9.,y,14.,5.6),2.8,white(0.97));
                    g.fill(rect(right+9.+dx,y+0.8,4.,4.),2.,tone([0.12,0.14,0.17],0.9));
                }
            } else { g.symbol(symbol,slot,14.,white(1.)); }
        }
        if let Some((level,charging)) = self.status.battery && right>240. {
            right-=42.;
            add(right,42.,Action::MacOpen("ms-settings:powersleep"));
            g.outline(rect(right+8.,9.5,23.,11.),3.,white(0.85),1.);
            g.fill(rect(right+32.,13.,2.,4.),1.,white(0.85));
            g.fill(rect(right+9.5,11.,20.*level.min(100) as f32/100.,8.),1.5,if charging {tone([0.4,1.,0.6],1.)} else {white(1.)});
        }
        let active = self.items.iter().find(|i| i.windows.contains(&self.front)).map_or("Finder",|i|i.name.as_str());
        let mut x = 40.;
        for (i,name) in [active,t("Arkiv"),t("Redigera"),t("Visning"),t("Gå"),t("Fönster"),t("Hjälp")].into_iter().enumerate() {
            let weight = if i == 0 { 700 } else { 500 };
            let w = g.width(name,13.,weight).min(142.)+21.;
            if x+w > right-6. { break; }
            g.text(name,add(x,w,Action::MacMenu(i+1)),13.,weight,Align::Center,white(1.));
            x+=w;
        }
        if !hint.is_empty() {
            let w = g.width(&hint,12.,600)+22.;
            if right-x > w+10. {
                let r = rect(right-w-6.,3.,w,24.);
                g.fill(r,12.,tone([0.05,0.07,0.12],0.58));
                g.text(&hint,r,12.,600,Align::Center,white(1.));
            }
        }
        hits
    }
}

pub fn mac_menu(index: usize) -> Vec<(&'static str, String, Action)> {
    let settings = ("\u{E713}", t("Inställningar").into(), Action::SettingsAt(None));
    let finder = ("\u{E8B7}", "Finder".into(), Action::MacOpen("explorer.exe"));
    let search = ("\u{E721}", "Spotlight".into(), Action::Spotlight);
    let look = ("\u{E790}", t("Utseende").into(), Action::SettingsAt(Some(page::COLOUR)));
    let files = || vec![
        finder, ("\u{E8A5}",t("Skrivbord").into(),Action::DesktopFolder),
        ("\u{E896}",t("Hämtade filer").into(),Action::MacOpen("shell:Downloads")),
        ("\u{E8A5}",t("Dokument").into(),Action::MacOpen("shell:Personal")),
        ("\u{EB9F}",t("Bilder").into(),Action::MacOpen("shell:My Pictures")),
        ("\u{E74D}",t("Papperskorg").into(),Action::Bin),
    ];
    match index {
        0 => vec![
            ("\u{E946}", t("Om den här datorn").into(), Action::MacOpen("ms-settings:about")),
            settings,look,("\u{E9E9}", t("Kontrollcenter").into(),Action::Quick),
            ("\u{E72E}",t("Lås").into(),Action::Power(Power::Lock)),
            ("\u{E708}",t("Vila").into(),Action::Power(Power::Sleep)),
            ("\u{E72C}",t("Starta om").into(),Action::Power(Power::Restart)),
            ("\u{E7E8}",t("Stäng av").into(),Action::Power(Power::Off)),
            ("\u{E712}",t("Avsluta Glimt").into(),Action::Quit),
        ],
        1 => vec![files().remove(0),search,settings],
        2 | 5 => files(),
        3 => vec![search,("\u{E77F}",t("Urklipp").into(),Action::Clips),("\u{E713}",t("Språk").into(),Action::Keyboard(false))],
        4 => vec![look,("\u{E91B}",t("Bakgrund").into(),Action::SettingsAt(Some(page::WALLPAPER))),("\u{E7F4}",t("Bildskärmens inställningar").into(),Action::Screen)],
        6 => vec![("\u{E7F4}",t("Aktivitetshanteraren").into(),Action::MacOpen("taskmgr.exe")),("\u{E75B}",t("Docka").into(),Action::SettingsAt(Some(page::DOCK))),("\u{E713}",t("Fönster").into(),Action::SettingsAt(Some(page::SHAPE)))],
        _ => vec![settings,("\u{E8A7}","Glimt • GitHub".into(),Action::MacOpen("https://github.com/aminadim54-maker/glimt"))],
    }
}
