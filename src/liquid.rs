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
            for x in 0..width {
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
        let w = image.width as usize;
        let x = (x*self.scale.0-0.5).clamp(0.,image.width as f32-1.);
        let y = (y*self.scale.1-0.5).clamp(0.,image.height as f32-1.);
        let (u,v) = (x.fract(),y.fract());
        let index = y as usize*w+x as usize;
        let dx = usize::from((x as usize)+1<w);
        let dy = if (y as u32)+1<image.height {w} else {0};
        let at = |i:usize| image.pixels[i*4+c] as f32;
        let line = |i| at(i)*(1.-u)+at(i+dx)*u;
        line(index)*(1.-v)+line(index+dy)*v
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
            for x in 0..width {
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
    pub(super) fn ambient_light(&self, r: Rect) -> f32 {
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
        self.glow_in(r, radius, (x, y), extent * 1.36, white(0.135 * gain));
        let shape = self.round(rect(r.left + 0.8, r.top + 0.8, w - 1.6, h - 1.6), (radius - 0.8).max(0.));
        _ = (|| unsafe {
            let gradient = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: Vector2 { x, y }, gradientOriginOffset: Vector2 { x: 0., y: 0. },
                radiusX: extent * 0.79, radiusY: extent * 0.79,
            };
            let stops = self.stops(white(0.73 * gain), white(0.))?;
            let brush = self.target.CreateRadialGradientBrush(&gradient, None, &stops)?;
            self.target.DrawRoundedRectangle(&shape, &brush, 1.45, None);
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
        for scale in [1., 1.25, 1.5, 2.] {
            let (w,h) = ((160.*scale) as i32, (80.*scale) as i32);
            let render = |cursor| g.canvas(w,h,scale,|g| {
                g.control_glass(rect(10.,10.,140.,60.),24.,cursor);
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
        assert_eq!(g.bevels.borrow().len(),4,"cursor motion must reuse the same four masks");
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
