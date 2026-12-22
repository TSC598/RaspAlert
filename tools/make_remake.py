# 検知音の合成。R2bがassets/detect.wav
# 旋律はUniversfield「Ringtone 021」（Pixabay）による。原曲の音源は使っていない
import os, sys, wave
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from make_sound import R, OUT, loud
from make_melody import hz
rng = np.random.default_rng(21)
T = lambda d: np.arange(int(R * d)) / R
def lp(x, fc):  # なめらかな低域通過（周波数の側で掛ける）
    F = np.fft.rfft(x, 2 * len(x)); f = np.fft.rfftfreq(2 * len(x), 1 / R); return np.fft.irfft(F / (1 + (f / fc) ** 4) ** .5)[:len(x)]
def click(d, lo, hi, dec):  # 叩いた瞬間の雑音
    n = rng.standard_normal(int(R * d)); return (lp(n, hi) - lp(n, lo)) * np.exp(-dec * T(d))
def modal(f, dur, modes, t60, tilt, hit=0.0):  # 倍音ごとに減り方が違い、2本ずつわずかにずれてうなる
    t = T(dur); x = np.zeros((len(t), 2))
    for r, a in modes:
        if f * r > 17000: continue
        env = np.exp(-6.9 * t / (t60 * r ** -tilt * (880 / f) ** .4))
        for s, c in ((-1, 0), (1, 1)):
            x[:, c] += a * np.sin(2 * np.pi * f * r * (1 + s * .0006) * t + rng.uniform(0, .6)) * env
            x[:, 1 - c] += .5 * a * np.sin(2 * np.pi * f * r * (1 + s * .0006) * t) * env
    x *= np.minimum(t / .0015, 1)[:, None]
    if hit: h = click(.03, 1500, 9000, 180); x[:len(h)] += hit * h[:, None]
    return x
def celesta(f, d=3.0): return modal(f, d, ((1, 1), (2.0, .18), (4.0, .30), (6.1, .08), (10.9, .05)), 2.6, .75, .25)
def vibra(f, d=3.0):
    x = modal(f, d, ((1, 1), (4.0, .22), (9.9, .06)), 4.0, .9, .15); return x * (1 + .14 * np.sin(2 * np.pi * 5.2 * T(d)))[:, None]
def handbell(f, d=3.2): return modal(f, d, ((.5, .25), (1, 1), (1.5, .12), (2.0, .55), (2.99, .28), (4.1, .16), (5.4, .09)), 3.4, .6, .2)
def epiano(f, d=2.6):  # FM電子ピアノ：胴の音と、金属の「チン」
    t = T(d); out = []
    for dt in (-.0012, .0012):
        g = f * (1 + dt); body = np.sin(2 * np.pi * g * t + 1.1 * np.exp(-3 * t) * np.sin(2 * np.pi * g * t))
        tine = .35 * np.sin(2 * np.pi * g * t + .9 * np.exp(-9 * t) * np.sin(2 * np.pi * 14 * g * t)) * np.exp(-4 * t); out.append((body + tine) * np.exp(-2.1 * t) * np.minimum(t / .002, 1))
    return np.stack(out, 1)
def pluck(f, d=1.8, bright=1.0):  # のこぎり波7本＋閉じていくフィルター（今ふうのシンセ）
    t = T(d); x = np.zeros((len(t), 2))
    for i, c in enumerate(np.linspace(-1, 1, 7)):
        g = f * 2 ** (c * 9 / 1200); s = np.zeros(len(t)); ph = rng.uniform(0, 6.28)
        for k in range(1, int(9000 / g) + 1):  # 高い倍音ほど早く消す＝フィルターが閉じる動き
            s += np.sin(k * (2 * np.pi * g * t + ph)) / k * np.exp(-t * (2.6 + k * 1.5 / bright))
        x[:, 0] += s * (1 - .6 * c) / 2; x[:, 1] += s * (1 + .6 * c) / 2
    return x * np.minimum(t / .003, 1)[:, None] * .5
def pad(fs, d):  # 下でふわっと支える和音
    t = T(d); x = np.zeros((len(t), 2))
    for f in fs:
        for c in (-6, -2, 3, 7):
            g = f * 2 ** (c / 1200); s = sum(np.sin(2 * np.pi * g * k * t + rng.uniform(0, 6.28)) / k ** 1.8 for k in range(1, 7))
            x[:, 0] += s * (1 - c / 12); x[:, 1] += s * (1 + c / 12)
    return x * (np.minimum(t / .12, 1) * np.minimum((d - t) / .5, 1))[:, None] / (4 * len(fs))
def bass(f, d=1.6):
    t = T(d); s = np.sin(2 * np.pi * f / 2 * t) * .8 + sum(np.sin(2 * np.pi * f / 2 * k * t) / k * np.exp(-t * (2 + 2.2 * k)) for k in range(2, 12))
    return np.stack([s, s], 1) * (np.exp(-1.6 * t) * np.minimum(t / .004, 1))[:, None]
def reverb(x, sec=1.5, wet=.25):  # 広がりのある残響
    t = T(sec); ir = np.stack([lp(rng.standard_normal(len(t)), 6500) * np.exp(-6.9 * t / sec) * np.minimum(t / .012, 1) for _ in (0, 1)], 1)
    ir /= np.sqrt((ir ** 2).sum(0)); n = len(x) + len(ir)
    w = np.fft.irfft(np.fft.rfft(x, n, axis=0) * np.fft.rfft(ir, n, axis=0), n, axis=0)[:len(x)]
    return x + wet * np.roll(w, int(.018 * R), 0)
def save(name, y):
    m = y.mean(1); y = y * 10 ** (-15 / 20) / loud(m); p = np.abs(y).max(); lim = 10 ** (-1.5 / 20)
    if p > lim * .8: y = np.where(np.abs(y) > lim * .7, np.sign(y) * lim * (.7 + .3 * np.tanh((np.abs(y) / lim - .7) / .3)), y)  # 山だけなだらかに抑える
    with wave.open(os.path.join(OUT, name + '.wav'), 'wb') as w:
        w.setnchannels(2); w.setsampwidth(2); w.setframerate(R); w.writeframes((y * 32767).astype('<i2').tobytes())
    print(f'{name} {len(y) / R:.2f}秒 山 {20 * np.log10(np.abs(y).max()):.1f}dBFS')
def remake(name, layers, bpm=100, beats=4, rep=3, fb=.4, pads=None, low=.5, wet=.25, mel='E5 G5 C5 G4 A4', tail=1.0):
    st = 60 / bpm / 4; per = st * 4 * beats; n = int(R * (rep * per + tail)); x = np.zeros((n, 2)); b = np.zeros((n, 2))
    def put(buf, s, sig, g=1.0):
        i = int(R * s); k = min(len(sig), n - i); buf[i:i + k] += g * sig[:k]
    for r in range(rep):
        for i, (m, v, p) in enumerate(zip(mel.split(), (1, .85, .95, .8, .92), (-.15, .25, -.05, -.3, .15))):
            for inst, g, tr in layers:
                s = inst(hz(m) * 2 ** (tr / 12)); s = s / np.abs(s).max(); put(x, r * per + i * st, s * [1 - p, 1 + p], g * v)
        if low: s = bass(hz('C4')); put(b, r * per, s / np.abs(s).max(), low)
        if pads: s = pad([hz(q) for q in pads.split()], per); put(b, r * per, s / np.abs(s).max(), .3)
    y = x + b; d = int(R * st * 4)
    for k in range(1, 5): e = fb ** k * lp(x[:, 0], 5000 / k), fb ** k * lp(x[:, 1], 5000 / k); e = np.stack(e if k % 2 == 0 else e[::-1], 1); y[k * d:] += e[:n - k * d]
    y = reverb(y, 1.6, wet); f = int(R * .5); y[-f:] *= np.linspace(1, 0, f)[:, None] ** 1.5; save(name, y)
if __name__ == '__main__':
    remake('R1_チェレスタ', [(celesta, 1, 0), (epiano, .35, 0)], pads='C4 G4')
    remake('R2_電子ピアノ', [(epiano, 1, 0), (celesta, .2, 12)], pads='C4 E4 G4')
    remake('R2b_電子ピアノ_2回', [(epiano, 1, 0), (celesta, .2, 12)], pads='C4 E4 G4', rep=2)
    remake('R3_ハンドベル', [(handbell, 1, 0)], wet=.32)
    remake('R4_ビブラフォン', [(vibra, 1, 0), (epiano, .25, 0)], wet=.3)
    remake('R5_今ふうのシンセ', [(pluck, 1, 0), (celesta, .3, 12)], low=.7)
    remake('R6_重ねて派手に', [(pluck, .8, 0), (handbell, .6, 0), (celesta, .25, 12)], pads='C4 G4', low=.8)
