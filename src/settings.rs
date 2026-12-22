use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub lang: String,
    pub time_mode: String,
    pub min_mag: f64,
    pub region_mode: String,
    pub center_lat: f64,
    pub center_lon: f64,
    pub radius_km: f64,
    pub raise_window: bool,
    pub raise_on_update: bool,
    pub always_on_top: bool,
    pub sound: bool,
    pub sound_file: String,
    pub quiet: bool,
    pub quiet_from: u32,
    pub quiet_to: u32,
    pub span: f64,
    pub show_plates: bool,
    pub show_borders: bool,
    pub show_cities: bool,
    pub show_inset: bool,
    pub show_grid: bool,
    pub show_legend: bool,
    pub anim: bool,
    pub anim_speed: f64,
    pub depth_unit: String,
    pub poll_sec: u64,
    pub history_days: u32,
    pub list: bool,
    pub side_tab: String,
    pub tts: bool,
    pub tts_new: bool,
    pub tts_upd: bool,
    pub tts_quiet: bool,
    pub tts_lang: String,
    /// 読み上げソフトの起動コマンド
    pub tts_cmd: String,
    pub tts_tpl: BTreeMap<String, String>,
}

/// 一覧の取り直しが要る設定：最小マグニチュード、日数、地域、中心の緯度と経度、半径
pub type Query = (f64, u32, String, f64, f64, f64);

impl Settings {
    pub fn query(&self) -> Query {
        (self.min_mag, self.history_days, self.region_mode.clone(), self.center_lat, self.center_lon, self.radius_km)
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lang: "ja".into(),
            time_mode: "both".into(),
            min_mag: 5.5,
            region_mode: "world".into(),
            center_lat: 35.68,
            center_lon: 139.77,
            radius_km: 3000.0,
            raise_window: true,
            raise_on_update: false,
            always_on_top: false,
            sound: true,
            sound_file: String::new(),
            quiet: true,
            quiet_from: 23,
            quiet_to: 7,
            span: 46.0,
            show_plates: true,
            show_borders: true,
            show_cities: true,
            show_inset: true,
            show_grid: true,
            show_legend: true,
            anim: true,
            anim_speed: 1.0,
            depth_unit: "km".into(),
            poll_sec: 15,
            history_days: 7,
            list: true,
            side_tab: "list".into(),
            tts: false,
            tts_new: true,
            tts_upd: false,
            tts_quiet: true,
            tts_lang: "ja".into(),
            tts_cmd: String::new(),
            tts_tpl: BTreeMap::new(),
        }
    }
}

/// 実行ファイルと同じフォルダーのsettings.jsonを優先する
pub fn path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("settings.json");
            if p.exists() {
                return p;
            }
        }
    }
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("RaspAlert").join("settings.json")
}

/// 読めなかったときは初期値と、元のファイルの場所を返す
pub fn load() -> (Settings, Option<PathBuf>) {
    load_from(&path())
}

fn load_from(p: &Path) -> (Settings, Option<PathBuf>) {
    let text = match std::fs::read_to_string(p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Settings::default(), None),
        Err(_) => return (Settings::default(), Some(keep(p))),
    };
    match serde_json::from_str::<Settings>(text.trim_start_matches('\u{feff}')) {
        Ok(mut s) => {
            s.history_days = s.history_days.clamp(1, 30);
            s.poll_sec = s.poll_sec.clamp(5, 600);
            (s, None)
        }
        Err(_) => (Settings::default(), Some(keep(p))),
    }
}

/// 上書きされる前に写しを残す
fn keep(p: &Path) -> PathBuf {
    let bak = p.with_extension("json.bak");
    if std::fs::copy(p, &bak).is_ok() { bak } else { p.to_path_buf() }
}

pub fn save(s: &Settings) -> Result<(), String> {
    save_to(&path(), s).map_err(|e| e.to_string())
}

/// 書きかけのファイルが残らないよう、別名で書いてから置き換える
fn save_to(p: &Path, s: &Settings) -> std::io::Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = p.with_extension("json.tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(serde_json::to_string_pretty(s)?.as_bytes())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, p).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// 二重起動の防止。起動済みならErr。ロックできない環境ではOk(None)
pub fn lock() -> Result<Option<std::fs::File>, ()> {
    let p = path().with_file_name("raspalert.lock");
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let Ok(f) = std::fs::File::create(p) else { return Ok(None) };
    match f.try_lock() {
        Ok(()) => Ok(Some(f)),
        Err(std::fs::TryLockError::WouldBlock) => Err(()),
        Err(_) => Ok(None),
    }
}

pub fn quiet_hours(s: &Settings) -> bool {
    use chrono::Timelike;
    let h = chrono::Local::now().hour();
    let (a, b) = (s.quiet_from, s.quiet_to);
    if a < b { a <= h && h < b } else { h >= a || h < b }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn broken_file_is_kept() {
        let d = std::env::temp_dir().join(format!("raspalert_test_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("settings.json");
        assert!(load_from(&p).1.is_none());

        let s = Settings { min_mag: 4.5, history_days: 99, ..Default::default() };
        save_to(&p, &s).unwrap();
        save_to(&p, &s).unwrap();
        assert_eq!(load_from(&p), (Settings { history_days: 30, ..s.clone() }, None));

        let text = std::fs::read_to_string(&p).unwrap();
        std::fs::write(&p, format!("\u{feff}{text}")).unwrap();
        assert_eq!(load_from(&p).0.min_mag, 4.5);

        std::fs::write(&p, "{\"min_mag\": 4.5,}").unwrap();
        let (t, bak) = load_from(&p);
        assert_eq!(t, Settings::default());
        assert_eq!(std::fs::read_to_string(bak.unwrap()).unwrap(), "{\"min_mag\": 4.5,}");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
