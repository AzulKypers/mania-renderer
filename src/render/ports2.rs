use super::overlays::P;
use super::ports::{ease_out_expo, rgba, Live};
use super::shapes::hex;
use super::text::{Align, Face, TextRenderer};
use super::Scene;
use tiny_skia::{LineCap, LineJoin, Paint, PathBuilder, Stroke, StrokeDash, Transform};

const WHITE: [u8; 4] = [255, 255, 255, 255];

impl P<'_> {
    pub fn line_path(&mut self, pts: &[(f32, f32)], width: f32, c: [u8; 4], dash: Option<(f32, f32, f32)>) {
        if pts.len() < 2 {
            return;
        }
        let col = rgba(c, self.alpha);
        if col[3] == 0 {
            return;
        }
        let mut pb = PathBuilder::new();
        pb.move_to(self.ox + pts[0].0 * self.k, self.oy + pts[0].1 * self.k);
        for p in &pts[1..] {
            pb.line_to(self.ox + p.0 * self.k, self.oy + p.1 * self.k);
        }
        let Some(path) = pb.finish() else { return };
        let mut paint = Paint::default();
        paint.anti_alias = true;
        paint.set_color_rgba8(col[0], col[1], col[2], col[3]);
        let mut stroke = Stroke {
            width: width * self.k,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        if let Some((on, off, phase)) = dash {
            stroke.line_cap = LineCap::Butt;
            stroke.dash = StrokeDash::new(vec![on * self.k, off * self.k], phase * self.k);
        }
        self.f.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    pub fn area_path(&mut self, pts: &[(f32, f32)], c: [u8; 4]) {
        if pts.len() < 3 {
            return;
        }
        let mut pb = PathBuilder::new();
        pb.move_to(self.ox + pts[0].0 * self.k, self.oy + pts[0].1 * self.k);
        for p in &pts[1..] {
            pb.line_to(self.ox + p.0 * self.k, self.oy + p.1 * self.k);
        }
        pb.close();
        if let Some(path) = pb.finish() {
            self.fill_path_color(&path, c);
        }
    }

    pub fn outlined(&mut self, tx: &TextRenderer, face: Face, s: &str, x: f32, y: f32, size: f32, c: [u8; 4], align: Align) {
        let black = [0, 0, 0, 255];
        for (dx, dy) in [(1.5, 1.5), (-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            self.ft(tx, face, s, x + dx, y + dy, size, black, align);
        }
        self.ft(tx, face, s, x, y, size, c, align);
    }

    pub fn star(&mut self, cx: f32, cy: f32, r: f32, c: [u8; 4]) {
        let mut pts = Vec::new();
        for i in 0..10 {
            let a = std::f32::consts::PI * (i as f32 / 5.0) - std::f32::consts::FRAC_PI_2;
            let rr = if i % 2 == 0 { r } else { r * 0.45 };
            pts.push((cx + a.cos() * rr, cy + a.sin() * rr));
        }
        self.area_path(&pts, c);
    }
}

fn smooth(changes: &[(f64, f64)], t: f64, dur: f64, ease: fn(f64) -> f64) -> f64 {
    if changes.is_empty() {
        return 0.0;
    }
    let mut shown = changes[0].1;
    let mut from = shown;
    let mut target = shown;
    let mut since = changes[0].0;
    for (at, v) in changes.iter().skip(1) {
        if *at > t {
            break;
        }
        let p = ((at - since) / dur).clamp(0.0, 1.0);
        shown = from + (target - from) * ease(p);
        from = shown;
        target = *v;
        since = *at;
    }
    let p = ((t - since) / dur).clamp(0.0, 1.0);
    from + (target - from) * ease(p)
}

fn ease_out_quint(x: f64) -> f64 {
    1.0 - (1.0 - x.clamp(0.0, 1.0)).powi(5)
}

fn mix(a: [u8; 4], b: [u8; 4], k: f32) -> [u8; 4] {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k).round() as u8;
    [l(a[0], b[0]), l(a[1], b[1]), l(a[2], b[2]), 255]
}

fn diff_colour(sr: f64) -> [u8; 4] {
    if sr < 0.1 {
        return hex("#AAAAAA");
    }
    if sr >= 9.0 {
        return [0, 0, 0, 255];
    }
    let dom = [0.1, 1.25, 2.0, 2.5, 3.3, 4.2, 4.9, 5.8, 6.7, 7.7, 9.0];
    let cols = ["#4290FB", "#4FC0FF", "#4FFFD5", "#7CFF4F", "#F6F05C", "#FF8068", "#FF4E6F", "#C645B8", "#6563DE", "#18158E", "#000000"];
    for i in 0..dom.len() - 1 {
        if sr <= dom[i + 1] {
            let k = ((sr - dom[i]) / (dom[i + 1] - dom[i])) as f32;
            let (a, b) = (hex(cols[i]), hex(cols[i + 1]));
            let g = |x: u8, y: u8| {
                let (x, y) = ((x as f32 / 255.0).powf(2.2), (y as f32 / 255.0).powf(2.2));
                ((x + (y - x) * k).powf(1.0 / 2.2) * 255.0).round() as u8
            };
            return [g(a[0], b[0]), g(a[1], b[1]), g(a[2], b[2]), 255];
        }
    }
    [0, 0, 0, 255]
}

fn fmt_time(ms: f64) -> String {
    let s = (ms.max(0.0) / 1000.0) as i64;
    format!("{}:{:02}", s / 60, s % 60)
}

impl Scene {
    pub(super) fn draw_port2(&self, p: &mut P, id: &str, t: f64, live: &Live) -> bool {
        match id {
            "tosu_hitcount" => self.port_hitcount(p, t, live),
            "tosu_judgement" => self.port_judgement(p, t, live),
            "tosu_hiterror" => self.port_hiterror(p, t, live),
            "tosu_pp" => self.port_pp(p, t, live),
            "tosu_usercard" => self.port_usercard(p, t, live),
            "tosu_btmc" => self.port_btmc(p, t, live),
            "tosu_bpm" => self.port_bpm(p, t, live),
            _ => return false,
        }
        true
    }

    fn early_late(&self, t: f64) -> (u32, u32, [u32; 6], [u32; 6]) {
        let mut early = [0u32; 6];
        let mut late = [0u32; 6];
        let end = self.sim.judgements.partition_point(|j| j.time <= t);
        for j in &self.sim.judgements[..end] {
            let k = j.kind.index();
            if k == 0 {
                continue;
            }
            match j.offset {
                Some(o) if o < 0.0 => early[k] += 1,
                _ => late[k] += 1,
            }
        }
        (early.iter().sum(), late.iter().sum(), early, late)
    }

    fn port_hitcount(&self, p: &mut P, t: f64, live: &Live) {
        let tx = &self.text;
        let face = Face::Roboto;
        let size = live.num("size", 25.0);
        let lh = size * 1.25;
        let (lx, rx) = (4.0, 234.0);
        let s = &live.snap;
        let total: u32 = s.counts.iter().sum();
        let ratio = if total == 0 {
            "0:1".to_string()
        } else if total - s.counts[0] == 0 {
            "∞:1".to_string()
        } else {
            format!("{:.1}:1", s.counts[0] as f64 / (total - s.counts[0]) as f64)
        };
        let (e, l, _, _) = self.early_late(t);
        let gold = hex("#ffcc22");
        let mut rows: Vec<Option<(&str, String, [u8; 4])>> = Vec::new();
        if live.on("stats") {
            rows.push(Some(("PP", format!("{}pp", live.pp.round()), WHITE)));
            rows.push(Some(("UR", format!("{:.2}", s.ur), WHITE)));
            rows.push(Some(("Ratio", ratio, WHITE)));
            rows.push(Some(("Max Combo", s.max_combo.to_string(), WHITE)));
        }
        if live.on("hits") {
            if !rows.is_empty() {
                rows.push(None);
            }
            rows.push(Some(("MAX", s.counts[0].to_string(), WHITE)));
            rows.push(Some(("Perfect", s.counts[1].to_string(), gold)));
            rows.push(Some(("Great", s.counts[2].to_string(), hex("#47e547"))));
            rows.push(Some(("Good", s.counts[3].to_string(), hex("#50b4ff"))));
            rows.push(Some(("Bad", s.counts[4].to_string(), hex("#888888"))));
            rows.push(Some(("Miss", s.counts[5].to_string(), hex("#ff0000"))));
        }
        if live.on("earlylate") {
            if !rows.is_empty() {
                rows.push(None);
            }
            rows.push(Some(("Early", e.to_string(), hex("#0000ff"))));
            rows.push(Some(("Late", l.to_string(), hex("#ff0000"))));
        }
        let label_values = live.get("values") == "label";
        let mut y = 4.0 + (lh - size) / 2.0;
        for r in rows {
            match r {
                None => y += size * 0.75,
                Some((label, value, c)) => {
                    p.outlined(tx, face, label, lx, y, size, c, Align::Left);
                    let vc = if label_values { c } else { WHITE };
                    p.outlined(tx, face, &value, rx, y, size, vc, Align::Right);
                    y += lh;
                }
            }
        }
    }

    fn port_judgement(&self, p: &mut P, t: f64, live: &Live) {
        let tx = &self.text;
        let w = &self.sim.windows;
        let r = self.rate;
        let wins = [(w.max / r) as f32, (w.great / r) as f32, (w.good / r) as f32, (w.ok / r) as f32, (w.meh / r) as f32];
        let palette = [WHITE, hex("#ffcc22"), hex("#47e547"), hex("#50b4ff"), hex("#888888"), hex("#ff4747")];
        let cx = 500.0f32;
        let my = 95.0f32;
        let max_bar = wins[4] * 4.0;
        if live.get("panel") == "on" {
            p.rrect(cx - max_bar / 2.0 - 10.0, my - 25.0, max_bar + 20.0, if live.on("counts") { 130.0 } else { 75.0 }, 0.0, [0, 0, 0, 128]);
        }
        for i in (0..5).rev() {
            let bw = wins[i] * 4.0;
            p.rrect(cx - bw / 2.0, my - 10.0, bw, 20.0, 0.0, palette[i]);
        }
        let errors: Vec<(f64, f64, usize)> = self.hit_errors_until(t).collect();
        let by_judgement = live.get("ticks") == "judgement";
        for (at, err, kind) in errors.iter().rev() {
            let age = t - at;
            if age > 2000.0 {
                break;
            }
            let a = if age < 1000.0 { 1.0 } else { 1.0 - ((age - 1000.0) / 1000.0) as f32 };
            let c = if by_judgement { palette[(*kind).min(5)] } else { WHITE };
            p.rrect(cx + *err as f32 * 2.0 - 3.0, my - 15.0, 6.0, 30.0, 3.0, rgba(c, a));
        }
        p.rrect(cx - 3.0, my - 20.0, 6.0, 40.0, 3.0, WHITE);
        let recent: Vec<f64> = errors.iter().rev().take(100).map(|e| e.1).collect();
        let median = |v: &[f64]| -> f64 {
            if v.is_empty() {
                return 0.0;
            }
            let mut s = v.to_vec();
            s.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let m = s.len() / 2;
            if s.len() % 2 == 0 { (s[m - 1] + s[m]) / 2.0 } else { s[m] }
        };
        let now_m = median(&recent);
        let prev_m = if errors.len() > 1 {
            let prev: Vec<f64> = errors.iter().rev().skip(1).take(100).map(|e| e.1).collect();
            median(&prev)
        } else {
            0.0
        };
        let last_at = errors.last().map(|e| e.0).unwrap_or(t);
        let k = (((t - last_at) / 150.0).clamp(0.0, 1.0)) as f32;
        let ax = cx + (prev_m + (now_m - prev_m) * (1.0 - (1.0 - k as f64).powi(2))) as f32 * 2.0;
        let ay = my + 25.0 + 9.0;
        let arrow = |q: &mut P, dx: f32, dy: f32, c: [u8; 4]| {
            q.line_path(&[(ax - 12.0 + dx, ay + 5.0 + dy), (ax + dx, ay - 6.0 + dy), (ax + 12.0 + dx, ay + 5.0 + dy)], 5.0, c, None);
        };
        if live.on("arrow") {
            arrow(p, 0.0, 2.0, [0, 0, 0, 150]);
            arrow(p, 0.0, 0.0, WHITE);
        }
        if !live.on("counts") {
            return;
        }
        let (_, _, early, late) = self.early_late(t);
        let maxc = self.sim.snapshot_at(t).counts[0];
        let digit = 40.0 * 0.65;
        let gap = max_bar * 0.04;
        let gy = my + 25.0 + 18.0 + 6.0;
        let cell = |q: &mut P, n: u32, x: f32, c: [u8; 4], align: Align| -> f32 {
            let s = n.to_string();
            let wdt = digit * s.chars().count() as f32;
            let left = match align {
                Align::Left => x,
                Align::Right => x - wdt,
                Align::Center => x - wdt / 2.0,
            };
            for (i, ch) in s.chars().enumerate() {
                let dx = left + digit * (i as f32 + 0.5);
                q.ft_glow(tx, Face::Chewy, &ch.to_string(), dx, gy, 40.0, c, Align::Center, [0, 0, 0, 255], 6.0, 0.0);
            }
            wdt
        };
        let center_w = cell(p, maxc, cx, palette[0], Align::Center);
        let mut x = cx + center_w / 2.0 + gap;
        for k in 1..=5 {
            let wdt = cell(p, late[k], x, palette[k], Align::Left);
            x += wdt + gap;
        }
        let mut x = cx - center_w / 2.0 - gap;
        for k in 1..=5 {
            let wdt = cell(p, early[k], x, palette[k], Align::Right);
            x -= wdt + gap;
        }
    }

    fn port_hiterror(&self, p: &mut P, t: f64, live: &Live) {
        let tx = &self.text;
        let w = &self.sim.windows;
        let px = 1.125f32 * live.num("width", 1.0);
        let cx = 360.0;
        let bar = 74.0;
        let edges = [w.max, w.great, w.good, w.ok, w.meh];
        let cols = [hex("#99ddff"), hex("#47b6eb"), hex("#99ffa0"), hex("#47eb54"), hex("#ebc247")];
        let late_count = if live.get("late50") == "on" { 5 } else { 4 };
        let mut prev = 0.0;
        for i in 0..5 {
            let a = prev as f32 * px;
            let b = (edges[i] as f32 * px).floor();
            let r = if i == 4 { 3.0 } else { 0.0 };
            p.rrect(cx - b, bar - 3.0, b - a, 6.0, r, cols[i]);
            if i < late_count {
                let r = if i == late_count - 1 { 3.0 } else { 0.0 };
                p.rrect(cx + a, bar - 3.0, b - a, 6.0, r, cols[i]);
            }
            prev = edges[i];
        }
        let mut ema = 0.0f64;
        let mut changes: Vec<(f64, f64)> = vec![(-1e9, 0.0)];
        let end = self.sim.judgements.partition_point(|j| j.time <= t);
        for j in &self.sim.judgements[..end] {
            let Some(o) = j.offset else { continue };
            if o > w.ok && late_count == 4 {
                continue;
            }
            let ci = edges.iter().position(|e| o.abs() <= *e).unwrap_or(4);
            let age = t - j.time;
            if age < 3250.0 {
                let grow = ease_out_expo((age / 250.0).min(1.0)) as f32;
                let fade = if age < 250.0 { 1.0 } else { 1.0 - ((age - 250.0) / 3000.0) as f32 };
                let h = 36.0 * grow;
                p.rrect(cx + o as f32 * px - 2.0, bar - h / 2.0, 4.0, h, 2.0, rgba(cols[ci], fade.clamp(0.0, 1.0) * 0.85));
            }
            ema = ema * 0.9 + o * 0.1;
            changes.push((j.time, ema));
        }
        p.shadow(cx - 2.0, bar - 12.0, 4.0, 24.0, 2.0, 5.0, [0, 0, 0, 255]);
        p.rrect(cx - 2.0, bar - 12.0, 4.0, 24.0, 2.0, WHITE);
        let m = smooth(&changes, t, 800.0, ease_out_quint);
        let ax = cx + m as f32 * px;
        let ay = 48.0;
        let chev = |q: &mut P, c: [u8; 4], d: f32| {
            q.line_path(&[(ax - 6.0, ay - 3.0 + d), (ax, ay + 3.0 + d), (ax + 6.0, ay - 3.0 + d)], 2.2, c, None);
        };
        if live.on("arrow") {
            chev(p, [0, 0, 0, 160], 1.0);
            chev(p, WHITE, 0.0);
        }
        if !live.on("ur") {
            return;
        }
        let ur = self.count_up(t, 1000.0, &|x| (self.sim.snapshot_at(x).ur * 100.0).round() / 100.0);
        let _ = live;
        p.ft_glow(tx, Face::Roboto, &format!("UR: {ur:.2}"), cx, 8.0, 24.0, WHITE, Align::Center, [0, 0, 0, 255], 5.0, 0.0);
    }

    fn port_pp(&self, p: &mut P, t: f64, live: &Live) {
        let tx = &self.text;
        let accent = live.accent("accent", hex("#4db8ff"));
        let (w, h) = (380.0, 270.0);
        let bg = (live.num("bg", 20.0).clamp(0.0, 100.0) / 100.0 * 255.0) as u8;
        if bg > 0 {
            p.rrect(0.0, 0.0, w, h, 8.0, [33, 33, 33, bg]);
        }
        p.ft(tx, Face::Comfortaa, "pp", 16.0, 9.0, 16.0, WHITE, Align::Left);
        let shown = self.count_up(t, 400.0, &|x| self.live(x).pp);
        p.ft(tx, Face::ComfortaaBold, &format!("{shown:.2}"), 16.0, 32.0, 32.0, WHITE, Align::Left);
        let (gx0, gx1, gy0, gy1) = (19.2f32, 332.0f32, 76.0f32, 238.0f32);
        let (gw, gh) = (gx1 - gx0, gy1 - gy0);
        let n = (self.map.notes.len()
            + if self.mods & crate::osu::replay::MOD_SCORE_V2 != 0 {
                self.map.notes.iter().filter(|n| n.is_long()).count()
            } else {
                0
            }) as u32;
        let pp_acc = |a: f64| -> f64 {
            let good = ((3.0 * n as f64 * (1.0 - a)).round() as u32).min(n);
            crate::game::pp::mania_pp(self.stars, [n - good, 0, good, 0, 0, 0], self.mods)
        };
        let max_pp = pp_acc(1.0).max(1.0);
        let yv = |v: f64| gy0 + 2.0 + (gh - 4.0) * (1.0 - (v / max_pp).clamp(0.0, 1.2) as f32);
        for a in [98, 96, 94, 92, 90].into_iter().filter(|_| live.on("guides")) {
            let v = pp_acc(a as f64 / 100.0);
            let next = pp_acc((a + 2) as f64 / 100.0);
            let top = yv(next);
            let bottom = yv(v);
            let op = {
                let s = 0.4 + (a as f32 - 90.0) / 10.0 * 0.6;
                1.0 - ((s * std::f32::consts::FRAC_PI_2).cos())
            };
            p.rrect(gx0, top, gw, (bottom - top).max(0.0), 0.0, [114, 114, 114, (127.0 * op) as u8]);
            if bottom - top > 14.0 {
                p.ft(tx, Face::ComfortaaBold, &format!("{a}%"), gx0 + 4.0, top + 2.4, 8.0, rgba(WHITE, op), Align::Left);
            }
        }
        let first = self.map.first_time() as f64;
        let last = (self.map.last_time() as f64).max(first + 1.0);
        let xt = |time: f64| gx0 + gw * ((time - first) / (last - first)).clamp(0.0, 1.0) as f32;
        let now_x = xt(t);
        p.rrect(now_x - 0.8, gy0, 1.6, gh, 0.0, [255, 255, 255, 26]);
        let mut pts = vec![(gx0, yv(0.0))];
        let mut time = first;
        while time < t {
            pts.push((xt(time), yv(self.live(time).pp)));
            time += (last - first) * 4.0 / gw as f64;
        }
        pts.push((now_x, yv(live.pp)));
        let mut area = pts.clone();
        area.push((now_x, gy1));
        area.push((gx0, gy1));
        p.area_path(&area, [255, 255, 255, 51]);
        p.line_path(&pts, 2.0, accent, None);
        let judged: u32 = live.snap.counts.iter().sum();
        let mut ach = live.snap.counts;
        ach[0] += n.saturating_sub(judged);
        let achievable = crate::game::pp::mania_pp(self.stars, ach, self.mods);
        let pred_y = yv(achievable);
        p.line_path(&[(now_x, yv(live.pp)), (gx1, pred_y)], 2.0, rgba(accent, 0.5), Some((6.0, 4.0, now_x)));
        p.circle(now_x, yv(live.pp), 3.0, accent);
        let pink = [232, 167, 255, 255];
        let fc_y = yv(live.pp_fc);
        p.line_path(&[(gx0, fc_y), (gx1, fc_y)], 1.6, pink, Some((4.0, 3.0, 0.0)));
        p.rrect(gx1, fc_y - 7.0, 32.0, 14.0, 0.0, pink);
        p.ft_mid(tx, Face::ComfortaaBold, &format!("{:.1}", live.pp_fc), gx1 + 4.0, fc_y, 8.0, [0, 0, 0, 255], Align::Left);
        p.line_path(&[(gx0, pred_y), (gx1, pred_y)], 1.6, accent, None);
        p.rrect(gx1, pred_y - 7.0, 32.0, 14.0, 0.0, accent);
        p.ft_mid(tx, Face::ComfortaaBold, &format!("{achievable:.1}"), gx1 + 4.0, pred_y, 8.0, [0, 0, 0, 255], Align::Left);
        p.ft_mid(tx, Face::ComfortaaBold, &format!("{:.2}", max_pp), gx1 + 4.0, gy0, 8.0, [216, 216, 216, 255], Align::Left);
        p.ft_mid(tx, Face::ComfortaaBold, &format!("{:.2}", max_pp / 2.0), gx1 + 4.0, gy0 + gh / 2.0, 8.0, [216, 216, 216, 128], Align::Left);
        let colors = [(3usize, [202, 234, 255, 255]), (4, [255, 244, 142, 255]), (5, [255, 143, 160, 255])];
        let end = self.sim.judgements.partition_point(|j| j.time <= t);
        for j in &self.sim.judgements[..end] {
            let k = j.kind.index();
            let Some((_, c)) = colors.iter().find(|(i, _)| *i == k) else { continue };
            let x = xt(j.time);
            let age = ((t - j.time) / 500.0).clamp(0.0, 1.0) as f32;
            let hh = gh * 0.1 * age;
            if k == 5 {
                p.rrect(x - 0.8, gy0, 1.6, gh + 8.0, 0.0, rgba(*c, 0.4 * age));
            }
            p.rrect(x - 1.6, gy1 + 8.0 - hh, 3.2, hh, 1.6, rgba(*c, age));
        }
        let trend = self.live((t - 1000.0).max(first)).pp;
        let prog = ((live.pp - trend) / (max_pp * 0.05)).clamp(-1.0, 1.0) as f32;
        p.rrect(gx0 - 3.2, gy0, 3.2, gh + 2.0, 0.0, [54, 54, 54, 255]);
        let mid = gy0 + gh / 2.0;
        if prog > 0.0 {
            p.rrect(gx0 - 3.2, mid - gh / 2.0 * prog, 3.2, gh / 2.0 * prog, 0.0, [151, 255, 91, 255]);
        } else if prog < 0.0 {
            p.rrect(gx0 - 3.2, mid, 3.2, gh / 2.0 * -prog, 0.0, [255, 63, 102, 255]);
        }
        let legends: [(&str, [u8; 4]); 5] = [
            ("100", [202, 234, 255, 255]),
            ("50", [255, 244, 142, 255]),
            ("miss", [255, 143, 160, 255]),
            ("pp if fc", pink),
            ("max achievable pp", accent),
        ];
        let mut lx = gx0 - 3.2;
        let ly = gy1 + 8.0 + 8.0;
        for (label, c) in legends.into_iter().filter(|_| live.on("legend")) {
            p.circle(lx + 4.0, ly - 0.8, 4.0, c);
            p.ft_mid(tx, Face::Comfortaa, label, lx + 12.0, ly, 8.0, c, Align::Left);
            lx += 12.0 + p.measure(tx, Face::Comfortaa, label, 8.0) + 8.0;
        }
    }

    fn port_usercard(&self, p: &mut P, t: f64, live: &Live) {
        let tx = &self.text;
        let status_key = match live.get("status") { "" => "playing", s => s };
        let status = hex(match status_key {
            "idle" => "#0f1e4b",
            "spectating" => "#3d2e6b",
            "multiplayer" => "#bea51e",
            "modding" => "#2e6b33",
            "editing" => "#92383b",
            _ => "#2e576b",
        });
        let w = 420.0;
        let prof_arc = self.profile();
        let prof = prof_arc.as_deref();
        self.cached_layer(p, &format!("usercard_bg_{status_key}"), 0.0, 0.0, w, 112.0, |q| {
            q.rrect(0.0, 52.0, w, 56.0, 12.0, status);
            q.shadow(0.0, 2.0, w, 68.0, 12.0, 4.0, [0, 0, 0, 64]);
            q.rrect(0.0, 0.0, w, 68.0, 12.0, status);
            let cover = prof.and_then(|pr| pr.cover.as_ref()).or_else(|| if prof.is_none() { self.port_bg() } else { None });
            if let Some(bg) = cover {
                q.cover(bg, 0.0, 0.0, w, 68.0, 12.0, 1.0);
            }
            q.rrect(0.0, 0.0, w, 68.0, 12.0, [0, 0, 0, 128]);
            if let Some(pr) = prof {
                let c = if pr.data.colour.starts_with('#') { Some(hex(&pr.data.colour)) } else { None };
                if let Some(c) = c {
                    q.grad(0.0, 0.0, 160.0, 68.0, 12.0, &[(0.0, c), (1.0, rgba(c, 0.0))], 90.0);
                }
            }
        });
        let name = match prof {
            Some(pr) => pr.data.username.clone(),
            None if self.opts.player.trim().is_empty() => "Guest".to_string(),
            None => self.opts.player.clone(),
        };
        match prof.and_then(|pr| pr.avatar.as_ref()) {
            Some(av) => {
                let saved = p.alpha;
                p.cover(av, 4.0, 4.0, 60.0, 60.0, 8.0, 1.0);
                p.alpha = saved;
            }
            None => {
                let seed = name.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
                let (r, g, b) = hsl((seed % 360) as f32, 0.45, 0.42);
                p.rrect(4.0, 4.0, 60.0, 60.0, 8.0, [r, g, b, 255]);
                let initial: String = name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into());
                p.ft_mid(tx, Face::ComfortaaBold, &initial, 34.0, 35.0, 30.0, WHITE, Align::Center);
            }
        }
        let title = prof
            .map(|pr| if !pr.data.title.is_empty() { pr.data.title.clone() } else { pr.data.groups.first().map(|g| g.name.clone()).unwrap_or_default() })
            .unwrap_or_default();
        let mx = 72.0;
        let (name_y, badge_y) = if title.is_empty() { (13.5, 36.0) } else { (8.0, 42.0) };
        p.ft_glow(tx, Face::ComfortaaBold, &name, mx, name_y, 16.0, WHITE, Align::Left, [0, 0, 0, 128], 2.0, 0.0);
        if !title.is_empty() {
            p.ft_glow(tx, Face::ComfortaaBold, &title, mx, name_y + 18.0, 12.0, WHITE, Align::Left, [0, 0, 0, 128], 2.0, 0.0);
        }
        let mut bx = mx;
        if let Some(pr) = prof {
            if let Some(flag) = &pr.flag {
                p.clip(bx, badge_y, 22.2, 16.0, |q| q.cover(flag, bx, badge_y, 22.2, 16.0, 4.0, 1.0));
                bx += 22.2 + 4.0;
            } else if !pr.data.country_code.is_empty() {
                p.rrect(bx, badge_y, 24.0, 16.0, 4.0, [0, 0, 0, 120]);
                p.ft_mid(tx, Face::ComfortaaBold, &pr.data.country_code, bx + 12.0, badge_y + 8.0, 10.0, WHITE, Align::Center);
                bx += 28.0;
            }
            if let Some(team) = &pr.team {
                p.rrect(bx, badge_y, 32.0, 16.0, 4.0, hex("#333333"));
                p.icon(team, bx, badge_y, 32.0, 16.0);
                bx += 32.0 + 4.0;
            }
            for g in &pr.data.groups {
                let gw = p.measure(tx, Face::ComfortaaBold, &g.identifier, 12.0) + 16.0;
                p.rrect(bx, badge_y - 2.0, gw, 20.0, 10.0, [23, 28, 26, 191]);
                let gc = if g.colour.starts_with('#') { hex(&g.colour) } else { WHITE };
                p.ft_mid(tx, Face::ComfortaaBold, &g.identifier, bx + 8.0, badge_y + 8.0, 12.0, gc, Align::Left);
                bx += gw + 4.0;
            }
            if pr.data.supporter {
                p.rrect(bx, badge_y, 40.0, 16.0, 8.0, hex("#EB549C"));
                heart(p, bx + 20.0, badge_y + 8.0, 4.8, WHITE);
            }
            let (hx, hy) = (391.0, 34.0);
            hexagon(p, hx, hy, 22.0, 3.0, tier_colours(pr.data.global_rank).0);
            p.ft_mid(tx, Face::ComfortaaBold, &pr.data.level.to_string(), hx, hy + 1.0, 14.0, WHITE, Align::Center);
        } else {
            p.ft(tx, Face::ComfortaaBold, "osu!mania", mx, badge_y, 12.0, rgba(WHITE, 0.85), Align::Left);
        }
        mania_icon(p, 34.0, 88.0, 12.0, mix(status, WHITE, 0.8));
        let rel = ((t - self.start) / self.rate).max(0.0);
        let phase = (rel / 10000.0).floor() as i64;
        let into = rel - phase as f64 * 10000.0;
        let showing_status = prof.is_none() || phase % 2 == 0;
        let (status_a, items_a) = if prof.is_none() || live.get("show") == "status" {
            (1.0f32, 0.0f32)
        } else if live.get("show") == "stats" {
            (0.0, 1.0)
        } else {
            let first = phase == 0;
            let out = (1.0 - (into / 600.0)).clamp(0.0, 1.0) as f32;
            let inn = ((into - 600.0) / 600.0).clamp(0.0, 1.0) as f32;
            if showing_status {
                (if first { 1.0 } else { inn }, if first { 0.0 } else { out })
            } else {
                (out, inn)
            }
        };
        if status_a > 0.0 {
            let saved = p.alpha;
            p.alpha *= status_a;
            let hl = mix(status, WHITE, 0.8);
            let mid = mix(status, WHITE, 0.5);
            let rest = format!(" {} - {} [{}]", self.map.artist, self.map.title, self.map.version);
            let pw = p.measure(tx, Face::ComfortaaBold, "Playing", 12.0);
            p.ft_mid(tx, Face::ComfortaaBold, "Playing", 72.0, 88.0, 12.0, hl, Align::Left);
            let max = w - 72.0 - pw - 6.0;
            let mut text = rest.clone();
            while p.measure(tx, Face::ComfortaaBold, &text, 12.0) > max && text.chars().count() > 4 {
                let keep = text.chars().count() - 2;
                text = text.chars().take(keep).collect::<String>().trim_end_matches('…').to_string() + "…";
            }
            p.ft_mid(tx, Face::ComfortaaBold, &text, 72.0 + pw, 88.0, 12.0, mid, Align::Left);
            p.alpha = saved;
        }
        if let (Some(pr), true) = (prof, items_a > 0.0) {
            let saved = p.alpha;
            p.alpha *= items_a;
            let label = mix(status, WHITE, 0.7);
            let rank = pr.data.global_rank.map(|r| format!("#{}", group_digits(r))).unwrap_or_else(|| "-".into());
            let (c1, c2) = tier_colours(pr.data.global_rank);
            let rows = 10;
            for r in 0..rows {
                let k = r as f32 / (rows - 1) as f32;
                let c = mix(c1, c2, k);
                let y0 = 79.0 + r as f32 * 2.0;
                p.clip(72.0, y0, 164.0, if r == rows - 1 { 12.0 } else { 2.0 }, |q| {
                    q.ft_mid(tx, Face::ComfortaaBold, &rank, 73.0, 89.0, 20.0, c, Align::Left);
                });
            }
            p.clip(72.0, 74.0, 164.0, 5.0, |q| {
                q.ft_mid(tx, Face::ComfortaaBold, &rank, 73.0, 89.0, 20.0, c1, Align::Left);
            });
            let items = [
                ("pp", group_digits(pr.data.pp.round() as u64)),
                ("accuracy", format!("{:.2}%", pr.data.accuracy)),
            ];
            for (k, (l, v)) in items.iter().enumerate() {
                let x = 72.0 + 164.0 + 8.0 + k as f32 * 90.0;
                p.ft(tx, Face::Comfortaa, l, x, 77.0, 10.0, label, Align::Left);
                p.ft(tx, Face::ComfortaaBold, v, x, 90.0, 12.0, WHITE, Align::Left);
            }
            p.alpha = saved;
        }
    }

    fn port_btmc(&self, p: &mut P, t: f64, live: &Live) {
        let tx = &self.text;
        let outline = live.accent("outline", hex("#F3F589"));
        let (g1, g2, dashed) = match live.get("theme") {
            "purple" => (hex("#3b1d60"), hex("#1d0745"), hex("#5a2582")),
            "red" => (hex("#601d2a"), hex("#450712"), hex("#82253a")),
            "green" => (hex("#1d6038"), hex("#07451e"), hex("#25824a")),
            "dark" => (hex("#2a2a2a"), hex("#111111"), hex("#444444")),
            _ => (hex("#1D3860"), hex("#072045"), hex("#254982")),
        };
        let (x0, y0, w, h) = (100.0f32, 0.0f32, 570.0f32, 92.0f32);
        let bw = 4.8;
        let beat = self.map.beat_length_at(t).max(1.0) / self.rate;
        let phase = (((t - self.map.timing.first().map(|tp| tp.time).unwrap_or(0.0)) / self.rate / beat).rem_euclid(1.0)) as f32;
        let glow = if phase < 0.25 { 20.0 - 20.0 * phase } else if phase < 0.75 { 15.0 - 30.0 * (phase - 0.25) } else { 20.0 * (phase - 0.75) };
        if glow > 0.5 && live.on("glow") {
            let saved = p.alpha;
            p.alpha *= glow / 20.0;
            self.cached_layer(p, &format!("btmc_glow_{:?}", outline), x0 - 40.0, y0 - 30.0, w + 80.0, 150.0, |q| {
                q.shadow(x0, y0 + 13.5, w, 65.0, 15.0, 20.0, rgba(outline, 0.9));
            });
            p.alpha = saved;
        }
        let mods: Vec<&str> = {
            let mut v = Vec::new();
            for (short, _) in &self.mod_icons {
                v.push(short.as_str());
            }
            v
        };
        if !mods.is_empty() && live.on("mods") {
            p.rrect(10.0, 14.0, 110.0, 70.0, 12.0, g2);
            p.rrect(10.0, 14.0, 110.0, 70.0, 12.0, [0, 0, 0, 0]);
            p.ft(tx, Face::Baloo, "Mods", 28.0, 20.0, 16.0, WHITE, Align::Left);
            p.ft(tx, Face::Baloo, &mods.join(" "), 28.0, 46.0, 11.2, outline, Align::Left);
        }
        p.rrect(x0, y0, w, h, 15.0, outline);
        p.grad(x0 + bw, y0 + bw, w - bw * 2.0, h - bw * 2.0, 10.2, &[(0.0, g1), (1.0, g2)], 180.0);
        let iw = w - bw * 2.0;
        let lw = iw * 0.6;
        let (ix, iy, ih) = (x0 + bw, y0 + bw, h - bw * 2.0);
        if let Some(bg) = self.port_bg() {
            p.clip(ix, iy, lw, ih, |q| {
                q.cover(bg, ix, iy - ih * 0.3, lw, ih * 1.6, 0.0, 1.0);
                q.rrect(ix, iy, lw, ih, 0.0, [0, 0, 0, 153]);
            });
        }
        let title = format!("{} - {}", self.map.artist, self.map.title);
        let tw = p.measure(tx, Face::Baloo, &title, 19.2);
        let avail = lw - 9.6;
        let shift = if tw > avail {
            let cyc = ((t / 8000.0) % 1.0) as f32;
            -(tw + 20.0) * cyc
        } else {
            0.0
        };
        p.clip(ix + 4.8, iy + 2.0, avail, 26.0, |q| {
            q.ft(tx, Face::Baloo, &title, ix + 4.8 + shift, iy + 4.8, 19.2, WHITE, Align::Left);
            if tw > avail {
                q.ft(tx, Face::Baloo, &title, ix + 4.8 + shift + tw + 20.0, iy + 4.8, 19.2, WHITE, Align::Left);
            }
        });
        p.clip(ix + 4.8, iy + 24.0, avail, 20.0, |q| {
            q.ft(tx, Face::BalooMedium, &self.map.version, ix + 4.8, iy + 25.0, 16.0, hex("#c2c2c2"), Align::Left);
        });
        let sr_w = lw * 0.25;
        let sr_c = diff_colour(self.stars);
        let sr_text = if self.stars >= 6.5 { hex("#ffdd55") } else { [0, 0, 0, 255] };
        let sry = iy + ih - 4.8 - 27.0;
        p.shadow(ix + 4.8, sry, sr_w, 27.0, 5.4, 6.0, [0, 0, 0, 178]);
        p.rrect(ix + 4.8, sry, sr_w, 27.0, 5.4, sr_c);
        p.ft_mid(tx, Face::Baloo, &format!("{:.2}", self.stars), ix + 4.8 + sr_w * 0.36, sry + 15.0, 17.6, sr_text, Align::Center);
        p.star(ix + 4.8 + sr_w * 0.76, sry + 13.5, 8.0, sr_text);
        let stats = [
            ("BPM", format!("{}", self.bpm_at(t).round())),
            ("CS", format!("{}", self.map.keys)),
            ("AR", "0".to_string()),
            ("OD", trim(self.map.od)),
            ("HP", trim(self.map.hp)),
        ];
        let mut sx = ix + lw - 4.8 - 5.0 * 40.0 + 4.0;
        for (label, value) in stats.iter() {
            p.ft(tx, Face::Baloo, label, sx + 16.0, iy + ih - 34.0, 14.4, WHITE, Align::Center);
            p.ft(tx, Face::Baloo, value, sx + 16.0, iy + ih - 21.0, 14.4, WHITE, Align::Center);
            sx += 40.0;
        }
        let rx = ix + lw;
        let rw = iw - lw;
        dashed_v(p, rx, iy, ih, dashed);
        let hit_h = ih * 0.6;
        dashed_h(p, rx + 3.0, iy + hit_h, rw - 3.0, dashed);
        let cols = [hex("#6EF063"), hex("#F0E263"), hex("#F06363")];
        let idx = [3usize, 4, 5];
        for i in 0..3 {
            let cx = rx + 3.0 + (rw - 3.0) * (i as f32 + 1.0) / 4.0;
            let k = idx[i];
            let (old, new, prog) = self.change_progress(t, 300.0, &|x| format!("{}", self.sim.snapshot_at(x).counts[k]));
            p.odometer(tx, Face::Baloo, &old, &new, prog, cx, iy + 8.0, 22.4, WHITE, Align::Center);
            p.shadow(cx - 16.0, iy + 34.0, 32.0, 7.0, 4.0, 4.0, [0, 0, 0, 128]);
            p.rrect(cx - 16.0, iy + 34.0, 32.0, 7.0, 4.0, cols[i]);
        }
        let py = iy + hit_h + (ih - hit_h) / 2.0;
        let cur = format!("{}pp", self.count_up(t, 500.0, &|x| self.live(x).pp.round()).round());
        let fc = format!("{}pp", live.pp_fc.round());
        p.ft_mid(tx, Face::Baloo, &cur, rx + rw * 0.25, py + 1.0, 16.0, WHITE, Align::Center);
        p.ft_mid(tx, Face::Baloo, "/", rx + rw * 0.5, py + 1.0, 16.0, WHITE, Align::Center);
        p.ft_mid(tx, Face::Baloo, &fc, rx + rw * 0.75, py + 1.0, 16.0, WHITE, Align::Center);
        if !live.on("graph") {
            return;
        }
        let (gx, gy, gw, gh) = (107.0f32, h + 8.0, 549.0f32, 64.0f32);
        let first = self.map.first_time() as f64;
        let bins = self.nps.len().max(1);
        let mut vals: Vec<f32> = self.nps.iter().map(|v| *v as f32).collect();
        let win = (bins / 60).max(1);
        let sm: Vec<f32> = (0..vals.len())
            .map(|i| {
                let a = i.saturating_sub(win);
                let b = (i + win + 1).min(vals.len());
                vals[a..b].iter().sum::<f32>() / (b - a) as f32
            })
            .collect();
        vals = sm;
        let mx = vals.iter().cloned().fold(1.0f32, f32::max);
        let graph = hex("#2A8270");
        let pts: Vec<(f32, f32)> = vals
            .iter()
            .enumerate()
            .map(|(i, v)| (gx + gw * i as f32 / (bins.max(2) - 1) as f32, gy + gh * (v / mx)))
            .collect();
        let mut area = vec![(gx, gy)];
        area.extend(pts.iter().cloned());
        area.push((gx + gw, gy));
        p.area_path(&area, rgba(graph, 0.35));
        let prog = ((t - first) / ((self.map.last_time() as f64 - first).max(1.0))).clamp(0.0, 1.0) as f32;
        p.clip(gx - 2.0, gy - 2.0, gw * prog + 2.0, gh + 4.0, |q| {
            q.area_path(&area, rgba(graph, 0.85));
            q.line_path(&pts, 1.5, mix(graph, WHITE, 0.35), None);
        });
    }

    fn port_bpm(&self, p: &mut P, t: f64, live: &Live) {
        let tx = &self.text;
        let (px, py, pw, ph) = (10.0f32, 10.0f32, 960.0f32, 410.0f32);
        self.cached_layer(p, "bpm_panel", 0.0, 0.0, 980.0, 480.0, |q| {
            q.shadow(px, py + 18.0, pw, ph, 8.0, 42.0, [0, 0, 0, 82]);
            q.grad(px, py, pw, ph, 8.0, &[(0.0, [18, 22, 29, 235]), (1.0, [10, 12, 16, 189])], 180.0);
            q.line_path(&[(px + 8.0, py), (px + pw - 8.0, py)], 1.0, [255, 255, 255, 36], None);
        });
        let text = hex("#f4f7fb");
        let muted = [244, 247, 251, 163];
        let title = format!("{} - {} [{}]", self.map.artist, self.map.title, self.map.version);
        p.ft(tx, Face::Roboto, &title, px + 18.0, py + 16.0, 18.0, text, Align::Left);
        let first = self.map.first_time() as f64;
        let last = (self.map.last_time() as f64).max(first + 1.0);
        let total = (self.map.last_time() as f64 + 2000.0) / self.rate;
        p.ft(tx, Face::Roboto, &format!("{} / {}", fmt_time(t / self.rate), fmt_time(total)), px + 18.0, py + 16.0 + 22.0, 12.0, muted, Align::Left);
        let player_c = live.accent("player", hex("#34d399"));
        let perfect_c = live.accent("perfect", hex("#facc15"));
        let avg = live.num("average", 5.0).clamp(1.0, 100.0) as usize;
        let cached = self.port_bpm.read().unwrap().get(&avg).cloned();
        let data = cached.unwrap_or_else(|| {
            let mut times: Vec<f64> = self.sim.key_events.iter().filter(|e| e.down).map(|e| e.time as f64).collect();
            times.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let mut grouped: Vec<f64> = Vec::with_capacity(times.len());
            for x in times {
                match grouped.last() {
                    Some(l) if x - *l < 30.0 * self.rate => {}
                    _ => grouped.push(x),
                }
            }
            let player = bpm_points(&grouped, 1000.0, self.rate, avg);
            let mut note_times: Vec<f64> = self.map.notes.iter().map(|n| n.time as f64).collect();
            note_times.sort_by(|a, b| a.partial_cmp(b).unwrap());
            note_times.dedup_by(|a, b| (*a - *b).abs() < 1.0);
            let perfect = bpm_points(&note_times, 1000.0 * self.rate, self.rate, avg);
            let d = std::sync::Arc::new((player, perfect));
            self.port_bpm.write().unwrap().insert(avg, d.clone());
            d
        });
        let (player, perfect) = (&data.0, &data.1);
        let current = player
            .iter()
            .rev()
            .find(|q| q.0 <= t)
            .map(|q| if t - q.0 > 1000.0 * self.rate { 0.0 } else { q.1 })
            .unwrap_or(0.0);
        let right = px + pw - 18.0;
        p.ft_mid(tx, Face::Roboto, "Perfect", right, py + 16.0 + 11.0, 14.0, text, Align::Right);
        let perf_w = p.measure(tx, Face::Roboto, "Perfect", 14.0);
        p.shadow(right - perf_w - 12.0, py + 22.0, 10.0, 10.0, 5.0, 12.0, perfect_c);
        p.circle(right - perf_w - 7.0, py + 27.0, 5.0, perfect_c);
        let vx = right - perf_w - 30.0;
        let val = format!("{}", current.round());
        p.ft_mid(tx, Face::Roboto, &val, vx, py + 16.0 + 11.0, 22.0, text, Align::Right);
        let vw = p.measure(tx, Face::Roboto, &val, 22.0).max(32.0);
        p.ft_mid(tx, Face::Roboto, "Player", vx - vw - 7.0, py + 16.0 + 11.0, 14.0, text, Align::Right);
        let pl_w = p.measure(tx, Face::Roboto, "Player", 14.0);
        let dot_x = vx - vw - 7.0 - pl_w - 12.0;
        p.shadow(dot_x - 5.0, py + 22.0, 10.0, 10.0, 5.0, 12.0, player_c);
        p.circle(dot_x, py + 27.0, 5.0, player_c);
        let (cx0, cy0) = (px + 18.0, py + 16.0 + 50.0);
        let (cw, ch) = (pw - 36.0, ph - 16.0 - 18.0 - 50.0);
        let (pl, pr, pt, pb) = (48.0f32, 16.0f32, 14.0f32, 34.0f32);
        let (gx, gy, gw, gh) = (cx0 + pl, cy0 + pt, cw - pl - pr, ch - pt - pb);
        let secs = live.num("window", 15.0);
        let window = if secs <= 0.0 { f64::MAX } else { secs as f64 * 1000.0 * self.rate };
        let (vs, ve) = if window >= last - first {
            (first, last)
        } else {
            let end = (t + window * 0.15).clamp(first + window, last);
            (end - window, end)
        };
        let xt = |time: f64| gx + gw * ((time - vs) / (ve - vs)).clamp(0.0, 1.0) as f32;
        let ymax = {
            let m = perfect.iter().map(|q| q.1).fold(0.0f64, f64::max) * 1.04;
            ((m / 50.0).ceil() * 50.0).max(150.0)
        };
        let yb = |b: f64, clamp: bool| {
            let r = if clamp { (b / ymax).clamp(0.0, 1.0) } else { (b / ymax).max(0.0) };
            gy + gh - gh * (r.powf(2.0) as f32)
        };
        let grid = hex("#303641");
        let label = hex("#cbd5e1");
        let mut v = (ymax / 50.0).floor() * 50.0;
        while v >= 0.0 {
            let y = yb(v, true);
            p.line_path(&[(gx, y), (gx + gw, y)], 1.0, grid, None);
            p.ft_mid(tx, Face::Roboto, &format!("{}", v as i64), cx0 + 8.0, y, 12.0, label, Align::Left);
            v -= 50.0;
        }
        for i in 0..=5 {
            let x = gx + gw / 5.0 * i as f32;
            p.line_path(&[(x, gy), (x, gy + gh)], 1.0, grid, None);
        }
        let mx = xt(t);
        p.line_path(&[(mx, gy), (mx, gy + gh)], 1.0, WHITE, Some((6.0, 7.0, 0.0)));
        let visible = |pts: &[(f64, f64)]| -> Vec<(f32, f32)> {
            let mut out = Vec::new();
            let mut prev: Option<(f64, f64)> = None;
            for q in pts {
                if q.0 < vs {
                    prev = Some(*q);
                    continue;
                }
                if q.0 > ve {
                    if !out.is_empty() {
                        out.push((xt(q.0), yb(q.1, false)));
                    }
                    break;
                }
                if out.is_empty() {
                    if let Some(pq) = prev {
                        out.push((xt(pq.0), yb(pq.1, false)));
                    }
                }
                out.push((xt(q.0), yb(q.1, false)));
            }
            out
        };
        let perf_line = visible(perfect);
        p.clip(gx, gy - 4.0, gw, gh + 8.0, |q| q.line_path(&perf_line, 2.0, perfect_c, None));
        let played: Vec<(f64, f64)> = player.iter().filter(|q| q.0 <= t).cloned().collect();
        let pl_line = visible(&played);
        p.clip(gx, gy - 4.0, gw, gh + 8.0, |q| q.line_path(&pl_line, 3.0, player_c, None));
        let axis = hex("#6b7280");
        p.line_path(&[(gx, gy), (gx, gy + gh)], 1.0, axis, None);
        p.line_path(&[(gx, gy + gh), (gx + gw, gy + gh)], 1.0, axis, None);
        p.ft_mid(tx, Face::Roboto, "BPM", gx + 6.0, cy0 + 6.0, 12.0, label, Align::Left);
        p.ft_mid(tx, Face::Roboto, &fmt_time(ve / self.rate), gx + gw, gy + gh + 20.0, 12.0, label, Align::Right);
        p.ft_mid(tx, Face::Roboto, &fmt_time(vs / self.rate), gx, gy + gh + 20.0, 12.0, label, Align::Left);
    }
}

fn bpm_points(times: &[f64], idle: f64, rate: f64, avg: usize) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut samples: Vec<f64> = Vec::new();
    for w in times.windows(2) {
        let dt = w[1] - w[0];
        if dt <= 0.0 {
            continue;
        }
        let real = dt / rate;
        let raw = (60000.0 / real).round();
        let b = (raw / 4.0).round();
        if !(b > 0.0 && b < 1200.0) {
            continue;
        }
        if dt > idle {
            samples.clear();
            out.push((w[0] + idle, 0.0));
        }
        samples.push(b);
        if samples.len() > avg {
            samples.remove(0);
        }
        let avg = (samples.iter().sum::<f64>() / samples.len() as f64).round();
        match out.last_mut() {
            Some(last) if (w[1] - last.0).abs() < 35.0 => last.1 = avg,
            _ => out.push((w[1], avg)),
        }
    }
    out
}

fn trim(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if r.fract() == 0.0 {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

fn hsl(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h / 60.0) as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (((r + m) * 255.0) as u8, ((g + m) * 255.0) as u8, ((b + m) * 255.0) as u8)
}

fn mania_icon(p: &mut P, cx: f32, cy: f32, r: f32, c: [u8; 4]) {
    p.circle(cx, cy, r, c);
    let bar_w = r * 0.22;
    for (i, hgt) in [0.9f32, 1.3, 0.9].iter().enumerate() {
        let x = cx - r * 0.45 + i as f32 * r * 0.45 - bar_w / 2.0;
        p.rrect(x, cy - r * hgt * 0.5, bar_w, r * hgt, bar_w / 2.0, [30, 50, 60, 255]);
    }
}

fn dashed_v(p: &mut P, x: f32, y: f32, h: f32, c: [u8; 4]) {
    p.line_path(&[(x + 1.5, y), (x + 1.5, y + h)], 3.0, c, Some((6.0, 4.0, 0.0)));
}

fn dashed_h(p: &mut P, x: f32, y: f32, w: f32, c: [u8; 4]) {
    p.line_path(&[(x, y + 1.5), (x + w, y + 1.5)], 3.0, c, Some((6.0, 4.0, 0.0)));
}

fn group_digits(v: u64) -> String {
    let s = v.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn tier_colours(rank: Option<u64>) -> ([u8; 4], [u8; 4]) {
    let Some(r) = rank else {
        return (hex("#bab3ab"), hex("#bab3ab"));
    };
    let pct = r as f64 / 870000.0 * 100.0;
    let (a, b) = if r <= 100 {
        ("#ffe600", "#ed82ff")
    } else if pct <= 0.05 {
        ("#97dcff", "#ed82ff")
    } else if pct <= 0.15 {
        ("#d9f8d3", "#a0cf96")
    } else if pct <= 0.5 {
        ("#a8f0ef", "#52e0df")
    } else if pct <= 1.5 {
        ("#f0e4a8", "#e0c952")
    } else if pct <= 5.0 {
        ("#e0e0eb", "#a3a3c2")
    } else if pct <= 15.0 {
        ("#b88f7a", "#855c47")
    } else {
        ("#bab3ab", "#bab3ab")
    };
    (hex(a), hex(b))
}

fn hexagon(p: &mut P, cx: f32, cy: f32, r: f32, width: f32, c: [u8; 4]) {
    let mut pts = Vec::new();
    for i in 0..=6 {
        let a = std::f32::consts::PI / 3.0 * i as f32 - std::f32::consts::FRAC_PI_2;
        pts.push((cx + a.cos() * r, cy + a.sin() * r));
    }
    p.line_path(&pts, width, c, None);
}

fn heart(p: &mut P, cx: f32, cy: f32, r: f32, c: [u8; 4]) {
    p.circle(cx - r * 0.5, cy - r * 0.2, r * 0.55, c);
    p.circle(cx + r * 0.5, cy - r * 0.2, r * 0.55, c);
    p.area_path(&[(cx - r * 1.02, cy), (cx + r * 1.02, cy), (cx, cy + r * 1.05)], c);
}
