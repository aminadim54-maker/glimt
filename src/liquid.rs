//! Optical rim for a clear, rounded surface. The interior remains a layered
//! window, so the compositor can keep showing live content at its own rate.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Lens {
    size: (u32,u32),
    origin: (f32,f32),
    scale: (f32,f32),
    radius: f32,
    depth: f32,
}

/// How far inside the outline of a shape with these halves a place is, and which way is out. The corners are those of macOS, measured on
/// a card: almost a part of a circle, but they begin a little earlier, so the light on them has no place where it jumps. What is as
/// round as it can be stays a true circle.
fn form(dx: f32, dy: f32, (w, h): (f32, f32), radius: f32) -> (f32, f32, f32) {
    let half = w.min(h);
    let round = smooth(0.6, 0.98, radius / half);
    let (power, reach) = corner(radius, half, round);
    let (ax, ay) = (dx.abs() - w + reach, dy.abs() - h + reach);
    if ax > 0. && ay > 0. {
        let length = (ax.powf(power) + ay.powf(power)).powf(1. / power);
        let (gx, gy) = ((ax / length).powf(power - 1.), (ay / length).powf(power - 1.));
        let steep = gx.hypot(gy);
        ((reach - length) / steep, gx * dx.signum() / steep, gy * dy.signum() / steep)
    } else if ax > ay { (reach - ax, dx.signum(), 0.) } else { (reach - ay, 0., dy.signum()) }
}

/// How square a corner is, 2 for a circle, and how far from the corner it begins.
fn corner(radius: f32, half: f32, round: f32) -> (f32, f32) {
    (2.2 - 0.2 * round, (radius * (1.1 - 0.1 * round)).min(half))
}

/// The outline of the same shape.
fn outline_of(r: Rect, radius: f32) -> Vec<(f32, f32)> {
    let (w, h) = ((r.right - r.left) * 0.5, (r.bottom - r.top) * 0.5);
    let (x, y, half) = (r.left + w, r.top + h, w.min(h).max(0.01));
    let round = smooth(0.6, 0.98, radius / half);
    let (power, reach) = corner(radius, half, round);
    const STEPS: usize = 16;
    [(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)].into_iter().enumerate().flat_map(|(i, (sx, sy))| (0..=STEPS).map(move |n| {
        let n = if i % 2 == 0 { n } else { STEPS - n };
        let (sin, cos) = (n as f32 / STEPS as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
        (x + sx * (w - reach + reach * cos.max(0.).powf(2. / power)), y + sy * (h - reach + reach * sin.max(0.).powf(2. / power)))
    })).collect()
}

/// What makes one piece of glass look different from another.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Finish {
    /// See `Curve`.
    pub power: f32,
    pub magnify: f32,
    /// The veil over all of it, at the top and at the bottom.
    pub top: Color,
    pub bottom: Color,
    /// How much of the side of the glass is seen, and how strong the light on its rim is.
    pub edge: f32,
    pub line: f32,
    /// How wide that light is.
    pub thick: f32,
    /// How much more blue light is bent than red. Without any blur it shows as coloured edges, so the clearest glass has little of it.
    pub fringe: f32,
}

/// A piece of glass for `lens.rs` to draw, in pixels of the screen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Order {
    /// Left, top, width and height, as it is shown.
    pub place: [f32; 4],
    /// The radius of the corners, `power`, `magnify` and the pixels to one unit, for the piece in its own size.
    pub shape: [f32; 4],
    /// `edge`, `line`, `thick` and `fringe`.
    pub light: [f32; 4],
    pub top: [f32; 4],
    pub bottom: [f32; 4],
    /// How large it is shown, less than 1 while it is pressed.
    pub shown: f32,
}

/// What a piece of glass looks at.
struct View<'a> {
    soft: &'a Picture,
    /// The same before it was blurred, for the rim.
    crisp: Option<&'a Picture>,
    /// Where the glass begins on it in pixels of the screen, and how many of its pixels there are to one of those.
    origin: (f32, f32),
    scale: (f32, f32),
    /// All of the glass shows it. Otherwise only the rim does, and Windows shows what moves behind the middle.
    whole: bool,
}

/// The whole of a clear piece of glass, measured on a picture of a card in macOS. At the very rim nothing is moved. Just inside of it
/// the glass is at its steepest, so a wide piece of what lies behind is pressed together into a narrow band that follows the corners.
/// From there it flattens out towards a middle that makes everything a little larger.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Curve {
    size: (u32, u32),
    radius: f32,
    /// 1 for a card, less for glass that is thinner.
    power: f32,
    /// How much closer to the middle one looks, 0 for as large as it is.
    magnify: f32,
    pixels_per_dip: f32,
}

/// Where each pixel looks: how far away, and how much of it is seen sharp.
pub(super) type Bends = std::rc::Rc<Vec<[f32; 3]>>;

impl Curve {
    fn bends(self) -> Vec<[f32; 3]> {
        let (w, h) = (self.size.0 as f32 * 0.5, self.size.1 as f32 * 0.5);
        let half = w.min(h);
        let radius = self.radius.clamp(0.01, half);
        let (unit, lip) = (self.unit(), self.lip());
        let (most, fade) = ( 0.185 * unit * self.power, 0.28 * unit);
        let mut out = Vec::with_capacity(self.size.0 as usize * self.size.1 as usize);
        for y in 0..self.size.1 {
            let dy = y as f32 + 0.5 - h;
            for x in 0..self.size.0 {
                let dx = x as f32 + 0.5 - w;
                // Away from the line in the middle of the shape, which is a point in a round one.
                let (qx, qy) = (dx - dx.clamp(half - w, w - half), dy - dy.clamp(half - h, h - half));
                let far = qx.hypot(qy);
                let out_of = if far > 0.01 { (qx / far, qy / far) } else { (0., 0.) };
                let (inside, out_x, out_y) = form(dx, dy, (w, h), radius);
                let (inside, normal) = (inside.max(0.), (out_x, out_y));
                // Straight in from the edge at the rim, and towards the middle as soon as it is bent much. A small corner turns faster than
                // one looks aside, and the same thing would be seen on both sides of where it begins.
                let turn = smooth(0., lip * 2., inside);
                let (nx, ny) = (normal.0 * (1. - turn) + out_of.0 * turn, normal.1 * (1. - turn) + out_of.1 * turn);
                let deep = inside;
                let rise = smooth(0., lip, deep);
                // It must not fade faster than one looks further in, or the same thing would be seen twice. In the middle nothing is left of it.
                let steep = most * rise * (-(deep - lip).max(0.) / fade).exp() * smooth(0., half * 0.8, far);
                let grow = self.magnify * far * rise;
                out.push([-(nx * steep + out_of.0 * grow), -(ny * steep + out_of.1 * grow), 1. - smooth(lip * 0.8, lip * 3.2, deep)]);
            }
        }
        out
    }

    /// Glass does not get thicker for ever, or a tall panel would show nothing of what it covers.
    fn unit(self) -> f32 {
        (self.size.0.min(self.size.1) as f32).min(210. * self.pixels_per_dip)
    }

    /// How wide the band is where everything is pressed together.
    fn lip(self) -> f32 {
        (0.048 * self.unit()).max(2.6 * self.pixels_per_dip)
    }

    /// The finished glass, with everything on it but the light of the pointer.
    fn raster(self, bends: &[[f32; 3]], finish: Finish, view: Option<View>) -> Picture {
        let mut pixels = vec![0; bends.len() * 4];
        let wide = self.size.0 as usize;
        // A large piece is shared out, because it has to be finished before the next picture on the screen.
        let hands = if bends.len() < 40_000 { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get()).min(4) };
        let rows = (self.size.1 as usize).div_ceil(hands);
        if hands == 1 {
            self.rows(0, bends, finish, view.as_ref(), &mut pixels);
        } else {
            std::thread::scope(|all| for (i, part) in pixels.chunks_mut(rows * wide * 4).enumerate() {
                let (view, first) = (view.as_ref(), i * rows);
                all.spawn(move || self.rows(first, bends, finish, view, part));
            });
        }
        Picture { width: self.size.0, height: self.size.1, pixels }
    }

    fn rows(self, first: usize, bends: &[[f32; 3]], finish: Finish, view: Option<&View>, out: &mut [u8]) {
        let (wide, high) = (self.size.0 as usize, self.size.1 as f32);
        let halves = (self.size.0 as f32 * 0.5, high * 0.5);
        let radius = self.radius.clamp(0.01, halves.0.min(halves.1));
        let k = self.pixels_per_dip;
        // The side of the glass, seen through its front.
        let wall = (0.019 * self.unit()).max(1.7 * k);
        let fringe = finish.fringe;
        let lobe = |x: f32| (1. - x * x).max(0.).powi(2);
        for (i, out) in out.chunks_exact_mut(4).enumerate() {
            let i = i + first * wide;
            let [sx, sy, near] = bends[i];
            let (x, y) = ((i % wide) as f32 + 0.5, (i / wide) as f32 + 0.5);
            let (inside, nx, ny) = if near > 0. { form(x - halves.0, y - halves.1, halves, radius) } else { (f32::MAX, 0., 0.) };
            let cover = (inside + 0.5).clamp(0., 1.);
            if cover == 0. {
                continue;
            }
            let (mut colour, mut alpha) = ([0f32; 3], 0f32);
            if let Some(view) = view {
                alpha = if view.whole { 1. } else { 0.92 * near };
                if alpha > 0. {
                    // The side looks out again, past the rim.
                    let past = finish.edge * (wall - inside).max(0.) * 2.4;
                    for (c, colour) in colour.iter_mut().enumerate() {
                        // Blue light bends more than red.
                        let by = 1. + (1. - c as f32) * fringe;
                        let (px, py) = ((view.origin.0 + x + sx * by + nx * past * by) * view.scale.0, (view.origin.1 + y + sy * by + ny * past * by) * view.scale.1);
                        *colour = match view.crisp {
                            Some(crisp) if near > 0. => between(view.soft, px, py, c) * (1. - near) + between(crisp, px, py, c) * near,
                            _ => between(view.soft, px, py, c),
                        } * alpha / 255.;
                    }
                }
            }
            let behind = colour.map(|c| c / alpha.max(0.01));
            let mut over = |with: [f32; 3], a: f32| {
                (0..3).for_each(|c| colour[c] += (with[c] - colour[c]) * a);
                alpha += (1. - alpha) * a;
            };
            let down = y / high;
            let veil = |a: f32, b: f32| a + (b - a) * down;
            over([veil(finish.top.b, finish.bottom.b), veil(finish.top.g, finish.bottom.g), veil(finish.top.r, finish.bottom.r)], veil(finish.top.a, finish.bottom.a));
            if near > 0. {
                // The light comes from the upper left, and leaves the glass again at the other side in the colours that it has gone through.
                let facing = -0.55 * nx - 0.835 * ny;
                let (lit, away) = (facing.max(0.), (-facing).max(0.));
                let strongest = behind.iter().fold(0f32, |a, b| a.max(*b));
                let coloured = 0.85 * (1. - smooth(0.05, 0.5, lit)) * smooth(0.10, 0.38, strongest);
                let light = behind.map(|c| 1. + (0.26 + 0.74 * c / strongest.max(0.01) - 1.) * coloured);
                // The side with its inner border is only seen where the light leaves. Towards the light there is nothing but a white line.
                over(light, finish.edge * 0.18 * away * (1. - smooth(wall - 0.7 * k, wall + 0.2 * k, inside)));
                over(light, finish.edge * 0.49 * away.sqrt() * lobe((inside - wall) / (0.95 * k)));
                // A line with a firm edge rather than a glow.
                let across = (inside - 0.52 * finish.thick * k) / (0.86 * finish.thick * k);
                // On black there is little light to catch, and a strong line would look like a frame.
                let caught = 0.50 + 0.50 * smooth(0.02, 0.30, strongest);
                over(light, caught * finish.line * (0.36 + 0.50 * lit.powf(2.2) + 0.34 * away.powf(1.5)) * (1. - across.powi(4)).max(0.));
            }
            for c in 0..3 {
                out[c] = (colour[c] * cover * 255.).round().clamp(0., 255.) as u8;
            }
            out[3] = (alpha * cover * 255.).round() as u8;
        }
    }
}

/// The colour between four pixels.
fn between(image: &Picture, x: f32, y: f32, c: usize) -> f32 {
    let w = image.width as usize;
    let (x, y) = ((x-0.5).clamp(0.,image.width as f32-1.), (y-0.5).clamp(0.,image.height as f32-1.));
    let (u,v) = (x.fract(),y.fract());
    let index = y as usize*w+x as usize;
    let dx = usize::from((x as usize)+1<w);
    let dy = if (y as u32)+1<image.height {w} else {0};
    let at = |i:usize| image.pixels[i*4+c] as f32;
    let line = |i| at(i)*(1.-u)+at(i+dx)*u;
    line(index)*(1.-v)+line(index+dy)*v
}

// The glass has a curved shoulder and a flat centre. Both the transmitted
// image and reflected light use the very same surface normal.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Bevel {
    size: (u32, u32),
    radius: f32,
    pixels_per_dip: f32,
}

fn edge(dx: f32, dy: f32, base: (f32, f32), radius: f32, depth: f32) -> Option<(f32, f32, f32)> {
    let (qx, qy) = (dx.abs() - base.0, dy.abs() - base.1);
    // Along a side the larger component is enough. In a corner both
    // components contribute. Testing only the larger one would cut a square
    // hole in the light and refraction on a round button.
    if qx.max(qy) <= 0. && qx.max(qy) < radius - depth { return None; }
    let (cx, cy) = (qx.max(0.), qy.max(0.));
    let length = (cx * cx + cy * cy).sqrt();
    let inside = radius - length - qx.max(qy).min(0.);
    if inside < 0. || inside >= depth { return None; }
    let (nx, ny) = if length > 0. {
        (cx * dx.signum() / length, cy * dy.signum() / length)
    } else if qx > qy { (dx.signum(), 0.) } else { (0., dy.signum()) };
    Some((inside, nx, ny))
}

/// The columns that can belong to the edge. Beside the straight sides that is only a few at each end.
fn rows(width: u32, straight: bool, depth: f32, radius: f32) -> impl Iterator<Item = u32> {
    let part = if straight && depth <= radius { (depth.ceil() as u32 + 1).min(width.div_ceil(2)) } else { width.div_ceil(2) };
    (0..part).chain(width.saturating_sub(part).max(part)..width)
}

impl Bevel {
    fn raster(self) -> Picture {
        let (width, height) = self.size;
        let (w, h) = (width as f32 * 0.5, height as f32 * 0.5);
        let radius = self.radius.min(w.min(h));
        let base = (w - radius, h - radius);
        let depth = (radius * 0.46).clamp(4. * self.pixels_per_dip, 14. * self.pixels_per_dip).min(w.min(h));
        let mut pixels = vec![0; width as usize * height as usize * 4];
        // An area light reflected above the viewer, with softer light from below.
        // Fall off on both sides of the reflection to keep the middle transparent.
        let lobe = |x: f32| (1. - x * x).max(0.).powi(2);
        for y in 0..height {
            let dy = y as f32 + 0.5 - h;
            for x in rows(width, dy.abs() < base.1, depth, radius) {
                let dx = x as f32 + 0.5 - w;
                let Some((inside, nx, ny)) = edge(dx, dy, base, radius, depth) else { continue };
                let position = inside / depth;
                let distance = inside / self.pixels_per_dip;
                let facing = -0.32 * nx - 0.947 * ny;
                let top = facing.max(0.);
                let lower = (-facing).max(0.);
                let grazing = top.powi(3) + 0.76 * lower.powi(3);
                let shoulder = (1. - position).powi(2);
                // A narrow white glint, an inset shadow and a broader reflected band.
                let rim = lobe((distance - 0.49) / 0.88) * (0.052 + 0.275 * grazing);
                let light = shoulder * (0.009 + 0.108 * top.powi(2) + 0.124 * lower.powi(2));
                let shade = lobe((position - 0.44) / 0.54) * (0.117 + 0.034 * lower - 0.044 * top);
                let white = (rim + light).clamp(0., 1.);
                let alpha = white + shade * (1. - white);
                let v = (white * 255.).round() as u8;
                let i = (y * width + x) as usize * 4;
                pixels[i..i+4].copy_from_slice(&[v, v, v, (alpha * 255.).round() as u8]);
            }
        }
        Picture { width, height, pixels }
    }
}

impl Lens {
    // The sharp backdrop is already lightly filtered. Interpolate here to
    // avoid stair steps where an oblique line crosses a curved corner.
    fn channel(&self, image: &Picture, x:f32, y:f32, c:usize) -> f32 {
        between(image, x*self.scale.0, y*self.scale.1, c)
    }

    fn raster(&self, image:&Picture) -> Picture {
        let (width,height) = self.size;
        let (w,h) = (width as f32*0.5,height as f32*0.5);
        let radius = self.radius.min(w.min(h));
        let base = (w-radius,h-radius);
        let mut pixels = vec![0; width as usize*height as usize*4];
        for y in 0..height {
            let py = y as f32 + 0.5;
            let dy = py-h;
            for x in rows(width, dy.abs() < base.1, self.depth, radius) {
                let px = x as f32 + 0.5;
                let dx = px-w;
                let Some((inside, nx, ny)) = edge(dx, dy, base, radius, self.depth) else { continue };
                // A circular bevel tilts away from the screen. Snell's law
                // gives the angle inside the lens. Fade the refracted image
                // smoothly as the surface flattens out.
                let slope = 1.-inside/self.depth;
                let cos = (1.-slope*slope).sqrt();
                let sin_t = slope/1.49;
                let cos_t = (1.-sin_t*sin_t).sqrt();
                let lift = self.depth*2.28*(slope*cos_t - cos*sin_t)/(cos*cos_t+slope*sin_t);
                let alpha = slope*slope*(3.-2.*slope)*0.88;
                let i = (y*width+x) as usize*4;
                for c in 0..3 {
                    // Small wavelength separation only at steep, high-contrast edges.
                    let d = lift*(1.+(1.-c as f32)*0.085*slope);
                    let value = self.channel(image,self.origin.0+px-nx*d,self.origin.1+py-ny*d,c);
                    pixels[i+c] = (value*alpha).round() as u8;
                }
                pixels[i+3] = (255.*alpha).round() as u8;
            }
        }
        Picture {width,height,pixels}
    }
}

impl Gfx {
    /// A piece of clear glass with everything that lies behind it, its side and the light on its rim. Over a desktop that moves only
    /// the rim shows a copy of it, and Windows shows the rest.
    pub(super) fn piece(&self, r: Rect, radius: f32, finish: Finish, desktop: bool) {
        self.glassy.set(true);
        let mut dpi = (0., 0.);
        unsafe { self.target.GetDpi(&mut dpi.0, &mut dpi.1) };
        let (pixels, (x, y, zoom)) = (dpi.0 / 96., self.small.get());
        let k = pixels * zoom;
        let size = (((r.right-r.left)*k).round() as u32, ((r.bottom-r.top)*k).round() as u32);
        if size.0 == 0 || size.1 == 0 || size.0.saturating_mul(size.1) > 6_000_000 { return; }
        let curve = Curve { size, radius: self.round(r, radius).radiusX * k, power: finish.power, magnify: finish.magnify, pixels_per_dip: k };
        // On whole pixels, or the thin light on the rim would be smeared over two of them.
        let corner = (((x + r.left*zoom)*pixels).round(), ((y + r.top*zoom)*pixels).round());
        let on_screen = (self.origin.0*pixels + corner.0, self.origin.1*pixels + corner.1);
        let left = (corner.0/pixels - x) / zoom;
        let top = (corner.1/pixels - y) / zoom;
        let place = Rect { left, top, right: left + size.0 as f32 / k, bottom: top + size.1 as f32 / k };
        let colour = |c: Color| [c.r, c.g, c.b, c.a];
        let (cx, cy, shown) = self.pressed.get();
        // About the middle of what is pressed, in the same units as `r`.
        let moved = |at: f32, middle: f32| middle + (at - middle) * shown;
        self.orders.borrow_mut().push(Order {
            place: [on_screen.0 + (moved(left, cx) - left) * k, on_screen.1 + (moved(top, cy) - top) * k, size.0 as f32 * shown, size.1 as f32 * shown],
            shape: [curve.radius, curve.power, curve.magnify, k],
            light: [finish.edge, finish.line, finish.thick, finish.fringe],
            top: colour(finish.top), bottom: colour(finish.bottom), shown,
        });
        if self.hollow.get() {
            // It lies in a window under this one. Here there is only enough to catch the pointer.
            self.fill(r, radius, Color { r: 1., g: 1., b: 1., a: 0.006 });
            return;
        }
        let show = |bitmap: &ID2D1Bitmap| unsafe { self.target.DrawBitmap(bitmap, Some(&place), 1., D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None) };
        // The pointer moves the light, not what lies behind, so the same picture does until there is a new one.
        let fine = self.surface.get().and_then(|surface| self.fine.get(&surface));
        let mut kept = fine.map_or(&self.pieces, |fine| &fine.pieces).borrow_mut();
        let key = (curve, finish, on_screen);
        if let Some(i) = kept.iter().position(|(other, _)| *other == key) {
            let item = kept.remove(i);
            show(&item.1);
            kept.push(item);
            return;
        }
        let step = 1. / crate::glass::FINE as f32;
        let view = match (fine, self.backdrop.as_ref().and_then(|b| b.sharp.as_ref())) {
            (Some(fine), _) => Some(View { soft: &fine.picture, crisp: fine.crisp.as_ref(), origin: (on_screen.0 - fine.covers[0], on_screen.1 - fine.covers[1]), scale: (step, step), whole: true }),
            (None, Some(sharp)) if desktop => Some(View { soft: sharp, crisp: None, origin: on_screen, scale: (sharp.width as f32 / (self.screen.0*pixels), sharp.height as f32 / (self.screen.1*pixels)), whole: false }),
            _ => None,
        };
        let Ok(bitmap) = self.bitmap(&curve.raster(&self.bends_of(curve), finish, view)) else { return };
        show(&bitmap);
        let mut used = size.0 * size.1;
        let keep = kept.iter().rev().take(23).take_while(|((curve, ..), _)| {
            used += curve.size.0 * curve.size.1;
            used < 2_500_000
        }).count();
        let drop = kept.len() - keep;
        kept.drain(..drop);
        kept.push((key, bitmap));
    }

    /// The form of the glass does not depend on what lies behind it, so it is only worked out once.
    fn bends_of(&self, curve: Curve) -> Bends {
        let mut known = self.curves.borrow_mut();
        if let Some(i) = known.iter().position(|(key, _)| *key == curve) {
            let item = known.remove(i);
            let bends = item.1.clone();
            known.push(item);
            return bends;
        }
        let bends = Bends::new(curve.bends());
        known.push((curve, bends.clone()));
        while known.len() > 24 || known.len() > 1 && known.iter().map(|(_, bends)| bends.len()).sum::<usize>() > 1_600_000 {
            known.remove(0);
        }
        bends
    }

    /// The light of the live windows behind a part of a surface.
    fn light_behind(&self, r: Rect) -> Option<f32> {
        let fine = self.fine.get(&self.surface.get()?)?;
        let mut dpi = (0., 0.);
        unsafe { self.target.GetDpi(&mut dpi.0, &mut dpi.1) };
        let (pixels, (x, y, zoom), step) = (dpi.0 / 96., self.small.get(), crate::glass::FINE as f32);
        let picture = &fine.picture;
        let mut total = 0.;
        for v in [0.2, 0.5, 0.8] {
            for i in 0..12 {
                let u = (i as f32 + 0.5) / 12.;
                let px = ((self.origin.0 + x + (r.left + (r.right-r.left)*u)*zoom)*pixels - fine.covers[0]) / step;
                let py = ((self.origin.1 + y + (r.top + (r.bottom-r.top)*v)*zoom)*pixels - fine.covers[1]) / step;
                let at = ((py.max(0.) as u32).min(picture.height-1)*picture.width + (px.max(0.) as u32).min(picture.width-1)) as usize*4;
                let p = &picture.pixels[at..at+3];
                total += 0.072*p[0] as f32 + 0.715*p[1] as f32 + 0.213*p[2] as f32;
            }
        }
        Some(total / (36. * 255.))
    }

    // Independent of the backdrop and position. Equal-sized buttons share a
    // single premultiplied surface, even as the desktop moves underneath them.
    pub(super) fn edge_light(&self, r: Rect, radius: f32, strength: f32) {
        let (mut dpi, mut other) = (0., 0.);
        unsafe { self.target.GetDpi(&mut dpi, &mut other) };
        let k = dpi / 96. * self.small.get().2;
        let size = (((r.right - r.left) * k).round() as u32, ((r.bottom - r.top) * k).round() as u32);
        if k <= 0. || size.0 == 0 || size.1 == 0 || size.0.saturating_mul(size.1) > 1_000_000 { return; }
        let shape = Bevel { size, radius: self.round(r, radius).radiusX * k, pixels_per_dip: k };
        let mut cache = self.bevels.borrow_mut();
        let texture = if let Some(i) = cache.iter().position(|(key, _)| *key == shape) {
            cache.remove(i).1
        } else {
            let Ok(bitmap) = self.bitmap(&shape.raster()) else { return };
            let mut used = size.0 * size.1;
            let mut keep = 0;
            for (key, _) in cache.iter().rev() {
                used += key.size.0 * key.size.1;
                if used > 1_500_000 || keep >= 23 { break; }
                keep += 1;
            }
            let drop = cache.len() - keep;
            cache.drain(..drop);
            bitmap
        };
        self.picture(&texture, r, radius, strength);
        cache.push((shape, texture));
    }

    /// Dark desktops need a little reflected light inside the lens. Estimate
    /// that from the existing blurred wallpaper, without reading any windows.
    pub fn ambient_light(&self, r: Rect) -> f32 {
        if let Some(light) = self.light_behind(r) { return light; }
        if self.windows.get() && self.over[0].is_some() { return 0.46; }
        let Some(backdrop) = &self.backdrop else { return 0.57 };
        let picture = &backdrop.soft;
        if picture.width == 0 || picture.height == 0 { return 0.57; }
        let (x, y, zoom) = self.small.get();
        let mut total = 0.;
        for v in [0.2, 0.5, 0.8] {
            for u in [0.2, 0.5, 0.8] {
                let px = self.origin.0 + x + (r.left + (r.right - r.left) * u) * zoom;
                let py = self.origin.1 + y + (r.top + (r.bottom - r.top) * v) * zoom;
                let ix = ((px / self.screen.0 * picture.width as f32) as u32).min(picture.width - 1);
                let iy = ((py / self.screen.1 * picture.height as f32) as u32).min(picture.height - 1);
                let i = (iy * picture.width + ix) as usize * 4;
                let p = &picture.pixels[i..i+3];
                total += 0.072 * p[0] as f32 + 0.715 * p[1] as f32 + 0.213 * p[2] as f32;
            }
        }
        total / (9. * 255.)
    }

    pub(super) fn rim(&self,r:Rect,radius:f32,depth:f32,desktop:bool) {
        self.glassy.set(true);
        if self.windows.get() && let Some(bitmap) = &self.over[1] {
            self.refract(bitmap,self.behind(bitmap),r,radius,depth,0.65);
            return;
        }
        if !desktop {return;}
        let Some(image) = self.backdrop.as_ref().and_then(|b|b.sharp.as_ref()) else {return};
        let mut dpi = (0.,0.);
        unsafe { self.target.GetDpi(&mut dpi.0,&mut dpi.1) };
        let (x,y,zoom) = self.small.get();
        let k = dpi.0/96.*zoom;
        let size = (((r.right-r.left)*k).round() as u32,((r.bottom-r.top)*k).round() as u32);
        if size.0==0 || size.1==0 || size.0.saturating_mul(size.1)>1_000_000 { return; }
        let lens = Lens {
            size, radius:radius*k, depth:depth*k,
            origin:((self.origin.0+x+r.left*zoom)*dpi.0/96.,(self.origin.1+y+r.top*zoom)*dpi.1/96.),
            scale:(image.width as f32/(self.screen.0*dpi.0/96.),image.height as f32/(self.screen.1*dpi.1/96.)),
        };
        // Only the wallpaper rim is cached. Never retain captures of other apps.
        let mut cache = self.rims.borrow_mut();
        if let Some(i) = cache.iter().position(|(key,_)| *key==lens) {
            let item = cache.remove(i);
            self.picture(&item.1,r,radius,1.);
            cache.push(item);
        } else if let Ok(bitmap) = self.bitmap(&lens.raster(image)) {
            self.picture(&bitmap,r,radius,1.);
            let mut used = size.0*size.1;
            let mut count = 0;
            for (key,_) in cache.iter().rev() {
                used += key.size.0*key.size.1;
                if used>2_000_000 || count>=31 {break;}
                count+=1;
            }
            let drop = cache.len()-count;
            cache.drain(..drop);
            cache.push((lens,bitmap));
        }
    }

    // A broad light moves over the face. The narrow reflection follows the
    // perimeter of the rounded rectangle, so it travels smoothly around corners.
    pub(super) fn moving_light(&self, r: Rect, radius: f32, pointer: Option<(f32, f32)>, ambient: f32) {
        let Some((x,y)) = pointer else { return };
        let w = r.right - r.left;
        let h = r.bottom - r.top;
        let distance = (x - x.clamp(r.left, r.right)).hypot(y - y.clamp(r.top, r.bottom));
        if distance >= 22. || w < 2. || h < 2. { return; }
        let gain = (1. - distance/22.).powi(2) * (0.78 + 0.22 * ambient);
        let extent = w.min(h).clamp(26., 84.);
        let mac = self.light_shadow.get();
        if !mac { self.glow_in(r, radius, (x, y), extent * 1.36, white(0.135 * gain)); }
        let line = rect(r.left + 0.8, r.top + 0.8, w - 1.6, h - 1.6);
        let shape = self.round(line, (radius - 0.8).max(0.));
        _ = (|| unsafe {
            let gradient = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: Vector2 { x, y }, gradientOriginOffset: Vector2 { x: 0., y: 0. },
                radiusX: extent * 0.79, radiusY: extent * 0.79,
            };
            let stops = self.stops(white(0.73 * gain), white(0.))?;
            let brush = self.target.CreateRadialGradientBrush(&gradient, None, &stops)?;
            if mac {
                let soft = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { radiusX: extent * 1.36, radiusY: extent * 1.36, ..gradient };
                let glow = self.target.CreateRadialGradientBrush(&soft, None, &self.stops(white(0.10 * gain), white(0.))?)?;
                self.target.FillGeometry(&self.path(&outline_of(r, self.round(r, radius).radiusX))?, &glow, None);
                self.target.DrawGeometry(&self.path(&outline_of(line, shape.radiusX))?, &brush, 1.2, None);
            } else {
                self.target.DrawRoundedRectangle(&shape, &brush, 1.45, None);
            }
            Ok::<(), windows::core::Error>(())
        })();
    }

    // One thin reflection, brightest where the rim catches the light.
    pub(crate) fn glint(&self, r:Rect, radius:f32, light:f32) {
        let w = r.right-r.left;
        let h = r.bottom-r.top;
        let line = rect(r.left+0.45,r.top+0.45,w-0.9,h-0.9);
        let border = self.round(line,(radius-0.45).max(0.));
        _ = (|| unsafe {
            let gradient = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint:Vector2{x:r.left,y:r.top}, endPoint:Vector2{x:r.right,y:r.bottom}
            };
            let stops = [(0.,1.),(0.28,0.5),(0.64,0.2),(1.,0.78)]
                .map(|(position,a)| D2D1_GRADIENT_STOP{position,color:white(a*light)});
            let colors = self.target.CreateGradientStopCollection(&stops,D2D1_GAMMA_2_2,D2D1_EXTEND_MODE_CLAMP)?;
            let brush = self.target.CreateLinearGradientBrush(&gradient,None,&colors)?;
            self.target.DrawRoundedRectangle(&border,&brush,0.85,None);
            Ok::<(),windows::core::Error>(())
        })();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reflections_follow_the_pointer_and_leave_the_middle_clear() {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
        _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let g = Gfx::new().unwrap();
        g.light_shadow.set(true);
        for scale in [1., 1.25, 1.5, 2.] {
            let (w,h) = ((160.*scale) as i32, (80.*scale) as i32);
            let render = |cursor| g.canvas(w,h,scale,|g| {
                g.control_glass(rect(10.,10.,140.,60.),24.,cursor,false);
            }, |_,pixels| {
                let at = |x: f32, y: f32| {
                    let i = (((y*scale) as i32*w + (x*scale) as i32)*4) as usize;
                    (pixels[i],pixels[i+3])
                };
                Ok([at(11.,40.),at(148.,40.),at(80.,40.),at(0.,0.)])
            }).unwrap();
            let base = render(None);
            let left = render(Some((14.,40.)));
            let right = render(Some((146.,40.)));
            assert!(left[0].0 > right[0].0 + 10);
            assert!(right[1].0 > left[1].0 + 10);
            assert!((20..95).contains(&base[2].1));
            assert_eq!(base[3],(0,0));
            assert_eq!(left[3],(0,0));
        }
        assert_eq!(g.pieces.borrow().len(),4,"cursor motion must reuse the same four pieces");
    }

    #[test]
    fn corners_turn_gently_and_circles_stay_round() {
        for (w, h, radius) in [(138., 97., 38.), (124., 27., 22.), (27., 27., 27.), (60., 27., 27.), (400., 22., 13.)] {
            let points = outline_of(rect(0., 0., 2. * w, 2. * h), radius);
            for (x, y) in &points {
                let (inside, nx, ny) = form(x - w, y - h, (w, h), radius);
                assert!(inside.abs() < 0.35, "{w} {h}: {x} {y} is {inside} inside of its own outline");
                assert!((nx.hypot(ny) - 1.).abs() < 0.01);
            }
            if radius >= h {
                assert!(points.iter().all(|(x, y)| ((x - w).abs().max(w - h) - (w - h)).hypot(y - h) - radius < 0.02));
            }
        }
    }

    #[test]
    fn the_light_comes_from_the_upper_left_and_takes_colour_with_it() {
        let blue = Picture { width: 200, height: 160, pixels: [230, 110, 20, 255].repeat(200 * 160) };
        let curve = Curve { size: (160, 110), radius: 24., power: 1., magnify: 0.26, pixels_per_dip: 1. };
        let clear = Color::default();
        let finish = Finish { power: 1., magnify: 0.26, top: clear, bottom: clear, edge: 1., line: 0.95, thick: 1., fringe: 0.075 };
        let glass = curve.raster(&curve.bends(), finish, Some(View { soft: &blue, crisp: None, origin: (20., 20.), scale: (1., 1.), whole: true }));
        let at = |x: usize, y: usize| { let p = &glass.pixels[(y * 160 + x) * 4..][..4]; [p[0] as i32, p[1] as i32, p[2] as i32, p[3] as i32] };
        let (top, bottom, middle) = (at(60, 0), at(100, 109), at(80, 55));
        assert!(top[2] > bottom[2] + 40, "white above and coloured below: {top:?} {bottom:?}");
        assert!(bottom[0] > bottom[2] + 40, "{bottom:?}");
        assert!((middle[0] - 230).abs() < 3 && (middle[2] - 20).abs() < 3 && middle[3] == 255, "{middle:?}");
        assert_eq!((at(0, 0), at(159, 109)), ([0; 4], [0; 4]));
    }

    #[test]
    fn a_card_presses_its_surroundings_together_along_the_rim() {
        for (size, radius, power, magnify) in [((276, 194), 38., 1., 0.26), ((55, 55), 27.5, 1., 0.26), ((248, 55), 22., 1., 0.26), ((500, 44), 13., 0.90, 0.10)] {
            let curve = Curve { size, radius, power, magnify, pixels_per_dip: 1. };
            let bends = curve.bends();
            let at = |x: u32, y: u32| bends[(y * size.0 + x) as usize];
            let (middle, unit) = (size.0 / 2, size.1 as f32);
            assert!(at(middle, 0)[1].abs() < 0.12 * unit, "the rim goes on into what lies beside it: {:?}", at(middle, 0));
            let steepest = (0..size.1 / 2).map(|y| at(middle, y)[1]).fold(0., f32::max);
            assert!(steepest > 0.2 * unit, "{steepest}");
            assert!(at(middle, size.1 / 2).iter().take(2).all(|n| n.abs() < 2.), "nothing moves in the middle");
            let looks: Vec<f32> = (0..size.1 / 2).map(|y| y as f32 + at(middle, y)[1]).collect();
            assert!(looks.windows(2).all(|p| p[1] > p[0] - 0.05), "nothing is seen twice: {looks:?}");
            // Nowhere a fold: two pixels beside each other away from the rim look at about the same place.
            for y in size.1 / 4..size.1 * 3 / 4 {
                for x in size.0 / 4..size.0 * 3 / 4 {
                    let (a, b) = (at(x, y), at(x + 1, y));
                    assert!((a[0] - b[0]).abs() < 2.5 && (a[1] - b[1]).abs() < 2.5, "{size:?} {x} {y}: {a:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn curved_shoulders_continue_around_the_diagonal() {
        for scale in [1., 1.25, 1.5, 2.] {
            let radius = 28. * scale;
            let depth = 11. * scale;
            for step in 0..=360 {
                let angle = (step as f32).to_radians();
                let (ny,nx) = angle.sin_cos();
                let d = radius - depth * 0.58;
                let (inset,x,y) = edge(nx*d,ny*d,(0.,0.),radius,depth).expect("a gap along the round rim");
                assert!((inset - depth*0.58).abs() < 0.001);
                assert!((x-nx).abs() < 0.001 && (y-ny).abs() < 0.001);
            }
            assert!(edge(0.,0.,(0.,0.),radius,depth).is_none());
        }
    }

    #[test]
    fn rim_refracts_normal_to_each_edge_and_leaves_middle_clear() {
        let mut image = Picture {width:160,height:80,pixels:vec![255;160*80*4]};
        for (i,p) in image.pixels.chunks_exact_mut(4).enumerate() {
            p[0] = (i%160) as u8;
            p[1] = (i/160) as u8;
        }
        let lens = Lens {size:(120,60),origin:(20.,10.),scale:(1.,1.),radius:16.,depth:9.};
        let rim = lens.raster(&image);
        let at = |x:usize,y:usize,c:usize| rim.pixels[(120*y+x)*4+c] as f32;
        let read = |x,y,c| at(x,y,c)*255./at(x,y,3);
        assert!(read(1,30,0)>25. && read(118,30,0)<135.);
        assert!(read(60,1,1)>15. && read(60,58,1)<65.);
        assert_eq!(at(60,30,3),0.);
        assert_eq!(at(0,0,3),0.);
    }
}
