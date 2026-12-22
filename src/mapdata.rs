use serde_json::Value;

pub fn merc(lat: f64) -> f64 {
    let la = lat.clamp(-85.0, 85.0).to_radians();
    (std::f64::consts::FRAC_PI_4 + la / 2.0).tan().ln()
}

pub fn inv_merc(y: f64) -> f64 {
    (2.0 * y.exp().atan() - std::f64::consts::FRAC_PI_2).to_degrees()
}

/// 経度とメルカトル図法のyで表した線・面。面は三角形分割済み
pub struct Poly {
    pub lon_min: f64,
    pub lon_max: f64,
    pub lat_min: f64,
    pub lat_max: f64,
    pub pts: Vec<(f64, f64)>,
    pub tris: Vec<u32>,
}

pub struct City {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub rank: i64,
}

pub struct MapData {
    pub land: Vec<Poly>,
    pub lakes: Vec<Poly>,
    pub borders: Vec<Poly>,
    pub plates: Vec<Poly>,
    pub cities: Vec<City>,
    /// 右下の世界地図用（正距円筒図法）
    pub inset: Vec<Poly>,
}

fn coords(v: &Value) -> Vec<(f64, f64)> {
    v.as_array()
        .map(|a| a.iter().filter_map(|p| Some((p.get(0)?.as_f64()?, p.get(1)?.as_f64()?))).collect())
        .unwrap_or_default()
}

fn make(raw: &[(f64, f64)], fill: bool, project: bool) -> Poly {
    let (mut a, mut b, mut c, mut d) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for &(lo, la) in raw {
        a = a.min(lo);
        b = b.max(lo);
        c = c.min(la);
        d = d.max(la);
    }
    let pts: Vec<(f64, f64)> = raw.iter().map(|&(lo, la)| (lo, if project { merc(la) } else { la })).collect();
    let mut tris = Vec::new();
    if fill && pts.len() >= 3 {
        let flat: Vec<f64> = pts.iter().flat_map(|&(x, y)| [x, y]).collect();
        if let Ok(t) = earcutr::earcut(&flat, &[], 2) {
            tris = t.into_iter().map(|i| i as u32).collect();
        }
    }
    Poly { lon_min: a, lon_max: b, lat_min: c, lat_max: d, pts, tris }
}

impl MapData {
    pub fn load(json: &str) -> MapData {
        let v: Value = serde_json::from_str(json).expect("map.json");
        let list = |k: &str| -> Vec<Vec<(f64, f64)>> {
            v[k].as_array().map(|a| a.iter().map(coords).filter(|p| p.len() >= 2).collect()).unwrap_or_default()
        };
        let land_raw = list("land");
        let inset = land_raw
            .iter()
            .filter_map(|p| {
                let poly = make(p, false, false);
                if poly.lon_max - poly.lon_min < 2.0 && poly.lat_max - poly.lat_min < 2.0 {
                    return None;
                }
                let step = (p.len() / 60).max(1);
                let pts: Vec<(f64, f64)> = p.iter().step_by(step).cloned().collect();
                (pts.len() >= 3).then(|| make(&pts, true, false))
            })
            .collect();
        let mut cities: Vec<City> = v["cities"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|c| {
                        Some(City {
                            name: c.get(0)?.as_str()?.to_string(),
                            lat: c.get(1)?.as_f64()?,
                            lon: c.get(2)?.as_f64()?,
                            rank: c.get(3)?.as_i64()?,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        cities.sort_by_key(|c| c.rank);
        MapData {
            land: land_raw.iter().map(|p| make(p, true, true)).collect(),
            lakes: list("lakes").iter().map(|p| make(p, true, true)).collect(),
            borders: list("borders").iter().map(|p| make(p, false, true)).collect(),
            plates: list("plates").iter().map(|p| make(p, false, true)).collect(),
            cities,
            inset,
        }
    }
}
