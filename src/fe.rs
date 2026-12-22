//! 緯度・経度からFlinn-Engdahlの日本語地域名を求める。
//! 表と計算方法はLL2FERC（MIT, Ichihai1415）に準拠。
//! 番号：USGS Geoserve Regions（1度ごと、180行×360列）
//! 名称：気象庁防災情報XMLフォーマット 個別コード表（20221118）
use std::sync::OnceLock;

const CODES: &str = include_str!("../assets/fe/codes.csv");
const NAMES_JA: &str = include_str!("../assets/fe/namelist_ja.csv");

struct Table {
    codes: Vec<u16>,
    ja: Vec<String>,
}

fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| {
        let codes: Vec<u16> = CODES
            .trim_start_matches('\u{feff}')
            .split(|c| c == ',' || c == '\n' || c == '\r')
            .filter(|v| !v.trim().is_empty())
            .map(|v| v.trim().parse().unwrap_or(0))
            .collect();
        let mut ja = vec![String::new(); 758];
        for line in NAMES_JA.trim_start_matches('\u{feff}').lines().skip(1) {
            if let Some((c, n)) = line.split_once(',') {
                if let Ok(c) = c.trim().parse::<usize>() {
                    if c < ja.len() {
                        ja[c] = n.trim().to_string();
                    }
                }
            }
        }
        Table { codes, ja }
    })
}

/// 緯度-90度と経度180度は端の行・列に含める
pub fn code(lat: f64, lon: f64) -> Option<u16> {
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return None;
    }
    let r = ((90.0 - lat).floor() as usize).min(179);
    let c = ((180.0 + lon).floor() as usize).min(359);
    table().codes.get(r * 360 + c).copied().filter(|&v| v >= 1)
}

pub fn name_ja(lat: f64, lon: f64) -> Option<&'static str> {
    let n = table().ja.get(code(lat, lon)? as usize)?;
    (!n.is_empty()).then_some(n.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn table_size() {
        assert_eq!(table().codes.len(), 180 * 360);
        assert!(table().ja[1..].iter().all(|n| !n.is_empty()));
    }
    #[test]
    fn examples() {
        println!("{:?} {:?}", code(52.6, 160.4), name_ja(52.6, 160.4));
        println!("{:?}", name_ja(35.79, 135.79));
        println!("{:?}", name_ja(-8.37, 121.5));
    }
}
