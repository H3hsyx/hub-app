//! Dessin des icônes au trait (`Icons.Shape`) : tracé étiré uniformément dans un carré `size × size`
//! comme `Stretch.Uniform` d'un `Path` WPF (l'épaisseur du trait n'est pas étirée), trait 1,6 aux bouts arrondis.

use crate::glass::{rgba, v2};
use crate::gpu::Gpu;
use hub_core::color::Color;
use hub_core::icons::{parse, Segment, STROKE_THICKNESS};
use windows::core::Result;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows_numerics::Matrix3x2;

/// Géométrie Direct2D d'un tracé WPF ; `None` s'il est mal formé.
pub fn geometry(gpu: &Gpu, path: &str) -> Result<Option<ID2D1PathGeometry1>> {
    let Some(segments) = parse(path) else { return Ok(None) };
    // SAFETY: géométrie remplie puis fermée ; chaque figure ouverte est terminée.
    unsafe {
        let geom = gpu.factory.CreatePathGeometry()?;
        let sink = geom.Open()?;
        let mut open = false;
        let end =
            |sink: &ID2D1GeometrySink, closed: bool| sink.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
        for s in segments {
            match s {
                Segment::Move(x, y) => {
                    if open {
                        end(&sink, false);
                    }
                    sink.BeginFigure(v2(x, y), D2D1_FIGURE_BEGIN_FILLED);
                    open = true;
                }
                Segment::Line(x, y) => sink.AddLine(v2(x, y)),
                Segment::Arc { rx, ry, rotation, large, clockwise, x, y } => sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: v2(x, y),
                    size: D2D_SIZE_F { width: rx as f32, height: ry as f32 },
                    rotationAngle: rotation as f32,
                    sweepDirection: if clockwise { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
                    arcSize: if large { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                }),
                Segment::Cubic(a, b, c, d, x, y) => {
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v2(a, b), point2: v2(c, d), point3: v2(x, y) })
                }
                Segment::Quad(a, b, x, y) => sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: v2(a, b), point2: v2(x, y) }),
                Segment::Close => {
                    if open {
                        end(&sink, true);
                        open = false;
                    }
                }
            }
        }
        if open {
            end(&sink, false);
        }
        sink.Close()?;
        Ok(Some(geom))
    }
}

/// Icône `name` dans le carré (x, y, size) ; couleur blanche par défaut.
pub fn draw_icon(gpu: &Gpu, name: &str, x: f64, y: f64, size: f64, color: Option<Color>) -> Result<()> {
    draw_path(gpu, hub_core::icons::get(name), x, y, size, color)
}

pub(crate) fn draw_path(gpu: &Gpu, path: &str, x: f64, y: f64, size: f64, color: Option<Color>) -> Result<()> {
    let Some(geom) = geometry(gpu, path)? else { return Ok(()) };
    let c = color.unwrap_or(Color::WHITE);
    let t = STROKE_THICKNESS as f32;
    // SAFETY: dessin pendant BeginDraw de l'appelant ; transformation remise ensuite.
    unsafe {
        let b = geom.GetBounds(None)?;
        let (bw, bh) = ((b.right - b.left).max(1e-6), (b.bottom - b.top).max(1e-6));
        // Stretch.Uniform de WPF (mesuré contre la référence) : le tracé remplit le carré moins l'épaisseur du trait,
        // centré dans le carré
        let room = size as f32 - t;
        let scale = (room / bw).min(room / bh);
        let (ox, oy) = ((size as f32 - bw * scale) / 2.0, (size as f32 - bh * scale) / 2.0);
        let mut old = Matrix3x2::default();
        gpu.dc.GetTransform(&mut old);
        let stretched =
            gpu.factory.CreateTransformedGeometry(&geom, &(Matrix3x2::translation(-b.left, -b.top) * Matrix3x2::scale(scale, scale)))?;
        let style = gpu.factory.CreateStrokeStyle(
            &D2D1_STROKE_STYLE_PROPERTIES1 {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 10.0,
                dashStyle: D2D1_DASH_STYLE_SOLID,
                dashOffset: 0.0,
                transformType: D2D1_STROKE_TRANSFORM_TYPE_NORMAL,
            },
            None,
        )?;
        let brush = gpu.dc.CreateSolidColorBrush(&rgba(c.a, c.r, c.g, c.b), None)?;
        gpu.dc.SetTransform(&(Matrix3x2::translation(x as f32 + ox, y as f32 + oy) * old));
        gpu.dc.DrawGeometry(&stretched, &brush, t, &style);
        gpu.dc.SetTransform(&old);
    }
    Ok(())
}
