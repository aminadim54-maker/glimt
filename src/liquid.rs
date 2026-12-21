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
                // Signed distance to a rounded rectangle, and its outward normal.
                let (qx,qy) = (dx.abs()-base.0,dy.abs()-base.1);
                if qx.max(qy) < radius-self.depth-1. { continue; }
                let (cx,cy) = (qx.max(0.),qy.max(0.));
                let l = (cx*cx+cy*cy).sqrt();
                let inside = radius-l-qx.max(qy).min(0.);
                if inside<0. || inside>=self.depth { continue; }
                let (nx,ny) = if l>0. { (cx*dx.signum()/l,cy*dy.signum()/l) }
                    else if qx>qy { (dx.signum(),0.) } else { (0.,dy.signum()) };
                // A circular bevel tilts away from the screen. Snell's law
                // gives the angle inside the lens. Fade the refracted image
                // smoothly as the surface flattens out.
                let slope = 1.-inside/self.depth;
                let cos = (1.-slope*slope).sqrt();
                let sin_t = slope/1.49;
                let cos_t = (1.-sin_t*sin_t).sqrt();
                let lift = self.depth*1.95*(slope*cos_t - cos*sin_t)/(cos*cos_t+slope*sin_t);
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
