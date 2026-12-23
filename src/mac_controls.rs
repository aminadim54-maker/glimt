//! Individual lenses on a four-column grid. The gaps are clear all the way
//! through to the desktop, including while the panel is opening.
use super::*;

pub(super) const WIDTH: f32 = 248.;
const STEP: f32 = 64.5;
const DISC: f32 = 54.5;
const PAIR: f32 = DISC + STEP;
const EDIT: f32 = STEP * 6. + 2.;

/// Starting closer to the final size keeps the labels readable and the small
/// overshoot inside the margins of the layered window.
pub fn controls_scale(progress: f32) -> f32 {
    0.79 + 0.21 * progress.clamp(0., 1.065)
}

pub fn controls_motion(progress: f32) -> f32 {
    let fraction = progress.clamp(0., 1.);
    fraction * (2. - fraction)
}

pub fn controls_spring(open: bool) -> Feel {
    if open { (548., 33.) } else { (870., 53.) }
}

pub fn controls_max_height() -> f32 {
    TOP + EDIT + STEP + 22. + SIDE
}

fn cell(x: f32, y: f32, w: f32, h: f32) -> Rect {
    rect(SIDE + x, TOP + y, w, h)
}

fn centre(r: Rect) -> (f32, f32) {
    ((r.left + r.right) * 0.5, (r.top + r.bottom) * 0.5)
}

fn share_mark(g: &Gfx, r: Rect, size: f32, ink: Color) {
    let (x, y) = centre(r);
    let dot = size * 0.15;
    g.fill(rect(x-dot, y-dot, dot*2., dot*2.), dot, ink);
    for f in [0.42, 0.72, 1.02] {
        let arc = |i: usize, side: f32| {
            let a = 2.15 + 5.125 * i as f32 / 40.;
            let radius = size * (f + 0.073 * side);
            (x + radius * a.cos(), y + radius * a.sin())
        };
        let points: Vec<_> = (0..=40).map(|i| arc(i, 1.)).chain((0..=40).rev().map(|i| arc(i, -1.))).collect();
        g.shape(&points, ink, ink, false);
    }
    let base = y + size * 1.07;
    g.shape(&[(x, y+0.38*size), (x+dot*2.15, base), (x-dot*2.15, base)], ink, ink, false);
}

#[derive(Clone, Copy)]
enum Tool {
    Appearance, Sun, Mirror, Display, Capture, Record, Extra(&'static str),
}

impl Tool {
    fn draw(self, g: &Gfx, r: Rect, c: Color) {
        let (x,y) = centre(r);
        match self {
            Self::Appearance => {
                g.outline(rect(x-8.8,y-8.8,17.6,17.6),8.8,c,1.9);
                let half: Vec<_> = (0..=24).map(|i| {
                    let a = std::f32::consts::PI * (0.5 + i as f32 / 24.);
                    (x + 8.8*a.cos(), y + 8.8*a.sin())
                }).collect();
                g.shape(&half,c,c,false);
            }
            Self::Sun => g.symbol("\u{E706}",r,18.,c),
            Self::Mirror => {
                // Leave the overlap clear, as if two screens sit behind one another.
                g.outline(rect(x-11.,y-9.,16.8,13.4),2.6,c,1.6);
                g.fill(rect(x-5.8,y-4.,16.8,13.4),2.6,white(0.12));
                g.outline(rect(x-5.8,y-4.,16.8,13.4),2.6,c,1.6);
            }
            Self::Display => {
                for (dx,dy,w,h) in [(-11.5,-7.,15.,11.),(-1.,-4.,12.5,8.)] {
                    let screen = rect(x+dx,y+dy,w,h);
                    g.fill(screen,1.5,white(0.22));
                    g.outline(screen,1.5,c,1.3);
                    g.fill(rect(x+dx+w*0.5-1.,screen.bottom,2.,2.),0.4,c);
                    g.fill(rect(x+dx+w*0.5-3.,screen.bottom+1.4,6.,1.),0.5,c);
                }
            }
            Self::Capture => {
                for a in [-1.,1.] {
                    for b in [-1.,1.] {
                        g.fill(rect(x+a*8.6-1.,y+b*6.8-2.7,2.,5.4),1.,c);
                        g.fill(rect(x+a*6.8-2.7,y+b*8.6-1.,5.4,2.),1.,c);
                    }
                }
                g.fill(rect(x-5.5,y-3.6,11.,8.3),2.,c);
                g.fill(rect(x-2.8,y-5.1,5.6,3.),1.,c);
                g.outline(rect(x-2.2,y-2.,4.4,4.4),2.2,tone([0.2;3],1.),1.2);
            }
            Self::Record => {
                g.outline(rect(x-8.8,y-8.8,17.6,17.6),8.8,c,1.75);
                g.fill(rect(x-3.9,y-3.9,7.8,7.8),3.9,c);
            }
            Self::Extra(symbol) => g.symbol(symbol,r,18.,c),
        }
    }
}

impl App {
    pub fn press_control(&mut self, x: f32, y: f32) {
        self.mac_press = Some((x, y, Spring { at: 0.32, speed: 32. }));
    }

    pub fn advance_press(&mut self, animated: bool, time: f32) -> bool {
        if let Some((_, _, spring)) = &mut self.mac_press {
            if animated && self.control_open && spring.step(0., (1280., 26.), time) {
                return true;
            }
            self.mac_press = None;
        }
        false
    }

    pub fn showing_controls(&self) -> bool {
        self.state.mac() && self.quick && self.page.is_none()
    }

    pub(super) fn controls_height(&self) -> f32 {
        EDIT + 22. + if self.mac_edit || self.state.mac_tools != 0 { STEP } else { 0. }
    }

    // Only the presentation moves. Hit boxes, slider endpoints and the cached
    // backdrop stay in the same coordinates throughout the spring.
    fn control(&self, g: &Gfx, r: Rect, radius: f32, body: impl FnOnce()) {
        let pointer = self.pointer.filter(|p| p.0 == Kind::Mixer).map(|p| (p.1,p.2));
        let press = self.mac_press.filter(|(x,y,_)| contains(&r,*x,*y)).map_or(0.,|p| p.2.at);
        let reduction = if r.right-r.left > 200. { 0.014 } else if r.right-r.left > 80. { 0.037 } else { 0.078 };
        g.elastic(r, 1. - reduction*press, || {
            g.control_glass(r, radius, pointer, true);
            body();
        });
    }

    fn circle(&self, g: &Gfx, hits: &mut Hits, r: Rect, tool: Tool, action: Action, on: bool) {
        self.control(g, r, DISC*0.5, || {
            if on { g.fill(r, DISC*0.5, white(0.99)); }
            tool.draw(g,r,if on { tone([0.12,0.12,0.13],1.) } else { white(0.99) });
        });
        hits.push((r,action));
    }

    fn radios(&self, g: &Gfx, hits: &mut Hits) {
        let radio = |of: fn(&Report) -> Option<bool>| self.outside.as_ref().and_then(of);
        let (wifi, bt) = (radio(|r| r.wifi), radio(|r| r.bluetooth));
        let said = |on: Option<bool>, none: &'static str| match on { Some(true) => t("På"), Some(false) => t("Av"), None => none };
        for (i, title, detail, on, switch, more) in [
            (0, "Wi-Fi", said(wifi, t("Nätverk")), wifi, wifi.map(|_| Action::Wifi), Action::Page(Some(Page::Networks))),
            (1, "Bluetooth", said(bt, t("Enheter")), bt, bt.map(|_| Action::Bluetooth), Action::Page(Some(Page::Devices))),
            (2, t("Delning"), t("I närheten"), Some(true), None, Action::MacOpen("ms-settings:crossdevice")),
        ] {
            let y = i as f32 * STEP;
            let r = cell(0.,y,PAIR,DISC);
            self.control(g, r, DISC*0.5, || {
                let badge = cell(11.,y+11.,32.5,32.5);
                let active = on == Some(true);
                let ink = if active { tone([0.02,0.45,0.94],1.) } else { white(1.) };
                g.fill(badge,16.25,white(if active { 0.99 } else { 0.2 }));
                match i {
                    0 => g.symbol("\u{E701}",badge,14.4,ink),
                    1 => g.symbol("\u{E702}",badge,14.4,ink),
                    _ => share_mark(g,badge,7.1,ink),
                }
                let font = if g.width(title,11.6,600) > 66. { 10.4 } else { 11.6 };
                g.text(title,cell(49.,y+11.,67.,17.),font,600,Align::Left,white(1.));
                g.text(detail,cell(49.,y+26.,66.,15.),10.3,400,Align::Left,white(0.84));
            });
            if let Some(switch) = switch {
                hits.push((cell(0.,y,46.,DISC),switch));
                hits.push((cell(46.,y,PAIR-46.,DISC),more));
            } else {
                hits.push((r,more));
            }
        }
    }

    fn control_media(&self, g: &Gfx, hits: &mut Hits) {
        let x = 2.*STEP-2.;
        let r = cell(x,-1.,PAIR+3.,PAIR+3.);
        self.control(g,r,26.,|| {
            let art = cell(x+12.,11.,35.,35.);
            if let Some(bitmap) = &self.cover { g.picture(bitmap,art,7.,1.); }
            else {
                g.fill(art,7.,white(0.17));
                g.symbol("\u{E8D6}",art,16.,white(0.85));
            }
            let song = self.song.as_ref();
            g.text(song.map_or(t("Spelas inte"),|s|s.title.as_str()),cell(x+12.,50.,99.,17.),11.4,600,Align::Left,white(1.));
            if let Some(s) = song {
                g.text(&s.artist,cell(x+12.,66.,99.,15.),10.25,400,Align::Left,white(0.77));
                hits.push((cell(x,-1.,PAIR+3.,80.),Action::Source));
            }
            for (i,cmd) in [Command::Previous,Command::Toggle,Command::Next].into_iter().enumerate() {
                let icon = cell(x+5.+37.*i as f32,79.,37.,36.);
                let hot = self.pointed(Kind::Mixer,&icon);
                if hot { g.fill(icon,18.,white(0.145)); }
                mac::transport(g,icon,cmd,song.is_some_and(|s|s.playing),true,if hot {1.} else if song.is_some() || i==1 {0.83} else {0.47});
                hits.push((icon,Action::Media(cmd)));
            }
        });
    }

    fn control_sliders(&self, g: &Gfx, hits: &mut Hits) {
        let master = self.mixer.first().filter(|c|c.sound.program==MASTER);
        for (y,display) in [(STEP*4.,true),(STEP*5.,false)] {
            let r = cell(0.,y,WIDTH,DISC);
            self.control(g,r,22.,|| {
                g.text(if display {t("Bildskärm")} else {t("Ljud")},cell(14.,y+5.,190.,19.),11.5,600,Align::Left,white(1.));
                let (value,action,symbol) = if display {
                    (self.bright, Action::Bright,"\u{E706}")
                } else {
                    (master.map(|c|if c.sound.muted {0.} else {c.sound.level}),Action::Level(0),"\u{E995}")
                };
                let Some(level) = value else {
                    g.text(t("Inställningar"),cell(14.,y+23.,206.,22.),11.,500,Align::Left,white(0.82));
                    g.symbol("\u{E76C}",cell(210.,y+10.,32.,35.),12.,white(0.96));
                    hits.push((r,if display {Action::Screen} else {Action::Mixer}));
                    return;
                };
                let (left,w) = if display { (32.,184.) } else { (32.,154.) };
                let track = cell(left,y+21.,w,31.);
                let h = if self.pointed(Kind::Mixer,&track) { 6.6 } else { 5.4 };
                let bar = cell(left,y+36.5-h/2.,w,h);
                g.fill(bar,h/2.,white(0.25));
                if level>0. {g.fill(Rect{right:bar.left+w*level.clamp(0.,1.),..bar},h/2.,white(1.));}
                hits.push((track,action));
                if display {
                    g.symbol(symbol,cell(4.,y+22.,27.,29.),10.,white(1.));
                    g.symbol(symbol,cell(216.,y+22.,25.,29.),13.,white(1.));
                    hits.push((cell(0.,y,WIDTH,21.),Action::Screen));
                } else {
                    g.symbol(if master.is_some_and(|c|c.sound.muted) {"\u{E74F}"} else {"\u{E992}"},cell(5.,y+22.,28.,29.),11.,white(1.));
                    g.symbol("\u{E995}",cell(187.,y+22.,24.,29.),11.5,white(1.));
                    hits.push((cell(1.,y+20.,32.,34.),Action::Mute(0)));
                    let out = cell(214.,y+25.,23.,23.);
                    g.fill(out,11.5,white(0.24));
                    share_mark(g,out,5.3,white(1.));
                    hits.push((cell(207.,y+19.,40.,35.),Action::Mixer));
                }
            });
        }
    }

    fn control_extras(&self, g: &Gfx, hits: &mut Hits) {
        let night = self.state.night != 0;
        let tools = [
            (Tool::Sun, t("Nattljus"), Action::Set(Setting::Night(if night {0} else {2})), night),
            (Tool::Extra("\u{E8EF}"), t("Miniräknare"), Action::MacOpen("calc.exe"), false),
            (Tool::Extra("\u{E916}"), t("Timer"), Action::Tool(crate::toolbox::Tab::Timer), false),
            (Tool::Record, t("Spela in skärmen"), Action::MacRecord, false),
        ];
        let count = if self.mac_edit { 4 } else { self.state.mac_tools.count_ones() };
        let mut x = (4-count) as f32 * STEP*0.5;
        let mut label = if self.mac_edit { t("Klar") } else { t("Redigera reglage") };
        for (i,(tool,name,action,on)) in tools.into_iter().enumerate() {
            let visible = self.state.mac_tools & (1<<i) != 0;
            if !visible && !self.mac_edit { continue; }
            let r = cell(x,STEP*6.,DISC,DISC);
            x += STEP;
            let act = if self.mac_edit {Action::MacEdit(Some(i as u8))} else {action};
            self.circle(g,hits,r,tool,act,on && !self.mac_edit);
            if self.mac_edit {
                let badge = rect(r.left,r.top,18.,18.);
                g.fill(badge,9.,white(1.));
                g.symbol(if visible {"\u{E738}"} else {"\u{E710}"},badge,10.,INK);
                if self.pointed(Kind::Mixer,&r) { label = name; }
            }
        }
        let w = (g.width(label,10.8,500)+24.).clamp(72.,WIDTH);
        let r = cell((WIDTH-w)*0.5,self.controls_height()-22.,w,21.);
        self.control(g,r,10.5,|| g.text(label,r,10.8,500,Align::Center,white(0.97)));
        hits.push((r,Action::MacEdit(None)));
    }

    pub(super) fn mac_controls(&self,g:&Gfx) -> Hits {
        let mut hits = vec![];
        g.floating.set(true);
        self.radios(g,&mut hits);
        self.control_media(g,&mut hits);
        for (column, row, tool, action, on) in [
            (2., 2., Tool::Display, Action::Screen, false),
            (3., 2., Tool::Mirror, Action::MacOpen("DisplaySwitch.exe"), false),
            (0., 3., Tool::Appearance, Action::Set(Setting::Tweak(0)), self.tweaks[0]),
            (1., 3., Tool::Capture, Action::Snip(crate::snip::Tool::Copy), false),
        ] {
            let r = cell(column*STEP,row*STEP,DISC,DISC);
            self.circle(g,&mut hits,r,tool,action,on);
        }
        let focus = cell(STEP*2.,STEP*3.,PAIR,DISC);
        self.control(g,focus,DISC/2.,|| {
            let active = self.focus.end.is_some();
            let moon = cell(STEP*2.+10.,STEP*3.+11.,32.5,32.5);
            g.fill(moon,16.25,white(if active {0.98} else {0.19}));
            g.symbol("\u{E708}",moon,15.,if active {tone([0.38,0.32,0.91],1.)} else {white(1.)});
            let x = STEP*2.+48.;
            g.text(t("Fokus"),cell(x,STEP*3.,67.,if active {36.} else {DISC}),11.5,600,Align::Left,white(1.));
            if active {
                let left = self.focus.left.as_secs();
                g.text(&format!("{}:{:02}",left/60,left%60),cell(x,STEP*3.+27.,64.,17.),10.5,400,Align::Left,white(0.8));
            }
        });
        hits.push((cell(STEP*2.,STEP*3.,46.,DISC),Action::FocusToggle));
        hits.push((cell(STEP*2.+46.,STEP*3.,PAIR-46.,DISC),Action::MacOpen("ms-settings:quiethours")));
        self.control_sliders(g,&mut hits);
        self.control_extras(g,&mut hits);
        hits
    }
}
