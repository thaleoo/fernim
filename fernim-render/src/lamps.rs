//! The lights of a frame, as the shader of the meshes has them, and what casts their shadows.
//!
//! All the lights and all the meshes of a frame are gathered once, wherever they are drawn: a
//! mesh inside of an effect has a shadow on what is out of it. The shadow of each light is an
//! image of the meshes as the light sees them, with how far the nearest one is.

use crate::mesh::{draws, topology};
use crate::project::Lens;
use crate::tess::srgb_to_linear;
use fernim_core::item::{Kind, Lamp, LampShape, MeshTopology, Paint, Picture, Placement, VItem};
use fernim_core::math::color::Color;
use fernim_core::scene::Light;
use fernim_core::timeline::Frame;
use glam::{DMat3, DVec3};

/// More light than this is not told apart. An infinite one would make NaN of black.
const MAX_LIGHT: f32 = 1e6;
/// The width and the height in pixels of the image of a shadow.
pub(crate) const SHADOW_SIZE: u32 = 2048;
/// How many images the shadow of a light that goes everywhere needs: one for each side of a cube.
const FACES: usize = 6;
/// How much larger the image of each side of the cube is, to blur across its edges.
const FACE_MARGIN: f64 = 1.02;
/// The widest cone of a spot light, from its axis.
const MAX_CONE: f64 = 80.0 * std::f64::consts::PI / 180.0;
/// The nearest thing that has a shadow, as a fraction of how far the farthest one is.
const NEAR: f64 = 1e-3;

/// Numbers for the shader, in groups of four.
type Row = [f32; 4];

/// `v` as light: neither negative nor NaN nor infinite.
fn light(v: f32) -> f32 {
    if v.is_nan() {
        0.0
    } else {
        v.clamp(0.0, MAX_LIGHT)
    }
}

/// The triangles that cast shadows, in the scene, and the images to draw them in.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Shadows {
    /// Where each vertex is, and how opaque.
    pub vertices: Vec<Row>,
    pub indices: Vec<u32>,
    /// For each image, the columns of the matrix that takes them to it.
    pub layers: Vec<[Row; 4]>,
}

impl Shadows {
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.indices.clear();
        self.layers.clear();
    }

    /// Whether the GPU gets the same for both.
    pub fn is_same(&self, other: &Self) -> bool {
        let Self {
            vertices,
            indices,
            layers,
        } = self;
        let all = |v: &[[Row; 4]]| v.iter().flatten().copied().collect::<Vec<_>>();
        same_rows(vertices, &other.vertices)
            && *indices == other.indices
            && same_rows(&all(layers), &all(&other.layers))
    }

    /// Adds the triangles of the meshes of `items`, also of those that are drawn apart.
    fn add(&mut self, items: &[VItem]) {
        for item in items {
            if let Kind::Offscreen(offscreen) = &item.kind {
                self.add(&offscreen.frame.items);
            }
            let in_scene = matches!(item.placement, None | Some(Placement::World));
            let Some(topology) = topology(item).filter(|t| in_scene && draws(item, t)) else {
                continue;
            };
            let first = self.vertices.len() as u32;
            let opacity = item.fill.opacity.clamp(0.0, 1.0);
            let alphas = Alphas::of(&item.fill.paint, topology);
            let vertex = |(i, p): (usize, &glam::Vec3)| [p.x, p.y, p.z, opacity * alphas.at(i)];
            let is_whole = |t: &&[u32; 3]| t.iter().all(|i| item.points[*i as usize].is_finite());
            let whole = topology.triangles().iter().filter(is_whole);
            self.indices.extend(whole.flatten().map(|i| first + i));
            self.vertices
                .extend(item.points.iter().enumerate().map(vertex));
        }
    }

    /// The places of the vertices that some triangle has.
    fn places(&self) -> impl Iterator<Item = DVec3> {
        self.indices.iter().map(|i| {
            let [x, y, z, _] = self.vertices[*i as usize];
            DVec3::new(x.into(), y.into(), z.into())
        })
    }
}

/// How opaque each vertex of a paint is.
enum Alphas<'a> {
    Same(f32),
    Each(&'a [Color], f32),
    /// That of an image where the vertex is.
    In(&'a Picture, &'a MeshTopology),
}

impl<'a> Alphas<'a> {
    fn of(paint: &'a Paint, topology: &'a MeshTopology) -> Self {
        match paint {
            Paint::Image(picture) if topology.has_image_places() && !picture.is_opaque() => {
                Self::In(picture, topology)
            }
            Paint::PerPoint(colors) => Self::Each(colors, colors.last().map_or(0.0, |c| c.3)),
            // the shadow does not need more than what it is as a whole
            Paint::Linear { stops, .. } => {
                Self::Same(stops.iter().map(|s| s.1.3).sum::<f32>() / stops.len().max(1) as f32)
            }
            paint => Self::Same(paint.color().3),
        }
    }

    fn at(&self, i: usize) -> f32 {
        let alpha = match self {
            Self::Same(alpha) => *alpha,
            Self::Each(colors, last) => colors.get(i).map_or(*last, |c| c.3),
            Self::In(picture, topology) => {
                let (x, y) = topology.image_place(i).unwrap_or_default();
                let layers = picture.layers().iter();
                let layers = layers.map(|l| l.part * l.alpha * l.pixels.color_at(x, y).3);
                let rest = picture.color();
                let rest = rest.map(|(paint, part)| part * Alphas::of(paint, topology).at(i));
                layers.chain(rest).sum()
            }
        };
        alpha.clamp(0.0, 1.0)
    }
}

fn same_rows(a: &[Row], b: &[Row]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| a.map(f32::to_bits) == b.map(f32::to_bits))
}

/// How a light sees what has a shadow in it.
#[derive(Clone, Debug)]
struct Sight {
    /// Its axes, as rows, and where it is, or some place from where all of it is in front.
    axes: DMat3,
    from: DVec3,
    /// See `caster` in the shader.
    projection: [f64; 4],
    /// The first of its images.
    layer: usize,
    /// The size of a pixel of them: that of what is at one unit, if it depends on the distance.
    texel: f64,
}

/// The matrix with these rows, by columns.
fn columns(rows: [[f64; 4]; 4]) -> [Row; 4] {
    std::array::from_fn(|column| std::array::from_fn(|row| rows[row][column] as f32))
}

impl Sight {
    /// The row that gives `scale` times how far a point is along `axis`, plus `more`.
    fn row(&self, axis: DVec3, scale: f64, more: f64) -> [f64; 4] {
        let along = axis * scale;
        [along.x, along.y, along.z, more - along.dot(self.from)]
    }

    /// From a direction, all that there is between two corners. `toward` is where it comes from.
    fn directional(toward: DVec3, casters: &Shadows, softness: f64) -> Self {
        let (right, up) = toward.any_orthonormal_pair();
        let axes = DMat3::from_cols(right, up, toward).transpose();
        let nothing = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        let grow = |(lo, hi): (DVec3, DVec3), p: DVec3| (lo.min(p), hi.max(p));
        let (lo, hi) = casters.places().map(|p| axes * p).fold(nothing, grow);
        let size = (hi - lo).max_element().max(1e-6);
        // there is nothing at the edges of the image, which stand for all that is out of it
        let half = (hi - lo).truncate().max_element() / 2.0 + 0.01 * size + softness;
        let depth = hi.z - lo.z + 0.02 * size;
        let middle = ((lo + hi) / 2.0).with_z(hi.z + 0.01 * size);
        Self {
            axes,
            from: axes.transpose() * middle,
            projection: [0.5 / half, 1.0 / depth, 0.0, 0.0],
            layer: 0,
            texel: 2.0 * half / f64::from(SHADOW_SIZE),
        }
    }

    /// From a point with these axes: `zoom` is the inverse of the tangent of half of what it sees.
    fn from_point(
        from: DVec3,
        axes: DMat3,
        zoom: f64,
        faces: usize,
        casters: &Shadows,
    ) -> Option<Self> {
        let far = casters.places().map(|p| p.distance(from));
        let far = far.fold(0.0, f64::max) * 1.01;
        if !(far > 0.0 && far.is_finite()) {
            return None;
        }
        let near = far * NEAR;
        Some(Self {
            axes,
            from,
            projection: [
                0.5 * zoom,
                -near / (far - near),
                near * far / (far - near),
                faces as f64,
            ],
            layer: 0,
            texel: 2.0 / (zoom * f64::from(SHADOW_SIZE)),
        })
    }

    /// The matrices of its images.
    fn matrices(&self) -> Vec<[Row; 4]> {
        let [zoom, a, b, faces] = self.projection;
        let [x, y, z] = [self.axes.row(0), self.axes.row(1), self.axes.row(2)];
        if faces == 0.0 {
            return vec![columns([
                self.row(x, 2.0 * zoom, 0.0),
                self.row(y, 2.0 * zoom, 0.0),
                self.row(z, a, 1.0),
                [0.0, 0.0, 0.0, 1.0],
            ])];
        }
        let face = |right: DVec3, up: DVec3, ahead: DVec3| {
            columns([
                self.row(right, 2.0 * zoom, 0.0),
                self.row(up, 2.0 * zoom, 0.0),
                self.row(ahead, a, b),
                self.row(ahead, 1.0, 0.0),
            ])
        };
        if faces == 1.0 {
            return vec![face(x, y, -z)];
        }
        // as the shader chooses them
        [(y, z, x), (z, x, y), (x, y, z)]
            .into_iter()
            .flat_map(|(right, up, ahead)| [face(right, up, ahead), face(right, up, -ahead)])
            .collect()
    }
}

/// A light that is on.
#[derive(Clone, Debug)]
struct Source {
    /// Without children.
    item: VItem,
    lamp: Lamp,
    /// In linear light, times its intensity.
    color: [f32; 3],
    sight: Option<Sight>,
}

/// The lights of a frame.
#[derive(Clone, Debug)]
pub(crate) struct Stage {
    base: Light,
    /// What is left of it, in the scene and on the screen: of what comes from everywhere, and of
    /// that of the camera.
    left: [[f32; 2]; 2],
    sources: Vec<Source>,
    /// Whether some shadow is of something that is seen through.
    is_pierced: bool,
}

/// Calls `f` with each of `items`, and with those that are drawn apart.
fn each<'a>(items: &'a [VItem], f: &mut impl FnMut(&'a VItem)) {
    for item in items {
        f(item);
        if let Kind::Offscreen(offscreen) = &item.kind {
            each(&offscreen.frame.items, f);
        }
    }
}

impl Stage {
    /// That of `frame`. What casts the shadows goes to `shadows`, which is empty.
    pub fn of(frame: &Frame, shadows: &mut Shadows) -> Self {
        let mut stage = Self {
            base: frame.light,
            left: [[1.0; 2]; 2],
            sources: Vec::new(),
            is_pierced: false,
        };
        let mut is_lit = false;
        each(&frame.items, &mut |item| match item.kind {
            Kind::Light(lamp) => stage.add(item, lamp),
            Kind::Mesh(_) => is_lit = true,
            _ => {}
        });
        if !is_lit {
            stage.sources.clear();
        }
        stage.look(&frame.items, shadows);
        stage
    }

    fn add(&mut self, item: &VItem, lamp: Lamp) {
        let color = item.fill.paint.color();
        let shown = light(item.fill.opacity).min(1.0) * light(color.3).min(1.0);
        let is_right = item.points.iter().all(|p| p.is_finite())
            && item.pivot.is_none_or(|p| p.is_finite())
            && color.to_array().iter().all(|v| v.is_finite());
        if !(is_right && shown > 0.0) {
            return;
        }
        // the lights take the place of what there is without them, and while one turns into
        // another they are one
        let part = usize::from(lamp.shape != LampShape::Ambient);
        let [scene, screen] = &mut self.left;
        scene[part] = (scene[part] - shown).max(0.0);
        if item.placement == Some(Placement::Screen) {
            screen[part] = (screen[part] - shown).max(0.0);
        }
        let amount = light(lamp.intensity) * shown;
        let color =
            [color.0, color.1, color.2].map(|c| light(srgb_to_linear(c.clamp(0.0, 1.0)) * amount));
        if color == [0.0; 3] {
            return;
        }
        let mut item = item.clone();
        item.children.clear();
        self.sources.push(Source {
            item,
            lamp,
            color,
            sight: None,
        });
    }

    /// Finds what each light sees, if it has shadows.
    fn look(&mut self, items: &[VItem], shadows: &mut Shadows) {
        let has_shadows = |s: &Source| {
            let in_scene = matches!(s.item.placement, None | Some(Placement::World));
            in_scene && s.lamp.shadow.is_some()
        };
        if !self.sources.iter().any(has_shadows) {
            return;
        }
        shadows.add(items);
        if shadows.indices.is_empty() {
            return;
        }
        self.is_pierced = shadows.vertices.iter().any(|v| v[3] < 1.0);
        for source in &mut self.sources {
            let Some(softness) = source.lamp.shadow.filter(|_| has_shadows(source)) else {
                continue;
            };
            let points: Vec<DVec3> = source.item.points.iter().map(|p| p.as_dvec3()).collect();
            let sight = match (source.lamp.shape, &points[..]) {
                (LampShape::Directional, [a, b]) => (*b - *a)
                    .try_normalize()
                    .map(|toward| Sight::directional(toward, shadows, light(softness).into())),
                (LampShape::Point, [from]) => {
                    let axes = DMat3::IDENTITY;
                    Sight::from_point(*from, axes, 1.0 / FACE_MARGIN, FACES, shadows)
                }
                (LampShape::Spot { angle, .. }, [from, to]) => {
                    (*from - *to).try_normalize().and_then(|back| {
                        let (right, up) = back.any_orthonormal_pair();
                        let axes = DMat3::from_cols(right, up, back).transpose();
                        let zoom = 1.0 / (cone(angle) * 1.03 + 0.01).tan();
                        Sight::from_point(*from, axes, zoom, 1, shadows)
                    })
                }
                _ => None,
            };
            source.sight = sight.map(|mut sight| {
                sight.layer = shadows.layers.len();
                shadows.layers.extend(sight.matrices());
                sight
            });
        }
    }

    /// Adds to `out` what the shader needs for what is seen through `lens`, and gives where it
    /// is: for what is in the scene, and for what is fixed on the screen.
    pub fn write(&self, lens: &Lens, out: &mut Vec<Row>) -> [u32; 2] {
        [false, true].map(|on_screen| {
            let first = out.len();
            let Light {
                ambient,
                directional,
                ..
            } = self.base;
            let left = self.left[usize::from(on_screen)];
            let mut everywhere = [light(ambient) * left[0]; 3];
            let camera = light(directional) * left[1];
            out.extend([[0.0; 4]; 2]);
            for source in &self.sources {
                let is_fixed = source.item.placement == Some(Placement::Screen);
                if on_screen && !is_fixed {
                    continue;
                }
                if source.lamp.shape == LampShape::Ambient {
                    for (all, c) in everywhere.iter_mut().zip(source.color) {
                        *all = light(*all + c);
                    }
                    continue;
                }
                out.extend(source.rows(lens, self.is_pierced).into_iter().flatten());
            }
            let count = (out.len() - first - 2) / LAMP_ROWS;
            let [r, g, b] = everywhere;
            out[first] = [r, g, b, camera];
            let perspective = if on_screen { 0.0 } else { lens.perspective() };
            out[first + 1] = [perspective as f32, count as f32, 0.0, 0.0];
            first as u32
        })
    }
}

/// How many rows each light has in the shader.
const LAMP_ROWS: usize = 8;

/// The angle of the cone of a spot light, in what makes sense.
fn cone(angle: f32) -> f64 {
    f64::from(light(angle)).clamp(1e-3, MAX_CONE)
}

impl Source {
    /// What the shader has of it, in the space of `lens`: see `Lamp` there. `None` if it lights
    /// nothing.
    fn rows(&self, lens: &Lens, is_pierced: bool) -> Option<[Row; LAMP_ROWS]> {
        let own = lens.of(&self.item)?;
        let places: Vec<DVec3> = (self.item.points.iter())
            .map(|p| own.lit_place(own.place(*p)))
            .collect();
        let first = *places.first()?;
        let row = |v: DVec3, w: f64| [v.x as f32, v.y as f32, v.z as f32, w as f32];
        let mut axis = [0.0, 0.0, 0.0, 1.0];
        let at = match self.lamp.shape {
            LampShape::Directional => row((*places.get(1)? - first).try_normalize()?, 0.0),
            LampShape::Point => row(first, 1.0),
            LampShape::Spot { angle, edge, .. } => {
                let angle = cone(angle);
                let inner = angle * (1.0 - f64::from(light(edge).min(1.0)));
                let ahead = (*places.get(1)? - first).try_normalize()?;
                let steep = 1.0 / (inner.cos() - angle.cos()).max(1e-4);
                axis = row(ahead * steep, -angle.cos() * steep);
                row(first, 1.0)
            }
            _ => return None,
        };
        let fall = if self.lamp.reach == f32::INFINITY {
            0.0
        } else {
            let reach = f64::from(light(self.lamp.reach)) * own.scale();
            1.0 / (reach * reach).max(1e-12)
        };
        let [r, g, b] = self.color;
        let mut out = [[0.0; 4]; LAMP_ROWS];
        (out[0], out[1], out[2]) = ([r, g, b, fall as f32], at, axis);
        out[3][0] = -1.0;
        if let (Some(sight), Some(softness)) = (&self.sight, self.lamp.shadow) {
            out[3] = [
                sight.layer as f32,
                light(softness),
                sight.texel as f32,
                f32::from(is_pierced),
            ];
            let (turn, focus) = lens.to_scene();
            let turn = sight.axes * turn;
            let from = sight.axes * (focus - sight.from);
            for i in 0..3 {
                out[4 + i] = row(turn.row(i), from[i]);
            }
            out[7] = sight.projection.map(|v| v as f32);
        }
        Some(out)
    }
}
