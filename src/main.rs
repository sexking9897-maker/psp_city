#![no_std]
#![no_main]

use libm::{sinf, sqrtf};
use psp::sys::{self, CtrlButtons as B, CtrlMode, DisplayMode, DisplayPixelFormat,
               DisplaySetBufSync, SceCtrlData};

psp::module!("sehir", 1, 0);
mod music;

const BW: i32 = 90;          // bina aralığı
const COUNT: i32 = 160;      // bina sayısı
const WORLD: f32 = (BW * COUNT) as f32;
const GROUND: f32 = 400.0;
const DISCS: usize = 40;

// Renkler ABGR
const SKY: u32 = 0xFF38_1810;
const ROAD: u32 = 0xFF30_3030;
const LIGHT: u32 = 0xFF60_E0FF;
const WHITE: u32 = 0xFFFF_FFFF;
const GOLD: u32 = 0xFF20_C0FF;

// Sarışın MC: beyaz tişört, bol kot
const MC: [&[u8]; 12] = [
    b"..YYYY..", b".YYYYYY.", b".YSSSSY.", b".SKSSKS.", b"..SSSS..", b".WWWWWW.",
    b"SWWWWWWS", b"S.WWWW.S", b"..JJJJ..", b"..JJJJ..", b"..J..J..", b".KK..KK.",
];
// Uçan maskeli MC: koyu kapüşon, turkuaz vizör
const FLY: [&[u8]; 12] = [
    b"..DDDD..", b".DDDDDD.", b".DGGGGD.", b".DCCCCD.", b"..GGGG..", b".PPPPPP.",
    b"SPPGGPPS", b"S.PPPP.S", b"..DDDD..", b"..DDDD..", b"..D..D..", b".KK..KK.",
];

fn color(c: u8) -> Option<u32> {
    Some(match c {
        b'Y' => 0xFF60_E8FF, b'S' => 0xFF90_C0F0, b'K' => 0xFF10_1010,
        b'W' => WHITE,       b'J' => 0xFFA0_6030, b'D' => 0xFF48_3838,
        b'G' => 0xFF90_9090, b'C' => 0xFF40_E060, b'P' => 0xFF70_2060,
        _ => return None,
    })
}

fn hash(i: i32) -> u32 {
    let mut h = (i as u32).wrapping_mul(2654435761);
    h ^= h >> 15;
    h.wrapping_mul(2246822519) >> 8
}

fn top(i: i32) -> f32 { (40 + hash(i) % 250) as f32 }

fn disc(i: usize) -> (f32, f32) {
    let b = i as i32 * (COUNT / DISCS as i32) + 2;
    (((b * BW) + 35) as f32, top(b) - 30.0 - (hash(b + 999) % 60) as f32)
}

unsafe fn rect(fb: *mut u32, x: i32, y: i32, w: i32, h: i32, c: u32) {
    for row in y.max(0)..(y + h).min(272) {
        for col in x.max(0)..(x + w).min(480) {
            fb.add((row * 512 + col) as usize).write_volatile(c);
        }
    }
}

struct Player { x: f32, y: f32, vx: f32, vy: f32, face: f32, rope: Option<(f32, f32, f32)> }

fn psp_main() {
    psp::enable_home_button();
    unsafe {
        music::start();
        let vram = sys::sceGeEdramGetAddr();
        sys::sceDisplaySetMode(DisplayMode::Lcd, 480, 272);
        sys::sceCtrlSetSamplingCycle(0);
        sys::sceCtrlSetSamplingMode(CtrlMode::Analog);

        let mut pad = SceCtrlData::default();
        let mut old = B::empty();
        let mut p = Player { x: 60.0, y: 30.0, vx: 0.0, vy: 0.0, face: 1.0, rope: None };
        let mut flying = false;
        let mut got = [false; DISCS];
        let (mut frame, mut back) = (0u32, 0usize);

        loop {
            sys::sceCtrlReadBufferPositive(&mut pad, 1);
            let b = pad.buttons;
            let pressed = b & !old;
            old = b;
            frame = frame.wrapping_add(1);

            let mut ax = 0.0;
            if b.contains(B::LEFT) || pad.lx < 60 { ax = -1.0; }
            if b.contains(B::RIGHT) || pad.lx > 195 { ax = 1.0; }
            if ax != 0.0 { p.face = ax; }

            if pressed.contains(B::TRIANGLE) { flying = !flying; p.rope = None; }

            if flying {
                let mut ay = 0.0;
                if b.contains(B::CROSS) || b.contains(B::UP) || pad.ly < 60 { ay = -1.0; }
                if b.contains(B::DOWN) || pad.ly > 195 { ay = 1.0; }
                p.vx = p.vx * 0.92 + ax * 0.45;
                p.vy = p.vy * 0.92 + ay * 0.35;
            } else {
                p.vy += 0.22;
                p.vx += ax * if p.rope.is_some() { 0.10 } else { 0.15 };
                p.vx *= if p.rope.is_some() { 0.998 } else { 0.98 };

                if pressed.contains(B::RTRIGGER) {
                    // Öndeki binalardan yeterince yüksek olan ilkine ağ at
                    let here = p.x as i32 / BW;
                    for n in 1..5 {
                        let i = here + n * p.face as i32;
                        if i < 0 || i >= COUNT { break; }
                        let (hx, hy) = ((i * BW + 35) as f32, top(i));
                        if hy < p.y - 30.0 {
                            let (dx, dy) = (p.x - hx, p.y - hy);
                            // İp, yere çarpmayacak kadar kısa olsun
                            let len = sqrtf(dx * dx + dy * dy).min(GROUND - 30.0 - hy);
                            p.rope = Some((hx, hy, len));
                            break;
                        }
                    }
                }
                if !b.contains(B::RTRIGGER) && p.rope.take().is_some() {
                    p.vx *= 1.15; // bırakınca fırla
                    p.vy -= 1.5;
                }
            }

            p.vx = p.vx.clamp(-7.0, 7.0);
            p.vy = p.vy.clamp(-7.0, 7.0);
            let old_y = p.y;
            p.x += p.vx;
            p.y += p.vy;

            if let Some((hx, hy, len)) = p.rope {
                let (dx, dy) = (p.x - hx, p.y - hy);
                let d = sqrtf(dx * dx + dy * dy);
                if d > len {
                    let (nx, ny) = (dx / d, dy / d);
                    p.x = hx + nx * len;
                    p.y = hy + ny * len;
                    let out = p.vx * nx + p.vy * ny;
                    if out > 0.0 { p.vx -= out * nx; p.vy -= out * ny; }
                }
            }

            p.x = p.x.clamp(0.0, WORLD - 16.0);
            p.y = p.y.max(-100.0);

            // Çatıya veya yola in; ✕ ile zıpla
            let roof = top((p.x as i32 + 8) / BW);
            let on_roof = ((p.x as i32 + 8) % BW) < 72
                && old_y + 24.0 <= roof && p.y + 24.0 >= roof;
            let floor = if on_roof { roof } else { GROUND };
            if p.y + 24.0 >= floor && p.vy >= 0.0 {
                p.y = floor - 24.0;
                p.vy = 0.0;
                if !flying && pressed.contains(B::CROSS) { p.vy = -5.0; }
            }

            for i in 0..DISCS {
                let (dx, dy) = disc(i);
                if (p.x + 8.0 - dx).abs() < 16.0 && (p.y + 12.0 - dy).abs() < 20.0 {
                    got[i] = true;
                }
            }

            let off = back * 512 * 272 * 4;
            let fb = (vram.add(off) as usize | 0x4000_0000) as *mut u32;
            let cx = (p.x - 232.0).clamp(0.0, WORLD - 480.0) as i32;
            let cy = (p.y - 130.0).clamp(-120.0, GROUND - 250.0) as i32;

            rect(fb, 0, 0, 480, 272, SKY);
            rect(fb, 390, 24, 24, 24, 0xFFC0_F0F0); // ay

            for i in cx / BW..=(cx + 480) / BW {
                if i >= COUNT { break; }
                let (x, y) = (i * BW - cx, top(i) as i32 - cy);
                let body = [0xFF60_3830, 0xFF50_2828, 0xFF58_4048][(hash(i) % 3) as usize];
                rect(fb, x, y, 72, GROUND as i32 - cy - y, body);
                let mut wy = y + 10;
                let mut row = 0;
                while wy < (GROUND as i32 - cy - 10).min(272) {
                    for k in 0..4 {
                        if hash(i * 97 + row * 5 + k) % 3 == 0 {
                            rect(fb, x + 8 + k * 16, wy, 7, 9, LIGHT);
                        }
                    }
                    wy += 20;
                    row += 1;
                }
            }
            rect(fb, 0, GROUND as i32 - cy, 480, 272, ROAD);

            for i in 0..DISCS {
                if got[i] { continue; }
                let (x, y) = (disc(i).0 as i32 - cx, disc(i).1 as i32 - cy);
                rect(fb, x - 6, y - 6, 12, 12, GOLD);
                rect(fb, x - 2, y - 2, 4, 4, SKY);
            }

            let (sx, sy) = (p.x as i32 - cx, p.y as i32 - cy);

            if let Some((hx, hy, _)) = p.rope {
                let (ex, ey) = (hx as i32 - cx, hy as i32 - cy);
                for s in 0..=80 {
                    rect(fb, sx + 8 + (ex - sx - 8) * s / 80, sy + 8 + (ey - sy - 8) * s / 80, 1, 2, WHITE);
                }
            }

            // Dalgalanan pelerin (yalnızca uçan karakter)
            if flying {
                for s in 0..14 {
                    let wave = (sinf(frame as f32 * 0.25 - s as f32 * 0.5) * s as f32 * 0.4) as i32;
                    let x = sx + 8 - (p.face as i32) * (s * 2);
                    rect(fb, x, sy + 10 + wave + s / 2, 3, 12 - s / 3, 0xFF30_A030);
                }
            }

            let art = if flying { &FLY } else { &MC };
            for (r, line) in art.iter().enumerate() {
                for (c, &ch) in line.iter().enumerate() {
                    if let Some(col) = color(ch) {
                        rect(fb, sx + c as i32 * 2, sy + r as i32 * 2, 2, 2, col);
                    }
                }
            }

            // Toplanan plak göstergesi
            for i in 0..DISCS {
                rect(fb, 40 + i as i32 * 10, 6, 7, 7, if got[i] { GOLD } else { ROAD });
            }

            sys::sceDisplayWaitVblankStart();
            sys::sceDisplaySetFrameBuf(vram.add(off) as *const u8, 512,
                DisplayPixelFormat::Psm8888, DisplaySetBufSync::NextFrame);
            back ^= 1;
        }
    }
}
