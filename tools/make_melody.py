# 通知音の試作（旋律）と、音名の変換
import os, sys
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from make_sound import R, seq, save
N = {n: i for i, n in enumerate(['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'])}
hz = lambda s: 440 * 2 ** ((N[s[:-1]] + 12 * (int(s[-1]) + 1) - 69) / 12)
TIMBRE = {  # （倍数、強さ、減り方の倍率）
    'bell': ((1, 1, 1), (2, .12, 1.8), (3, .06, 2.5), (5.4, .04, 6)),
    'glass': ((1, 1, 1), (2.76, .18, 2.5), (5.4, .07, 5)),
    'chime': ((1, 1, 1), (2, .3, 1.5), (3, .15, 2), (4.2, .1, 3)),
    'soft': ((1, 1, 1), (3, .11, 1.3), (5, .04, 1.6)),
    'mallet': ((1, 1, 1), (4, .22, 5), (9.2, .06, 12)),
}
def note(f, kind, decay=3.0, dur=2.2):
    t = np.arange(int(R * dur)) / R
    return sum(a * np.sin(2 * np.pi * f * k * t) * np.exp(-decay * m * t) for k, a, m in TIMBRE[kind]) * np.minimum(t / .006, 1)
def make(name, mel, times, kind='bell', period=1.9, rep=3, bass=None, echo=0, decay=3.0):
    parts = []
    for r in range(rep):
        for s, t in zip(mel.split(), times): parts.append((r * period + t, note(hz(s), kind, decay)))
        if bass: parts.append((r * period, .6 * note(hz(bass), 'soft', 1.8)))
    x = seq(parts, rep * period + .3); d = int(R * echo) if echo else 0; y = x.copy()
    for k in range(1, 4) if d else (): y[k * d:] += .4 ** k * x[:len(x) - k * d]
    n = int(R * .3); y[-n:] *= np.linspace(1, 0, n); save(name, y)
even = lambda st, n=5: [i * st for i in range(n)]
AREA = [0, .15, .5, .65, .87]   # エリアメールに近い「タタッ、タタター」
if __name__ == '__main__':
    make('E01_跳ねて上がる',   'A5 D5 F#5 A5 D6', AREA)
    make('E02_跳ねて下がる',   'G5 E5 C6 G5 D5', even(.16), 'bell', 2.4, 3, 'C4', .6)
    make('E03_間を取った形',   'C5 G5 E5 C6 G5', AREA, 'bell', 2.2, 3, 'C4', .55)
    make('E04_下りるだけ',     'D6 B5 G5 E5 D5', even(.15), 'chime')
    make('E05_少し緊張',       'A5 D5 G5 A5 D6', AREA, 'bell')            # sus4：明るくも暗くもない
    make('E06_少し不安',       'A5 E5 G5 C6 E6', AREA, 'bell', 2.0, 3, 'A3')   # Am7
    make('E07_せわしない',     'G5 C5 E5 G5 C5 G5', even(.13, 6), 'soft', 1.5, 4)
    make('E08_高いガラス',     'E6 B5 G#5 B5 E6', [0, .14, .28, .56, .72], 'glass')
    make('E09_電子音ふう',     'F5 A5 C5 F5 C6', [0, .14, .42, .56, .78], 'soft', 1.8, 3, None, 0, 3.6)
    make('E10_木琴ふう',       'B5 F#5 D#5 B5 F#5', even(.14), 'mallet', 1.7, 3, None, .42, 4.5)
