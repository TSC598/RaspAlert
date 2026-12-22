use crate::settings::{Query, Settings};
use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use std::collections::HashMap;
use std::time::Instant;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};

pub const API: &str = "https://quakelink.raspberryshake.org/events/query";
pub const EVENT_PAGE: &str = "https://stationview.raspberryshake.org/#?event=";
pub const SITE: &str = "https://raspberryshake.org";

#[derive(Clone, Debug)]
pub struct Event {
    pub id: String,
    pub updated: DateTime<Utc>,
    pub time: DateTime<Utc>,
    pub mag: f64,
    pub magtype: String,
    pub lat: f64,
    pub lon: f64,
    pub depth: f64,
    pub agency: String,
    pub mode: String,
    pub region: String,
    pub peak: (f64, String),
}

fn parse_time(s: &str) -> Option<DateTime<Utc>> {
    let s = s.trim();
    NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f")
        .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S"))
        .ok()
        .map(|t| t.and_utc())
}

impl Event {
    pub fn parse(row: &str) -> Option<Event> {
        let p: Vec<&str> = row.split(';').collect();
        if p.len() < 13 {
            return None;
        }
        let mag: f64 = p[3].parse().ok()?;
        Some(Event {
            id: p[0].to_string(),
            updated: parse_time(p[1])?,
            time: parse_time(p[2])?,
            mag,
            magtype: p[4].to_string(),
            lat: p[5].parse().ok()?,
            lon: p[6].parse().ok()?,
            depth: if p[7].is_empty() { 0.0 } else { p[7].parse().ok()? },
            agency: p[9].to_string(),
            mode: p[10].to_string(),
            region: p[12].to_string(),
            peak: (mag, p[9].to_string()),
        })
    }

    /// 日本語はFlinn-Engdahlの地域名、ほかの言語は配信データの地域名
    pub fn region_in(&self, lang: &str) -> String {
        if lang == "ja" {
            if let Some(n) = crate::fe::name_ja(self.lat, self.lon) {
                return n.to_string();
            }
        }
        self.region.clone()
    }

    pub fn same(&self, o: &Event) -> bool {
        self.mag == o.mag
            && self.magtype == o.magtype
            && self.lat == o.lat
            && self.lon == o.lon
            && self.depth == o.depth
            && self.agency == o.agency
            && self.time == o.time
    }
}

pub fn dist_km(a: f64, b: f64, c: f64, d: f64) -> f64 {
    let (p1, p2) = (a.to_radians(), c.to_radians());
    let dl = (d - b).to_radians();
    let x = ((p2 - p1) / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    6371.0 * 2.0 * x.sqrt().min(1.0).asin()
}

pub fn in_area(s: &Settings, e: &Event) -> bool {
    if s.region_mode == "radius" {
        return dist_km(s.center_lat, s.center_lon, e.lat, e.lon) <= s.radius_km;
    }
    true
}

/// 問い合わせ先。開発版だけ環境変数で変えられる
fn api() -> String {
    #[cfg(any(debug_assertions, test))]
    if let Ok(u) = std::env::var("RASPALERT_API") {
        return u;
    }
    API.to_string()
}

fn q_time(t: DateTime<Utc>) -> String {
    t.format("%Y-%m-%dT%H:%M:%S").to_string()
}

pub fn agent() -> ureq::Agent {
    let b = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(30)))
        .user_agent(concat!("RaspAlert/", env!("CARGO_PKG_VERSION")));
    #[cfg(windows)]
    let b = b.tls_config(
        ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build(),
    );
    ureq::Agent::new_with_config(b.build())
}

/// 本文と、サーバーの時刻を返す
fn get(agent: &ureq::Agent, params: &[(&str, String)]) -> Result<(Vec<u8>, Option<DateTime<Utc>>), ureq::Error> {
    let mut req = agent.get(api());
    for (k, v) in params {
        req = req.query(*k, v);
    }
    let mut res = req.call()?;
    let date = res
        .headers()
        .get("date")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| DateTime::parse_from_rfc2822(v).ok())
        .map(|t| t.with_timezone(&Utc));
    Ok((res.body_mut().with_config().limit(64 * 1024 * 1024).read_to_vec()?, date))
}

/// サーバーの時計とPCの時計の差
#[derive(Default)]
struct Clock(Duration);

impl Clock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now() + self.0
    }
}

/// 1回の問い合わせで受け取る件数の上限
const LIMIT: usize = 5000;

/// 上限に達したときは続きも取得する。サーバーは更新の古い順に返す
fn fetch(
    agent: &ureq::Agent,
    params: &[(&str, String)],
    mut after: Option<DateTime<Utc>>,
    clock: &mut Clock,
) -> Result<Vec<Event>, ureq::Error> {
    let mut found: HashMap<String, Event> = HashMap::new();
    for _ in 0..20 {
        let mut q = params.to_vec();
        q.push(("limit", LIMIT.to_string()));
        if let Some(t) = after {
            q.push(("updatedafter", q_time(t)));
        }
        let (body, date) = get(agent, &q)?;
        if let Some(d) = date {
            clock.0 = d - Utc::now();
        }
        let text = String::from_utf8_lossy(&body);
        let rows: Vec<&str> = text.lines().filter(|l| l.starts_with("rs") && l.matches(';').count() >= 12).collect();
        let evs: Vec<Event> = rows.iter().filter_map(|l| Event::parse(l)).collect();
        let last = evs.iter().map(|e| e.updated).max();
        found.extend(evs.into_iter().map(|e| (e.id.clone(), e)));
        if rows.len() < LIMIT || last.is_none() || last <= after {
            break;
        }
        after = last;
    }
    Ok(found.into_values().collect())
}

/// 各版のXMLから最大のマグニチュードと発表機関を返す
pub fn peak_of(agent: &ureq::Agent, id: &str) -> Option<(f64, String)> {
    let mut best: Option<(f64, String)> = None;
    for rev in 1..=10 {
        let body = match get(agent, &[("id", id.to_string()), ("rev", rev.to_string())]) {
            Ok(b) => b.0,
            Err(ureq::Error::StatusCode(404)) => break,
            Err(_) => return best,
        };
        let text = String::from_utf8_lossy(&body);
        let Ok(doc) = roxmltree::Document::parse(&text) else { continue };
        let Some(ev) = doc.descendants().find(|n| n.has_tag_name("event")) else { continue };
        let child = |n: roxmltree::Node, name: &str| {
            n.children().find(|c| c.has_tag_name(name)).and_then(|c| c.text()).unwrap_or("").trim().to_string()
        };
        let pm = child(ev, "preferredMagnitudeID");
        let po = child(ev, "preferredOriginID");
        for org in doc.descendants().filter(|n| n.has_tag_name("origin")) {
            if org.attribute("publicID") != Some(po.as_str()) {
                continue;
            }
            let agency = org
                .children()
                .find(|c| c.has_tag_name("creationInfo"))
                .map(|ci| child(ci, "agencyID"))
                .unwrap_or_default();
            for m in org.children().filter(|c| c.has_tag_name("magnitude")) {
                if m.attribute("publicID") != Some(pm.as_str()) {
                    continue;
                }
                let v = m
                    .children()
                    .find(|c| c.has_tag_name("magnitude"))
                    .map(|mm| child(mm, "value"))
                    .and_then(|s| s.parse::<f64>().ok());
                if let Some(v) = v {
                    if best.as_ref().is_none_or(|b| v > b.0) {
                        best = Some((v, agency.clone()));
                    }
                }
            }
        }
    }
    best
}

pub struct Got {
    pub evs: Vec<Event>,
    /// 問い合わせを始めた時刻
    pub now: DateTime<Utc>,
    /// 問い合わせたときの設定
    pub query: Query,
}

pub enum Msg {
    /// 一覧の取り直し
    History(Got),
    Poll(Got),
    Error(String),
    Log(String, &'static str),
}

pub struct Ctl {
    pub settings: Settings,
    pub reload: bool,
    pub wake: bool,
}

pub type Shared = Arc<(Mutex<Ctl>, Condvar)>;

fn err_text(e: &ureq::Error) -> String {
    format!("{e}")
}

fn load_history(agent: &ureq::Agent, s: &Settings, clock: &mut Clock) -> Result<(Vec<Event>, DateTime<Utc>), ureq::Error> {
    let lo = (s.min_mag - 0.5).max(0.0);
    let load = |clock: &mut Clock| {
        let (now, t0) = (clock.now(), Instant::now());
        let params = [
            ("start", q_time(now - Duration::days(s.history_days as i64))),
            ("end", q_time(now + Duration::days(1))),
            ("minmag", format!("{lo}")),
        ];
        fetch(agent, &params, None, clock).map(|evs| (evs, clock.now() - t0.elapsed()))
    };
    let before = clock.0;
    let (mut evs, mut now) = load(clock)?;
    // PCの時計がずれていたら、サーバーの時刻で期間を計算し直す
    if (clock.0 - before).num_minutes().abs() >= 5 {
        (evs, now) = load(clock)?;
    }
    let mut checks: Vec<usize> = (0..evs.len()).filter(|&i| evs[i].mag < s.min_mag && in_area(s, &evs[i])).collect();
    checks.sort_by(|&a, &b| evs[b].mag.total_cmp(&evs[a].mag));
    checks.truncate(80);
    let ids: Vec<String> = checks.iter().map(|&i| evs[i].id.clone()).collect();
    let results: Vec<Mutex<Option<(f64, String)>>> = ids.iter().map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..6 {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                if i >= ids.len() {
                    break;
                }
                *results[i].lock().unwrap() = peak_of(agent, &ids[i]);
            });
        }
    });
    for (k, &i) in checks.iter().enumerate() {
        if let Some(p) = results[k].lock().unwrap().take() {
            evs[i].peak = p;
        }
    }
    Ok((evs, now))
}

pub fn spawn_worker(shared: Shared, tx: Sender<Msg>, ctx: egui::Context) {
    std::thread::spawn(move || {
        let agent = agent();
        let mut since: Option<DateTime<Utc>> = None;
        let mut clock = Clock::default();
        loop {
            let (s, reload) = {
                let mut g = shared.0.lock().unwrap();
                (g.settings.clone(), std::mem::take(&mut g.reload))
            };
            if reload {
                match load_history(&agent, &s, &mut clock) {
                    Ok((evs, t)) => {
                        since = Some(t - Duration::minutes(5));
                        let _ = tx.send(Msg::History(Got { evs, now: t, query: s.query() }));
                    }
                    Err(e) => {
                        shared.0.lock().unwrap().reload = true;
                        let _ = tx.send(Msg::Error(err_text(&e)));
                    }
                }
            } else if let Some(sn) = since {
                let (now, t0) = (clock.now(), Instant::now());
                match fetch(&agent, &[("end", q_time(now + Duration::days(1)))], Some(sn - Duration::seconds(120)), &mut clock) {
                    Ok(evs) => {
                        if let Some(m) = evs.iter().map(|e| e.updated).max() {
                            since = Some(sn.max(m));
                        }
                        let _ = tx.send(Msg::Poll(Got { evs, now: clock.now() - t0.elapsed(), query: s.query() }));
                    }
                    Err(e) => {
                        let _ = tx.send(Msg::Error(err_text(&e)));
                    }
                }
            }
            ctx.request_repaint();
            let (lock, cv) = &*shared;
            let g = lock.lock().unwrap();
            let wait = std::time::Duration::from_secs(s.poll_sec.max(5));
            let (mut g, _) = cv.wait_timeout_while(g, wait, |c| !c.wake).unwrap();
            g.wake = false;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::sync::mpsc::channel;

    fn row(i: usize, updated: DateTime<Utc>, mag: f64) -> String {
        let t = updated.format("%Y-%m-%d %H:%M:%S%.3f");
        format!("rs{i:06};{t};{t};{mag};mww;36.90;141.70;10;;USGS;M;;Near East Coast of Honshu, Japan\n")
    }

    /// 5200件を持つサーバー。時計は9時間遅れていて、minmagの付いた問い合わせには1秒かけて答える
    fn server() -> (String, Arc<Mutex<Vec<String>>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/query", l.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            let now = Utc::now() - Duration::hours(9);
            for c in l.incoming() {
                let mut c = c.unwrap();
                let mut line = String::new();
                let mut r = BufReader::new(c.try_clone().unwrap());
                r.read_line(&mut line).unwrap();
                let mut h = String::new();
                while r.read_line(&mut h).unwrap() > 2 {
                    h.clear();
                }
                let q = line.split(' ').nth(1).unwrap().replace("%3A", ":");
                log.lock().unwrap().push(q.clone());
                if q.contains("minmag") {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                }
                let after = q.split("updatedafter=").nth(1).map(|v| v.split('&').next().unwrap().to_string());
                let body: String = (0..5200)
                    .map(|i| (i, now - Duration::seconds(5200 - i as i64)))
                    .filter(|(_, t)| after.as_ref().is_none_or(|a| q_time(*t) >= *a))
                    .take(LIMIT)
                    .map(|(i, t)| row(i, t, 6.0))
                    .collect();
                let date = now.format("%a, %d %b %Y %H:%M:%S GMT");
                let _ = write!(c, "HTTP/1.1 200 OK\r\nDate: {date}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        (url, seen)
    }

    #[test]
    fn history_and_poll() {
        let (url, seen) = server();
        unsafe { std::env::set_var("RASPALERT_API", url) };
        let s = Settings { poll_sec: 5, ..Default::default() };
        let shared: Shared = Arc::new((Mutex::new(Ctl { settings: s, reload: true, wake: false }), Condvar::new()));
        let (tx, rx) = channel();
        spawn_worker(shared.clone(), tx, egui::Context::default());

        // 取得中に設定を変える
        std::thread::sleep(std::time::Duration::from_millis(500));
        {
            let mut g = shared.0.lock().unwrap();
            g.settings.min_mag = 4.0;
            g.reload = true;
            g.wake = true;
        }
        let wait = std::time::Duration::from_secs(20);
        for _ in 0..2 {
            let Ok(Msg::History(Got { evs, now, .. })) = rx.recv_timeout(wait) else { panic!("一覧が届かない") };
            assert_eq!(evs.len(), 5200);
            assert!((Utc::now() - Duration::hours(9) - now).num_seconds().abs() < 60);
        }
        assert!(seen.lock().unwrap().iter().any(|q| q.contains("minmag=3.5")));
        let Ok(Msg::Poll(Got { evs, .. })) = rx.recv_timeout(wait) else { panic!("更新が届かない") };
        assert!(!evs.is_empty());
    }
}
