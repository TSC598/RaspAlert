use crate::i18n::{LANGS, fill, tr};
use crate::mapdata::{MapData, Poly, inv_merc, merc};
use crate::quake::{self, Ctl, EVENT_PAGE, Event, Got, Msg, SITE, Shared, in_area};
use crate::settings::{self, Settings, quiet_hours};
use crate::{sound, tts};
use chrono::{DateTime, FixedOffset, Local, Utc};
use egui::epaint::{Mesh, Vertex};
use egui::{
    Align, Align2, Color32, CornerRadius, FontFamily, FontId, Frame, Layout, Margin, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, TextureHandle, Vec2, pos2, vec2,
};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub const SIDE_W: f32 = 340.0;
const INSET_W: f32 = 280.0;
const INSET_H: f32 = 140.0;
const CARD_W: f32 = 440.0;

const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
pub const BG: Color32 = hex(0x00172a);
const SEA: Color32 = hex(0x0a1f35);
const LAND: Color32 = hex(0x16314f);
const LAND_EDGE: Color32 = hex(0x24486f);
const GRID: Color32 = hex(0x10283f);
const BORDER: Color32 = hex(0x2d5078);
const PLATE: Color32 = hex(0xc97b5a);
pub const CARD: Color32 = hex(0x071a2d);
pub const CARD_EDGE: Color32 = hex(0x1f4466);
pub const TEXT: Color32 = hex(0xe9f0f7);
pub const SUB: Color32 = hex(0x8aa6c4);
pub const ACCENT: Color32 = hex(0xe42049);
const CITY: Color32 = hex(0xbfe3ff);
pub const BTN: Color32 = hex(0x0f2a45);
pub const BTN_HOVER: Color32 = hex(0x1d4a75);
const HEAD: Color32 = hex(0x0c2640);
const ERR: Color32 = hex(0xff8a80);
const OK_GREEN: Color32 = hex(0x3ddc97);
const NEW_YELLOW: Color32 = hex(0xffd166);

const DEPTH_CLASSES: [(f64, Color32); 5] = [
    (50.0, hex(0xff5a5f)),
    (100.0, hex(0xff9f43)),
    (250.0, hex(0xffd166)),
    (600.0, hex(0x3ddc97)),
    (1e9, hex(0xc77dff)),
];

fn depth_color(d: f64) -> Color32 {
    DEPTH_CLASSES.iter().find(|(lim, _)| d <= *lim).map(|x| x.1).unwrap_or(DEPTH_CLASSES[4].1)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// ポイントをeguiの単位に換算
fn pt(p: f32) -> f32 {
    p * 4.0 / 3.0
}
fn reg(p: f32) -> FontId {
    FontId::new(pt(p), FontFamily::Proportional)
}
fn bold(p: f32) -> FontId {
    FontId::new(pt(p), FontFamily::Name("bold".into()))
}

#[derive(Clone, Copy)]
struct View {
    clon: f64,
    my: f64,
    span: f64,
    scale: f64,
    rect: Rect,
}

impl View {
    fn xy(&self, lon: f64, y: f64, off: f64) -> Pos2 {
        let c = self.rect.center();
        pos2(
            c.x + ((lon - self.clon + off).to_radians() * self.scale) as f32,
            c.y - ((y - self.my) * self.scale) as f32,
        )
    }
    fn half(&self) -> f64 {
        self.rect.height() as f64 / 2.0 / self.scale
    }
}

struct TtsDraft {
    on: bool,
    new: bool,
    upd: bool,
    quiet: bool,
    lang: String,
    cmd: String,
    edits: HashMap<String, String>,
    new_txt: String,
    upd_txt: String,
}

impl TtsDraft {
    fn from(s: &Settings) -> Self {
        Self {
            on: s.tts,
            new: s.tts_new,
            upd: s.tts_upd,
            quiet: s.tts_quiet,
            lang: s.tts_lang.clone(),
            cmd: s.tts_cmd.clone(),
            edits: HashMap::new(),
            new_txt: tts::template(s, "new", &s.tts_lang),
            upd_txt: tts::template(s, "upd", &s.tts_lang),
        }
    }
    fn keep(&mut self) {
        self.edits.insert(format!("{}_new", self.lang), self.new_txt.trim().to_string());
        self.edits.insert(format!("{}_upd", self.lang), self.upd_txt.trim().to_string());
    }
    fn switch(&mut self, s: &Settings, lang: &str) {
        self.keep();
        self.lang = lang.to_string();
        let get = |kind: &str| {
            self.edits.get(&format!("{lang}_{kind}")).filter(|t| !t.is_empty()).cloned()
                .unwrap_or_else(|| tts::template(s, kind, lang))
        };
        self.new_txt = get("new");
        self.upd_txt = get("upd");
    }
    fn apply(&mut self, s: &Settings) -> Settings {
        self.keep();
        let mut o = s.clone();
        o.tts = self.on;
        o.tts_new = self.new;
        o.tts_upd = self.upd;
        o.tts_quiet = self.quiet;
        o.tts_lang = self.lang.clone();
        // 改行は空白に置き換え、1行のコマンドにする
        o.tts_cmd = self.cmd.replace("\r\n", " ").replace(['\r', '\n'], " ").trim().to_string();
        for (k, v) in &self.edits {
            let (lang, kind) = k.split_once('_').unwrap_or(("ja", "new"));
            if v.is_empty() || v == tts::default_template(lang, kind) {
                o.tts_tpl.remove(k);
            } else {
                o.tts_tpl.insert(k.clone(), v.clone());
            }
        }
        o
    }
}

/// 設定ウィンドウの編集中の値。保存時に反映
struct SettingsDlg {
    d: Settings,
    tts: TtsDraft,
    tab: usize,
    pos: Option<Pos2>,
    /// 直前のフレームで入力欄にフォーカスがあったか
    typing: bool,
}

pub struct App {
    s: Settings,
    map: MapData,
    events: HashMap<String, Event>,
    peaks: HashMap<String, Peak>,
    /// 最後に取得した時刻。Noneなら未取得
    seen: Option<DateTime<Utc>>,
    error_on_map: bool,
    order: Vec<String>,
    cur: Option<Event>,
    view: Option<(f64, f64, f64)>,
    anim_t0: Instant,
    error: Option<String>,
    last_err: Option<String>,
    rx: Receiver<Msg>,
    speech: Sender<Speech>,
    shared: Shared,
    logo: TextureHandle,
    log: Vec<(String, String, &'static str)>,
    dlg: Option<SettingsDlg>,
    /// 検知音の終了時刻
    sound_until: Option<Instant>,
    topmost_until: Option<Instant>,
    cache_key: Option<Vec<u64>>,
    cache: Vec<Shape>,
    scroll_to_cur: bool,
    title_sent: String,
    raise_pending: bool,
    icon: Arc<egui::IconData>,
    /// ICOから読んだアイコン（大・小）
    #[cfg(windows)]
    win_icons: Option<[isize; 2]>,
}

/// 発生からこの時間を過ぎて届いた地震は、一覧に加えるだけで通知しない
const LATE: chrono::Duration = chrono::Duration::hours(3);

/// これまでに受け取った地震の記録
struct Peak {
    /// 最大のマグニチュードと、その発表機関
    peak: (f64, String),
    time: DateTime<Utc>,
    /// 一覧に載せたことがある
    listed: bool,
}

struct Speech {
    cmd: String,
    lang: String,
    text: String,
    /// この時刻まで待つ
    after: Option<Instant>,
}

/// 読み上げが重ならないよう、1件ずつ順に処理する
fn speech_worker(tx: Sender<Msg>, ctx: egui::Context) -> Sender<Speech> {
    let (jobs, rx) = channel::<Speech>();
    std::thread::spawn(move || {
        for j in rx {
            if let Some(t) = j.after {
                std::thread::sleep(t.saturating_duration_since(Instant::now()));
            }
            let log = |key: &str, args: &[(&str, String)], tag| {
                let _ = tx.send(Msg::Log(fill(tr(&j.lang, key), args), tag));
                ctx.request_repaint();
            };
            match tts::speak(&j.cmd, &j.text, || log("log_tts", &[("t", j.text.clone())], "tts")) {
                Ok(()) => {}
                Err(tts::Fail::NoCommand) => log("log_tts_nocmd", &[], "tts"),
                Err(tts::Fail::Start(e)) => log("log_tts_err", &[("e", e)], "err"),
                Err(tts::Fail::Exit(e)) => log("log_tts_exit", &[("e", e)], "err"),
            }
        }
    });
    jobs
}

/// 設定ウィンドウの初期サイズ
const SET_W: f32 = 700.0;
const SET_H: f32 = 640.0;

/// アプリのロゴ。形はtools/make_icon.pyと揃える（dは直径）
fn paint_app_icon(p: &egui::Painter, c: egui::Pos2, d: f32) {
    let k = d / 64.0;
    let (c1, c2, c3) = (Color32::from_rgb(0xe4, 0x20, 0x49), Color32::from_rgb(0xc4, 0x1f, 0x43), Color32::from_rgb(0x96, 0x1c, 0x3c));
    // 内径、外径、開き角、色
    let full: &[(f32, f32, f32, Color32)] = &[(15.2, 18.6, 57.0, c1), (20.4, 23.8, 54.0, c2), (25.6, 29.0, 51.0, c3)];
    let mid: &[(f32, f32, f32, Color32)] = &[(16.0, 20.0, 57.0, c1), (23.5, 27.5, 54.0, c2)];
    let (arcs, w) = if d * p.ctx().pixels_per_point() <= 32.5 { (mid, 5.0) } else { (full, 4.4) };
    p.circle_filled(c, 31.5 * k, Color32::from_rgb(0x00, 0x17, 0x2a));
    for &(a, b, deg, col) in arcs {
        for side in [0.0_f32, 180.0] {
            let pts = (0..=24)
                .map(|i| {
                    let t = (side - deg + deg * i as f32 / 12.0).to_radians();
                    c + egui::vec2(t.cos(), t.sin()) * ((a + b) / 2.0 * k)
                })
                .collect::<Vec<_>>();
            p.add(Shape::line(pts, Stroke::new((b - a) * k, col)));
        }
    }
    let white = Color32::from_rgb(0xf6, 0xf8, 0xfc);
    let q = [(-10.5, 1.0), (-5.0, -13.0), (2.0, 14.0), (7.0, -5.0), (10.5, 1.0)].map(|(x, y)| c + egui::vec2(x, y) * (0.93 * k));
    for s in q.windows(2) {
        p.line_segment([s[0], s[1]], Stroke::new(w * k, white));
    }
    for v in q {
        p.circle_filled(v, w * k / 2.0, white);
    }
}

fn load_logo(ctx: &egui::Context) -> TextureHandle {
    let img = image::load_from_memory(include_bytes!("../assets/raspberryshake_logo.png")).expect("logo").to_rgba8();
    let img = image::imageops::resize(&img, 388, 64, image::imageops::FilterType::Lanczos3);
    let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
    ctx.load_texture("logo", ci, egui::TextureOptions::LINEAR)
}

pub fn setup_style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "noto".into(),
        Arc::new(egui::FontData::from_static(include_bytes!("../assets/NotoSansCJK-Regular-sub.otf"))),
    );
    fonts.font_data.insert(
        "noto_bold".into(),
        Arc::new(egui::FontData::from_static(include_bytes!("../assets/NotoSansCJK-Bold-sub.otf"))),
    );
    let prop = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut p = vec!["noto".to_string()];
    p.extend(prop.iter().cloned());
    fonts.families.insert(FontFamily::Proportional, p);
    let mut b = vec!["noto_bold".to_string(), "noto".to_string()];
    b.extend(prop);
    fonts.families.insert(FontFamily::Name("bold".into()), b);
    fonts.families.entry(FontFamily::Monospace).or_default().push("noto".into());
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|st| {
        use egui::TextStyle::*;
        st.text_styles.insert(Body, reg(10.0));
        st.text_styles.insert(Button, reg(10.0));
        st.text_styles.insert(Small, reg(8.5));
        st.text_styles.insert(Heading, bold(13.0));
        st.text_styles.insert(Monospace, FontId::new(pt(10.0), FontFamily::Monospace));
        let v = &mut st.visuals;
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.window_stroke = Stroke::new(1.0, CARD_EDGE);
        v.extreme_bg_color = SEA;
        v.faint_bg_color = CARD;
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = BTN_HOVER;
        v.widgets.inactive.weak_bg_fill = BTN;
        v.widgets.inactive.bg_fill = BTN;
        v.widgets.hovered.weak_bg_fill = BTN_HOVER;
        v.widgets.hovered.bg_fill = BTN_HOVER;
        v.widgets.active.weak_bg_fill = BTN_HOVER;
        v.widgets.active.bg_fill = BTN_HOVER;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, CARD_EDGE);
        st.spacing.item_spacing = vec2(8.0, 6.0);
    });
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, s: Settings, bad: Option<std::path::PathBuf>) -> Self {
        let ctx = cc.egui_ctx.clone();
        setup_style(&ctx);
        let (tx, rx) = channel();
        let shared: Shared = Arc::new((Mutex::new(Ctl { settings: s.clone(), reload: true, wake: false }), Condvar::new()));
        quake::spawn_worker(shared.clone(), tx.clone(), ctx.clone());
        if s.always_on_top {
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        }
        let mut app = App {
            map: MapData::load(include_str!("../assets/map.json")),
            events: HashMap::new(),
            peaks: HashMap::new(),
            seen: None,
            error_on_map: false,
            order: Vec::new(),
            cur: None,
            view: None,
            anim_t0: Instant::now(),
            error: None,
            last_err: None,
            rx,
            speech: speech_worker(tx.clone(), ctx.clone()),
            shared,
            logo: load_logo(&ctx),
            log: Vec::new(),
            dlg: None,
            sound_until: None,
            topmost_until: None,
            cache_key: None,
            cache: Vec::new(),
            scroll_to_cur: false,
            title_sent: String::new(),
            raise_pending: false,
            icon: Arc::new(crate::icon()),
            #[cfg(windows)]
            win_icons: None,
            s,
        };
        app.log_line(app.t_fill("log_start", &[("v", env!("CARGO_PKG_VERSION").into())]), "");
        if let Some(p) = bad {
            app.log_line(app.t_fill("log_set_bad", &[("p", p.display().to_string())]), "err");
        }
        #[cfg(debug_assertions)]
        if std::env::var("RASPALERT_TEST_INJECT").is_ok() || std::env::args().any(|a| a == "--test-detect") {
            let tx = tx.clone();
            let query = app.s.query();
            let c2 = ctx.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(20));
                let now = Utc::now();
                let got = |r: String| Msg::Poll(Got { evs: Event::parse(&r).into_iter().collect(), now, query: query.clone() });
                let row = |u: DateTime<Utc>, m: &str, d: &str, mode: &str| {
                    format!("rs2026testxx;{};{};{m};mww;36.90;141.70;{d};;USGS;{mode};;Near East Coast of Honshu, Japan",
                        u.format("%Y-%m-%d %H:%M:%S%.f"), (now - chrono::Duration::minutes(4)).format("%Y-%m-%d %H:%M:%S%.f"))
                };
                let _ = tx.send(got(row(now, "6.1", "45.0", "A")));
                c2.request_repaint();
                std::thread::sleep(Duration::from_secs(3));
                let _ = tx.send(got(row(Utc::now(), "6.3", "40.0", "M")));
                c2.request_repaint();
            });
        }
        app
    }

    fn t(&self, key: &str) -> &'static str {
        tr(&self.s.lang, key)
    }
    fn t_fill(&self, key: &str, args: &[(&str, String)]) -> String {
        fill(self.t(key), args)
    }

    fn log_line(&mut self, msg: String, tag: &'static str) {
        self.log.push((Local::now().format("%m/%d %H:%M:%S").to_string(), msg, tag));
        if self.log.len() > 1000 {
            let n = self.log.len() - 1000;
            self.log.drain(..n);
        }
    }

    fn visible(&self, e: &Event) -> bool {
        e.peak.0 >= self.s.min_mag && in_area(&self.s, e)
    }

    fn refresh_order(&mut self) {
        let mut v: Vec<&Event> = self.events.values().collect();
        v.sort_by(|a, b| b.time.cmp(&a.time));
        self.order = v.iter().map(|e| e.id.clone()).collect();
    }

    fn show(&mut self, e: Option<Event>) {
        self.cur = e;
        self.view = None;
        self.anim_t0 = Instant::now();
        self.scroll_to_cur = true;
    }

    fn alert(&mut self, ctx: &egui::Context, with_sound: bool) {
        if self.s.raise_window {
            self.raise_pending = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
            if !self.s.always_on_top {
                self.topmost_until = Some(Instant::now() + Duration::from_millis(1500));
            }
        }
        if with_sound && self.s.sound && !(self.s.quiet && quiet_hours(&self.s)) {
            self.sound_until = Some(Instant::now() + sound::play(&self.s.sound_file));
        }
    }

    fn speak(&mut self, e: &Event, kind: &str) {
        let s = &self.s;
        if !s.tts || !(if kind == "new" { s.tts_new } else { s.tts_upd }) {
            return;
        }
        if s.tts_quiet && quiet_hours(s) {
            self.log_line(self.t("log_tts_quiet").to_string(), "tts");
            return;
        }
        let text = tts::text(s, e, kind, None);
        self.send_text(&self.s, text, self.sound_until);
    }

    fn send_text(&self, s: &Settings, text: String, after: Option<Instant>) {
        let _ = self.speech.send(Speech { cmd: s.tts_cmd.clone(), lang: s.lang.clone(), text, after });
    }

    fn save_settings(&mut self) {
        if let Err(e) = settings::save(&self.s) {
            self.log_line(self.t_fill("log_set_err", &[("e", e)]), "err");
        }
    }

    fn handle(&mut self, ctx: &egui::Context, msg: Msg) {
        match msg {
            Msg::Log(m, tag) => self.log_line(m, tag),
            Msg::Error(e) => {
                self.error = Some(if e.chars().count() > 40 { e.chars().take(40).collect::<String>() + "…" } else { e.clone() });
                if self.last_err.as_deref() != Some(e.as_str()) {
                    self.log_line(self.t_fill("log_err", &[("e", e.clone())]), "err");
                    self.last_err = Some(e);
                }
            }
            Msg::History(got) => self.take(ctx, got, true),
            Msg::Poll(got) => self.take(ctx, got, false),
        }
    }

    fn take(&mut self, ctx: &egui::Context, got: Got, history: bool) {
        // 問い合わせの間に設定が変わったら使わない。すぐに取り直しの結果が届く
        if got.query != self.s.query() {
            return;
        }
        let Got { mut evs, now, .. } = got;
        if self.last_err.take().is_some() {
            self.log_line(self.t("log_back").to_string(), "");
        }
        self.error = None;
        let seen = self.seen.replace(now);
        let before = if history { std::mem::take(&mut self.events) } else { HashMap::new() };
        let oldest = now - chrono::Duration::days(self.s.history_days as i64);
        self.events.retain(|_, e| e.time >= oldest);
        self.peaks.retain(|_, p| p.time >= oldest);
        let total = evs.len();
        evs.sort_by_key(|e| e.updated);
        let (mut newest, mut updated) = (None, None);
        let mut speeches = Vec::new();
        for mut e in evs {
            if e.time < oldest {
                continue;
            }
            let known = self.peaks.remove(&e.id);
            if let Some(p) = known.as_ref().filter(|p| p.peak.0 >= e.peak.0) {
                e.peak = p.peak.clone();
            }
            let listed = known.as_ref().is_some_and(|p| p.listed);
            let visible = self.visible(&e);
            self.peaks.insert(e.id.clone(), Peak { peak: e.peak.clone(), time: e.time, listed: listed || visible });
            if !visible {
                self.events.remove(&e.id);
                continue;
            }
            let old = self.events.insert(e.id.clone(), e.clone()).or_else(|| before.get(&e.id).cloned());
            if old.as_ref().is_some_and(|o| o.same(&e)) {
                continue;
            }
            // 一覧の取り直しでは、前回の取得より後に届いたものだけを知らせる
            let unseen = old.is_some() || known.is_none_or(|p| p.peak.0 < e.peak.0);
            if !history || (unseen && seen.is_some_and(|t| e.updated > t - chrono::Duration::seconds(120))) {
                let args = [("m", format!("{:.1}", e.mag)), ("r", e.region.clone())];
                if old.is_none() && !listed {
                    self.log_line(self.t_fill("log_new", &args), "new");
                    if now - e.time < LATE {
                        speeches.push((e.clone(), "new"));
                        newest = Some(e.clone());
                    }
                } else {
                    self.log_line(self.t_fill("log_upd", &args), "");
                    speeches.push((e.clone(), "upd"));
                    updated = Some(e.clone());
                }
            }
            if self.cur.as_ref().is_some_and(|c| c.id == e.id) {
                self.cur = Some(e);
            }
        }
        self.refresh_order();
        if history {
            self.log_line(self.t_fill("log_hist", &[("n", total.to_string()), ("m", self.events.len().to_string())]), "");
        }
        let keep = self.cur.as_ref().is_some_and(|c| self.events.contains_key(&c.id));
        if let Some(e) = newest {
            self.show(Some(e));
            self.alert(ctx, true);
        } else if let Some(e) = updated.filter(|_| self.s.raise_on_update) {
            self.show(Some(e));
            self.alert(ctx, false);
        } else if history && keep {
            self.show(self.cur.clone());
        } else if !keep {
            self.show(self.order.first().map(|i| self.events[i].clone()));
        }
        // 検知音のあとに読み上げる
        for (e, kind) in speeches {
            self.speak(&e, kind);
        }
    }

    fn apply_settings(&mut self, ctx: &egui::Context, old: &Settings) {
        self.save_settings();
        let s = &self.s;
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if s.always_on_top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        }));
        let reload = old.query() != s.query();
        if reload {
            self.peaks.values_mut().for_each(|p| p.listed = false);
        }
        {
            let mut g = self.shared.0.lock().unwrap();
            g.settings = s.clone();
            if reload {
                g.reload = true;
            }
            if reload || old.poll_sec != s.poll_sec {
                g.wake = true;
            }
        }
        self.shared.1.notify_all();
        self.cache_key = None;
    }

    fn toggle_list(&mut self, ctx: &egui::Context) {
        let (maxed, size) = ctx.input(|i| {
            (i.viewport().maximized.unwrap_or(false), i.viewport().inner_rect.map(|r| r.size()))
        });
        let shown = self.s.list;
        if !maxed {
            if let Some(sz) = size {
                let w = if shown { (sz.x - SIDE_W - 12.0).max(620.0) } else { sz.x + SIDE_W + 12.0 };
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(w, sz.y)));
            }
        }
        self.s.list = !shown;
        self.save_settings();
    }

    fn tz_main(&self, t: DateTime<Utc>) -> String {
        match self.s.time_mode.as_str() {
            "utc" => t.format("%Y-%m-%d %H:%M:%S UTC").to_string(),
            "local" => format!("{} {}", t.with_timezone(&Local).format("%Y-%m-%d %H:%M:%S"), self.t("local")),
            _ => format!("{} {}", t.with_timezone(&jst()).format("%Y-%m-%d %H:%M:%S"), self.t("jst")),
        }
    }

    fn tz_short(&self, t: DateTime<Utc>) -> String {
        match self.s.time_mode.as_str() {
            "utc" => t.format("%m/%d %H:%M:%S").to_string(),
            "local" => t.with_timezone(&Local).format("%m/%d %H:%M:%S").to_string(),
            _ => t.with_timezone(&jst()).format("%m/%d %H:%M:%S").to_string(),
        }
    }

    fn depth_text(&self, d: f64) -> String {
        if self.s.depth_unit == "mi" { format!("{:.0} mi", d * 0.621371) } else { format!("{d:.0} km") }
    }

    fn info_rows(&self, e: &Event) -> Vec<(&'static str, String)> {
        let mode = match e.mode.as_str() {
            "M" => self.t("manual").to_string(),
            "A" => self.t("auto").to_string(),
            m => m.to_string(),
        };
        let ns = if e.lat >= 0.0 { "N" } else { "S" };
        let ew = if e.lon >= 0.0 { "E" } else { "W" };
        let mut rows = vec![
            ("pos", format!("{:.3}°{ns}   {:.3}°{ew}", e.lat.abs(), e.lon.abs())),
            ("depth", self.depth_text(e.depth)),
            ("time", self.tz_main(e.time)),
        ];
        if self.s.time_mode == "both" {
            rows.push(("", e.time.format("%Y-%m-%d %H:%M:%S UTC").to_string()));
        }
        let mt = if e.magtype.is_empty() { self.t("notype").to_string() } else { e.magtype.clone() };
        rows.push(("source", format!("{}  ·  {}  ·  {}", e.agency, mt, mode)));
        if e.peak.0 > e.mag + 0.05 {
            rows.push(("peak", self.t_fill("peak_v", &[("m", format!("{:.1}", e.peak.0)), ("a", e.peak.1.clone())])));
        }
        rows.push(("id", e.id.clone()));
        rows.push(("updated", self.tz_main(e.updated)));
        rows
    }
}

/// ウィンドウのアイコンをICOの該当サイズに差し替える。
/// eframeは256pxの画像を縮小して設定し、後から上書きすることもあるため毎回確認する
#[cfg(windows)]
fn native_icons(frame: &eframe::Frame, icons: &mut Option<[isize; 2]>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumThreadWindows, GetClassNameW, GetSystemMetrics, GetWindowThreadProcessId, ICON_BIG, ICON_SMALL, IMAGE_ICON, IsWindowVisible, LoadImageW,
        SM_CXICON, SM_CXSMICON, SendMessageW, WM_GETICON, WM_SETICON,
    };
    struct Arg {
        class: [u16; 64],
        icons: [isize; 2],
    }
    unsafe fn class_of(h: HWND) -> [u16; 64] {
        let mut b = [0u16; 64];
        unsafe { GetClassNameW(h, b.as_mut_ptr(), 64) };
        b
    }
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> i32 {
        unsafe {
            let a = &*(l as *const Arg);
            // ファイル選択ダイアログなどは対象外
            if IsWindowVisible(h) != 0 && class_of(h) == a.class {
                for (kind, icon) in [(ICON_BIG, a.icons[0]), (ICON_SMALL, a.icons[1])] {
                    if icon != 0 && SendMessageW(h, WM_GETICON, kind as usize, 0) != icon {
                        SendMessageW(h, WM_SETICON, kind as usize, icon);
                    }
                }
            }
        }
        1
    }
    let Ok(h) = frame.window_handle() else { return };
    let RawWindowHandle::Win32(w) = h.as_raw() else { return };
    let hwnd = w.hwnd.get() as HWND;
    unsafe {
        let own = icons.get_or_insert_with(|| {
            [SM_CXICON, SM_CXSMICON].map(|m| {
                let n = GetSystemMetrics(m);
                // 1はwinresourceが付けるリソースID
                LoadImageW(GetModuleHandleW(std::ptr::null()), 1 as *const u16, IMAGE_ICON, n, n, 0) as isize
            })
        });
        let arg = Arg { class: class_of(hwnd), icons: *own };
        EnumThreadWindows(GetWindowThreadProcessId(hwnd, std::ptr::null_mut()), Some(each), &arg as *const Arg as LPARAM);
    }
}

/// 最小化を解除して前面に出す
#[cfg(windows)]
fn raise_native(frame: &eframe::Frame) -> String {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow};
    if let Ok(h) = frame.window_handle() {
        if let RawWindowHandle::Win32(w) = h.as_raw() {
            let hwnd = w.hwnd.get() as _;
            unsafe {
                let ic = IsIconic(hwnd);
                if ic != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                }
                let fg = SetForegroundWindow(hwnd);
                return format!("iconic={ic} fg={fg}");
            }
        }
        return "not win32".into();
    }
    "no handle".into()
}

#[cfg(not(windows))]
fn raise_native(_frame: &eframe::Frame) -> String {
    String::new()
}

fn jst() -> FixedOffset {
    FixedOffset::east_opt(9 * 3600).unwrap()
}

// 部品

#[derive(Clone, Copy)]
enum Icon {
    List(bool),
    Gear,
    Target,
}

fn icon_button(ui: &mut egui::Ui, icon: Icon, tip: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
    paint_icon(ui.painter(), rect, icon, resp.hovered());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip);
    resp.clicked()
}

fn paint_icon(p: &egui::Painter, rect: Rect, icon: Icon, hover: bool) {
    let c = rect.center();
    p.circle(c, 17.0, if hover { BTN_HOVER } else { BTN }, Stroke::new(1.0, CARD_EDGE));
    let o = rect.min;
    let at = |x: f32, y: f32| pos2(o.x + x, o.y + y);
    let st = Stroke::new(2.0, TEXT);
    match icon {
        Icon::List(shown) => {
            for y in [12.0, 18.0, 24.0] {
                p.line_segment([at(11.0, y), at(25.0, y)], st);
            }
            let a = Stroke::new(2.0, ACCENT);
            let pts = if shown { [at(26.0, 14.0), at(29.0, 18.0), at(26.0, 22.0)] } else { [at(29.0, 14.0), at(26.0, 18.0), at(29.0, 22.0)] };
            p.add(Shape::line(pts.to_vec(), a));
        }
        Icon::Gear => {
            p.circle_filled(c, 8.5, TEXT);
            for i in 0..8 {
                let a = std::f32::consts::TAU * i as f32 / 8.0;
                let w = 0.28;
                let q = |r: f32, da: f32| {
                    let (s2, c2) = (a + da).sin_cos();
                    pos2(c.x + r * c2, c.y + r * s2)
                };
                p.add(Shape::convex_polygon(vec![q(7.0, -w), q(11.5, -w * 0.7), q(11.5, w * 0.7), q(7.0, w)], TEXT, Stroke::NONE));
            }
            p.circle_filled(c, 3.8, BTN);
        }
        Icon::Target => {
            p.circle_stroke(c, 7.0, st);
            p.circle_filled(c, 2.2, ACCENT);
            for (a, b, d, e) in [(18.0, 6.0, 18.0, 11.0), (18.0, 25.0, 18.0, 30.0), (6.0, 18.0, 11.0, 18.0), (25.0, 18.0, 30.0, 18.0)] {
                p.line_segment([at(a, b), at(d, e)], st);
            }
        }
    }
}

fn flat_button(ui: &mut egui::Ui, text: &str, fill: Color32, size: Vec2, font: FontId, fg: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let col = if resp.hovered() { BTN_HOVER } else { fill };
    ui.painter().rect_filled(rect, CornerRadius::ZERO, col);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, font, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn text_button(ui: &mut egui::Ui, text: &str, fill: Color32, font: FontId, fg: Color32) -> egui::Response {
    let g = ui.painter().layout_no_wrap(text.to_string(), font.clone(), fg);
    flat_button(ui, text, fill, vec2(g.size().x + 20.0, g.size().y + 10.0), font, fg)
}

impl eframe::App for App {
    /// 最小化中はuiが呼ばれないため、受信の処理はここで行う
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        while let Ok(m) = self.rx.try_recv() {
            self.handle(ctx, m);
        }
        #[cfg(windows)]
        native_icons(frame, &mut self.win_icons);
        if std::mem::take(&mut self.raise_pending) {
            let r = raise_native(frame);
            if cfg!(debug_assertions) {
                self.log_line(format!("raise: {r}"), "");
            }
        }
        if let Some(t) = self.topmost_until {
            if Instant::now() >= t {
                self.topmost_until = None;
                if !self.s.always_on_top {
                    ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
                }
            } else {
                ctx.request_repaint_after(t - Instant::now());
            }
        }
        let dev = if cfg!(debug_assertions) { "【開発版】" } else { "" };
        let title = format!("{dev}RaspAlert {} Mag {}+", self.t("title"), fmt_g(self.s.min_mag));
        if title != self.title_sent {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title_sent = title;
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        egui::Panel::top("top")
            .frame(Frame::new().fill(BG).inner_margin(Margin { left: 16, right: 16, top: 12, bottom: 8 }))
            .show_separator_line(false)
            .resizable(false)
            .show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("legend")
            .frame(Frame::new().fill(BG).inner_margin(Margin { left: 16, right: 16, top: 0, bottom: 12 }))
            .show_separator_line(false)
            .resizable(false)
            .show(ui, |ui| self.legend(ui));
        if self.s.list {
            egui::Panel::right("side")
                .exact_size(SIDE_W + 28.0)
                .frame(Frame::new().fill(BG).inner_margin(Margin { left: 12, right: 16, top: 0, bottom: 8 }))
                .show_separator_line(false)
                .resizable(false)
                .show(ui, |ui| self.side(ui));
        }
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin {
                left: 16,
                right: if self.s.list { 0 } else { 16 },
                top: 0,
                bottom: 8,
            }))
            .show(ui, |ui| {
                let rect = ui.available_rect_before_wrap();
                self.map_view(ui, rect);
            });
        self.settings_window(&ctx);
        if self.cur.is_some() && self.s.anim {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }
}

fn fmt_g(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

impl App {
    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            ui.set_min_height(36.0);
            let (r, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
            paint_app_icon(ui.painter(), r.center(), 34.0);
            ui.add_space(8.0);
            ui.label(egui::RichText::new("RaspAlert").font(bold(19.0)).color(TEXT));
            ui.add_space(6.0);
            let badge = format!("Mag {}+", fmt_g(self.s.min_mag));
            let g = ui.painter().layout_no_wrap(badge.clone(), bold(13.0), Color32::WHITE);
            // 幅が足りないときは副題を省く
            let width = |text: &str, font: FontId| ui.painter().layout_no_wrap(text.to_string(), font, TEXT).size().x;
            let rest = g.size().x + width(self.t("data_by"), reg(9.0)) + 320.0;
            if width(self.t("title"), bold(19.0)) + rest <= ui.available_width() {
                ui.label(egui::RichText::new(self.t("title")).font(bold(19.0)).color(TEXT));
                ui.add_space(10.0);
            }
            let (r, _) = ui.allocate_exact_size(vec2(g.size().x + 16.0, g.size().y + 4.0), Sense::hover());
            ui.painter().rect_filled(r, CornerRadius::ZERO, ACCENT);
            ui.painter().text(r.center(), Align2::CENTER_CENTER, badge, bold(13.0), Color32::WHITE);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, Icon::Gear, self.t("tip_settings")) {
                    self.open_settings(&ctx);
                }
                ui.add_space(0.0);
                if icon_button(ui, Icon::List(self.s.list), self.t("tip_list")) {
                    self.toggle_list(&ctx);
                }
                // データの出典
                ui.add_space(12.0);
                ui.add(egui::Image::new(&self.logo).fit_to_exact_size(vec2(133.0, 22.0)));
                ui.add_space(2.0);
                ui.label(egui::RichText::new(self.t("data_by")).font(reg(9.0)).color(SUB));
                // 狭いときと、まだ何も取得できていないときは、地図の側に出す
                self.error_on_map = self.seen.is_none() || ui.available_width() < 200.0;
                if let Some(e) = self.error.as_ref().filter(|_| !self.error_on_map) {
                    ui.add_space(10.0);
                    ui.add(egui::Label::new(egui::RichText::new(self.t_fill("error", &[("e", e.clone())])).font(reg(10.0)).color(ERR)).truncate());
                }
            });
        });
    }

    fn legend(&mut self, ui: &mut egui::Ui) {
        Frame::new().fill(CARD).inner_margin(Margin { left: 12, right: 12, top: 7, bottom: 7 }).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let credit = |ui: &mut egui::Ui| ui.label(egui::RichText::new(self.t("credit")).font(reg(9.0)).color(SUB));
            let mut fits = true;
            ui.horizontal(|ui| {
                if self.s.show_legend {
                    ui.label(egui::RichText::new(self.t("depth")).font(bold(10.0)).color(SUB));
                    ui.add_space(6.0);
                    let mi = self.s.depth_unit == "mi";
                    let u = if mi { "mi" } else { "km" }.to_string();
                    let v = |x: f64| if mi { format!("{:.0}", x * 0.621371) } else { fmt_g(x) };
                    let names = [
                        fill(self.t("d_le"), &[("v", v(50.0)), ("u", u.clone())]),
                        fill(self.t("d_range"), &[("a", v(51.0)), ("b", v(100.0)), ("u", u.clone())]),
                        fill(self.t("d_range"), &[("a", v(101.0)), ("b", v(250.0)), ("u", u.clone())]),
                        fill(self.t("d_range"), &[("a", v(251.0)), ("b", v(600.0)), ("u", u.clone())]),
                        fill(self.t("d_gt"), &[("v", v(600.0)), ("u", u.clone())]),
                    ];
                    for ((_, col), name) in DEPTH_CLASSES.iter().zip(names) {
                        let (r, _) = ui.allocate_exact_size(vec2(10.0, 14.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 5.0, *col);
                        ui.label(egui::RichText::new(name).font(reg(10.0)).color(TEXT));
                        ui.add_space(8.0);
                    }
                }
                let w = ui.painter().layout_no_wrap(self.t("credit").to_string(), reg(9.0), SUB).size().x;
                fits = w <= ui.available_width();
                if fits {
                    ui.with_layout(Layout::right_to_left(Align::Center), credit);
                }
            });
            // 幅が足りないときは次の行に出す
            if !fits {
                credit(ui);
            }
        });
    }

    fn side(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let w = ui.available_width();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let bw = (w - 4.0) / 2.0;
            for key in ["list", "log"] {
                let sel = (self.s.side_tab == "log") == (key == "log");
                let (r, resp) = ui.allocate_exact_size(vec2(bw, 30.0), Sense::click());
                ui.painter().rect_filled(r, CornerRadius::ZERO, if sel { CARD } else if resp.hovered() { BTN_HOVER } else { BTN });
                ui.painter().text(r.center(), Align2::CENTER_CENTER, self.t(&format!("side_{key}")), bold(10.0), if sel { TEXT } else { SUB });
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !sel {
                    self.s.side_tab = key.to_string();
                    self.save_settings();
                }
            }
        });
        ui.add_space(8.0);
        match self.s.side_tab.as_str() {
            "log" => self.log_page(ui),
            _ => self.list_page(ui, &ctx),
        }
    }

    fn list_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.label(egui::RichText::new(self.t_fill("list_head", &[("n", self.s.history_days.to_string())])).font(bold(11.0)).color(SUB));
        let w = ui.available_width();
        let list_h = ui.available_height() - 42.0;
        let cols = [112.0f32, 44.0];
        Frame::new().fill(CARD).stroke(Stroke::new(1.0, CARD_EDGE)).show(ui, |ui| {
            ui.set_width(w - 2.0);
            ui.set_height(list_h - 2.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            let (hr, _) = ui.allocate_exact_size(vec2(w - 2.0, 24.0), Sense::hover());
            ui.painter().rect_filled(hr, CornerRadius::ZERO, HEAD);
            let hx = hr.min.x;
            ui.painter().text(pos2(hx + cols[0] / 2.0, hr.center().y), Align2::CENTER_CENTER, self.t("col_time"), reg(10.0), SUB);
            ui.painter().text(pos2(hx + cols[0] + cols[1] / 2.0, hr.center().y), Align2::CENTER_CENTER, "M", reg(10.0), SUB);
            ui.painter().text(pos2(hx + cols[0] + cols[1] + (w - cols[0] - cols[1]) / 2.0, hr.center().y), Align2::CENTER_CENTER, self.t("col_region"), reg(10.0), SUB);
            let mut clicked = None;
            const ROW: f32 = 27.0;
            egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, ROW, self.order.len(), |ui, range| {
                if self.scroll_to_cur {
                    if let Some(i) = self.cur.as_ref().and_then(|c| self.order.iter().position(|id| *id == c.id)) {
                        let top = ui.max_rect().top() + (i as f32 - range.start as f32) * ROW;
                        ui.scroll_to_rect(Rect::from_min_size(pos2(ui.max_rect().left(), top), vec2(1.0, ROW)), None);
                    }
                }
                for id in &self.order[range] {
                    let e = &self.events[id];
                    let sel = self.cur.as_ref().is_some_and(|c| c.id == *id);
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
                    if sel {
                        ui.painter().rect_filled(r, CornerRadius::ZERO, BTN_HOVER);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(r, CornerRadius::ZERO, hex(0x0d2742));
                    }
                    let y = r.center().y;
                    let p = ui.painter_at(r);
                    p.text(pos2(r.min.x + 6.0, y), Align2::LEFT_CENTER, self.tz_short(e.time), reg(10.0), TEXT);
                    p.text(pos2(r.min.x + cols[0] + cols[1] / 2.0, y), Align2::CENTER_CENTER, format!("{:.1}", e.mag), reg(10.0), TEXT);
                    p.text(pos2(r.min.x + cols[0] + cols[1] + 6.0, y), Align2::LEFT_CENTER, &e.region, reg(10.0), TEXT);
                    if resp.clicked() && !sel {
                        clicked = Some(e.clone());
                    }
                }
            });
            self.scroll_to_cur = false;
            if let Some(e) = clicked {
                self.show(Some(e));
                self.scroll_to_cur = false;
            }
        });
        ui.add_space(8.0);
        if flat_button(ui, self.t("open_page"), BTN, vec2(w, 34.0), reg(10.0), TEXT).clicked() {
            if let Some(e) = &self.cur {
                ctx.open_url(egui::OpenUrl::new_tab(format!("{EVENT_PAGE}{}", e.id)));
            }
        }
    }

    fn log_page(&mut self, ui: &mut egui::Ui) {
        let w = ui.available_width();
        let h = ui.available_height() - 42.0;
        Frame::new().fill(CARD).inner_margin(Margin::symmetric(8, 6)).show(ui, |ui| {
            ui.set_width(w - 16.0);
            ui.set_height(h - 12.0);
            egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (ts, msg, tag) in &self.log {
                    let col = match *tag {
                        "err" => ERR,
                        "new" => NEW_YELLOW,
                        "tts" => OK_GREEN,
                        _ => TEXT,
                    };
                    let mut job = egui::text::LayoutJob::default();
                    job.wrap.max_width = ui.available_width();
                    job.append(&format!("{ts}  "), 0.0, egui::TextFormat::simple(reg(9.0), SUB));
                    job.append(msg, 0.0, egui::TextFormat::simple(reg(9.0), col));
                    ui.label(job);
                }
            });
        });
        ui.add_space(8.0);
        if flat_button(ui, self.t("log_clear"), BTN, vec2(w, 34.0), reg(10.0), TEXT).clicked() {
            self.log.clear();
        }
    }

    // 地図

    fn compute_view(&mut self, rect: Rect) -> View {
        let w = rect.width() as f64;
        let h = rect.height() as f64;
        let (mut clon, mut my, span);
        if let Some((c, m, s)) = self.view {
            clon = c;
            my = m;
            span = s;
        } else {
            span = self.s.span;
            let scale = w / span.to_radians();
            clon = self.cur.as_ref().map(|e| e.lon).unwrap_or(135.0);
            if let Some(e) = &self.cur {
                if w > 800.0 {
                    let card = CARD_W as f64 + 40.0;
                    clon = e.lon - ((card + (w - card) / 2.0 - w / 2.0) / scale).to_degrees();
                }
            }
            my = merc(self.cur.as_ref().map(|e| e.lat).unwrap_or(35.0));
        }
        let scale = w / span.to_radians();
        let half = h / 2.0 / scale;
        let (lo, hi) = (merc(-84.0), merc(84.0));
        my = if 2.0 * half < hi - lo { my.clamp(lo + half, hi - half) } else { 0.0 };
        clon = (clon + 180.0).rem_euclid(360.0) - 180.0;
        if self.view.is_some() {
            self.view = Some((clon, my, span));
        }
        View { clon, my, span, scale, rect }
    }

    fn map_view(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let resp = ui.allocate_rect(rect, Sense::click_and_drag());
        let reset_rect = Rect::from_min_size(pos2(rect.right() - 14.0 - 36.0, rect.top() + 14.0), vec2(36.0, 36.0));
        let reset_resp = if self.view.is_some() && self.cur.is_some() {
            Some(ui.interact(reset_rect, ui.scope_id().with("reset"), Sense::click()).on_hover_text(self.t("tip_reset")))
        } else {
            None
        };
        if reset_resp.as_ref().is_some_and(|r| r.clicked()) || resp.double_clicked() {
            self.view = None;
        }
        let v = self.compute_view(rect);
        if self.cur.is_some() {
            if resp.hovered() {
                let notches: f32 = ui.ctx().input(|i| {
                    i.events
                        .iter()
                        .map(|ev| match ev {
                            egui::Event::MouseWheel { unit, delta, .. } => match unit {
                                egui::MouseWheelUnit::Line => delta.y,
                                egui::MouseWheelUnit::Page => delta.y * 3.0,
                                egui::MouseWheelUnit::Point => delta.y / 50.0,
                            },
                            _ => 0.0,
                        })
                        .sum()
                });
                if notches != 0.0 {
                    let nspan = (v.span * 0.8f64.powf(notches as f64)).clamp(1.0, 360.0);
                    if let Some(pp) = resp.hover_pos() {
                        let c = rect.center();
                        let lon_c = v.clon + ((pp.x - c.x) as f64 / v.scale).to_degrees();
                        let y_m = v.my - (pp.y - c.y) as f64 / v.scale;
                        let ns = rect.width() as f64 / nspan.to_radians();
                        self.view = Some((
                            lon_c - ((pp.x - c.x) as f64 / ns).to_degrees(),
                            y_m + (pp.y - c.y) as f64 / ns,
                            nspan,
                        ));
                    }
                }
            }
            if resp.dragged_by(egui::PointerButton::Primary) {
                let d = resp.drag_delta();
                if d != Vec2::ZERO {
                    self.view = Some((v.clon - (d.x as f64 / v.scale).to_degrees(), v.my + d.y as f64 / v.scale, v.span));
                }
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            }
        }
        let v = self.compute_view(rect);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, CornerRadius::ZERO, SEA);

        let rows = self.cur.as_ref().map(|e| self.info_rows(e)).unwrap_or_default();
        let card_h = 132.0 + rows.len() as f32 * 26.0;
        let key: Vec<u64> = vec![
            v.clon.to_bits(), v.my.to_bits(), v.span.to_bits(),
            rect.min.x.to_bits() as u64, rect.min.y.to_bits() as u64, rect.max.x.to_bits() as u64, rect.max.y.to_bits() as u64,
            self.s.show_grid as u64, self.s.show_borders as u64, self.s.show_plates as u64, self.s.show_cities as u64,
            self.s.show_inset as u64, card_h.to_bits() as u64, self.cur.is_some() as u64,
        ];
        if self.cache_key.as_ref() != Some(&key) {
            self.cache = self.build_base(&v, card_h, &painter);
            self.cache_key = Some(key);
        }
        painter.extend(self.cache.iter().cloned());

        if let Some(e) = self.error.as_ref().filter(|_| self.error_on_map) {
            let g = painter.layout(self.t_fill("error", &[("e", e.clone())]), reg(10.0), ERR, rect.width() - 48.0);
            let r = Rect::from_min_size(pos2(rect.left() + 12.0, rect.bottom() - g.size().y - 24.0), g.size() + vec2(24.0, 12.0));
            painter.rect_filled(r, CornerRadius::ZERO, CARD);
            painter.galley(r.min + vec2(12.0, 6.0), g, ERR);
        }
        let Some(e) = self.cur.clone() else {
            let msg = match (&self.error, self.seen) {
                (Some(_), None) => "",
                (None, None) => self.t("loading"),
                _ => self.t("empty"),
            };
            painter.text(rect.center(), Align2::CENTER_CENTER, msg, reg(16.0), SUB);
            return;
        };
        let off = [-360.0, 0.0, 360.0].into_iter().min_by(|a, b| (e.lon - v.clon + a).abs().total_cmp(&(e.lon - v.clon + b).abs())).unwrap();
        let p = v.xy(e.lon, merc(e.lat), off);
        let col = depth_color(e.depth);
        let r = (11.0 + (e.mag as f32 - 5.5) * 7.0).max(9.0);
        if self.s.anim {
            let dt = self.anim_t0.elapsed().as_secs_f32();
            let period = 2.4 / (self.s.anim_speed as f32).max(0.2);
            let fresh = dt < 20.0;
            let reach = r * if fresh { 5.5 } else { 3.8 };
            for i in 0..3 {
                let ph = (dt / period + i as f32 / 3.0).fract();
                let rr = r + (reach - r) * ph;
                painter.circle_stroke(p, rr, Stroke::new(if fresh { 3.0 } else { 2.0 }, mix(col, SEA, ph.powf(0.8))));
            }
        }
        painter.circle_stroke(p, r + 5.0, Stroke::new(2.0, mix(col, SEA, 0.5)));
        painter.circle(p, r, col, Stroke::new(2.0, Color32::WHITE));
        self.draw_card(&painter, rect, &e, &rows);
        // 地震の詳細やエラーと重なるときは出さない
        let clear = !(self.error_on_map && self.error.is_some());
        let beside = rect.width() >= CARD_W + INSET_W + 44.0;
        let below = rect.height() >= card_h + INSET_H + 44.0 && rect.width() >= INSET_W + 28.0;
        if self.s.show_inset && clear && (beside || below) {
            self.draw_inset(&painter, rect, &e, &v);
        }
        if let Some(rr) = reset_resp {
            paint_icon(&painter, reset_rect, Icon::Target, rr.hovered());
        }
    }

    fn build_base(&self, v: &View, card_h: f32, painter: &egui::Painter) -> Vec<Shape> {
        let mut out = Vec::new();
        let rect = v.rect;
        let half = v.half();
        let lat_top = inv_merc(v.my + half);
        let lat_bot = inv_merc(v.my - half);
        let lon_half = v.span / 2.0 + 1.0;
        let offsets = |b: &Poly| -> Vec<f64> {
            [-360.0, 0.0, 360.0]
                .into_iter()
                .filter(|off| {
                    b.lon_max + off >= v.clon - lon_half && b.lon_min + off <= v.clon + lon_half && b.lat_max >= lat_bot && b.lat_min <= lat_top
                })
                .collect()
        };
        let path = |b: &Poly, off: f64| -> Vec<Pos2> { b.pts.iter().map(|&(lo, y)| v.xy(lo, y, off)).collect() };
        if self.s.show_grid {
            let step = if v.span <= 8.0 { 1 } else if v.span <= 25.0 { 5 } else if v.span <= 90.0 { 10 } else { 30 };
            let st = Stroke::new(1.0, GRID);
            for g in (-180..=180).step_by(step) {
                for off in [-360.0, 0.0, 360.0] {
                    let x = v.xy(g as f64, 0.0, off).x;
                    if x >= rect.left() && x <= rect.right() {
                        out.extend(Shape::dashed_line(&[pos2(x, rect.top()), pos2(x, rect.bottom())], st, 2.0, 4.0));
                    }
                }
            }
            for g in (-80..=80).step_by(step) {
                let y = v.xy(v.clon, merc(g as f64), 0.0).y;
                if y >= rect.top() && y <= rect.bottom() {
                    out.extend(Shape::dashed_line(&[pos2(rect.left(), y), pos2(rect.right(), y)], st, 2.0, 4.0));
                }
            }
        }
        let fill_polys = |polys: &[Poly], color: Color32, out: &mut Vec<Shape>| {
            let mut mesh = Mesh::default();
            let mut lines = Vec::new();
            for b in polys {
                for off in offsets(b) {
                    let pts = path(b, off);
                    let base = mesh.vertices.len() as u32;
                    for &p in &pts {
                        mesh.vertices.push(Vertex { pos: p, uv: egui::epaint::WHITE_UV, color });
                    }
                    mesh.indices.extend(b.tris.iter().map(|i| base + i));
                    lines.push(Shape::closed_line(pts, Stroke::new(1.0, LAND_EDGE)));
                }
            }
            out.push(Shape::mesh(mesh));
            out.extend(lines);
        };
        fill_polys(&self.map.land, LAND, &mut out);
        fill_polys(&self.map.lakes, SEA, &mut out);
        if self.s.show_borders {
            for b in &self.map.borders {
                for off in offsets(b) {
                    out.extend(Shape::dashed_line(&path(b, off), Stroke::new(1.0, BORDER), 4.0, 3.0));
                }
            }
        }
        if self.s.show_plates {
            for b in &self.map.plates {
                for off in offsets(b) {
                    out.extend(Shape::dashed_line(&path(b, off), Stroke::new(1.0, PLATE), 6.0, 3.0));
                }
            }
        }
        if self.s.show_cities {
            let mut boxes = Vec::new();
            if self.cur.is_some() {
                boxes.push(Rect::from_min_size(rect.min, vec2(CARD_W + 40.0, card_h + 30.0)));
            }
            if self.s.show_inset && self.cur.is_some() {
                boxes.push(Rect::from_min_max(pos2(rect.right() - INSET_W - 120.0, rect.bottom() - INSET_H - 40.0), rect.max));
            }
            let limit = if v.span > 90.0 { 1 } else if v.span > 30.0 { 2 } else { 3 };
            let mut placed: Vec<Pos2> = Vec::new();
            for c in &self.map.cities {
                if c.rank > limit {
                    continue;
                }
                for off in [-360.0, 0.0, 360.0] {
                    let p = v.xy(c.lon, merc(c.lat), off);
                    if boxes.iter().any(|b| b.contains(p)) {
                        continue;
                    }
                    if p.x > rect.left() + 10.0 && p.x < rect.right() - 90.0 && p.y > rect.top() + 10.0 && p.y < rect.bottom() - 10.0 {
                        if placed.iter().any(|q| (p.x - q.x).abs() < 90.0 && (p.y - q.y).abs() < 22.0) {
                            continue;
                        }
                        placed.push(p);
                        out.push(Shape::rect_filled(Rect::from_center_size(p, vec2(6.0, 6.0)), CornerRadius::ZERO, CITY));
                        let g = painter.layout_no_wrap(c.name.clone(), reg(9.0), CITY);
                        out.push(Shape::galley(pos2(p.x + 8.0, p.y - g.size().y / 2.0), g, CITY));
                    }
                }
            }
        }
        out
    }

    fn draw_card(&self, p: &egui::Painter, rect: Rect, e: &Event, rows: &[(&'static str, String)]) {
        let x0 = rect.min.x + 18.0;
        let y0 = rect.min.y + 18.0;
        let bh = 132.0 + rows.len() as f32 * 26.0;
        let col = depth_color(e.depth);
        p.rect_filled(Rect::from_min_size(pos2(x0 + 4.0, y0 + 4.0), vec2(CARD_W, bh)), CornerRadius::ZERO, hex(0x000c18));
        let card = Rect::from_min_size(pos2(x0, y0), vec2(CARD_W, bh));
        p.rect_filled(card, CornerRadius::ZERO, CARD);
        p.rect_stroke(card, CornerRadius::ZERO, Stroke::new(1.0, CARD_EDGE), StrokeKind::Inside);
        p.rect_filled(Rect::from_min_size(pos2(x0, y0), vec2(6.0, bh)), CornerRadius::ZERO, col);
        p.circle_filled(pos2(x0 + 67.0, y0 + 63.0), 45.0, col);
        p.text(pos2(x0 + 67.0, y0 + 50.0), Align2::CENTER_CENTER, "M", bold(12.0), hex(0x00172a));
        p.text(pos2(x0 + 67.0, y0 + 73.0), Align2::CENTER_CENTER, format!("{:.1}", e.mag), bold(26.0), hex(0x00172a));
        let g = p.layout(e.region.clone(), bold(15.0), TEXT, CARD_W - 140.0);
        p.galley(pos2(x0 + 128.0, y0 + 40.0 - g.size().y / 2.0), g, TEXT);
        p.text(pos2(x0 + 128.0, y0 + 82.0), Align2::LEFT_CENTER, self.tz_main(e.time), reg(10.0), SUB);
        p.line_segment([pos2(x0 + 22.0, y0 + 122.0), pos2(x0 + CARD_W - 18.0, y0 + 122.0)], Stroke::new(1.0, CARD_EDGE));
        let mut yy = y0 + 142.0;
        for (k, val) in rows {
            if !k.is_empty() {
                p.text(pos2(x0 + 24.0, yy), Align2::LEFT_CENTER, self.t(k), reg(10.0), SUB);
            }
            p.text(pos2(x0 + 120.0, yy), Align2::LEFT_CENTER, val, reg(11.0), TEXT);
            yy += 26.0;
        }
    }

    fn draw_inset(&self, main: &egui::Painter, rect: Rect, e: &Event, v: &View) {
        let r = Rect::from_min_size(pos2(rect.right() - 14.0 - INSET_W, rect.bottom() - 14.0 - INSET_H), vec2(INSET_W, INSET_H));
        main.rect_filled(r, CornerRadius::ZERO, CARD);
        let p = main.with_clip_rect(r);
        let cl = e.lon;
        let ixy = |lo: f64, la: f64, off: f64| {
            pos2(r.min.x + ((lo - cl + off + 180.0) / 360.0) as f32 * INSET_W, r.min.y + ((90.0 - la) / 180.0) as f32 * INSET_H)
        };
        let mut mesh = Mesh::default();
        for b in &self.map.inset {
            for off in [-360.0, 0.0, 360.0] {
                if b.lon_max + off < cl - 180.0 || b.lon_min + off > cl + 180.0 {
                    continue;
                }
                let base = mesh.vertices.len() as u32;
                for &(lo, la) in &b.pts {
                    mesh.vertices.push(Vertex { pos: ixy(lo, la, off), uv: egui::epaint::WHITE_UV, color: LAND });
                }
                mesh.indices.extend(b.tris.iter().map(|i| base + i));
            }
        }
        p.add(Shape::mesh(mesh));
        let half = v.half();
        let lat_t = inv_merc(v.my + half);
        let lat_b = inv_merc(v.my - half);
        for off in [-360.0, 0.0, 360.0] {
            let a = ixy(v.clon - v.span / 2.0, lat_t, off);
            let b = ixy(v.clon + v.span / 2.0, lat_b, off);
            let pts = [a, pos2(b.x, a.y), b, pos2(a.x, b.y), a];
            p.extend(Shape::dashed_line(&pts, Stroke::new(1.0, SUB), 2.0, 2.0));
        }
        let q = ixy(e.lon, e.lat, 0.0);
        p.circle(q, 4.0, depth_color(e.depth), Stroke::new(1.0, Color32::WHITE));
        main.rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.0, CARD_EDGE), StrokeKind::Inside);
    }

    // 設定

    fn open_settings(&mut self, ctx: &egui::Context) {
        let id = egui::ViewportId::from_hash_of("raspalert_settings");
        if self.dlg.is_some() {
            ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Focus);
            return;
        }
        let pos = ctx.input(|i| i.viewport().outer_rect).map(|r| pos2(r.center().x - SET_W / 2.0, (r.center().y - SET_H / 2.0).max(r.top() + 30.0)));
        self.dlg = Some(SettingsDlg { d: self.s.clone(), tts: TtsDraft::from(&self.s), tab: 0, pos, typing: false });
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        let Some(dlg) = self.dlg.as_mut() else { return };
        let lang = self.s.lang.clone();
        let t = |k: &str| tr(&lang, k);
        let has_event = self.cur.is_some();
        let (mut save, mut cancel, mut test) = (false, false, false);
        let mut vb = egui::ViewportBuilder::default()
            .with_title(format!("{} - RaspAlert", t("s_title")))
            .with_app_id("raspalert")
            .with_inner_size([SET_W, SET_H])
            .with_min_inner_size([560.0, 420.0])
            .with_icon(self.icon.clone());
        if self.s.always_on_top {
            vb = vb.with_always_on_top();
        }
        if let Some(p) = dlg.pos {
            vb = vb.with_position(p);
        }
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("raspalert_settings"), vb, |ui, _| {
            ui.painter().rect_filled(ui.max_rect(), CornerRadius::ZERO, BG);
            egui::Panel::top("set_tabs").frame(Frame::new().fill(BG).inner_margin(Margin { left: 12, right: 12, top: 12, bottom: 0 })).show_separator_line(false).resizable(false).show(ui, |ui| {
                let tabs = ["tab_general", "tab_filter", "tab_notify", "tab_map", "tab_fetch", "tab_tts", "tab_about"];
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (i, k) in tabs.iter().enumerate() {
                        let sel = dlg.tab == i;
                        if text_button(ui, t(k), if sel { CARD } else { BTN }, reg(10.0), if sel { TEXT } else { SUB }).clicked() {
                            dlg.tab = i;
                        }
                    }
                });
            });
            egui::Panel::bottom("set_buttons").frame(Frame::new().fill(BG).inner_margin(Margin::same(12))).show_separator_line(false).resizable(false).show(ui, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    cancel = text_button(ui, t("cancel"), BTN, reg(10.0), Color32::WHITE).clicked();
                    save = text_button(ui, t("ok"), ACCENT, reg(10.0), Color32::WHITE).clicked();
                });
            });
            let frame = Frame::new().fill(CARD).inner_margin(Margin::same(14)).outer_margin(Margin { left: 12, right: 12, top: 0, bottom: 0 });
            egui::CentralPanel::default().frame(frame).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt(dlg.tab).auto_shrink([false, false]).show(ui, |ui| {
                let d = &mut dlg.d;
                let choice = |ui: &mut egui::Ui, id: &str, val: &mut String, opts: &[(&str, String)]| {
                    let cur = opts.iter().find(|(k, _)| k == val).map(|x| x.1.clone()).unwrap_or_default();
                    egui::ComboBox::from_id_salt(id).selected_text(cur).width(220.0).show_ui(ui, |ui| {
                        for (k, n) in opts {
                            if ui.selectable_label(val == k, n).clicked() {
                                *val = k.to_string();
                            }
                        }
                    });
                };
                match dlg.tab {
                    0 => {
                        egui::Grid::new("g0").num_columns(2).spacing(vec2(14.0, 10.0)).show(ui, |ui| {
                            ui.label(t("lang"));
                            let opts: Vec<(&str, String)> = LANGS.iter().map(|(k, n)| (*k, n.to_string())).collect();
                            choice(ui, "lang", &mut d.lang, &opts);
                            ui.end_row();
                            ui.label(t("time_mode"));
                            let opts = [("both", t("tm_both").to_string()), ("jst", t("tm_jst").into()), ("utc", t("tm_utc").into()), ("local", t("tm_local").into())];
                            choice(ui, "tm", &mut d.time_mode, &opts);
                            ui.end_row();
                            ui.label(t("depth_unit"));
                            choice(ui, "du", &mut d.depth_unit, &[("km", "km".into()), ("mi", "mi".into())]);
                            ui.end_row();
                        });
                    }
                    1 => {
                        egui::Grid::new("g1").num_columns(2).spacing(vec2(14.0, 10.0)).show(ui, |ui| {
                            ui.label(t("min_mag"));
                            ui.add(egui::DragValue::new(&mut d.min_mag).range(0.0..=9.5).speed(0.1).fixed_decimals(1));
                            ui.end_row();
                            ui.label(egui::RichText::new(t("min_mag_note")).font(reg(9.0)).color(SUB));
                            ui.end_row();
                            ui.label(t("region_mode"));
                            choice(ui, "rm", &mut d.region_mode, &[("world", t("rm_world").into()), ("radius", t("rm_radius").into())]);
                            ui.end_row();
                            ui.label(t("center_lat"));
                            ui.add(egui::DragValue::new(&mut d.center_lat).range(-90.0..=90.0).speed(0.01).fixed_decimals(2));
                            ui.end_row();
                            ui.label(t("center_lon"));
                            ui.add(egui::DragValue::new(&mut d.center_lon).range(-180.0..=180.0).speed(0.01).fixed_decimals(2));
                            ui.end_row();
                            ui.label(t("radius_km"));
                            ui.add(egui::DragValue::new(&mut d.radius_km).range(50.0..=20000.0).speed(50.0).fixed_decimals(0));
                            ui.end_row();
                        });
                    }
                    2 => {
                        ui.checkbox(&mut d.raise_window, t("raise_window"));
                        ui.checkbox(&mut d.raise_on_update, t("raise_on_update"));
                        ui.checkbox(&mut d.always_on_top, t("always_on_top"));
                        ui.checkbox(&mut d.sound, t("sound"));
                        ui.label(t("sound_file"));
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut d.sound_file).desired_width(300.0));
                            if text_button(ui, t("browse"), BTN, reg(10.0), TEXT).clicked() {
                                if let Some(f) = rfd::FileDialog::new().add_filter("WAV", &["wav"]).pick_file() {
                                    d.sound_file = f.to_string_lossy().into_owned();
                                }
                            }
                            if text_button(ui, t("test"), BTN, reg(10.0), TEXT).clicked() {
                                sound::play(&d.sound_file);
                            }
                        });
                        ui.checkbox(&mut d.quiet, t("quiet"));
                        egui::Grid::new("g2").num_columns(2).spacing(vec2(14.0, 10.0)).show(ui, |ui| {
                            ui.label(t("quiet_from"));
                            ui.add(egui::DragValue::new(&mut d.quiet_from).range(0..=23));
                            ui.end_row();
                            ui.label(t("quiet_to"));
                            ui.add(egui::DragValue::new(&mut d.quiet_to).range(0..=23));
                            ui.end_row();
                        });
                    }
                    3 => {
                        egui::Grid::new("g3").num_columns(2).spacing(vec2(14.0, 10.0)).show(ui, |ui| {
                            ui.label(t("span"));
                            ui.add(egui::DragValue::new(&mut d.span).range(10.0..=360.0).speed(2.0).fixed_decimals(0));
                            ui.end_row();
                        });
                        ui.checkbox(&mut d.show_plates, t("show_plates"));
                        ui.checkbox(&mut d.show_borders, t("show_borders"));
                        ui.checkbox(&mut d.show_cities, t("show_cities"));
                        ui.checkbox(&mut d.show_inset, t("show_inset"));
                        ui.checkbox(&mut d.show_grid, t("show_grid"));
                        ui.checkbox(&mut d.show_legend, t("show_legend"));
                        ui.checkbox(&mut d.anim, t("anim"));
                        egui::Grid::new("g3b").num_columns(2).spacing(vec2(14.0, 10.0)).show(ui, |ui| {
                            ui.label(t("anim_speed"));
                            ui.add(egui::DragValue::new(&mut d.anim_speed).range(0.2..=3.0).speed(0.1).fixed_decimals(1));
                            ui.end_row();
                        });
                    }
                    4 => {
                        egui::Grid::new("g4").num_columns(2).spacing(vec2(14.0, 10.0)).show(ui, |ui| {
                            ui.label(t("poll_sec"));
                            ui.add(egui::DragValue::new(&mut d.poll_sec).range(5..=600).speed(5.0));
                            ui.end_row();
                            ui.label(t("history_days"));
                            ui.add(egui::DragValue::new(&mut d.history_days).range(1..=30));
                            ui.end_row();
                        });
                    }
                    5 => {
                        let d = &mut dlg.tts;
                        ui.checkbox(&mut d.on, t("tts"));
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut d.new, t("tts_new"));
                            ui.add_space(12.0);
                            ui.checkbox(&mut d.upd, t("tts_upd"));
                        });
                        ui.checkbox(&mut d.quiet, t("tts_quiet"));
                        ui.add_space(6.0);
                        ui.label(t("tts_cmd"));
                        ui.add(egui::TextEdit::multiline(&mut d.cmd).desired_rows(3).desired_width(f32::INFINITY).margin(Margin::same(6)).font(reg(10.0)));
                        ui.label(egui::RichText::new(t("tts_cmd_note")).font(reg(9.0)).color(SUB));
                        ui.add_space(6.0);
                        let mut new_lang = None;
                        ui.horizontal(|ui| {
                            ui.label(t("tts_lang"));
                            let cur = LANGS.iter().find(|(k, _)| *k == d.lang).map(|x| x.1).unwrap_or("English");
                            egui::ComboBox::from_id_salt("tts_lang").selected_text(cur).width(140.0).show_ui(ui, |ui| {
                                for (k, n) in LANGS {
                                    if ui.selectable_label(d.lang == k, n).clicked() && d.lang != k {
                                        new_lang = Some(k.to_string());
                                    }
                                }
                            });
                        });
                        if let Some(l) = new_lang {
                            d.switch(&self.s, &l);
                        }
                        ui.label(t("tpl_new"));
                        ui.add(egui::TextEdit::multiline(&mut d.new_txt).desired_rows(3).desired_width(f32::INFINITY).margin(Margin::same(6)).font(reg(10.0)));
                        ui.label(t("tpl_upd"));
                        ui.add(egui::TextEdit::multiline(&mut d.upd_txt).desired_rows(3).desired_width(f32::INFINITY).margin(Margin::same(6)).font(reg(10.0)));
                        ui.label(egui::RichText::new(format!("{}{}", t("tts_vars"), tts::VARS)).font(reg(9.0)).color(SUB));
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if has_event {
                                test = text_button(ui, t("tts_test"), BTN, reg(10.0), TEXT).clicked();
                            }
                            if text_button(ui, t("tts_reset"), BTN, reg(10.0), TEXT).clicked() {
                                d.new_txt = tts::default_template(&d.lang, "new").to_string();
                                d.upd_txt = tts::default_template(&d.lang, "upd").to_string();
                            }
                        });
                    }
                    _ => {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                            paint_app_icon(ui.painter(), r.center(), 32.0);
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(format!("RaspAlert {}", env!("CARGO_PKG_VERSION"))).font(bold(16.0)).color(TEXT));
                        });
                        ui.add_space(8.0);
                        ui.label(t("about"));
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.add(egui::Image::new(&self.logo).fit_to_exact_size(vec2(133.0, 22.0)));
                            ui.add_space(8.0);
                            if text_button(ui, t("visit"), BTN, reg(10.0), TEXT).clicked() {
                                ctx.open_url(egui::OpenUrl::new_tab(SITE));
                            }
                        });
                    }
                }
                });
            });
            // 入力中のEscではフォーカスを外すだけにする。
            // eguiは描画前にフォーカスを外すため、直前のフレームの状態で判定する
            let typing = std::mem::replace(&mut dlg.typing, ui.ctx().memory(|m| m.focused().is_some()));
            if ui.input(|i| i.viewport().close_requested() || (!typing && i.key_pressed(egui::Key::Escape))) {
                cancel = true;
            }
        });
        if test {
            if let Some(e) = self.cur.clone() {
                let dlg = self.dlg.as_mut().unwrap();
                let ss = dlg.tts.apply(&dlg.d);
                let text = tts::text(&ss, &e, "new", None);
                self.send_text(&ss, text, None);
            }
        }
        if save {
            let old = self.s.clone();
            let mut dlg = self.dlg.take().unwrap();
            let mut d = dlg.tts.apply(&dlg.d);
            // メインウィンドウ側で変わる項目は現在の値を残す
            d.list = old.list;
            d.side_tab = old.side_tab.clone();
            self.s = d;
            self.apply_settings(ctx, &old);
        } else if cancel {
            self.dlg = None;
        }
    }
}
