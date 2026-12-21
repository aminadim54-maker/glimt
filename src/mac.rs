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

pub(super) fn explorer(item: &Item) -> bool {
    [&item.program,&item.launch].iter().any(|path| path.rsplit(['/', '\\']).next().is_some_and(|p| p.eq_ignore_ascii_case("explorer.exe")))
}

pub(super) fn app_tile(g: &Gfx, r: Rect, icon: &ID2D1Bitmap) {
    // Opaque porcelain base. Never wash the app artwork with the glass tint.
    let d = (r.right-r.left)*1.15;
    let face = tile(r,d);
    g.fill(Rect {top:face.top+1.3, bottom:face.bottom+1.3, ..face},d*0.23,tone([0.02,0.04,0.08],0.26));
    g.sheen(face,d*0.23,white(1.),tone([0.9,0.93,0.98],1.),false);
    g.icon(icon,tile(r,d*0.88));
}

pub(super) fn running(g:&Gfx,area:Rect,edge:usize) {
    let (cx,cy) = ((area.left+area.right)*0.5,(area.top+area.bottom)*0.5);
    let (x,y) = match edge {
        1=>(cx,area.top-0.3),2=>(area.left-0.3,cy),3=>(area.right+0.3,cy),_=>(cx,area.bottom+0.3)
    };
    g.fill(rect(x-1.25,y-1.25,2.5,2.5),1.25,tone([0.025,0.045,0.075],0.92));
}

pub(super) fn finder(g: &Gfx, area: Rect) {
    let r = tile(area, 30.0);
    let (x,y) = (r.left,r.top);
    g.sheen(r, 7.0, tone([0.27,0.87,1.0],1.0), tone([0.0,0.46,0.97],1.0), false);
    g.outline(rect(x+0.45,y+0.45,29.1,29.1),6.6,white(0.39),0.7);
    let side = [(16.2,2.),(22.,2.),(25.,2.5),(27.,4.),(28.,7.),(28.,23.),(27.,26.),(24.,28.),(18.,28.),(16.5,27.),(15.,22.),(15.,16.8),(11.5,16.8),(12.,13.),(13.5,7.)];
    g.shape(&side.map(|(u,v)| (x+u,y+v)),white(1.),tone([0.69,0.85,1.],1.),false);
    let ink = tone([0.03,0.08,0.16],1.);
    for a in [7.6,20.7] { g.fill(rect(x+a,y+8.8,1.25,3.3),0.62,ink); }
    let smile: Vec<_> = (0..=24).chain((0..=24).rev().map(|n|n+25)).map(|n| {
        let t = (n%25) as f32/24.;
        (x+5.8+17.6*t,y+19.+12.8*t*(1.-t)+if n>=25 {1.25} else {0.})
    }).collect();
    g.shape(&smile,ink,ink,false);
}

pub(super) fn utility(g: &Gfx, area: Rect, symbol: &str, i: usize) {
    let r = tile(area, 29.);
    if i == 2 {
        let (x,y) = (r.left+1.,r.top);
        g.shape(&[(x+1.,y+3.),(x+26.,y+3.),(x+22.5,y+27.),(x+20.,y+29.),(x+7.,y+29.),(x+4.5,y+27.)],
            white(0.97),tone([0.77,0.79,0.83],0.94),false);
        g.fill(rect(x+1.,y,25.,6.),3.,white(0.93));
        g.fill(rect(x+2.,y+1.,23.,4.),2.,tone([0.48,0.55,0.62],0.78));
        for n in 0..5 { g.fill(rect(x+6.5+n as f32*3.4,y+7.,1.1,19.),0.5,white(0.41)); }
        return;
    }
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
    let b = rect(row.left+7.,row.top+7.,21.,21.);
    g.fill(b,6.,tone(color,1.));
    g.symbol(symbol,b,12.,white(1.));
}

fn transport(g:&Gfx,r:Rect,command:Command,playing:bool,compact:bool,alpha:f32) {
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

pub(super) const WIDTH: f32 = 248.;
pub(super) const HEIGHT: f32 = 418.;

impl App {
    pub(super) fn mac_music(&self,g:&Gfx) -> Hits {
        let mut hits = vec![];
        let r = |x,y,w,h|rect(SIDE+x,TOP+y,w,h);
        let full = r(0.,0.,276.,194.);
        g.control_glass(full,38.,false);
        g.floating.set(true);
        let cover = r(22.,21.,64.,64.);
        if let Some(bitmap) = &self.cover {g.picture(bitmap,cover,16.,1.);}
        else {
            g.fill(cover,16.,white(0.19));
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

    pub(super) fn mac_controls(&self,g:&Gfx) -> Hits {
        let mut hits = vec![];
        g.floating.set(true);
        let cell = |x:f32,y:f32,w:f32,h:f32| rect(SIDE+x,TOP+y,w,h);
        let glass = |r:Rect,rad:f32| g.control_glass(r,rad,self.pointed(Kind::Mixer,&r));
        let button = |hits:&mut Hits, r:Rect, symbol:&str, action:Action, on:bool| {
            glass(r,28.);
            if on { g.fill(r,28.,white(0.97)); }
            let c = if on {tone([0.,0.46,0.98],1.)} else {white(1.)};
            let (x,y) = (r.left+28.,r.top+28.);
            match symbol {
                "\u{EBC6}" => {
                    g.outline(rect(x-11.,y-9.,17.,13.),3.,white(0.55),2.);
                    g.fill(rect(x-6.,y-4.,17.,13.),3.,tone([0.08,0.18,0.29],0.7));
                    g.outline(rect(x-6.,y-4.,17.,13.),3.,c,2.);
                }
                "\u{E7F4}" => {
                    g.outline(rect(x-4.,y-8.,16.,16.),3.,c,2.);
                    for dy in [-7.,0.,7.] { g.fill(rect(x-12.,y+dy-2.,4.,4.),1.,c); }
                }
                "\u{E72D}" => {
                    g.fill(rect(x-2.,y-3.,4.,4.),2.,c);
                    for i in [5.,8.,11.] {
                        let arc:Vec<_>=(0..=32).map(|p|{
                            let a=2.2+5.*p as f32/32.;
                            (x+i*a.cos(),y-1.+i*a.sin())
                        }).collect();
                        for idx in 0..arc.len()-1 {
                            let (u,v)=arc[idx];
                            g.fill(rect(u-0.95,v-0.95,1.9,1.9),0.95,c);
                        }
                    }
                }
                _ => g.symbol(symbol,r,19.,c)
            }
            hits.push((r,action));
        };
        let (wifi,bt) = self.outside.as_ref().map_or((None,None),|o|(o.wifi,o.bluetooth));
        let net = cell(0.,0.,120.,56.);
        glass(net,28.);
        let radio = cell(7.,7.,42.,42.);
        let connected = wifi.unwrap_or(self.status.online);
        g.fill(radio,21.,white(if connected {0.98} else {0.19}));
        g.symbol(if connected {"\u{E701}"} else {"\u{E783}"},radio,18.,if connected {tone([0.,0.46,1.],1.)} else {white(1.)});
        g.text(if wifi.is_some() {"Wi-Fi"} else {"Internet"},cell(55.,9.,61.,20.),12.,600,Align::Left,white(1.));
        let network = self.nearby.networks.as_ref().and_then(|list|list.iter().find(|n|n.connected)).map(|n|n.name.as_str());
        g.text(if connected {network.unwrap_or(t("På"))} else {t("Av")},cell(55.,27.,60.,17.),11.,400,Align::Left,white(0.85));
        if wifi.is_some() {
            hits.push((cell(0.,0.,50.,56.),Action::Wifi));
            hits.push((cell(50.,0.,70.,56.),Action::Page(Some(Page::Networks))));
        } else { hits.push((net,Action::Page(Some(Page::Networks)))); }
        button(&mut hits,cell(0.,64.,56.,56.),"\u{E702}",if bt.is_some() {Action::Bluetooth} else {Action::Page(Some(Page::Devices))},bt==Some(true));
        button(&mut hits,cell(64.,64.,56.,56.),"\u{E72D}",Action::MacOpen("ms-settings:crossdevice"),false);
        let media = cell(128.,0.,120.,120.);
        glass(media,26.);
        let art = cell(140.,10.,34.,34.);
        if let Some(bitmap) = &self.cover {g.picture(bitmap,art,8.,1.);}
        else {
            g.fill(art,8.,white(0.18));
            g.symbol("\u{E8D6}",art,16.,white(0.85));
        }
        let song = self.song.as_ref();
        let title = song.map_or(t("Spelas inte"),|s|s.title.as_str());
        g.text(title,cell(140.,47.,98.,18.),11.5,600,Align::Left,white(1.));
        if let Some(s) = song {
            g.text(&s.artist,cell(140.,64.,98.,15.),10.,400,Align::Left,white(0.8));
            hits.push((cell(128.,0.,120.,80.),Action::Source));
        }
        for (i,cmd) in [Command::Previous,Command::Toggle,Command::Next].into_iter().enumerate() {
            let r = cell(134.+36.*i as f32,80.,36.,34.);
            if self.pointed(Kind::Mixer,&r) { g.fill(r,17.,white(0.16)); }
            transport(g,r,cmd,song.is_some_and(|s|s.playing),true,if song.is_some() || i==1 {1.} else {0.58});
            hits.push((r,Action::Media(cmd)));
        }
        let focus = cell(0.,128.,120.,56.);
        glass(focus,28.);
        let moon = cell(7.,135.,42.,42.);
        g.fill(moon,21.,white(0.18));
        g.symbol("\u{E708}",moon,18.,white(1.));
        g.text(t("Fokus"),cell(55.,128.,62.,56.),12.,600,Align::Left,white(1.));
        hits.push((focus,Action::MacOpen("ms-settings:quiethours")));
        button(&mut hits,cell(128.,128.,56.,56.),"\u{E7F4}",Action::MacOpen("ms-settings:multitasking"),false);
        button(&mut hits,cell(192.,128.,56.,56.),"\u{EBC6}",Action::MacOpen("DisplaySwitch.exe"),false);

        let master = self.mixer.first().filter(|c|c.sound.program==MASTER);
        for (y,display) in [(192.,true),(256.,false)] {
            let r = cell(0.,y,WIDTH,56.);
            glass(r,21.);
            g.text(if display {t("Bildskärm")} else {t("Ljud")},cell(14.,y+4.,185.,21.),12.,600,Align::Left,white(1.));
            let (value,action,symbol) = if display {
                (self.bright, Action::Bright,"\u{E706}")
            } else {
                (master.map(|c|if c.sound.muted {0.} else {c.sound.level}),Action::Level(0),"\u{E995}")
            };
            let Some(level) = value else {
                g.text(t("Inställningar"),cell(14.,y+23.,210.,24.),11.,500,Align::Left,white(0.82));
                g.symbol("\u{E76C}",cell(210.,y+10.,32.,36.),12.,white(0.96));
                hits.push((r,if display {Action::Screen} else {Action::Mixer}));
                continue;
            };
            let w = if display {178.} else {150.};
            let bar = cell(34.,y+34.,w,5.);
            g.fill(bar,2.5,white(0.27));
            if level>0. {g.fill(Rect{right:bar.left+w*level.clamp(0.,1.),..bar},2.5,white(1.));}
            hits.push((cell(34.,y+22.,w,31.),action));
            g.symbol(if display {symbol} else if master.is_some_and(|c|c.sound.muted) {"\u{E74F}"} else {"\u{E992}"},cell(5.,y+22.,28.,29.),10.,white(1.));
            g.symbol(symbol,cell(36.+w,y+22.,28.,29.),14.,white(1.));
            if !display {
                hits.push((cell(1.,y+20.,32.,34.),Action::Mute(0)));
                let out = cell(214.,y+23.,26.,26.);
                g.fill(out,13.,white(0.18));
                g.symbol("\u{E7F5}",out,13.,white(1.));
                hits.push((out,Action::Mixer));
            }
        }
        let tools = [("\u{F08C}",Action::Set(Setting::Night(if self.state.night>0 {0} else {1}))),
            ("\u{E8EF}",Action::MacOpen("calc.exe")),("\u{E916}",Action::MacOpen("ms-clock:")),
            ("\u{E722}",Action::MacOpen("ms-screenclip:"))];
        for (i,(symbol,action)) in tools.into_iter().enumerate() {
            let visible = self.state.mac_tools & (1<<i) != 0;
            if !visible && !self.mac_edit {continue;}
            let r = cell(i as f32*64.,320.,56.,56.);
            button(&mut hits,r,symbol,if self.mac_edit {Action::MacEdit(Some(i as u8))} else {action},i==0 && self.state.night>0);
            if self.mac_edit {
                let badge = rect(r.left,r.top,18.,18.);
                g.fill(badge,9.,white(1.));
                g.symbol(if visible {"\u{E738}"} else {"\u{E710}"},badge,10.,INK);
            }
        }
        let label = if self.mac_edit {t("Klar")} else {t("Redigera reglage")};
        let w = g.width(label,11.,500)+23.;
        let r = cell((WIDTH-w)*0.5,389.,w,24.);
        glass(r,12.);
        g.text(label,r,11.,500,Align::Center,white(1.));
        hits.push((r,Action::MacEdit(None)));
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
        apple(g,23.,14.,16.);
        let n = self.now;
        let day: String = capitalised(WEEKDAYS[n.wDayOfWeek as usize%7]).chars().take(3).collect();
        let month: String = capitalised(MONTHS[(n.wMonth as usize+11)%12]).chars().take(3).collect();
        let clock = format!("{day} {month} {}  {}:{:02}",n.wDay,n.wHour,n.wMinute);
        let w = g.width(&clock,12.5,600)+20.;
        let mut right = width-w-5.;
        g.text(&clock,add(right,w,Action::Notices),12.5,600,Align::Center,white(1.));
        for (symbol,action) in [("",Action::Tray),("",Action::Quick),("\u{E721}",Action::Spotlight),(if self.status.online {"\u{E701}"} else {"\u{E783}"},Action::MacWifi)] {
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
        if let Some((level,charging)) = self.status.battery && right>240. {
            right-=42.;
            add(right,42.,Action::MacOpen("ms-settings:powersleep"));
            g.outline(rect(right+8.,9.5,23.,11.),3.,white(0.85),1.);
            g.fill(rect(right+32.,13.,2.,4.),1.,white(0.85));
            g.fill(rect(right+9.5,11.,20.*level.min(100) as f32/100.,8.),1.5,if charging {tone([0.4,1.,0.6],1.)} else {white(1.)});
        }
        if right>240. {
            right-=30.;
            g.symbol("\u{E767}",add(right,30.,Action::Mixer),13.,white(1.));
        }
        let active = self.items.iter().find(|i| !explorer(i) && i.windows.contains(&self.front)).map_or("Finder",|i|i.name.as_str());
        let mut x = 40.;
        for (i,name) in [active,t("Arkiv"),t("Redigera"),t("Visning"),t("Gå"),t("Fönstermeny"),t("Hjälp")].into_iter().enumerate() {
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
