use super::overlays::P;
use super::shapes::hex;
use super::text::{Align, Face, TextRenderer};
use super::Scene;
use crate::game::Snapshot;
use crate::overlays::catalog::OverlayConfig;
use tiny_skia::{
    FillRule, FilterQuality, GradientStop, LinearGradient, Mask, Paint, Path, PathBuilder, Pixmap, PixmapPaint,
    Point, SpreadMode, Transform,
};

pub struct Live {
    pub opts: std::collections::BTreeMap<String, String>,
    pub snap: Snapshot,
    pub pp: f64,
    pub pp_fc: f64,
    pub grade: &'static str,
    pub progress: f32,
}

impl Live {
    pub fn on(&self, key: &str) -> bool {
        self.opts.get(key).map(|v| v != "off").unwrap_or(true)
    }

    pub fn get(&self, key: &str) -> &str {
        self.opts.get(key).map(|v| v.as_str()).unwrap_or("")
    }

    pub fn accent(&self, key: &str, default: [u8; 4]) -> [u8; 4] {
        match self.get(key) {
            "" | "default" => default,
            "white" => [255, 255, 255, 255],
            other => crate::overlays::catalog::colour(other),
        }
    }

    pub fn num(&self, key: &str, default: f32) -> f32 {
        self.get(key).parse().unwrap_or(default)
    }
}

pub fn rgba(c: [u8; 4], a: f32) -> [u8; 4] {
    [c[0], c[1], c[2], (c[3] as f32 * a).round().clamp(0.0, 255.0) as u8]
}

pub fn ease_out_expo(x: f64) -> f64 {
    if x >= 1.0 {
        1.0
    } else {
        (1.0 - 2f64.powf(-10.0 * x)) * 1024.0 / 1023.0
    }
}

pub fn ease_in_out(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

pub fn grade_label(g: &str) -> String {
    g.replace('X', "SS").replace('H', "")
}

fn round_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let mut pb = PathBuilder::new();
    if r <= 0.0 {
        pb.push_rect(tiny_skia::Rect::from_xywh(x, y, w.max(0.01), h.max(0.01))?);
        return pb.finish();
    }
    let c = r * 0.5523;
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + c, y, x + w, y + r - c, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + c, x + w - r + c, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - c, y + h, x, y + h - r + c, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - c, x + r - c, y, x + r, y);
    pb.close();
    pb.finish()
}

pub fn box_blur(img: &mut Pixmap, radius: usize) {
    if radius == 0 {
        return;
    }
    let (w, h) = (img.width() as usize, img.height() as usize);
    let data = img.data_mut();
    let mut tmp = vec![0u8; data.len()];
    for _ in 0..3 {
        for y in 0..h {
            let row = y * w * 4;
            for c in 0..4 {
                let mut acc: u32 = 0;
                let win = 2 * radius + 1;
                for x in 0..radius.min(w) {
                    acc += data[row + x * 4 + c] as u32;
                }
                for x in 0..w {
                    if x + radius < w {
                        acc += data[row + (x + radius) * 4 + c] as u32;
                    }
                    if x > radius {
                        acc -= data[row + (x - radius - 1) * 4 + c] as u32;
                    }
                    tmp[row + x * 4 + c] = (acc / win as u32) as u8;
                }
            }
        }
        for x in 0..w {
            for c in 0..4 {
                let mut acc: u32 = 0;
                let win = 2 * radius + 1;
                for y in 0..radius.min(h) {
                    acc += tmp[(y * w + x) * 4 + c] as u32;
                }
                for y in 0..h {
                    if y + radius < h {
                        acc += tmp[((y + radius) * w + x) * 4 + c] as u32;
                    }
                    if y > radius {
                        acc -= tmp[((y - radius - 1) * w + x) * 4 + c] as u32;
                    }
                    data[(y * w + x) * 4 + c] = (acc / win as u32) as u8;
                }
            }
        }
    }
}

impl P<'_> {
    fn blurred(&mut self, x: f32, y: f32, w: f32, h: f32, blur: f32, strength: f32, draw: impl FnOnce(&mut P)) {
        let pad = blur * 1.5 + 2.0;
        let (bx, by) = ((self.px(x - pad)).floor(), (self.py(y - pad)).floor());
        let (pw, ph) = (((w + pad * 2.0) * self.k).ceil() as u32 + 2, ((h + pad * 2.0) * self.k).ceil() as u32 + 2);
        let Some(mut tmp) = Pixmap::new(pw.max(1), ph.max(1)) else {
            return;
        };
        {
            let mut q = P {
                f: &mut tmp,
                k: self.k,
                ox: self.ox - bx,
                oy: self.oy - by,
                alpha: 1.0,
            };
            draw(&mut q);
        }
        let r = ((blur * self.k) / 2.0).round().max(1.0) as usize;
        box_blur(&mut tmp, r.min(40));
        let paint = PixmapPaint {
            opacity: (self.alpha * strength).clamp(0.0, 1.0),
            quality: FilterQuality::Nearest,
            ..Default::default()
        };
        self.f.draw_pixmap(bx as i32, by as i32, tmp.as_ref(), &paint, Transform::identity(), None);
    }

    fn px(&self, x: f32) -> f32 {
        self.ox + x * self.k
    }

    fn py(&self, y: f32) -> f32 {
        self.oy + y * self.k
    }

    pub fn measure(&self, tx: &TextRenderer, face: Face, s: &str, size: f32) -> f32 {
        tx.measure_face(s, size * self.k, false, face) / self.k
    }

    pub fn ft(&mut self, tx: &TextRenderer, face: Face, s: &str, x: f32, y: f32, size: f32, c: [u8; 4], align: Align) {
        let col = rgba(c, self.alpha);
        if col[3] == 0 {
            return;
        }
        let (px, py) = (self.px(x), self.py(y));
        tx.draw_face(self.f, s, px, py, size * self.k, col, align, false, face);
    }

    pub fn ft_mid(&mut self, tx: &TextRenderer, face: Face, s: &str, x: f32, cy: f32, size: f32, c: [u8; 4], align: Align) {
        self.ft(tx, face, s, x, cy - size * 0.5, size, c, align);
    }

    pub fn ft_glow(
        &mut self,
        tx: &TextRenderer,
        face: Face,
        s: &str,
        x: f32,
        y: f32,
        size: f32,
        c: [u8; 4],
        align: Align,
        glow: [u8; 4],
        radius: f32,
        dy: f32,
    ) {
        if radius > 0.0 && glow[3] > 0 {
            let w = self.measure(tx, face, s, size);
            let left = match align {
                Align::Left => x,
                Align::Center => x - w / 2.0,
                Align::Right => x - w,
            };
            let text = s.to_string();
            self.blurred(left, y + dy, w, size * 1.2, radius, 1.0, |q| {
                q.ft(tx, face, &text, x, y + dy, size, glow, align);
            });
        }
        self.ft(tx, face, s, x, y, size, c, align);
    }

    pub fn fill_path_color(&mut self, path: &Path, c: [u8; 4]) {
        let col = rgba(c, self.alpha);
        if col[3] == 0 {
            return;
        }
        let mut paint = Paint::default();
        paint.anti_alias = true;
        paint.set_color_rgba8(col[0], col[1], col[2], col[3]);
        self.f.fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
    }

    pub fn rrect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: [u8; 4]) {
        if let Some(path) = round_rect(self.px(x), self.py(y), w * self.k, h * self.k, r * self.k) {
            self.fill_path_color(&path, c);
        }
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, c: [u8; 4]) {
        if let Some(path) = PathBuilder::from_circle(self.px(cx), self.py(cy), (r * self.k).max(0.1)) {
            self.fill_path_color(&path, c);
        }
    }

    pub fn grad(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, stops: &[(f32, [u8; 4])], angle_deg: f32) {
        let Some(path) = round_rect(self.px(x), self.py(y), w * self.k, h * self.k, r * self.k) else {
            return;
        };
        let (cx, cy) = (self.px(x + w / 2.0), self.py(y + h / 2.0));
        let a = (angle_deg - 90.0).to_radians();
        let (dx, dy) = (a.cos(), a.sin());
        let half = ((w * dx).abs() + (h * dy).abs()) * self.k / 2.0;
        let p0 = Point::from_xy(cx - dx * half, cy - dy * half);
        let p1 = Point::from_xy(cx + dx * half, cy + dy * half);
        let gs: Vec<GradientStop> = stops
            .iter()
            .map(|(pos, c)| {
                let col = rgba(*c, self.alpha);
                GradientStop::new(*pos, tiny_skia::Color::from_rgba8(col[0], col[1], col[2], col[3]))
            })
            .collect();
        let Some(shader) = LinearGradient::new(p0, p1, gs, SpreadMode::Pad, Transform::identity()) else {
            return;
        };
        let mut paint = Paint::default();
        paint.anti_alias = true;
        paint.shader = shader;
        self.f.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }

    pub fn shadow(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, blur: f32, c: [u8; 4]) {
        self.blurred(x, y, w, h, blur, 1.0, |q| q.rrect(x, y, w, h, r, c));
    }

    pub fn cover(&mut self, img: &Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, zoom: f32) {
        let (pw, ph) = (w * self.k, h * self.k);
        let s = (pw / img.width() as f32).max(ph / img.height() as f32) * zoom;
        let (iw, ih) = (img.width() as f32 * s, img.height() as f32 * s);
        let (ix, iy) = (self.px(x) + (pw - iw) / 2.0, self.py(y) + (ph - ih) / 2.0);
        let mask = round_rect(self.px(x), self.py(y), pw, ph, r * self.k).and_then(|path| {
            let mut m = Mask::new(self.f.width(), self.f.height())?;
            m.fill_path(&path, FillRule::Winding, true, Transform::identity());
            Some(m)
        });
        let paint = PixmapPaint {
            opacity: self.alpha,
            quality: FilterQuality::Bilinear,
            ..Default::default()
        };
        self.f.draw_pixmap(0, 0, img.as_ref(), &paint, Transform::from_row(s, 0.0, 0.0, s, ix, iy), mask.as_ref());
    }

    pub fn icon(&mut self, img: &Pixmap, x: f32, y: f32, w: f32, h: f32) {
        let s = (w * self.k / img.width() as f32).min(h * self.k / img.height() as f32);
        let paint = PixmapPaint {
            opacity: self.alpha,
            quality: FilterQuality::Bilinear,
            ..Default::default()
        };
        let (iw, ih) = (img.width() as f32 * s, img.height() as f32 * s);
        let (ix, iy) = (self.px(x) + (w * self.k - iw) / 2.0, self.py(y) + (h * self.k - ih) / 2.0);
        self.f.draw_pixmap(0, 0, img.as_ref(), &paint, Transform::from_row(s, 0.0, 0.0, s, ix, iy), None);
    }

    pub fn clip(&mut self, x: f32, y: f32, w: f32, h: f32, draw: impl FnOnce(&mut P)) {
        let (pw, ph) = ((w * self.k).ceil().max(1.0) as u32, (h * self.k).ceil().max(1.0) as u32);
        let Some(mut tmp) = Pixmap::new(pw, ph) else {
            return;
        };
        let (bx, by) = (self.px(x).round(), self.py(y).round());
        {
            let mut q = P {
                f: &mut tmp,
                k: self.k,
                ox: self.ox - bx,
                oy: self.oy - by,
                alpha: self.alpha,
            };
            draw(&mut q);
        }
        self.f.draw_pixmap(bx as i32, by as i32, tmp.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }

    pub fn odometer(
        &mut self,
        tx: &TextRenderer,
        face: Face,
        old: &str,
        new: &str,
        p: f32,
        x: f32,
        y: f32,
        size: f32,
        c: [u8; 4],
        align: Align,
    ) {
        if p >= 1.0 || old == new {
            self.ft(tx, face, new, x, y, size, c, align);
            return;
        }
        let k = self.k;
        let line = size * 1.25;
        let width = self.measure(tx, face, new, size).max(self.measure(tx, face, old, size)) + size;
        let (bw, bh) = ((width * k).ceil() as u32 + 4, (line * k).ceil() as u32 + 4);
        let Some(mut tmp) = Pixmap::new(bw, bh) else {
            self.ft(tx, face, new, x, y, size, c, align);
            return;
        };
        let e = ease_in_out(p);
        let col = [c[0], c[1], c[2], 255];
        let olds: Vec<char> = old.chars().collect();
        let news: Vec<char> = new.chars().collect();
        let pad = news.len().max(olds.len());
        let o: Vec<char> = std::iter::repeat(' ').take(pad - olds.len()).chain(olds.iter().cloned()).collect();
        let n: Vec<char> = std::iter::repeat(' ').take(pad - news.len()).chain(news.iter().cloned()).collect();
        let total = self.measure(tx, face, new, size);
        let mut pen = 2.0 + (width - total).max(0.0) / 2.0 * 0.0;
        let up = news.len() >= olds.len();
        for i in 0..pad {
            let nc = n[i].to_string();
            let oc = o[i].to_string();
            let cw = self.measure(tx, face, if n[i] == ' ' { &oc } else { &nc }, size);
            if n[i] == o[i] {
                tx.draw_face(&mut tmp, &nc, pen * k, 2.0 + (line - size) / 2.0 * k, size * k, col, Align::Left, false, face);
            } else {
                let dir = if up { -1.0 } else { 1.0 };
                let off = e * line * dir;
                if o[i] != ' ' {
                    tx.draw_face(&mut tmp, &oc, pen * k, 2.0 + ((line - size) / 2.0 + off) * k, size * k, col, Align::Left, false, face);
                }
                if n[i] != ' ' {
                    tx.draw_face(&mut tmp, &nc, pen * k, 2.0 + ((line - size) / 2.0 + off - dir * line) * k, size * k, col, Align::Left, false, face);
                }
            }
            if n[i] != ' ' {
                pen += cw;
            }
        }
        let left = match align {
            Align::Left => x,
            Align::Center => x - total / 2.0,
            Align::Right => x - total,
        };
        let paint = PixmapPaint {
            opacity: self.alpha * c[3] as f32 / 255.0,
            quality: FilterQuality::Nearest,
            ..Default::default()
        };
        let dx = self.px(left) - 2.0;
        let dy = self.py(y - (line - size) / 2.0) - 2.0;
        self.f.draw_pixmap(dx.round() as i32, dy.round() as i32, tmp.as_ref(), &paint, Transform::identity(), None);
    }
}

impl Scene {
    pub(super) fn live(&self, t: f64) -> Live {
        let snap = self.sim.snapshot_at(t);
        let pp = self.pp_at(t, &snap);
        let total = (self.map.notes.len() + if self.mods & crate::osu::replay::MOD_SCORE_V2 != 0 {
            self.map.notes.iter().filter(|n| n.is_long()).count()
        } else {
            0
        }) as u32;
        let judged: u32 = snap.counts.iter().sum();
        let mut fc = snap.counts;
        fc[0] += total.saturating_sub(judged) + fc[5];
        fc[5] = 0;
        let pp_fc = crate::game::pp::mania_pp(self.stars, fc, self.mods);
        let first = self.map.first_time() as f64;
        let last = (self.map.last_time() as f64).max(first + 1.0);
        Live {
            opts: Default::default(),
            snap,
            pp,
            pp_fc,
            grade: super::results::grade(&snap, self.mods),
            progress: ((t - first) / (last - first)).clamp(0.0, 1.0) as f32,
        }
    }

    pub(super) fn count_up(&self, t: f64, dur: f64, f: &dyn Fn(f64) -> f64) -> f64 {
        let poll = 100.0;
        let steps = ((dur * 4.0) / poll).ceil() as i64;
        let now = (t / poll).floor() as i64;
        let mut shown = f(((now - steps) as f64) * poll);
        let mut from = shown;
        let mut target = shown;
        let mut since = 0.0;
        for i in (now - steps + 1)..=now {
            let at = i as f64 * poll;
            let v = f(at);
            if v != target {
                let p = ((at - since) / dur).clamp(0.0, 1.0);
                shown = from + (target - from) * ease_out_expo(p);
                from = shown;
                target = v;
                since = at;
            }
        }
        let p = ((t - since) / dur).clamp(0.0, 1.0);
        from + (target - from) * ease_out_expo(p)
    }

    pub(super) fn change_progress(&self, t: f64, dur: f64, f: &dyn Fn(f64) -> String) -> (String, String, f32) {
        let now = f(t);
        let step = 16.0;
        let mut back = 0.0;
        while back < dur {
            let prev = f(t - back - step);
            if prev != now {
                let p = ((back + step / 2.0) / dur) as f32;
                return (prev, now, p.clamp(0.0, 1.0));
            }
            back += step;
        }
        (now.clone(), now, 1.0)
    }

    pub(super) fn last_hit_change(&self, t: f64, idx: usize) -> Option<f64> {
        let end = self.sim.judgements.partition_point(|j| j.time <= t);
        self.sim.judgements[..end]
            .iter()
            .rev()
            .find(|j| j.kind.index() == idx)
            .map(|j| j.time)
    }

    pub(super) fn cached_layer(&self, p: &mut P, key: &str, x: f32, y: f32, w: f32, h: f32, draw: impl FnOnce(&mut P)) {
        let full = format!("{key}@{:.4}", p.k);
        let hit = self.port_cache.read().unwrap().get(&full).cloned();
        let img = match hit {
            Some(img) => img,
            None => {
                let (pw, ph) = ((w * p.k).ceil().max(1.0) as u32, (h * p.k).ceil().max(1.0) as u32);
                let Some(mut tmp) = Pixmap::new(pw, ph) else { return };
                {
                    let mut q = P {
                        f: &mut tmp,
                        k: p.k,
                        ox: -x * p.k,
                        oy: -y * p.k,
                        alpha: 1.0,
                    };
                    draw(&mut q);
                }
                let img = std::sync::Arc::new(tmp);
                self.port_cache.write().unwrap().insert(full, img.clone());
                img
            }
        };
        let paint = PixmapPaint {
            opacity: p.alpha,
            quality: FilterQuality::Nearest,
            ..Default::default()
        };
        let (bx, by) = ((p.ox + x * p.k).round(), (p.oy + y * p.k).round());
        p.f.draw_pixmap(bx as i32, by as i32, img.as_ref().as_ref(), &paint, Transform::identity(), None);
    }

    pub(super) fn port_bg(&self) -> Option<&Pixmap> {
        self.port_bg_image().or(self.cover.as_ref())
    }

    pub(super) fn bpm_at(&self, t: f64) -> f64 {
        60000.0 / self.map.beat_length_at(t).max(1.0) * self.rate
    }

    pub(super) fn hit_errors_until(&self, t: f64) -> impl Iterator<Item = (f64, f64, usize)> + '_ {
        let end = self.sim.judgements.partition_point(|j| j.time <= t);
        let rate = self.rate;
        self.sim.judgements[..end]
            .iter()
            .filter_map(move |j| j.offset.map(|o| (j.time, o / rate, j.kind.index())))
    }

    pub(super) fn draw_port(&self, p: &mut P, cfg: &OverlayConfig, t: f64) -> bool {
        let mut live = self.live(t);
        live.opts = cfg.options.clone();
        match cfg.id.as_str() {
            "tosu_ingame2" => self.port_ingame2(p, t, &live),
            "tosu_simplistic" => self.port_simplistic(p, t, &live),
            "tosu_victimcrasher" => self.port_victim(p, t, &live),
            "tosu_recomfortaa" => self.port_recomfortaa(p, t, &live),
            "tosu_monokai" => self.port_monokai(p, t, &live),
            other => return self.draw_port2(p, other, t, &live),
        }
        true
    }

    fn port_ingame2(&self, p: &mut P, t: f64, live: &Live) {
        let tx = &self.text;
        let accent = live.accent("accent", hex("#582A7D"));
        let miss = live.snap.counts[5];
        let fc_vis = if miss > 0 && live.on("fc") {
            let since = self.last_hit_change(t, 5).map(|first| {
                let firsts = self.sim.judgements.iter().find(|j| j.kind.index() == 5).map(|j| j.time).unwrap_or(first);
                t - firsts
            });
            (since.unwrap_or(1000.0) / 300.0).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        p.grad(0.0, 25.0, 335.0, 72.0, 10.0, &[(0.0, hex("#0F0F0F")), (1.0, hex("#0C0C0C"))], 84.26);
        let pp = self.count_up(t, 500.0, &|x| self.live(x).pp.round()).round();
        let pps = format!("{pp}");
        let unit_w = p.measure(tx, Face::Rounded, "pp", 30.0);
        p.ft_mid(tx, Face::Rounded, "pp", 325.0, 62.0, 30.0, accent, Align::Right);
        p.ft_mid(tx, Face::Rounded, &pps, 325.0 - unit_w, 62.0, 30.0, [255, 255, 255, 255], Align::Right);
        if live.on("progress") {
            p.rrect(10.0, 40.0, 188.0, 4.0, 2.0, hex("#272727"));
            p.rrect(10.0, 40.0, 178.0 * live.progress, 4.0, 2.0, accent);
        }
        let cols = [hex("#2A7D3D"), hex("#2A377D"), hex("#7D2A2A"), hex("#999999")];
        let idx = [3usize, 4, 5];
        for i in 0..4 {
            let cx = 10.0 + 23.5 + 47.0 * i as f32;
            let v = if i < 3 {
                let k = idx[i];
                self.count_up(t, 500.0, &|x| self.sim.snapshot_at(x).counts[k] as f64).round()
            } else {
                0.0
            };
            p.ft_mid(tx, Face::Rounded, &format!("{v}"), cx, 71.0, 20.0, [255, 255, 255, 255], Align::Center);
            p.shadow(cx - 4.0, 83.0, 8.0, 4.0, 2.0, 10.0, cols[i]);
            p.rrect(cx - 4.0, 83.0, 8.0, 4.0, 2.0, cols[i]);
        }
        if fc_vis > 0.0 {
            let v = self.count_up(t, 500.0, &|x| self.live(x).pp_fc.round()).round();
            let num = format!("{v}");
            let w = p.measure(tx, Face::Rounded, &num, 18.0) + p.measure(tx, Face::Rounded, "pp", 18.0) + 10.0;
            let saved = p.alpha;
            p.alpha *= fc_vis;
            p.shadow(325.0 - w / 2.0, 10.0, w, 31.0, 10.0, 10.0, [0, 0, 0, 255]);
            p.rrect(325.0 - w / 2.0, 10.0, w, 31.0, 10.0, hex("#0F0F0F"));
            let nw = p.measure(tx, Face::Rounded, &num, 18.0);
            p.ft_mid(tx, Face::Rounded, &num, 325.0 - w / 2.0 + 5.0, 26.5, 18.0, [255, 255, 255, 255], Align::Left);
            p.ft_mid(tx, Face::Rounded, "pp", 325.0 - w / 2.0 + 5.0 + nw, 26.5, 18.0, accent, Align::Left);
            p.alpha = saved;
        }
    }

    fn port_simplistic(&self, p: &mut P, t: f64, live: &Live) {
        let tx = &self.text;
        let accent = live.accent("accent", [88, 55, 236, 255]);
        let accent2 = [(accent[0] as f32 * 0.55) as u8, (accent[1] as f32 * 0.53) as u8, (accent[2] as f32 * 0.55) as u8, 255];
        let (gc, _) = match live.grade {
            "XH" | "SH" => (hex("#e0e0e0"), 0),
            "X" | "S" => (hex("#d6c253"), 0),
            "A" => (hex("#7ed653"), 0),
            "B" => (hex("#53d4d6"), 0),
            "C" => (hex("#d6538e"), 0),
            _ => (hex("#f04848"), 0),
        };
        let label = grade_label(live.grade);
        if live.on("rank") {
            p.ft_glow(tx, Face::Roboto, &label, 70.0, 70.0 - 37.5, 75.0, gc, Align::Center, gc, 8.0, 0.0);
        }
        let (bx, by, bw, bh) = (130.0, 25.0, 500.0, 90.0);
        self.cached_layer(p, "simplistic_shadow", bx - 40.0, by - 30.0, bw + 80.0, bh + 80.0, |q| {
            q.shadow(bx, by + 10.0, bw, bh, 10.0, 20.0, [0, 0, 0, 200]);
        });
        if live.on("progress") {
            p.rrect(bx, by + 5.0, bw, bh, 10.0, [128, 128, 128, 255]);
        }
        if live.progress > 0.0 && live.on("progress") {
            let shift = ((t / 5000.0) % 2.0) as f32;
            let s = if shift > 1.0 { 2.0 - shift } else { shift };
            p.grad(bx, by + 5.0, bw * live.progress, bh, 10.0, &[(0.0, if s > 0.5 { accent2 } else { accent }), (1.0, if s > 0.5 { accent } else { accent2 })], 135.0);
        }
        p.grad(bx, by, bw, bh, 10.0, &[(0.0, hex("#313131")), (1.0, hex("#161616"))], 90.0);
        let pp = self.count_up(t, 500.0, &|x| self.live(x).pp.round()).round();
        let num = format!("{pp}");
        let nw = p.measure(tx, Face::Roboto, &num, 44.0);
        let uw = p.measure(tx, Face::Roboto, "pp", 44.0);
        let start = bx + 20.0 + 96.0 - (nw + uw) / 2.0;
        p.ft_mid(tx, Face::Roboto, &num, start, by + 45.0, 44.0, [255, 255, 255, 255], Align::Left);
        p.ft_glow(tx, Face::Roboto, "pp", start + nw, by + 45.0 - 22.0, 44.0, accent, Align::Left, accent2, 10.0, 0.0);
        let cols = [hex("#ADFF2F"), hex("#8A2BE2"), hex("#FF0000")];
        let idx = [3usize, 4, 5];
        let vals: Vec<String> = idx
            .iter()
            .map(|k| format!("{}", self.count_up(t, 500.0, &|x| self.sim.snapshot_at(x).counts[*k] as f64).round()))
            .collect();
        let widths: Vec<f32> = vals.iter().map(|v| p.measure(tx, Face::Roboto, v, 36.0).max(10.0)).collect();
        let (hx, hw) = (bx + 20.0 + 192.0, 288.0);
        let gap = (hw - widths.iter().sum::<f32>()) / 4.0;
        let mut x = hx + gap;
        for i in 0..3 {
            let cx = x + widths[i] / 2.0;
            p.ft_mid(tx, Face::Roboto, &vals[i], cx, by + 42.5, 36.0, [255, 255, 255, 255], Align::Center);
            p.shadow(cx - 5.0, by + 67.5, 10.0, 5.0, 5.0, 5.0, cols[i]);
            p.rrect(cx - 5.0, by + 67.5, 10.0, 5.0, 5.0, cols[i]);
            x += widths[i] + gap;
        }
        if live.snap.counts[5] > 0 && live.on("fc") {
            let first = self.sim.judgements.iter().find(|j| j.kind.index() == 5).map(|j| j.time).unwrap_or(t);
            let s = ((t - first) / 200.0).clamp(0.0, 1.0) as f32;
            let v = self.count_up(t, 500.0, &|x| self.live(x).pp_fc.round()).round();
            let text = format!("{v}pp");
            let w = p.measure(tx, Face::Roboto, &text, 20.0) + 20.0;
            let saved = p.alpha;
            p.alpha *= s;
            let (cx, cy) = (bx + 70.0 + w / 2.0, by - 15.0 + 12.5);
            let (ww, hh) = (w * s, 25.0 * s);
            p.shadow(cx - ww / 2.0, cy - hh / 2.0 + 2.0, ww, hh, 10.0 * s, 5.0, accent);
            p.grad(cx - ww / 2.0, cy - hh / 2.0, ww, hh, 10.0 * s, &[(0.0, accent), (1.0, accent2)], 90.0);
            p.ft_mid(tx, Face::Roboto, &text, cx, cy, 20.0 * s, [255, 255, 255, 255], Align::Center);
            p.alpha = saved;
        }
    }

    fn port_victim(&self, p: &mut P, t: f64, live: &Live) {
        let tx = &self.text;
        let face = Face::Baloo;
        let (w, h) = (600.0, 132.0);
        let show_bg = live.on("bg");
        let dim = match live.get("dim") { "light" => 90u8, "dark" => 215, _ => 166 };
        self.cached_layer(p, &format!("victim_bg_{show_bg}_{dim}"), 0.0, 0.0, w, h, |q| {
            q.rrect(0.0, 0.0, w, h, 13.0, [71, 83, 109, 255]);
            if show_bg {
                if let Some(bg) = self.port_bg() {
                    q.cover(bg, 0.0, 0.0, w, h, 13.0, 1.0);
                }
            }
            q.rrect(0.0, 0.0, w, h, 13.0, [0, 0, 0, dim]);
        });
        let title = format!("{} - {}", self.map.artist, self.map.title);
        let tw = p.measure(tx, face, &title, 24.0);
        let shift = if tw > 300.0 {
            let cyc = ((t / 1000.0) % 5.0 / 5.0) as f32;
            let k = ((cyc - 0.1) / 0.8).clamp(0.0, 1.0);
            -(tw - 300.0) * k
        } else {
            0.0
        };
        p.clip(15.0, 10.0, 300.0, 36.0, |q| {
            q.ft(tx, face, &title, 15.0 + shift, 15.0, 24.0, [255, 255, 255, 255], Align::Left);
        });
        let diff = format!("[{}]", self.map.version);
        p.ft(tx, face, &diff, 15.0, 42.0, 24.0, [255, 255, 255, 255], Align::Left);
        let stats = [
            ("CS", format!("{}", self.map.keys), hex("#9C9236")),
            ("AR", "0".to_string(), hex("#4A9C36")),
            ("OD", fmt1(self.map.od), hex("#36849C")),
            ("HP", fmt1(self.map.hp), hex("#9C365B")),
        ];
        for (i, (k, v, c)) in stats.iter().enumerate().filter(|_| live.on("stats")) {
            let x = 347.0 + 60.0 * i as f32;
            p.rrect(x, 15.0, 56.0, 58.0, 5.0, *c);
            p.ft(tx, face, k, x + 28.0, 15.0 + 2.0, 24.0, [255, 255, 255, 255], Align::Center);
            p.ft(tx, face, v, x + 28.0, 15.0 + 30.0, 24.0, [255, 255, 255, 255], Align::Center);
        }
        let (old, new, prog) = self.change_progress(t, 500.0, &|x| format!("{}", self.live(x).pp.round()));
        let nw = p.measure(tx, face, &new, 50.0);
        p.odometer(tx, face, &old, &new, prog, 15.0, h - 5.0 - 62.0, 50.0, [255, 255, 255, 255], Align::Left);
        p.ft(tx, face, " pp", 15.0 + nw, h - 5.0 - 62.0, 50.0, [255, 255, 255, 255], Align::Left);
        let cols = [hex("#51A347"), hex("#8B61FF"), hex("#FF5C5C")];
        let idx = [3usize, 4, 5];
        for i in 0..3 {
            let cx = 418.3 + 66.7 * i as f32;
            let k = idx[i];
            let (old, new, prog) = self.change_progress(t, 500.0, &|x| format!("{}", self.sim.snapshot_at(x).counts[k]));
            p.odometer(tx, face, &old, &new, prog, cx, h - 5.0 - 13.0 - 30.0, 24.0, [255, 255, 255, 255], Align::Center);
            p.rrect(cx - 25.0, h - 5.0 - 12.0, 50.0, 10.0, 5.0, cols[i]);
        }
        let icons: Vec<&Pixmap> = if live.on("mods") { self.mod_icons.iter().filter_map(|(_, i)| i.as_ref()).collect() } else { Vec::new() };
        let n = icons.len();
        for (i, img) in icons.iter().enumerate() {
            let right = 375.0 - 25.0 * (n - 1 - i) as f32;
            p.shadow(right - 50.0 - 5.0, h - 55.0 + 5.0, 50.0, 50.0, 10.0, 6.0, [0, 0, 0, 120]);
            p.icon(img, right - 50.0, h - 55.0, 50.0, 50.0);
        }
    }

    fn port_recomfortaa(&self, p: &mut P, t: f64, live: &Live) {
        let tx = &self.text;
        let (w, h) = (1152.0, 243.2);
        let show_bg = live.on("bg");
        self.cached_layer(p, &format!("recomfortaa_bg_{show_bg}"), 0.0, 0.0, w, h, |q| {
            q.rrect(0.0, 0.0, w, h, 64.0, [40, 40, 40, 255]);
            if let Some(bg) = self.port_bg().filter(|_| show_bg) {
                q.cover(bg, 0.0, 0.0, w, h, 64.0, 1.1);
            }
            q.rrect(0.0, 0.0, w, h, 64.0, [0, 0, 0, 153]);
        });
        let white = [255, 255, 255, 255];
        let shadow = [0, 0, 0, 200];
        let title = &self.map.title;
        let sep = " - ";
        let artist = &self.map.artist;
        let w1 = p.measure(tx, Face::ComfortaaBold, title, 38.4);
        let w2 = p.measure(tx, Face::ComfortaaLight, sep, 38.4);
        let w3 = p.measure(tx, Face::ComfortaaLight, artist, 38.4);
        let total = w1 + w2 + w3;
        let limit = w * 0.9;
        let mut x0 = w / 2.0 - total / 2.0;
        if total > limit {
            let speed = total / 64.0;
            let cyc = ((t / 1000.0) % speed as f64 / speed as f64) as f32;
            x0 = (w / 2.0 + total / 2.0 + 288.0) - cyc * (total + 576.0 + total) + 0.0 - total / 2.0;
        }
        let info = |q: &mut P, x0: f32| {
            let ty = 6.4 + 4.0;
            q.ft_glow(tx, Face::ComfortaaBold, title, x0, ty, 38.4, white, Align::Left, shadow, 6.4, 3.2);
            q.ft_glow(tx, Face::ComfortaaLight, sep, x0 + w1, ty, 38.4, white, Align::Left, shadow, 6.4, 0.0);
            q.ft_glow(tx, Face::ComfortaaLight, artist, x0 + w1 + w2, ty, 38.4, white, Align::Left, shadow, 6.4, 3.2);
            let my = ty + 48.0;
            let sec = [255, 255, 255, 208];
            let dl = "difficulty ";
            let dw1 = q.measure(tx, Face::Comfortaa, dl, 25.6);
            let dw2 = q.measure(tx, Face::ComfortaaBold, &self.map.version, 25.6).min(288.0 - dw1);
            let right = w / 2.0 - 12.8 - 6.0;
            q.ft_glow(tx, Face::Comfortaa, dl, right - dw1 - dw2, my, 25.6, sec, Align::Left, shadow, 6.4, 0.0);
            q.ft_glow(tx, Face::ComfortaaBold, &self.map.version, right - dw2, my, 25.6, white, Align::Left, shadow, 6.4, 0.0);
            chevrons(q, w / 2.0, my + 13.0, 11.0, hex("#929292"));
            let ml = "mapper ";
            let mw1 = q.measure(tx, Face::Comfortaa, ml, 25.6);
            let left = w / 2.0 + 12.8 + 6.0;
            q.ft_glow(tx, Face::Comfortaa, ml, left, my, 25.6, sec, Align::Left, shadow, 6.4, 0.0);
            q.ft_glow(tx, Face::ComfortaaBold, &self.map.creator, left + mw1, my, 25.6, white, Align::Left, shadow, 6.4, 0.0);
        };
        if !live.on("info") {
        } else if total > limit {
            p.clip(0.0, 0.0, w, 110.0, |q| info(q, x0));
        } else {
            self.cached_layer(p, "recomfortaa_info", 0.0, 0.0, w, 110.0, |q| info(q, x0));
        }
        let pp = self.count_up(t, 500.0, &|x| self.live(x).pp.round()).round();
        let num = format!("{pp}");
        let nw = p.measure(tx, Face::ComfortaaBold, &num, 64.0);
        let uw = p.measure(tx, Face::ComfortaaBold, "pp", 51.2);
        let px0 = 172.8 - (nw + uw + 12.8) / 2.0 + 12.8;
        p.ft_glow(tx, Face::ComfortaaBold, &num, px0, 92.0, 64.0, white, Align::Left, shadow, 12.0, 0.0);
        p.ft_glow(tx, Face::ComfortaaBold, "pp", px0 + nw, 92.0 + 64.0 * 0.8 - 51.2 * 0.8, 51.2, live.accent("accent", hex("#537fd6")), Align::Left, shadow, 12.0, 0.0);
        let cols = [hex("#9DF9AA"), hex("#F9EB9D"), hex("#F99D9D")];
        let idx = [3usize, 4, 5];
        for i in 0..3 {
            let cx = 422.4 + 153.6 * i as f32;
            let k = idx[i];
            let v = self.count_up(t, 500.0, &|x| self.sim.snapshot_at(x).counts[k] as f64).round();
            let click = self.last_hit_change(t, k).map(|c| t - c).unwrap_or(1e9);
            let s = if click < 200.0 { 1.0 - 0.1 * (1.0 - ((click as f32 / 100.0) - 1.0).abs()) } else { 1.0 };
            let size = 51.2 * s;
            p.ft_glow(tx, Face::Comfortaa, &format!("{v}"), cx, 150.0 + (51.2 - size) / 2.0, size, white, Align::Center, shadow, 6.4, 0.0);
            p.shadow(cx - 9.6, 205.0, 19.2, 9.6, 6.4, 4.0, [0, 0, 0, 200]);
            p.rrect(cx - 9.6, 205.0, 19.2, 9.6, 6.4, cols[i]);
        }
        let gc = match live.grade {
            "XH" | "SH" => hex("#E4E4E4"),
            "X" | "S" => hex("#FFFB8B"),
            "A" => hex("#9DF9AA"),
            "B" => hex("#9DACF9"),
            "C" => hex("#ED9DF9"),
            _ => hex("#F99D9D"),
        };
        if live.on("rank") {
            p.ft_glow(tx, Face::ComfortaaBold, &grade_label(live.grade), 979.2, 72.0, 96.0, gc, Align::Center, shadow, 18.0, 0.0);
        }
    }

    fn port_monokai(&self, p: &mut P, t: f64, live: &Live) {
        let tx = &self.text;
        let (w, h) = (512.0, 144.0);
        let purple = live.accent("accent", hex("#ab9df2"));
        let white = [255, 255, 255, 255];
        p.rrect(0.0, 0.0, w, 4.0, 0.0, purple);
        let show_bg = live.on("bg");
        self.cached_layer(p, &format!("monokai_bg_{show_bg}"), 0.0, 4.0, w, h, |q| {
            q.rrect(0.0, 4.0, w, h, 0.0, [34, 34, 34, 255]);
            if let Some(bg) = self.port_bg().filter(|_| show_bg) {
                q.cover(bg, 0.0, 4.0, w, h, 0.0, 1.0);
            }
            q.grad(0.0, 4.0, w, h, 0.0, &[(0.0, [0, 0, 0, 204]), (0.4, [0, 0, 0, 77]), (0.6, [0, 0, 0, 77]), (1.0, [0, 0, 0, 204])], 90.0);
        });
        let secs = ((t - self.start) / self.rate / 1000.0).max(0.0);
        let phase = (secs / 10.0).floor() as i64;
        let into = ((secs % 10.0) * 1000.0) as f32;
        let fade = (into / 400.0).clamp(0.0, 1.0);
        let rank_on = phase % 2 == 1;
        let (title_a, rank_a) = if phase == 0 || !live.on("rank") {
            (1.0, 0.0)
        } else if rank_on {
            (1.0 - fade, fade)
        } else {
            (fade, 1.0 - fade)
        };
        let cy = 4.0 + h / 2.0 - 19.6;
        let shadow = [0, 0, 0, 255];
        if title_a > 0.0 {
            let saved = p.alpha;
            p.alpha *= title_a;
            p.ft_glow(tx, Face::UbuntuMedium, &self.map.title, w / 2.0, cy - 30.0, 24.0, white, Align::Center, shadow, 2.0, 2.0);
            p.ft_glow(tx, Face::Ubuntu, &self.map.artist, w / 2.0, cy - 3.0, 19.2, white, Align::Center, shadow, 2.0, 1.2);
            p.alpha = saved;
        }
        if rank_a > 0.0 {
            let gc = match live.grade {
                "XH" | "SH" => hex("#D3D3D3"),
                "X" | "S" => hex("#d6c253"),
                "A" => hex("#7ed653"),
                "B" => hex("#53d4d6"),
                "C" => hex("#d6538e"),
                _ => hex("#d65353"),
            };
            let saved = p.alpha;
            p.alpha *= rank_a;
            p.ft_glow(tx, Face::UbuntuMedium, &grade_label(live.grade), w / 2.0, cy - 32.0, 64.0, gc, Align::Center, gc, 8.0, 0.0);
            p.alpha = saved;
        }
        let box_y = cy - 15.0;
        let boxes = live.on("boxes");
        if boxes {
            let mapper_w = (p.measure(tx, Face::UbuntuLight, &self.map.creator, 16.0) + 28.0).min(100.0 + 8.0);
            p.shadow(12.0, box_y, mapper_w + 6.4, 30.0, 0.0, 4.0, [36, 36, 36, 255]);
            p.rrect(12.0, box_y, mapper_w + 6.4, 30.0, 0.0, [34, 34, 34, 255]);
            p.rrect(12.0, box_y, 3.2, 30.0, 0.0, purple);
            p.rrect(12.0 + mapper_w + 3.2, box_y, 3.2, 30.0, 0.0, purple);
            user_icon(p, 12.0 + 3.2 + 8.0 + 6.0, box_y + 15.0, 6.0, white);
            p.ft_mid(tx, Face::UbuntuLight, &clip_text(p, tx, Face::UbuntuLight, &self.map.creator, 16.0, mapper_w - 26.0), 12.0 + 3.2 + 26.0, box_y + 15.0, 16.0, white, Align::Left);
            let diff_w = (p.measure(tx, Face::UbuntuLight, &self.map.version, 16.0) + 30.0).min(100.0 + 8.0);
            let dx = w - 12.0 - diff_w - 6.4;
            p.shadow(dx, box_y, diff_w + 6.4, 30.0, 0.0, 4.0, [36, 36, 36, 255]);
            p.rrect(dx, box_y, diff_w + 6.4, 30.0, 0.0, [34, 34, 34, 255]);
            p.rrect(dx, box_y, 3.2, 30.0, 0.0, purple);
            p.rrect(dx + diff_w + 3.2, box_y, 3.2, 30.0, 0.0, purple);
            chevrons(p, dx + 3.2 + 8.0 + 6.0, box_y + 15.0, 6.0, hex("#929292"));
            p.ft_mid(tx, Face::UbuntuLight, &clip_text(p, tx, Face::UbuntuLight, &self.map.version, 16.0, diff_w - 28.0), dx + 3.2 + 28.0, box_y + 15.0, 16.0, white, Align::Left);
        }
        let bar_y = 4.0 + h - 35.0;
        p.rrect(0.0, bar_y - 4.0, w, 4.0, 0.0, purple);
        p.rrect(0.0, bar_y - 4.0, w * live.progress, 4.0, 0.0, [255, 255, 255, 204]);
        p.rrect(0.0, bar_y, w, 35.0, 0.0, [34, 34, 34, 255]);
        let inner_x = w * 0.075;
        let cell = w * 0.85 / 4.0;
        let base = bar_y + 3.2 + 4.0;
        let items: [(usize, &str, [u8; 4], &str); 4] = [
            (99, "pp", hex("#537fd6"), ""),
            (3, "x", hex("#a9dc76"), "100"),
            (4, "x", hex("#ffd866"), "50"),
            (5, "x", hex("#ff6188"), "Miss"),
        ];
        for (i, (k, mid, c, tail)) in items.iter().enumerate() {
            let cx = inner_x + cell * (i as f32 + 0.5);
            let key = *k;
            let (old, new, prog) = self.change_progress(t, 300.0, &|x| {
                if key == 99 {
                    format!("{}", self.live(x).pp.round())
                } else {
                    format!("{}", self.sim.snapshot_at(x).counts[key])
                }
            });
            let nw = p.measure(tx, Face::Ubuntu, &new, 24.0);
            let mw = p.measure(tx, Face::Ubuntu, mid, 16.0);
            let tw = p.measure(tx, Face::Ubuntu, tail, 16.0);
            let x0 = cx - (nw + mw + tw + if key == 99 { 1.6 } else { 0.0 }) / 2.0;
            p.odometer(tx, Face::Ubuntu, &old, &new, prog, x0, base, 24.0, white, Align::Left);
            let gap = if key == 99 { 1.6 } else { 0.0 };
            p.ft(tx, Face::Ubuntu, mid, x0 + nw + gap, base + 7.0, 16.0, *c, Align::Left);
            p.ft(tx, Face::Ubuntu, tail, x0 + nw + gap + mw, base + 7.0, 16.0, [255, 255, 255, 187], Align::Left);
        }
    }
}

fn fmt1(v: f64) -> String {
    let r = (v * 10.0).round() / 10.0;
    if r.fract() == 0.0 {
        format!("{}", r as i64)
    } else {
        format!("{r:.1}")
    }
}

fn clip_text(p: &P, tx: &TextRenderer, face: Face, s: &str, size: f32, max: f32) -> String {
    if p.measure(tx, face, s, size) <= max {
        return s.to_string();
    }
    let mut out = String::new();
    for c in s.chars() {
        let next = format!("{out}{c}");
        if p.measure(tx, face, &next, size) > max {
            break;
        }
        out = next;
    }
    out
}

pub fn chevrons(p: &mut P, cx: f32, cy: f32, s: f32, c: [u8; 4]) {
    for dy in [-0.45f32, 0.25] {
        let mut pb = PathBuilder::new();
        let y = cy + dy * s;
        pb.move_to(p.ox + (cx - s * 0.7) * p.k, p.oy + (y + s * 0.45) * p.k);
        pb.line_to(p.ox + cx * p.k, p.oy + (y - s * 0.25) * p.k);
        pb.line_to(p.ox + (cx + s * 0.7) * p.k, p.oy + (y + s * 0.45) * p.k);
        pb.line_to(p.ox + (cx + s * 0.7) * p.k, p.oy + (y + s * 0.8) * p.k);
        pb.line_to(p.ox + cx * p.k, p.oy + (y + s * 0.1) * p.k);
        pb.line_to(p.ox + (cx - s * 0.7) * p.k, p.oy + (y + s * 0.8) * p.k);
        pb.close();
        if let Some(path) = pb.finish() {
            p.fill_path_color(&path, c);
        }
    }
}

pub fn user_icon(p: &mut P, cx: f32, cy: f32, s: f32, c: [u8; 4]) {
    p.circle(cx, cy - s * 0.35, s * 0.45, c);
    p.rrect(cx - s * 0.8, cy + s * 0.2, s * 1.6, s * 0.8, s * 0.4, c);
}
