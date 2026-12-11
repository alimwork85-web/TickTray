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

/// What the icon shows.
#[derive(Clone, PartialEq, Debug)]
pub enum Face {
    /// Idle: the app icon (three-quarter ring and a check mark).
    Idle,
    /// Time's up: empty ring and a check mark.
    Done,
    /// Running/paused: the share of time left (0..1) and a short label such as minutes left.
    Left(f32, String),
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

        // Background: rounded square, indigo to violet.
        let stops = [
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba(99, 102, 241, 255) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba(139, 61, 214, 255) },
        ];
        let stops = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let grad = rt.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: pt!(0.0, 0.0), endPoint: pt!(0.0, SIZE) },
            None,
            &stops,
        )?;
        let square = D2D_RECT_F { left: 2.5, top: 2.5, right: SIZE - 2.5, bottom: SIZE - 2.5 };
        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: square, radiusX: 14.0, radiusY: 14.0 }, &grad);

        let (fraction, label) = match face {
            Face::Idle => (0.75, None),
            Face::Done => (0.0, None),
            Face::Left(fr, l) => (fr.clamp(0.0, 1.0), Some(l.as_str())),
        };
        let (r, sw) = if label.is_some() { (SIZE * 0.41, SIZE * 0.06) } else { (SIZE * 0.322, SIZE * 0.084) };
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
        let faint = rt.CreateSolidColorBrush(&rgba(255, 255, 255, 70), None)?;
        let white = rt.CreateSolidColorBrush(&rgba(255, 255, 255, 255), None)?;

        // Track ring, then the arc of time left, clockwise from 12 o'clock.
        let ring = D2D1_ELLIPSE { point: pt!(c, c), radiusX: r, radiusY: r };
        rt.DrawEllipse(&ring, &faint, sw, None);
        if fraction >= 0.9999 {
            rt.DrawEllipse(&ring, &white, sw, None);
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
            rt.DrawGeometry(&path, &white, sw, &round);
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
            let size = (inner * 0.94 / m.width * 100.0).min(inner * 0.6 / CAP).floor();
            let layout = layout_at(size)?;
            layout.GetMetrics(&mut m)?;
            let mut line = [DWRITE_LINE_METRICS::default()];
            let mut count = 0;
            layout.GetLineMetrics(Some(&mut line), &mut count)?;
            let baseline = c + size * CAP / 2.0;
            let origin = pt!((SIZE - m.width) / 2.0, baseline - line[0].baseline);
            rt.DrawTextLayout(origin, &layout, &white, D2D1_DRAW_TEXT_OPTIONS_NONE);
        } else {
            // Check mark, from the 1024-unit app icon.
            let k = SIZE / 1024.0;
            let path = f.d2d.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(pt!(c - 135.0 * k, c + 8.0 * k), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddLine(pt!(c - 28.0 * k, c + 118.0 * k));
            sink.AddLine(pt!(c + 150.0 * k, c - 105.0 * k));
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            rt.DrawGeometry(&path, &white, SIZE * 0.076, &round);
        }
        rt.EndDraw(None, None)
    }
}

/// Short label on the icon: minutes left, or hours once it no longer fits in 2 digits.
pub fn label(seconds: f64) -> String {
    let minutes = (seconds.max(0.0) / 60.0).ceil() as i64;
    if minutes <= 99 { minutes.to_string() } else { format!("{}h", (minutes as f64 / 60.0).ceil() as i64) }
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
        assert_eq!(format_time(65.2), "01:06");
        assert_eq!(format_time(3600.0), "01:00:00");
        assert_eq!(format_time(-3.0), "00:00");
    }

    #[test]
    fn renders_every_face_without_leaking() {
        for face in [Face::Idle, Face::Done, Face::Left(0.3, "25".into()), Face::Left(1.0, "2h".into())] {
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
        let faces = [("idle", Face::Idle), ("done", Face::Done), ("25", Face::Left(0.62, "25".into())), ("2h", Face::Left(0.15, "2h".into()))];
        for (name, face) in faces {
            for px in [16, 24, 32, 64] {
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
