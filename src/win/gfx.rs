//! Direct2D / DirectWrite drawing of a display list built by `ui.rs`.

use std::cell::RefCell;
use std::collections::HashMap;

use windows::core::{w, Result};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_FILL_MODE_WINDING,
    D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U, D2D1_BEZIER_SEGMENT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1PathGeometry,
    ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT,
    D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_SOLID,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_FEATURE_LEVEL_DEFAULT, D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_LINE_JOIN_ROUND,
    D2D1_PRESENT_OPTIONS_IMMEDIATELY, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout, IDWriteTypography,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS,
    DWRITE_TEXT_RANGE, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows_numerics::{Matrix3x2, Vector2};

use focusdot::icons;
use focusdot::svg::{self, Seg};

pub type Color = [f32; 4];

pub const fn rgb(hex: u32) -> Color {
    [
        ((hex >> 16) & 0xff) as f32 / 255.0,
        ((hex >> 8) & 0xff) as f32 / 255.0,
        (hex & 0xff) as f32 / 255.0,
        1.0,
    ]
}

pub const fn alpha(c: Color, a: f32) -> Color {
    [c[0], c[1], c[2], c[3] * a]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct R {
    pub l: f32,
    pub t: f32,
    pub r: f32,
    pub b: f32,
}

impl R {
    pub const fn new(l: f32, t: f32, w: f32, h: f32) -> Self {
        Self {
            l,
            t,
            r: l + w,
            b: t + h,
        }
    }
    pub fn w(&self) -> f32 {
        self.r - self.l
    }
    pub fn h(&self) -> f32 {
        self.b - self.t
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.l && x < self.r && y >= self.t && y < self.b
    }
    pub fn inset(&self, d: f32) -> Self {
        Self {
            l: self.l + d,
            t: self.t + d,
            r: self.r - d,
            b: self.b - d,
        }
    }
    pub fn offset(&self, dy: f32) -> Self {
        Self {
            t: self.t + dy,
            b: self.b + dy,
            ..*self
        }
    }
    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.l,
            top: self.t,
            right: self.r,
            bottom: self.b,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Font {
    /// Size in px times 10, so the key stays hashable.
    pub size10: u16,
    pub weight: u16,
    pub display: bool,
}

pub const fn font(size: u16, weight: u16) -> Font {
    Font {
        size10: size * 10,
        weight,
        display: false,
    }
}

pub const fn display_font(size: u16, weight: u16) -> Font {
    Font {
        size10: size * 10,
        weight,
        display: true,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Gear,
    Back,
    Chevron,
    Pause,
    Skip,
    Check,
    Play,
    Edit,
    Delete,
}

impl Icon {
    /// Path data and whether it is stroked (1.8 units, round) rather than filled.
    fn source(self) -> (&'static [&'static str], bool) {
        match self {
            Icon::Gear => (&[icons::GEAR_HUB, icons::GEAR], true),
            Icon::Back => (&[icons::BACK], true),
            Icon::Chevron => (&[icons::CHEVRON], true),
            Icon::Pause => (&[icons::PAUSE], false),
            Icon::Skip => (&[icons::SKIP], false),
            Icon::Check => (&[icons::CHECK], false),
            Icon::Play => (&[icons::PLAY], false),
            Icon::Edit => (&[icons::EDIT], false),
            Icon::Delete => (&[icons::DELETE], false),
        }
    }
}

pub enum Prim {
    Rect {
        r: R,
        radius: f32,
        fill: Option<Color>,
        stroke: Option<Color>,
    },
    Text {
        r: R,
        text: String,
        font: Font,
        color: Color,
        align: Align,
        tabular: bool,
    },
    /// Icon drawn in the square `r` (24 units mapped onto it), rotated around its centre.
    Icon {
        icon: Icon,
        r: R,
        color: Color,
        rotate: f32,
    },
    Circle {
        cx: f32,
        cy: f32,
        radius: f32,
        fill: Color,
    },
}

fn d2d_color(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c[0],
        g: c[1],
        b: c[2],
        a: c[3],
    }
}

fn pt(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

pub struct Gfx {
    factory: ID2D1Factory,
    dw: IDWriteFactory,
    tabular: IDWriteTypography,
    formats: RefCell<HashMap<Font, IDWriteTextFormat>>,
    icons: HashMap<Icon, ID2D1PathGeometry>,
    round: ID2D1StrokeStyle,
    rt: Option<(ID2D1HwndRenderTarget, ID2D1SolidColorBrush)>,
}

impl Gfx {
    pub fn new() -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let tabular = dw.CreateTypography()?;
            tabular.AddFontFeature(DWRITE_FONT_FEATURE {
                nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                parameter: 1,
            })?;
            let round = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    dashStyle: D2D1_DASH_STYLE_SOLID,
                    dashOffset: 0.0,
                },
                None,
            )?;
            let mut icons = HashMap::new();
            for icon in [
                Icon::Gear,
                Icon::Back,
                Icon::Chevron,
                Icon::Pause,
                Icon::Skip,
                Icon::Check,
                Icon::Play,
                Icon::Edit,
                Icon::Delete,
            ] {
                let (paths, stroked) = icon.source();
                icons.insert(icon, geometry(&factory, paths, !stroked)?);
            }
            Ok(Self {
                factory,
                dw,
                tabular,
                formats: RefCell::new(HashMap::new()),
                icons,
                round,
                rt: None,
            })
        }
    }

    fn format(&self, f: Font) -> Result<IDWriteTextFormat> {
        if let Some(fmt) = self.formats.borrow().get(&f) {
            return Ok(fmt.clone());
        }
        let family = if f.display {
            w!("Segoe UI Variable Display")
        } else {
            w!("Segoe UI Variable Text")
        };
        let fmt = unsafe {
            let fmt = self.dw.CreateTextFormat(
                family,
                None,
                DWRITE_FONT_WEIGHT(i32::from(f.weight)),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                f32::from(f.size10) / 10.0,
                w!("en-us"),
            )?;
            fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            let sign = self.dw.CreateEllipsisTrimmingSign(&fmt)?;
            fmt.SetTrimming(
                &DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                },
                &sign,
            )?;
            fmt
        };
        self.formats.borrow_mut().insert(f, fmt.clone());
        Ok(fmt)
    }

    fn layout(&self, f: Font, text: &str, w: f32, h: f32, tabular: bool) -> Result<IDWriteTextLayout> {
        let fmt = self.format(f)?;
        let units: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let l = self.dw.CreateTextLayout(&units, &fmt, w.max(0.0), h.max(0.0))?;
            if tabular {
                l.SetTypography(
                    &self.tabular,
                    DWRITE_TEXT_RANGE {
                        startPosition: 0,
                        length: units.len() as u32,
                    },
                )?;
            }
            Ok(l)
        }
    }

    /// Width of `text` in logical px.
    pub fn measure(&self, f: Font, text: &str) -> f32 {
        self.measure_with(f, text, false)
    }

    /// Width of `text` drawn with tabular figures (as `Prim::Text { tabular: true }`).
    pub fn measure_nums(&self, f: Font, text: &str) -> f32 {
        self.measure_with(f, text, true)
    }

    fn measure_with(&self, f: Font, text: &str, tabular: bool) -> f32 {
        let mut m = DWRITE_TEXT_METRICS::default();
        if let Ok(l) = self.layout(f, text, 10000.0, 100.0, tabular) {
            unsafe {
                let _ = l.GetMetrics(&mut m);
            }
        }
        m.widthIncludingTrailingWhitespace
    }

    /// Drops the render target (window hidden): its bitmaps are the bulk of the memory.
    pub fn release(&mut self) {
        self.rt = None;
    }

    fn target(&mut self, hwnd: HWND, size: D2D_SIZE_U, dpi: f32) -> Result<()> {
        unsafe {
            if let Some((rt, _)) = &self.rt {
                rt.SetDpi(dpi, dpi);
                if rt.GetPixelSize() != size {
                    rt.Resize(&size)?;
                }
                return Ok(());
            }
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi,
                dpiY: dpi,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let hprops = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: size,
                presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
            };
            let rt = self.factory.CreateHwndRenderTarget(&props, &hprops)?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            let brush = rt.CreateSolidColorBrush(&d2d_color([1.0; 4]), None)?;
            self.rt = Some((rt, brush));
            Ok(())
        }
    }

    /// Paints `content` scrolled up by `scroll` px, then `overlay` unscrolled.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        hwnd: HWND,
        size: D2D_SIZE_U,
        dpi: f32,
        background: Color,
        content: &[Prim],
        scroll: f32,
        overlay: &[Prim],
    ) -> Result<()> {
        self.target(hwnd, size, dpi)?;
        let Some((rt, brush)) = self.rt.clone() else {
            return Ok(());
        };
        let r = unsafe {
            rt.BeginDraw();
            rt.Clear(Some(&d2d_color(background)));
            let base = Matrix3x2::translation(0.0, -scroll);
            for p in content {
                self.prim(&rt, &brush, p, base)?;
            }
            for p in overlay {
                self.prim(&rt, &brush, p, Matrix3x2::identity())?;
            }
            rt.EndDraw(None, None)
        };
        if r.is_err() {
            self.rt = None;
        }
        r
    }

    unsafe fn prim(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        p: &Prim,
        base: Matrix3x2,
    ) -> Result<()> {
        rt.SetTransform(&base);
        match p {
            Prim::Rect {
                r,
                radius,
                fill,
                stroke,
            } => {
                if let Some(c) = fill {
                    brush.SetColor(&d2d_color(*c));
                    let rr = D2D1_ROUNDED_RECT {
                        rect: r.d2d(),
                        radiusX: *radius,
                        radiusY: *radius,
                    };
                    rt.FillRoundedRectangle(&rr, brush);
                }
                if let Some(c) = stroke {
                    brush.SetColor(&d2d_color(*c));
                    let inner = r.inset(0.5);
                    let rr = D2D1_ROUNDED_RECT {
                        rect: inner.d2d(),
                        radiusX: (radius - 0.5).max(0.0),
                        radiusY: (radius - 0.5).max(0.0),
                    };
                    rt.DrawRoundedRectangle(&rr, brush, 1.0, None);
                }
            }
            Prim::Text {
                r,
                text,
                font,
                color,
                align,
                tabular,
            } => {
                let l = self.layout(*font, text, r.w(), r.h(), *tabular)?;
                l.SetTextAlignment(match align {
                    Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                    Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                    Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
                })?;
                brush.SetColor(&d2d_color(*color));
                rt.DrawTextLayout(
                    Vector2 { X: r.l, Y: r.t },
                    &l,
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
            Prim::Icon {
                icon,
                r,
                color,
                rotate,
            } => {
                let Some(geo) = self.icons.get(icon) else {
                    return Ok(());
                };
                let k = r.w() / 24.0;
                let m = Matrix3x2::rotation_around(*rotate, Vector2 { X: 12.0, Y: 12.0 })
                    * Matrix3x2 {
                        M11: k,
                        M12: 0.0,
                        M21: 0.0,
                        M22: k,
                        M31: r.l,
                        M32: r.t,
                    }
                    * base;
                rt.SetTransform(&m);
                brush.SetColor(&d2d_color(*color));
                if icon.source().1 {
                    rt.DrawGeometry(geo, brush, 1.8, &self.round);
                } else {
                    rt.FillGeometry(geo, brush, None);
                }
            }
            Prim::Circle {
                cx,
                cy,
                radius,
                fill,
            } => {
                brush.SetColor(&d2d_color(*fill));
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: pt(*cx, *cy),
                        radiusX: *radius,
                        radiusY: *radius,
                    },
                    brush,
                );
            }
        }
        Ok(())
    }
}

/// Direct2D geometry for SVG paths in a 24-unit box.
fn geometry(factory: &ID2D1Factory, paths: &[&str], filled: bool) -> Result<ID2D1PathGeometry> {
    unsafe {
        let geo = factory.CreatePathGeometry()?;
        let sink = geo.Open()?;
        sink.SetFillMode(D2D1_FILL_MODE_WINDING);
        let begin = if filled {
            D2D1_FIGURE_BEGIN_FILLED
        } else {
            D2D1_FIGURE_BEGIN_HOLLOW
        };
        for d in paths {
            let segs = svg::parse(d).unwrap_or_default();
            let mut open = false;
            let mut cur = (0.0f32, 0.0f32);
            for s in segs {
                match s {
                    Seg::Move(x, y) => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        }
                        sink.BeginFigure(pt(x, y), begin);
                        open = true;
                        cur = (x, y);
                    }
                    Seg::Line(x, y) => {
                        sink.AddLine(pt(x, y));
                        cur = (x, y);
                    }
                    Seg::Cubic(x1, y1, x2, y2, x, y) => {
                        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                            point1: pt(x1, y1),
                            point2: pt(x2, y2),
                            point3: pt(x, y),
                        });
                        cur = (x, y);
                    }
                    Seg::Arc {
                        rx,
                        ry,
                        rot,
                        large,
                        sweep,
                        x,
                        y,
                    } => {
                        if (x, y) != cur {
                            sink.AddArc(&D2D1_ARC_SEGMENT {
                                point: pt(x, y),
                                size: D2D_SIZE_F {
                                    width: rx,
                                    height: ry,
                                },
                                rotationAngle: rot,
                                sweepDirection: if sweep {
                                    D2D1_SWEEP_DIRECTION_CLOCKWISE
                                } else {
                                    D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
                                },
                                arcSize: if large {
                                    D2D1_ARC_SIZE_LARGE
                                } else {
                                    D2D1_ARC_SIZE_SMALL
                                },
                            });
                        }
                        cur = (x, y);
                    }
                    Seg::Close => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                            open = false;
                        }
                    }
                }
            }
            if open {
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
        }
        sink.Close()?;
        Ok(geo)
    }
}
