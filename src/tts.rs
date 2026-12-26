use crate::quake::Event;
use crate::settings::Settings;
use chrono::{Datelike, FixedOffset, Local, Timelike};
use std::time::{Duration, Instant};

pub const VARS: &str = "{source} {agency} {tz} {month} {monthname} {day} {hour} {minute} {region} {depth} {unit} {mag} {mode_note}";

pub fn default_template(lang: &str, kind: &str) -> &'static str {
    match (lang, kind) {
        ("ja", "new") => "{source}が暫定マグニチュード{mag}の地震を検知しました。{tz}{month}月{day}日{hour}時{minute}分ごろ、震央は{region}、震源の深さは{depth}{unit}です。{mode_note}",
        ("ja", _) => "{source}地震情報の更新。{tz}{month}月{day}日{hour}時{minute}分ごろの{region}の地震について、震源の深さは{depth}{unit}、マグニチュードは{mag}に更新されました。",
        ("en", "new") => "{source} has detected an earthquake with a preliminary magnitude of {mag}. At about {hour}:{minute} {tz}, {monthname} {day}, the epicenter was {region}, at a depth of {depth} {unit}.{mode_note}",
        ("en", _) => "{source} earthquake update. The {region} earthquake at {hour}:{minute} {tz}, {monthname} {day}, now has a depth of {depth} {unit} and a magnitude of {mag}.",
        ("zh", "new") => "{source}检测到暂定震级{mag}级的地震。{tz}{month}月{day}日{hour}时{minute}分左右，震中位于{region}，震源深度{depth}{unit}。{mode_note}",
        ("zh", _) => "{source}地震信息更新。{tz}{month}月{day}日{hour}时{minute}分左右{region}的地震，震源深度更新为{depth}{unit}，震级更新为{mag}级。",
        ("ko", "new") => "{source}가 잠정 규모 {mag}의 지진을 감지했습니다. {tz} {month}월 {day}일 {hour}시 {minute}분쯤, 진앙은 {region}, 진원 깊이는 {depth}{unit}입니다. {mode_note}",
        ("ko", _) => "{source} 지진 정보 갱신. {tz} {month}월 {day}일 {hour}시 {minute}분쯤 발생한 {region} 지진의 정보가 갱신되었습니다. 진원 깊이는 {depth}{unit}, 규모는 {mag}입니다.",
        _ => default_template("en", kind),
    }
}

fn word(key: &str, lang: &str) -> &'static str {
    let i = ["ja", "en", "zh", "ko"].iter().position(|l| *l == lang).unwrap_or(1);
    let v: [&str; 4] = match key {
        "source" => ["ラズベリーシェイク", "Raspberry Shake", "Raspberry Shake", "라즈베리 셰이크"],
        "jst" => ["日本時間", "Japan time", "日本时间", "일본 시간"],
        "utc" => ["協定世界時", "UTC", "协调世界时", "협정 세계시"],
        "km" => ["キロメートル", "kilometers", "公里", "킬로미터"],
        "mi" => ["マイル", "miles", "英里", "마일"],
        _ => ["この情報は自動処理によるものです。", " This is an automatic solution.", "本信息为自动测定结果。",
              "이 정보는 자동 처리에 의한 것입니다."],
    };
    v[i]
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September",
    "October", "November", "December"];

pub fn template(s: &Settings, kind: &str, lang: &str) -> String {
    s.tts_tpl
        .get(&format!("{lang}_{kind}"))
        .filter(|t| !t.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| default_template(lang, kind).to_string())
}

/// {name}を値に置き換える。未知の名前はそのまま残す
fn render(tpl: &str, vars: &[(&str, String)]) -> String {
    let mut out = String::new();
    let mut rest = tpl;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('}') {
            Some(j) => {
                let name = &after[..j];
                match vars.iter().find(|(k, _)| *k == name) {
                    Some((_, v)) => out.push_str(v),
                    None => {
                        out.push('{');
                        out.push_str(name);
                        out.push('}');
                    }
                }
                rest = &after[j + 1..];
            }
            None => {
                out.push_str(&rest[i..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 発表した機関の名前。機関名が無いときだけRaspberry Shakeとする
fn source(e: &Event, lang: &str) -> String {
    let a = e.agency.trim();
    if a.is_empty() { word("source", lang).to_string() } else { a.to_string() }
}

pub fn text(s: &Settings, e: &Event, kind: &str, tpl: Option<&str>) -> String {
    let lang = s.tts_lang.as_str();
    let (date, tz) = match s.time_mode.as_str() {
        "utc" => {
            let t = e.time;
            ((t.month(), t.day(), t.hour(), t.minute()), word("utc", lang))
        }
        "local" => {
            let t = e.time.with_timezone(&Local);
            ((t.month(), t.day(), t.hour(), t.minute()), "")
        }
        _ => {
            let t = e.time.with_timezone(&FixedOffset::east_opt(9 * 3600).unwrap());
            ((t.month(), t.day(), t.hour(), t.minute()), word("jst", lang))
        }
    };
    let (mo, d, h, mi) = date;
    let mile = s.depth_unit == "mi";
    let depth = if mile { e.depth * 0.621371 } else { e.depth };
    let vars = [
        ("source", source(e, lang)),
        ("agency", e.agency.clone()),
        ("tz", tz.to_string()),
        ("month", mo.to_string()),
        ("monthname", MONTHS[(mo as usize).saturating_sub(1)].to_string()),
        ("day", d.to_string()),
        ("hour", h.to_string()),
        ("minute", if lang == "en" { format!("{mi:02}") } else { mi.to_string() }),
        ("region", e.region_in(lang)),
        ("depth", format!("{depth:.0}")),
        ("unit", word(if mile { "mi" } else { "km" }, lang).to_string()),
        ("mag", format!("{:.1}", e.mag)),
        ("mode_note", if e.mode == "A" { word("auto", lang).to_string() } else { String::new() }),
    ];
    let t = tpl.map(|t| t.to_string()).unwrap_or_else(|| template(s, kind, lang));
    render(&t, &vars)
}

/// 空白で分割する。" "の中は分割せず、\はWindowsのパスとしてそのまま扱う
fn split_args(cmd: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let (mut quoted, mut has) = (false, false);
    for c in cmd.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                has = true;
            }
            c if c.is_whitespace() && !quoted => {
                if has {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            c => {
                cur.push(c);
                has = true;
            }
        }
    }
    if has {
        out.push(cur);
    }
    out
}

fn url_encode(t: &str) -> String {
    let mut o = String::new();
    for b in t.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

/// 分割後に置き換えるため、空白を含む文も1つの引数になる
pub fn command(cmd: &str, text: &str) -> Vec<String> {
    let enc = url_encode(text);
    split_args(cmd).into_iter().map(|a| a.replace("{text_url}", &enc).replace("{text}", text)).collect()
}

pub enum Fail {
    NoCommand,
    Start(String),
    Exit(String),
}

/// 読み上げソフトを起動し、終わるまで待つ（最長1分）。文を渡せたらsentを呼ぶ
pub fn speak(cmd: &str, text: &str, mut sent: impl FnMut()) -> Result<(), Fail> {
    let args = command(cmd.trim(), text);
    let Some((prog, rest)) = args.split_first() else { return Err(Fail::NoCommand) };
    let mut c = std::process::Command::new(prog);
    c.args(rest).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = c.spawn().map_err(|e| Fail::Start(format!("{prog}: {e}")))?;
    let start = Instant::now();
    let mut told = false;
    loop {
        if let Ok(Some(st)) = child.try_wait() {
            if !st.success() {
                return Err(Fail::Exit(st.code().map_or("-".into(), |c| c.to_string())));
            }
            if !told {
                sent();
            }
            return Ok(());
        }
        if !told && start.elapsed() > Duration::from_secs(2) {
            told = true;
            sent();
        }
        if start.elapsed() > Duration::from_secs(60) {
            std::thread::spawn(move || child.wait());
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_is_agency() {
        let row = |a: &str| {
            let r = format!("rs1;2026-12-25 22:00:00.0;2026-12-25 21:52:23.0;5.5;mb;0.89;119.93;10;;{a};M;;Minahassa Peninsula, Sulawesi");
            Event::parse(&r).unwrap()
        };
        let mut s = Settings::default();
        for (lang, name) in [("ja", "ラズベリーシェイク"), ("en", "Raspberry Shake"), ("zh", "Raspberry Shake"), ("ko", "라즈베리 셰이크")] {
            s.tts_lang = lang.into();
            for kind in ["new", "upd"] {
                assert!(text(&s, &row("GFZ"), kind, None).starts_with("GFZ"));
                assert!(!text(&s, &row("GFZ"), kind, None).contains(name));
                assert!(text(&s, &row(""), kind, None).starts_with(name));
            }
        }
    }

    /// RASPALERT_SAMPLE：QuakeLinkのtext形式のファイル
    #[test]
    fn sample() {
        let Ok(p) = std::env::var("RASPALERT_SAMPLE") else { return };
        let mut s = Settings::default();
        for line in std::fs::read_to_string(p).unwrap().lines() {
            let Some(mut e) = Event::parse(line) else { continue };
            for lang in ["ja", "en", "zh", "ko"] {
                s.tts_lang = lang.into();
                for k in ["new", "upd"] {
                    println!("[{lang}/{k}] {}", text(&s, &e, k, None));
                }
            }
            e.mode = "A".into();
            s.tts_lang = "ja".into();
            println!("[ja/new/auto] {}", text(&s, &e, "new", None));
            println!("{:?}", command(r#""C:\Program Files\x y\talk.exe" /t "{text}" http://127.0.0.1:1/?t={text_url}"#, "a b&c"));
            println!();
        }
    }
}

#[cfg(test)]
mod send_tests {
    /// RASPALERT_CMD：実行するコマンド
    #[test]
    fn run() {
        let Ok(cmd) = std::env::var("RASPALERT_CMD") else { return };
        let t = std::env::var("RASPALERT_TEXT")
            .unwrap_or_else(|_| "USGSが暫定マグニチュード6.7の地震を検知しました。A&B \"引用\" 100%".into());
        assert!(super::speak(&cmd, &t, || println!("送信")).is_ok());
    }
}
