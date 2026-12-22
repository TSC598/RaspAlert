use std::time::Duration;

/// 標準の検知音。出典はnotices/DATA-NOTICE.txt
const DETECT: &[u8] = include_bytes!("../assets/detect.wav");

/// 検知音の再生を始め、音の長さを返す。fileが空なら標準の音
pub fn play(file: &str) -> Duration {
    let file = file.trim().to_string();
    let own = if file.is_empty() { None } else { std::fs::read(&file).ok() };
    let len = wav_len(own.as_deref().unwrap_or(DETECT));
    #[cfg(windows)]
    {
        use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_MEMORY, SND_NODEFAULT};
        let ok = unsafe {
            if own.is_some() {
                let w: Vec<u16> = file.encode_utf16().chain(std::iter::once(0)).collect();
                PlaySoundW(w.as_ptr(), std::ptr::null_mut(), SND_FILENAME | SND_ASYNC | SND_NODEFAULT)
            } else {
                PlaySoundW(DETECT.as_ptr() as *const u16, std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT)
            }
        };
        if ok == 0 {
            return Duration::ZERO;
        }
    }
    #[cfg(not(windows))]
    {
        let use_own = own.is_some();
        std::thread::spawn(move || {
            let path = if use_own {
                std::path::PathBuf::from(&file)
            } else {
                let p = std::env::temp_dir().join("raspalert_detect.wav");
                if std::fs::metadata(&p).map(|m| m.len()).ok() != Some(DETECT.len() as u64) {
                    let _ = std::fs::write(&p, DETECT);
                }
                p
            };
            for player in ["pw-play", "paplay", "aplay", "afplay"] {
                if std::process::Command::new(player)
                    .arg(&path)
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status()
                    .is_ok_and(|s| s.success())
                {
                    break;
                }
            }
        });
    }
    len
}

/// WAVの長さ。解析できなければ0
fn wav_len(b: &[u8]) -> Duration {
    let u32_at = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()));
    if b.get(..4) != Some(b"RIFF") || b.get(8..12) != Some(b"WAVE") {
        return Duration::ZERO;
    }
    let (mut i, mut rate) = (12usize, 0u32);
    while let (Some(id), Some(n)) = (b.get(i..i + 4), u32_at(i + 4)) {
        match id {
            b"fmt " => rate = u32_at(i + 16).unwrap_or(0), // バイト/秒
            b"data" if rate > 0 => {
                let n = (n as usize).min(b.len() - i - 8);
                return Duration::from_secs_f64(n as f64 / rate as f64);
            }
            _ => {}
        }
        i = i.saturating_add(8).saturating_add(n as usize).saturating_add(n as usize & 1);
    }
    Duration::ZERO
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn length() {
        assert!((wav_len(DETECT).as_secs_f64() - 5.8).abs() < 0.01);
        assert_eq!(wav_len(b"not a wav"), Duration::ZERO);
        assert_eq!(wav_len(&DETECT[..30]), Duration::ZERO);
    }
}
