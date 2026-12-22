# 通知音の試作と、音声合成の共通関数（44.1kHz・モノラル・16bit）
# 緊急地震速報や救急車の音と紛らわしい音は作らない
import os, wave
import numpy as np
R = 44100
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'sound_candidates')
os.makedirs(OUT, exist_ok=True)
def osc(f, dur, kind='saw', top=6000, edge=0.006):
    """倍音をtop[Hz]まで足した音。fは高さ（数か、時間ごとの配列）。saw＝ビリビリ、square＝電子ブザー"""
    n = int(R * dur); t = np.arange(n) / R; f = np.broadcast_to(np.asarray(f, float), n)
    ph = 2 * np.pi * np.cumsum(f) / R; x = np.zeros(n); k = 1
    while k * f.min() < top:
        x += np.sin(k * ph) / k * np.clip((top - k * f) / (top * 0.3), 0, 1); k += 2 if kind == 'square' else 1
    return x * np.minimum(1, np.minimum(t, dur - t) / edge)
def seq(parts, total):
    out = np.zeros(int(R * total))
    for s, x in parts:
        i = int(R * s); n = min(len(x), len(out) - i); out[i:i + n] += x[:n]
    return out
def loud(x):  # いちばん大きい0.1秒の実効値
    n = R // 10; c = np.cumsum(np.concatenate([[0], x ** 2])); return np.sqrt(np.max(c[n:] - c[:-n]) / n)
def save(name, x):
    x = x * 10 ** (-15 / 20) / loud(x); x = x * min(1, 10 ** (-1.5 / 20) / np.max(np.abs(x)))
    with wave.open(os.path.join(OUT, name + '.wav'), 'wb') as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(R); w.writeframes((x * 32767).astype('<i2').tobytes())
    print(f'{name} {len(x) / R:.2f}秒 山 {20 * np.log10(np.max(np.abs(x))):.1f} 実効 {20 * np.log10(loud(x)):.1f}dBFS')
if __name__ == '__main__':
    # 1：低いブザー「ブーッ、ブーッ」：わずかにずれた2つの音でうなる
    low = lambda d: osc(196, d, top=4000) + osc(199.5, d, top=4000)
    save('1_低いブザー', seq([(0, low(0.55)), (0.75, low(0.55))], 1.35))
    # 2：電子ブザー「ビーッ、ビーッ、ビーッ」
    save('2_電子ブザー', seq([(i * 0.5, osc(880, 0.32, 'square')) for i in range(3)], 1.4))
    # 3：不協和音の警報「プァーッ、プァーッ」：半音ぶつけた2音
    dis = lambda d: osc(554.4, d, top=5000) + osc(587.3, d, top=5000)
    save('3_不協和音', seq([(0, dis(0.5)), (0.68, dis(0.5))], 1.25))
    # 4：アラーム「ピピピピッ、ピピピピッ」
    save('4_ピピピピ', seq([(r * 0.62 + i * 0.1, osc(2093, 0.055, 'square', 9000, 0.004)) for r in range(2) for i in range(4)], 1.05))
    # 5：せり上がる警報「ウィッ、ウィッ、ウィッ」
    up = 520 * (1250 / 520) ** np.linspace(0, 1, int(R * 0.26))
    save('5_せり上がり', seq([(i * 0.36, osc(up, 0.26, 'saw', 5000)) for i in range(3)], 1.05))
    # 6：震えるブザー「ビリリリリッ」：1秒に25回、高さが入れ替わる
    t = np.arange(int(R * 1.1)) / R
    save('6_震えるブザー', osc(np.where((t * 25) % 1 < 0.5, 700.0, 933.0), 1.1, 'square', 5000))
