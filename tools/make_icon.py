# アイコンを作る。出力：assets/raspalert_icon.png、assets/raspalert.ico
# 座標は全体を64とした値。小さいサイズでは波の本数を減らす
# app.rsのpaint_app_iconと形を揃えること
import os

from PIL import Image, ImageChops, ImageDraw

out_dir = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'assets')
N = 2048
K = N / 64
NAVY, WHITE = (0x00, 0x17, 0x2a), (0xf6, 0xf8, 0xfc)
C1, C2, C3 = (0xe4, 0x20, 0x49), (0xc4, 0x1f, 0x43), (0x96, 0x1c, 0x3c)
WAVE = [(-10.5, 1), (-5, -13), (2, 14), (7, -5), (10.5, 1)]
# (左右の波 [(内側の半径, 外側の半径, 上下に開く角度, 色)], 波形の倍率, 波形の太さ)
FULL = ([(15.2, 18.6, 57, C1), (20.4, 23.8, 54, C2), (25.6, 29, 51, C3)], .93, 4.4)
MID = ([(16, 20, 57, C1), (23.5, 27.5, 54, C2)], .93, 5)
SMALL = ([(20, 26.5, 54, C1)], 1.12, 6.2)


def box(r):
    return [N / 2 - r * K, N / 2 - r * K, N / 2 + r * K, N / 2 + r * K]


def mask(fn):
    m = Image.new('L', (N, N))
    fn(ImageDraw.Draw(m))
    return m


def draw(shape):
    arcs, scale, width = shape
    im = Image.new('RGB', (N, N), NAVY)
    for a, b, deg, col in arcs:
        ring = ImageChops.subtract(mask(lambda d: d.ellipse(box(b), fill=255)), mask(lambda d: d.ellipse(box(a), fill=255)))
        side = mask(lambda d: [d.pieslice(box(40), s - deg, s + deg, fill=255) for s in (0, 180)])
        im.paste(col, (0, 0), ImageChops.multiply(ring, side))
    q = [(N / 2 + x * scale * K, N / 2 + y * scale * K) for x, y in WAVE]
    r = width * K / 2
    d = ImageDraw.Draw(im)
    d.line(q, fill=WHITE, width=int(width * K), joint='curve')
    for x, y in q:
        d.ellipse([x - r, y - r, x + r, y + r], fill=WHITE)
    im = im.convert('RGBA')
    im.putalpha(mask(lambda d: d.ellipse(box(31.5), fill=255)))
    return im


full, mid, small = draw(FULL), draw(MID), draw(SMALL)
sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
imgs = [(small if s <= 20 else mid if s <= 32 else full).resize((s, s), Image.LANCZOS) for s in sizes]
imgs[-1].save(os.path.join(out_dir, 'raspalert_icon.png'))
imgs[-1].save(os.path.join(out_dir, 'raspalert.ico'), sizes=[(s, s) for s in sizes], append_images=imgs[:-1])
print('ok')
