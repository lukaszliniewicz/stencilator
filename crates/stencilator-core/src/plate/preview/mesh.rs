//! A shaded, orthographic picture of the export mesh. Render into a depth
//! buffer so the arches can occlude one another and the openings stay open.

use resvg::tiny_skia::{Color, ColorU8, FilterQuality, Pixmap, PixmapPaint, Transform};

use super::{PlatePreview, check_size};
use crate::Error;
use crate::geometry::UM_PER_MM;
use crate::mesh::Mesh;
use crate::plate::Ends;

/// Camera options for a shaded plate preview.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshPreviewOptions {
    /// Length of the picture's longest side in pixels.
    pub size_px: u32,
    /// Rotation around Z, in degrees: 0 looks from the bottom edge of the plate.
    pub azimuth_deg: f64,
    /// Angle above the plate, in degrees.
    pub elevation_deg: f64,
    /// Optional bridge ends in plate coordinates, in micrometres.
    pub focus: Option<Ends>,
}

impl Default for MeshPreviewOptions {
    fn default() -> Self {
        Self { size_px: 800, azimuth_deg: -15.0, elevation_deg: 38.0, focus: None }
    }
}

impl MeshPreviewOptions {
    /// Check the image size and angles before building the mesh.
    ///
    /// # Errors
    ///
    /// [`Error::Settings`] when an option is outside its supported range.
    pub fn check(self) -> Result<(), Error> {
        check_size(self.size_px)?;
        if !(-180.0..=180.0).contains(&self.azimuth_deg) {
            return Err(Error::Settings("The preview azimuth must be between −180 and 180 degrees.".to_owned()));
        }
        if !(10.0..=85.0).contains(&self.elevation_deg) {
            return Err(Error::Settings("The preview elevation must be between 10 and 85 degrees.".to_owned()));
        }
        Ok(())
    }
}

struct Camera {
    sin_a: f64,
    cos_a: f64,
    sin_e: f64,
    cos_e: f64,
}

impl Camera {
    fn new(options: &MeshPreviewOptions) -> Self {
        let a = options.azimuth_deg.to_radians();
        let e = options.elevation_deg.to_radians();
        Self { sin_a: libm::sin(a), cos_a: libm::cos(a), sin_e: libm::sin(e), cos_e: libm::cos(e) }
    }

    fn project(&self, [x, y, z]: [f64; 3]) -> [f64; 3] {
        let along = -self.sin_a * x + self.cos_a * y;
        [self.cos_a * x + self.sin_a * y, -self.sin_e * along - self.cos_e * z, -self.cos_e * along + self.sin_e * z]
    }
}

struct Bounds {
    low: [f64; 2],
    high: [f64; 2],
}

impl Bounds {
    fn of(points: impl IntoIterator<Item = [f64; 3]>) -> Self {
        let mut low = [f64::INFINITY; 2];
        let mut high = [f64::NEG_INFINITY; 2];
        for [x, y, _] in points {
            low = [low[0].min(x), low[1].min(y)];
            high = [high[0].max(x), high[1].max(y)];
        }
        Self { low, high }
    }

    fn around_bridge(mesh: &Mesh, camera: &Camera, ends: Ends) -> Self {
        let [[x0, y0], [x1, y1]] = ends.map(|p| p.map(f64::from));
        let radius = (0.8 * libm::hypot(x1 - x0, y1 - y0)).max(6_000.0);
        let [x, y] = [x0.midpoint(x1), y0.midpoint(y1)];
        let mut corners = [[0.0; 3]; 8];
        let mut z_top = 0;
        for &[vx, vy, vz] in &mesh.vertices {
            if (f64::from(vx) - x).abs() <= radius && (f64::from(vy) - y).abs() <= radius {
                z_top = z_top.max(vz);
            }
        }
        for (i, p) in corners.iter_mut().enumerate() {
            *p = camera.project([
                if i & 1 == 0 { x - radius } else { x + radius },
                if i & 2 == 0 { y - radius } else { y + radius },
                if i & 4 == 0 { 0.0 } else { f64::from(z_top) },
            ]);
        }
        Self::of(corners)
    }
}

const SAMPLES: u8 = 2; // Render at twice the resolution, then average each 2 × 2 square.

/// Render the exported plate mesh without changing its geometry. Surfaces
/// rising above the plate are coloured blue; openings show the background.
///
/// # Errors
///
/// [`Error::Settings`] for unsupported camera settings and [`Error::Image`]
/// if the mesh is empty or a picture cannot be made from it.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "image sides are limited to 1600 px")]
pub fn mesh_preview_png(mesh: &Mesh, thickness_mm: f64, options: &MeshPreviewOptions) -> Result<PlatePreview, Error> {
    options.check()?;
    if mesh.triangles.is_empty() || mesh.vertices.is_empty() {
        return Err(Error::Image("There is no plate mesh to preview.".to_owned()));
    }
    let camera = Camera::new(options);
    let mut points: Vec<_> = mesh.vertices.iter().map(|v| camera.project(v.map(f64::from))).collect();
    let bounds = options
        .focus
        .map_or_else(|| Bounds::of(points.iter().copied()), |ends| Bounds::around_bridge(mesh, &camera, ends));
    let [dx, dy] = std::array::from_fn(|i| bounds.high[i] - bounds.low[i]);
    let longest = f64::from(options.size_px);
    let gap = (longest * 0.034).max(10.0);
    let scale = (longest - 2.0 * gap) / dx.max(dy).max(1.0);
    let side = |extent: f64| (extent * scale + 2.0 * gap).ceil().min(longest) as u32;
    let (width_px, height_px) = (side(dx), side(dy));
    let (width, height) = (width_px * u32::from(SAMPLES), height_px * u32::from(SAMPLES));
    let offset = [(f64::from(width_px) - dx * scale) * 0.5, (f64::from(height_px) - dy * scale) * 0.5];
    for [x, y, z] in &mut points {
        *x = ((*x - bounds.low[0]) * scale + offset[0]) * f64::from(SAMPLES);
        *y = ((*y - bounds.low[1]) * scale + offset[1]) * f64::from(SAMPLES);
        *z /= UM_PER_MM; // Compare depths in millimetres.
    }
    let mut image = Raster::new(width, height)?;
    for triangle in &mesh.triangles {
        let indices = triangle.map(|i| i as usize);
        let [Some(&a), Some(&b), Some(&c)] = indices.map(|i| points.get(i)) else {
            return Err(Error::Image("A face of the plate mesh could not be drawn.".to_owned()));
        };
        let xyz = indices.map(|i| mesh.vertices[i].map(f64::from));
        if let Some(colour) = shade(xyz, thickness_mm * UM_PER_MM) {
            image.triangle([a, b, c], colour);
        }
    }
    let mut out = pixmap(width_px, height_px)?;
    let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
    let shrink = 1.0 / f32::from(SAMPLES);
    out.draw_pixmap(0, 0, image.colour.as_ref(), &paint, Transform::from_scale(shrink, shrink), None);
    let png = out.encode_png().map_err(|e| Error::Image(format!("The 3D preview could not be encoded: {e}")))?;
    Ok(PlatePreview { png, width_px, height_px, px_per_mm: scale * UM_PER_MM })
}

fn pixmap(width: u32, height: u32) -> Result<Pixmap, Error> {
    Pixmap::new(width, height).ok_or_else(|| Error::Image("There is not enough room for the 3D preview.".to_owned()))
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "shaded colours are clamped to a byte")]
fn shade([first, second, third]: [[f64; 3]; 3], plate_top: f64) -> Option<ColorU8> {
    let [u, v] = [second, third].map(|p| std::array::from_fn::<_, 3, _>(|i| p[i] - first[i]));
    let [nx, ny, nz] = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let length = libm::sqrt(nx * nx + ny * ny + nz * nz);
    (length > 0.0).then(|| {
        // A fixed overhead light leaves the sides and the roof's slope easy to read.
        let light = 0.55 + 0.45 * ((-0.36 * nx - 0.46 * ny + 0.81 * nz) / length).max(0.0);
        let base =
            if first[2].max(second[2]).max(third[2]) > plate_top + 0.5 { [61, 145, 224] } else { [170, 178, 189] };
        let [red, green, blue] = base.map(|channel| (f64::from(channel) * light).round().clamp(0.0, 255.0) as u8);
        ColorU8::from_rgba(red, green, blue, 255)
    })
}

struct Raster {
    depth: Vec<f32>,
    colour: Pixmap,
}

impl Raster {
    fn new(width: u32, height: u32) -> Result<Self, Error> {
        let mut colour = pixmap(width, height)?;
        colour.fill(Color::from_rgba8(247, 248, 250, 255));
        Ok(Self { depth: vec![f32::NEG_INFINITY; width as usize * height as usize], colour })
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "pixels are clipped to the buffer")]
    fn triangle(&mut self, [a, b, c]: [[f64; 3]; 3], colour: ColorU8) {
        let edge = |u: [f64; 3], v: [f64; 3], x: f64, y: f64| (v[0] - u[0]) * (y - u[1]) - (v[1] - u[1]) * (x - u[0]);
        let area = edge(a, b, c[0], c[1]);
        if area.abs() < 1e-9 {
            return;
        }
        let limit = [self.colour.width(), self.colour.height()];
        let stride = limit[0] as usize;
        let range = |i: usize| {
            let max = f64::from(limit[i]);
            let lo = a[i].min(b[i]).min(c[i]).floor().clamp(0.0, max) as usize;
            let hi = a[i].max(b[i]).max(c[i]).ceil().clamp(0.0, max) as usize;
            lo..hi
        };
        let across = range(0);
        if across.is_empty() {
            return;
        }
        let pixels = self.colour.pixels_mut();
        let paint = colour.premultiply();
        let sides = [(a, b), (b, c), (c, a)];
        let inv = 1.0 / area;
        for row in range(1) {
            let sample_y = f64::from(row as u32) + 0.5;
            // Limit each scanline to the triangle's crossings, rather than
            // testing the full bounds of a long, thin, diagonal face.
            let (mut left, mut right) = (f64::INFINITY, f64::NEG_INFINITY);
            for (start, end) in sides {
                if sample_y < start[1].min(end[1]) || sample_y > start[1].max(end[1]) {
                    continue;
                }
                let rise = end[1] - start[1];
                if rise.abs() < 1e-12 {
                    left = left.min(start[0]).min(end[0]);
                    right = right.max(start[0]).max(end[0]);
                } else {
                    let hit = start[0] + (end[0] - start[0]) * (sample_y - start[1]) / rise;
                    left = left.min(hit);
                    right = right.max(hit);
                }
            }
            let lo = (left - 0.500_001).ceil().max(0.0) as usize;
            let hi = (right - 0.499_999).floor().max(-1.0) as isize + 1;
            for col in across.start.max(lo)..across.end.min(hi as usize) {
                let sample_x = f64::from(col as u32) + 0.5;
                let weights = [
                    edge(b, c, sample_x, sample_y) * inv,
                    edge(c, a, sample_x, sample_y) * inv,
                    edge(a, b, sample_x, sample_y) * inv,
                ];
                if weights.iter().any(|&w| w < -1e-9) {
                    continue;
                }
                let depth = (weights[0] * a[2] + weights[1] * b[2] + weights[2] * c[2]) as f32;
                let pixel = row * stride + col;
                if depth > self.depth[pixel] {
                    self.depth[pixel] = depth;
                    pixels[pixel] = paint;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearer_surfaces_hide_farther_ones_in_either_order() {
        let faces = |z| [[0.0, 0.0, z], [8.0, 0.0, z], [0.0, 8.0, z]];
        let close = ColorU8::from_rgba(30, 60, 120, 255);
        let far = ColorU8::from_rgba(180, 190, 200, 255);
        for order in [[(0.0, far), (2.0, close)], [(2.0, close), (0.0, far)]] {
            let mut raster = Raster::new(8, 8).unwrap();
            for (z, colour) in order {
                raster.triangle(faces(z), colour);
            }
            assert_eq!(raster.colour.pixel(1, 1), Some(close.premultiply()));
            assert_eq!(raster.colour.pixel(7, 7), Some(ColorU8::from_rgba(247, 248, 250, 255).premultiply()));
        }
    }
}
