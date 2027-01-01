// The live tray icon, drawn with Direct2D + DirectWrite (port of tray_icon.py).
// Geometry is in the 64-unit design of v0.3.4; the render target's DPI scales it to the real icon size.
use std::cell::RefCell;
use windows::{
    Win32::{
        Foundation::RECT,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::*,
        },
        UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO},
    },
    core::{Result, w},
};

const SIZE: f32 = 64.0;
// Segoe UI's cap height (1434 of 2048 design units), to center digits optically.
const CAP: f32 = 1434.0 / 2048.0;

macro_rules! pt {
    ($x:expr, $y:expr) => {{
        let mut p = D2D1_ELLIPSE::default().point;
        p.x = $x;
        p.y = $y;
        p
    }};
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: a as f32 / 255.0 }
}

struct Factories {
    d2d: ID2D1Factory,
    write: IDWriteFactory,
}

thread_local! {
    static FACTORIES: RefCell<Option<Factories>> = const { RefCell::new(None) };
}

fn with_factories<T>(f: impl FnOnce(&Factories) -> Result<T>) -> Result<T> {
    FACTORIES.with_borrow_mut(|slot| {
        if slot.is_none() {
            *slot = Some(unsafe {
                Factories {
                    d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                    write: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                }
            });
        }
        f(slot.as_ref().unwrap())
    })
}

/// Frees Direct2D and DirectWrite. Call before `main` returns: left to thread-local cleanup, which runs
/// while the process unloads, releasing them crashes with 0xC000000D.
pub fn release_factories() {
    FACTORIES.replace(None);
}

/// What the icon shows.
#[derive(Clone, PartialEq, Debug)]
pub enum Face {
    /// Idle: the app icon (dark slate + indigo + gold hourglass).
    Idle,
    /// Time's up (settled): a large check mark, used by no other state.
    Done,
    /// Time's up (pulsing for a limited window): pulse intensity 1..=8 (0 == settled Done).
    DonePulse(u8),
    /// Running (> 1 minute): the share of time left (0..1) and minutes/hours label.
    Left(f32, String),
    /// Last minute (<= 59s): amber tile, crisp ring border + `:ss` seconds label (not color alone).
    LastMinute(f32, String),
    /// Paused: calm muted tile, remaining arc, and a pause glyph (not color alone).
    Paused(f32),
}

/// Renders `face` at `px` x `px` pixels. The caller owns the HICON (DestroyIcon).
pub fn render(face: &Face, px: i32) -> Result<HICON> {
    with_factories(|f| unsafe {
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: px,
                biHeight: -px, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let dib = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0);
        let mask_bits = vec![0u8; ((px as usize + 15) / 16 * 2) * px as usize];
        let mask = CreateBitmap(px, px, 1, 1, Some(mask_bits.as_ptr().cast()));
        let result = dib.and_then(|dib| {
            let old = SelectObject(dc, dib.into());
            let drawn = draw(f, dc, face, px);
            SelectObject(dc, old);
            let _ = GdiFlush();
            let icon = drawn.and_then(|_| {
                unpremultiply(std::slice::from_raw_parts_mut(bits.cast::<u32>(), (px * px) as usize));
                CreateIconIndirect(&ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: dib, ..Default::default() })
            });
            let _ = DeleteObject(dib.into());
            icon
        });
        let _ = DeleteObject(mask.into());
        let _ = DeleteDC(dc);
        result
    })
}

/// Direct2D writes premultiplied alpha; icon bitmaps are straight alpha.
fn unpremultiply(pixels: &mut [u32]) {
    for p in pixels {
        let a = *p >> 24;
        if a == 0 || a == 255 {
            continue;
        }
        let ch = |shift: u32| (((*p >> shift) & 255) * 255 / a).min(255) << shift;
        *p = a << 24 | ch(16) | ch(8) | ch(0);
    }
}

unsafe fn draw(f: &Factories, dc: HDC, face: &Face, px: i32) -> Result<()> {
    unsafe {
        let dpi = 96.0 * px as f32 / SIZE;
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: dpi,
            dpiY: dpi,
            ..Default::default()
        };
        let rt = f.d2d.CreateDCRenderTarget(&props)?;
        rt.BindDC(dc, &RECT { left: 0, top: 0, right: px, bottom: px })?;
        rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        rt.BeginDraw();
        rt.Clear(Some(&rgba(0, 0, 0, 0)));

        // Background: rounded square, styled by state (always paired with distinct shapes, never color alone).
        let pulse = match face {
            Face::DonePulse(p) => (*p).min(8) as f32 / 8.0,
            _ => 0.0,
        };
        let square = D2D_RECT_F { left: 2.0, top: 2.0, right: SIZE - 2.0, bottom: SIZE - 2.0 };
        let tile = D2D1_ROUNDED_RECT { rect: square, radiusX: 14.0, radiusY: 14.0 };
        if matches!(face, Face::Idle) {
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(49, 53, 82, 255) },
                D2D1_GRADIENT_STOP { position: 0.65, color: rgba(35, 37, 47, 255) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(23, 25, 35, 255) },
            ];
            let stop_coll = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let grad_props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: pt!(SIZE * 0.5, SIZE * 0.4),
                gradientOriginOffset: pt!(0.0, 0.0),
                radiusX: SIZE * 0.7,
                radiusY: SIZE * 0.7,
            };
            let bg = rt.CreateRadialGradientBrush(&grad_props, None, &stop_coll)?;
            rt.FillRoundedRectangle(&tile, &bg);
        } else {
            let fill = match face {
                Face::Paused(_) => rgba(58, 63, 84, 255),
                Face::LastMinute(_, _) => rgba(196, 81, 10, 255),
                _ => rgba(35, 37, 47, 255),
            };
            let fill = rt.CreateSolidColorBrush(&fill, None)?;
            rt.FillRoundedRectangle(&tile, &fill);
        }

        // Subtle indigo border on dark tiles so they stay crisp on dark Windows taskbars.
        if !matches!(face, Face::LastMinute(_, _)) {
            let (border_color, border_width) = match face {
                Face::Paused(_) => (rgba(129, 140, 248, 90), 1.8),
                _ => (rgba(99, 102, 241, 148), 2.2),
            };
            let border = rt.CreateSolidColorBrush(&border_color, None)?;
            let inset = border_width * 0.5;
            let border_rect = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: square.left + inset,
                    top: square.top + inset,
                    right: square.right - inset,
                    bottom: square.bottom - inset,
                },
                radiusX: 14.0 - inset * 0.5,
                radiusY: 14.0 - inset * 0.5,
            };
            rt.DrawRoundedRectangle(&border_rect, &border, border_width, None);
        }

        let c = SIZE / 2.0;
        let round = f.d2d.CreateStrokeStyle(
            &D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                ..Default::default()
            },
            None,
        )?;
        let white = rt.CreateSolidColorBrush(&rgba(255, 255, 255, 255), None)?;
        let yellow = rt.CreateSolidColorBrush(&rgba(255, 197, 49, 255), None)?;

        if matches!(face, Face::Idle) {
            draw_idle_hourglass(f, &rt, c, &round, &yellow)?;
            return rt.EndDraw(None, None);
        }

        let (fraction, label, paused, is_done, is_last_min) = match face {
            Face::Idle => unreachable!(),
            Face::Done | Face::DonePulse(_) => (1.0, None, false, true, false),
            Face::Left(fr, l) => (fr.clamp(0.0, 1.0), Some(l.as_str()), false, false, false),
            Face::LastMinute(fr, l) => (fr.clamp(0.0, 1.0), Some(l.as_str()), false, false, true),
            Face::Paused(fr) => (fr.clamp(0.0, 1.0), None, true, false, false),
        };
        let (r, sw) = (24.5, 4.5);
        let faint = rt.CreateSolidColorBrush(&rgba(255, 255, 255, if is_last_min { 90 } else { 58 }), None)?;
        let arc_brush = rt.CreateSolidColorBrush(
            &if is_last_min {
                rgba(255, 255, 255, 255)
            } else if paused {
                rgba(214, 218, 240, 255)
            } else {
                rgba(229, 232, 255, 255)
            },
            None,
        )?;

        if is_done {
            // The check appears in no other state, so it reads as "done" even in grayscale at 16px.
            // During the 12s completion pulse, a calm breathing ring expands softly around it.
            if pulse > 0.01 {
                let halo = rt.CreateSolidColorBrush(&rgba(129, 140, 248, (175.0 * pulse) as u8), None)?;
                let halo_ring = D2D1_ELLIPSE { point: pt!(c, c), radiusX: SIZE * (0.33 + 0.08 * pulse), radiusY: SIZE * (0.33 + 0.08 * pulse) };
                rt.DrawEllipse(&halo_ring, &halo, SIZE * (0.045 + 0.025 * pulse), None);
            }
            let k = 1.15 - 0.2 * pulse; // smaller while the ring is around it
            let path = f.d2d.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(pt!(c - 15.0 * k, c + k), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddLine(pt!(c - 4.0 * k, c + 12.0 * k));
            sink.AddLine(pt!(c + 15.0 * k, c - 11.0 * k));
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            rt.DrawGeometry(&path, &yellow, 8.0 * k, &round);
            return rt.EndDraw(None, None);
        }

        // Track ring (dashed in LastMinute for non-color distinction), then the arc of time left.
        let ring = D2D1_ELLIPSE { point: pt!(c, c), radiusX: r, radiusY: r };
        if is_last_min {
            let dashed = f.d2d.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    dashStyle: D2D1_DASH_STYLE_CUSTOM,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    ..Default::default()
                },
                Some(&[1.2, 2.2]),
            )?;
            rt.DrawEllipse(&ring, &faint, sw, &dashed);
        } else {
            rt.DrawEllipse(&ring, &faint, sw, None);
        }
        if fraction >= 0.9999 {
            rt.DrawEllipse(&ring, &arc_brush, sw, None);
        } else if fraction > 0.0 {
            let angle = fraction * std::f32::consts::TAU;
            let path = f.d2d.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(pt!(c, c - r), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: pt!(c + r * angle.sin(), c - r * angle.cos()),
                size: D2D_SIZE_F { width: r, height: r },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if fraction > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            rt.DrawGeometry(&path, &arc_brush, sw, &round);
        }
        // Dot where the time left ends. Not in the last minute: it would touch the colon of the label.
        if fraction > 0.0 && !is_last_min {
            let angle = fraction * std::f32::consts::TAU;
            let dot = D2D1_ELLIPSE { point: pt!(c + r * angle.sin(), c - r * angle.cos()), radiusX: 4.2, radiusY: 4.2 };
            rt.FillEllipse(&dot, &yellow);
        }

        if let Some(text) = label {
            // The largest bold size whose digits fit inside the ring.
            let inner = 2.0 * (r - sw / 2.0);
            let wide: Vec<u16> = text.encode_utf16().collect();
            let layout_at = |size: f32| -> Result<IDWriteTextLayout> {
                let fmt = f.write.CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    DWRITE_FONT_WEIGHT_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("en-us"),
                )?;
                fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                f.write.CreateTextLayout(&wide, &fmt, SIZE * 4.0, SIZE)
            };
            let mut m = DWRITE_TEXT_METRICS::default();
            layout_at(100.0)?.GetMetrics(&mut m)?;
            let size = (inner * 0.88 / m.width * 100.0).min(inner * 0.62 / CAP).floor();
            let layout = layout_at(size)?;
            layout.GetMetrics(&mut m)?;
            let mut line = [DWRITE_LINE_METRICS::default()];
            let mut count = 0;
            layout.GetLineMetrics(Some(&mut line), &mut count)?;
            let baseline = c + size * CAP / 2.0;
            let origin = pt!((SIZE - m.width) / 2.0, baseline - line[0].baseline);
            rt.DrawTextLayout(origin, &layout, &white, D2D1_DRAW_TEXT_OPTIONS_NONE);
        } else if paused {
            // Two bold rounded vertical pause bars centered inside the ring, legible at 16px.
            let bar_w = 5.5;
            let bar_h = 20.0;
            let gap = 5.0;
            let left_bar = D2D_RECT_F { left: c - gap / 2.0 - bar_w, top: c - bar_h / 2.0, right: c - gap / 2.0, bottom: c + bar_h / 2.0 };
            let right_bar = D2D_RECT_F { left: c + gap / 2.0, top: c - bar_h / 2.0, right: c + gap / 2.0 + bar_w, bottom: c + bar_h / 2.0 };
            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: left_bar, radiusX: 2.2, radiusY: 2.2 }, &white);
            rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: right_bar, radiusX: 2.2, radiusY: 2.2 }, &white);
        }
        rt.EndDraw(None, None)
    }
}

/// Simplified, bold hourglass drawn in the 64x64 design space so Idle stays crisp at 16px-32px.
unsafe fn draw_idle_hourglass(
    f: &Factories,
    rt: &ID2D1DCRenderTarget,
    c: f32,
    round: &ID2D1StrokeStyle,
    sand: &ID2D1SolidColorBrush,
) -> Result<()> {
    unsafe {
        let glass_fill = rt.CreateSolidColorBrush(&rgba(199, 203, 255, 36), None)?;
        let glass_stroke = rt.CreateSolidColorBrush(&rgba(221, 225, 255, 255), None)?;
        let cap_brush = rt.CreateSolidColorBrush(&rgba(229, 232, 255, 255), None)?;
        let stream_brush = rt.CreateSolidColorBrush(&rgba(255, 228, 148, 255), None)?;

        // Glass bulb silhouette
        let bulb = f.d2d.CreatePathGeometry()?;
        let sink = bulb.Open()?;
        sink.BeginFigure(pt!(c - 13.0, c - 16.0), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLine(pt!(c + 13.0, c - 16.0));
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt!(c + 13.0, c - 6.0),
            point2: pt!(c + 3.5, c - 3.0),
            point3: pt!(c + 2.2, c),
        });
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt!(c + 3.5, c + 3.0),
            point2: pt!(c + 13.0, c + 6.0),
            point3: pt!(c + 13.0, c + 16.0),
        });
        sink.AddLine(pt!(c - 13.0, c + 16.0));
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt!(c - 13.0, c + 6.0),
            point2: pt!(c - 3.5, c + 3.0),
            point3: pt!(c - 2.2, c),
        });
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt!(c - 3.5, c - 3.0),
            point2: pt!(c - 13.0, c - 6.0),
            point3: pt!(c - 13.0, c - 16.0),
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        rt.FillGeometry(&bulb, &glass_fill, None);
        rt.DrawGeometry(&bulb, &glass_stroke, 2.8, round);

        // Upper sand reservoir
        let top_sand = f.d2d.CreatePathGeometry()?;
        let sink = top_sand.Open()?;
        sink.BeginFigure(pt!(c - 9.0, c - 9.0), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLine(pt!(c + 9.0, c - 9.0));
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt!(c + 7.0, c - 4.0),
            point2: pt!(c + 2.5, c - 2.0),
            point3: pt!(c + 1.0, c),
        });
        sink.AddLine(pt!(c - 1.0, c));
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt!(c - 2.5, c - 2.0),
            point2: pt!(c - 7.0, c - 4.0),
            point3: pt!(c - 9.0, c - 9.0),
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        rt.FillGeometry(&top_sand, sand, None);

        // Falling sand stream
        rt.DrawLine(pt!(c, c), pt!(c, c + 11.0), &stream_brush, 2.2, round);

        // Bottom sand mound
        let bot_sand = f.d2d.CreatePathGeometry()?;
        let sink = bot_sand.Open()?;
        sink.BeginFigure(pt!(c - 10.5, c + 14.5), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt!(c - 8.0, c + 8.0),
            point2: pt!(c - 3.0, c + 5.5),
            point3: pt!(c, c + 5.0),
        });
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt!(c + 3.0, c + 5.5),
            point2: pt!(c + 8.0, c + 8.0),
            point3: pt!(c + 10.5, c + 14.5),
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        rt.FillGeometry(&bot_sand, sand, None);

        // Top and bottom caps
        let top_cap = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: c - 17.0, top: c - 20.0, right: c + 17.0, bottom: c - 15.0 },
            radiusX: 2.5,
            radiusY: 2.5,
        };
        let bot_cap = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: c - 17.0, top: c + 15.0, right: c + 17.0, bottom: c + 20.0 },
            radiusX: 2.5,
            radiusY: 2.5,
        };
        rt.FillRoundedRectangle(&top_cap, &cap_brush);
        rt.FillRoundedRectangle(&bot_cap, &cap_brush);
        Ok(())
    }
}

/// Short label on the icon: minutes left, or hours once it no longer fits in 2 digits.
pub fn label(seconds: f64) -> String {
    let minutes = (seconds.max(0.0) / 60.0).ceil() as i64;
    if minutes <= 99 { minutes.to_string() } else { format!("{}h", (minutes as f64 / 60.0).ceil() as i64) }
}

/// Seconds label for the last minute (1..=59), prefixed with `:` so it is clearly seconds (not minutes).
pub fn last_minute_label(seconds: f64) -> String {
    let s = (seconds.max(0.0).ceil() as i64).clamp(1, 59);
    format!(":{s:02}")
}

/// mm:ss, or h:mm:ss from one hour up (format_time in v0.3.4).
pub fn format_time(seconds: f64) -> String {
    let s = seconds.max(0.0).ceil() as i64;
    let (h, m, s) = (s / 3600, s % 3600 / 60, s % 60);
    if h > 0 { format!("{h:02}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::DestroyIcon;

    #[test]
    fn labels_and_times() {
        assert_eq!(label(59.0), "1");
        assert_eq!(label(99.0 * 60.0), "99");
        assert_eq!(label(100.0 * 60.0), "2h");
        assert_eq!(last_minute_label(59.0), ":59");
        assert_eq!(last_minute_label(9.1), ":10");
        assert_eq!(last_minute_label(0.2), ":01");
        assert_eq!(format_time(65.2), "01:06");
        assert_eq!(format_time(3600.0), "01:00:00");
        assert_eq!(format_time(-3.0), "00:00");
    }

    #[test]
    fn renders_every_face_without_leaking() {
        for face in [
            Face::Idle,
            Face::Done,
            Face::DonePulse(6),
            Face::Left(0.3, "25".into()),
            Face::Left(1.0, "2h".into()),
            Face::LastMinute(0.45, ":27".into()),
            Face::Paused(0.55),
        ] {
            for px in [16, 20, 24, 32, 64] {
                let icon = render(&face, px).expect("render");
                unsafe { DestroyIcon(icon) }.expect("destroy");
            }
        }
    }

    /// Writes every face as a 32-bit BMP to target/test-tmp for a visual check:
    /// cargo test dump_icons -- --ignored
    #[test]
    #[ignore]
    fn dump_icons() {
        use windows::Win32::{Graphics::Gdi::*, UI::WindowsAndMessaging::*};
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target").join("test-tmp");
        std::fs::create_dir_all(&dir).unwrap();
        let faces = [
            ("idle", Face::Idle),
            ("done", Face::Done),
            ("done-pulse", Face::DonePulse(8)),
            ("25", Face::Left(0.62, "25".into())),
            ("2h", Face::Left(0.15, "2h".into())),
            ("lastmin-42", Face::LastMinute(0.7, ":42".into())),
            ("lastmin-08", Face::LastMinute(0.13, ":08".into())),
            ("paused", Face::Paused(0.55)),
        ];
        for (name, face) in faces {
            for px in [16, 20, 24, 32, 48, 64, 128, 256] {
                let icon = render(&face, px).unwrap();
                let mut info = ICONINFO::default();
                let mut bits = vec![0u8; (px * px * 4) as usize];
                unsafe {
                    GetIconInfo(icon, &mut info).unwrap();
                    let mut bmi = BITMAPINFO::default();
                    bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
                    bmi.bmiHeader.biWidth = px;
                    bmi.bmiHeader.biHeight = -px;
                    bmi.bmiHeader.biPlanes = 1;
                    bmi.bmiHeader.biBitCount = 32;
                    let dc = GetDC(None);
                    GetDIBits(dc, info.hbmColor, 0, px as u32, Some(bits.as_mut_ptr().cast()), &mut bmi, DIB_RGB_COLORS);
                    ReleaseDC(None, dc);
                    let _ = DeleteObject(info.hbmColor.into());
                    let _ = DeleteObject(info.hbmMask.into());
                    DestroyIcon(icon).unwrap();
                }
                let mut bmp = Vec::new();
                let size = 54 + bits.len() as u32;
                bmp.extend_from_slice(b"BM");
                for v in [size, 0, 54, 40] { bmp.extend_from_slice(&v.to_le_bytes()); }
                bmp.extend_from_slice(&px.to_le_bytes());
                bmp.extend_from_slice(&(-px).to_le_bytes());
                bmp.extend_from_slice(&1u16.to_le_bytes());
                bmp.extend_from_slice(&32u16.to_le_bytes());
                for v in [0u32, bits.len() as u32, 2835, 2835, 0, 0] { bmp.extend_from_slice(&v.to_le_bytes()); }
                bmp.extend_from_slice(&bits);
                std::fs::write(dir.join(format!("icon-{name}-{px}.bmp")), bmp).unwrap();
            }
        }
    }
}
