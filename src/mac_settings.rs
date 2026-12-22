//! The Mac window uses the same settings, data and undo stack as the other layout.
use super::*;

pub const BLUE: Rgb = [0.06,0.48,1.];

pub const GROUP: Color = Color { r:0.193, g:0.192, b:0.226, a:1. };

pub(super) fn grouped_row(g:&Gfx, plate:Rect, tab:usize, index:usize, last:f32) {
    let start = match tab {
        page::COLOUR => matches!(index, 1 | 2),
        page::ADVANCED => matches!(index, 3 | 6),
        page::ISLAND => matches!(index, 1 | 7),
        page::SHAPE | page::DOCK | page::DOCK_MORE | page::GENERAL => matches!(index, 2 | 5 | 8),
        _ => index % 3 == 0,
    };
    g.fill(plate, 10., GROUP);
    if !start && (plate.top - last - GAP).abs() < 0.5 {
        let w = plate.right - plate.left;
        g.fill(rect(plate.left, last-10., w, GAP+20.), 0., GROUP);
        g.fill(rect(plate.left+14., last+GAP*0.5, w-28., 0.8), 0., white(0.105));
    }
}

#[derive(Default)]
pub struct Navigation {
    pub back: Vec<Setting>,
    pub forward: Vec<Setting>,
    pub zoomed: bool,
    pub active: bool,
}

impl Navigation {
    pub fn visit(&mut self, from:Setting, to:Setting) {
        if from == to {return;}
        if self.back.len() >= 48 {self.back.remove(0);}
        self.back.push(from);
        self.forward.clear();
    }

    pub fn go(&mut self, current:Setting, forward:bool) -> Option<Setting> {
        let (from,to) = if forward { (&mut self.forward,&mut self.back) } else { (&mut self.back,&mut self.forward) };
        let page=from.pop()?;
        to.push(current);
        Some(page)
    }
}

type Tab = (usize,usize,&'static str);

// The native Windows services remain reachable through their existing Glimt panels.
struct Entry {
    label: &'static str,
    symbol: &'static str,
    colour: u32,
    action: Action,
    gap: bool,
}

const fn tab(label:&'static str,symbol:&'static str,colour:u32,tab:usize,gap:bool) -> Entry {
    Entry {label,symbol,colour,action:Action::Set(Setting::Tab(tab)),gap}
}
const LINKS: [Entry;13] = [
    Entry { label:"Wi-Fi",symbol:"\u{E701}",colour:0x168afa,action:Action::MacWifi,gap:false },
    Entry { label:"Bluetooth",symbol:"\u{E702}",colour:0x147efb,action:Action::MacBluetooth,gap:false },
    tab("Allmänt","\u{E713}",0x85878d,page::GENERAL,true),
    tab("Visningsläge","\u{E790}",0x5c69db,page::COLOUR,false),
    tab("Skrivbord och docka","\u{E75B}",0x448cea,page::DOCK,false),
    tab("Menyrad","\u{E8A1}",0x787981,page::ISLAND,false),
    tab("Skrivbordsbild","\u{E91B}",0x098fe1,page::WALLPAPER,false),
    tab("Färdiga teman","\u{E7B5}",0x875adf,page::READY,false),
    tab("Widgetar","\u{ECA5}",0x398ef8,page::PARTS,false),
    tab("Klocka","\u{E823}",0x4c505c,page::CLOCK,false),
    Entry {label:"Aviseringar",symbol:"\u{EA8F}",colour:0xfb404b,action:Action::Notices,gap:true},
    tab("Ljud","\u{E767}",0xf45767,page::SOUND,false),
    tab("Avancerade inställningar","\u{E9E9}",0x797b83,page::ADVANCED,true),
];

fn parent(tab:usize) -> usize {
    match tab {
        page::ICONS | page::LOOK => page::DOCK,
        tab if PARTS[PARTS.len() - 1].3.iter().any(|p| p.0 == tab) => page::ADVANCED,
        _ => tab
    }
}

fn nav_y(index:usize) -> f32 {
    index as f32 * 33. + LINKS.iter().take(index+1).filter(|s|s.gap).count() as f32 * 10.
}

pub fn title(tab:usize) -> &'static str {
    if parent(tab) == page::ADVANCED { return t(page_name(tab)); }
    LINKS.iter().find(|s|s.action==Action::Set(Setting::Tab(parent(tab)))).map_or(t("Inställningar"),|s|t(s.label))
}

pub fn tabs(tab:usize) -> &'static [Tab] {
    match parent(tab) {
        page::DOCK => PARTS[0].3,
        page::WALLPAPER => &[(page::WALLPAPER,0,"Bläddra"),(page::WALLPAPER,2,"Windows"),(page::WALLPAPER,1,"Egna bilder")],
        page::READY => &[(page::READY,0,"Färdiga teman"),(page::READY,1,"Mina skrivbord")],
        _ => &[],
    }
}

pub fn traffic(g:&Gfx,r:Rect,hits:&mut Hits,actions:[Action;3],hover:bool) {
    for (i,c) in [[1.,0.365,0.345],[1.,0.744,0.175],[0.156,0.792,0.258]].into_iter().enumerate() {
        let dot = rect(r.left+4.+i as f32*21.,r.top+6.,13.,13.);
        g.fill(dot,6.5,tone(c,1.));
        if hover {g.symbol(["\u{E711}","\u{E738}","\u{E8A7}"][i],dot,7.5,tone([0.08,0.08,0.11],0.7));}
        hits.push((rect(dot.left-3.,dot.top-4.,19.,21.),actions[i]));
    }
}

pub fn badge(g:&Gfx, r:Rect, symbol:&str, rgb:u32) {
    let c = hex(rgb);
    let lighter = Color{r:c.r+(1.-c.r)*0.20,g:c.g+(1.-c.g)*0.20,b:c.b+(1.-c.b)*0.20,a:1.};
    g.sheen(r,5.,lighter,c,false);
    g.outline(r,5.,white(0.13),0.7);
    g.symbol(symbol,r,12.5,white(1.));
}

impl App {
    pub fn sidebar_index(&self) -> f32 {
        if !self.state.mac() {return self.section() as f32;}
        let idx=LINKS.iter().position(|item|item.action==Action::Set(Setting::Tab(parent(self.tab)))).unwrap_or(2);
        nav_y(idx)/33.
    }

    pub(super) fn mac_header(&self, g:&Gfx, r:Rect, hits:&mut Hits) {
        let panel = rect(r.left-12.,r.top-8.,194.,r.bottom-r.top+16.);
        g.sheen(panel,16.,tone([0.05,0.05,0.065],0.51),tone([0.025,0.03,0.055],0.47),false);
        g.outline(panel,16.,white(0.07),0.8);
        let pointing = |r:&Rect|self.pointed(Kind::Settings,r);
        let lights = rect(r.left,r.top,65.,25.);
        traffic(g,r,hits,[Action::Close(Kind::Settings),Action::MacMinimise,Action::MacZoom],pointing(&lights));

        let nav_row = |y:f32|rect(r.left-5.,r.top+79.+y,180.,31.);
        if self.finding.is_empty() {
            let at=self.sidebar.map_or_else(||self.sidebar_index(),|s|s.at);
            g.fill(nav_row(at*33.),8.,white(0.17));
        }
        for (i,entry) in LINKS.iter().enumerate() {
            let row = nav_row(nav_y(i));
            let selected=self.finding.is_empty() && entry.action==Action::Set(Setting::Tab(parent(self.tab)));
            if pointing(&row) && !selected {g.fill(row,8.,white(0.075));}
            badge(g,rect(row.left+7.,row.top+5.,21.,21.),entry.symbol,entry.colour);
            let name=t(entry.label);
            let size=if g.width(name,13.,500)>136. {11.7} else {13.};
            g.text(name,rect(row.left+36.,row.top,139.,31.),size,if selected {600} else {400},Align::Left,white(0.97));
            hits.push((row,entry.action));
        }
        // Undo is independent of page history. Both keep their original keyboard actions.
        let lower=r.bottom-106.;
        g.fill(rect(r.left+2.,lower-6.,165.,0.75),0.,white(0.16));
        for (i,(symbol,name,action,enabled)) in [
            ("\u{E7A7}",t("Ångra"),Setting::Undo,!self.undo.is_empty()),
            ("\u{E72C}",t("Återställ sidan"),Setting::ResetPage,!self.changed_on_page().is_empty())
        ].into_iter().enumerate(){
            let row=rect(r.left-4.,lower+i as f32*31.,179.,29.);
            if pointing(&row)&&enabled {g.fill(row,7.,white(0.08));}
            let ink=white(if enabled {0.92} else {0.41});
            g.symbol(symbol,rect(row.left+4.,row.top,27.,29.),12.,ink);
            g.text(name,rect(row.left+36.,row.top,142.,29.),12.,500,Align::Left,ink);
            if enabled {hits.push((row,Action::Set(action)));}
        }
        // Back to the other layout, in the same place as the switch that led here.
        let row=rect(r.left-4.,r.bottom-38.,179.,38.);
        g.fill(row,10.,white(if pointing(&row) {0.13} else {0.08}));
        g.emblem(rect(row.left+10.,row.top+10.,17.,17.));
        g.text(t("Mac-stil"),rect(row.left+36.,row.top,80.,38.),13.,600,Align::Left,white(0.98));
        self.mac_switch(g,hits,Rect{right:row.right-9.,..row},true,Setting::Mac);
        let x=r.left+196.;
        let nav=rect(x,r.top-2.,66.,31.);
        g.sheen(nav,15.5,white(0.09),white(0.05),false);
        g.outline(nav,15.5,white(0.12),0.7);
        for (i,forward) in [false,true].into_iter().enumerate() {
            let enabled = if forward {!self.prefs.forward.is_empty()} else {!self.prefs.back.is_empty()};
            let b=rect(x+i as f32*33.,nav.top,33.,31.);
            if enabled {
                if pointing(&b) {g.fill(b,15.5,white(0.12));}
                hits.push((b,Action::MacHistory(forward)));
            }
            g.symbol(if forward {"\u{E76C}"} else {"\u{E76B}"},b,12.,white(if enabled {0.93} else {0.31}));
        }
        if self.finding.is_empty() {
            g.text(title(self.tab),rect(x+79.,r.top-2.,r.right-x-85.,31.),17.,600,Align::Left,white(0.98));
        }
    }

    pub(super) fn mac_switch(&self,g:&Gfx,hits:&mut Hits,area:Rect,on:bool,setting:Setting) {
        let track=rect(area.right-36.,(area.bottom+area.top)*0.5-10.5,36.,21.);
        let hover=self.pointed(Kind::Settings,&area);
        let p=self.selected_from(setting).map_or(1.,|s|s.1);
        let t=if on {p} else {1.-p};
        g.fill(track,10.5,white(if hover {0.36} else {0.24}));
        g.fill(track,10.5,tone(BLUE,t));
        let knob=rect(track.left+2.+15.*t,track.top+2.,17.,17.);
        g.fill(Rect {top:knob.top+1.,bottom:knob.bottom+1.,..knob},8.5,tone([0.;3],0.20));
        g.fill(knob,8.5,white(1.));
        hits.push((area,Action::Set(setting)));
    }

    pub(super) fn mac_segments(&self,g:&Gfx,hits:&mut Hits,controls:&[(Rect,&str,Setting)],chosen:Setting,size:f32) {
        let Some((first,..)) = controls.first() else {return;};
        let last=controls.last().unwrap().0;
        let y=(first.top+first.bottom)*0.5;
        let rail=rect(first.left,y-14.,last.right-first.left,28.);
        g.fill(rail,14.,tone([0.05,0.055,0.065],0.47));
        g.outline(rail,14.,white(0.09),0.75);
        let thumb=|r:Rect|rect(r.left+2.,y-12.,r.right-r.left-4.,24.);
        let mut b=thumb(controls.iter().find(|c|c.2==chosen).unwrap_or(&controls[0]).0);
        if let Some((from,p))=self.selected_from(chosen) && let Some(prev)=controls.iter().find(|c|c.2==from) {
            let a=thumb(prev.0);
            b.left=a.left+(b.left-a.left)*p;
            b.right=a.right+(b.right-a.right)*p;
        }
        g.sheen(b,12.,white(0.26),white(0.19),false);
        g.outline(b,12.,white(0.19),0.7);
        for &(r,label,setting) in controls {
            let chosen=setting==chosen;
            if !chosen && self.pointed(Kind::Settings,&r) {g.fill(thumb(r),12.,white(0.08));}
            let size=size.min(12.5);
            g.text(label,r,size,if chosen {600} else {400},Align::Center,white(if chosen {1.} else {0.86}));
            hits.push((r,Action::Set(setting)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_keeps_subpages_and_branches_after_back() {
        let mut nav = Navigation::default();
        let colours = Setting::Tab(page::COLOUR);
        let pictures = Setting::Gallery(1);
        let themes = Setting::OwnReady(1);
        nav.visit(colours, pictures);
        nav.visit(pictures, pictures);
        assert_eq!(nav.go(pictures, false), Some(colours));
        assert_eq!(nav.go(colours, false), None);
        assert_eq!(nav.go(colours, true), Some(pictures));
        assert_eq!(nav.go(pictures, false), Some(colours));
        nav.visit(colours, themes);
        assert_eq!(nav.go(themes, true), None);
        assert_eq!(nav.go(themes, false), Some(colours));
    }

    #[test]
    fn menu_and_shortcuts_survive_relaunch_and_layout_changes() {
        let mut s = State::new();
        s.switch_mac();
        for flags in 0..=63 {
            s.mac_status = flags;
            s.mac_tools = flags & 15;
            let mut restored = State::parse(&s.to_text());
            restored.switch_mac();
            restored.switch_mac();
            assert_eq!(restored.mac_status, flags);
            assert_eq!(restored.mac_tools, flags & 15);
        }
    }
}
