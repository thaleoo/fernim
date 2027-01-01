//! What is drawn for a frame.

use crate::crossing::Crossing;
use crate::dots::{self, DotInstance};
use crate::effect::Effect;
use crate::images::{self, ImageVertex};
use crate::lamps::{Shadows, Stage};
use crate::mesh::{self, MeshVertex, is_opaque};
use crate::order::{self, Order, draw_order};
use crate::project::{Lens, Look, Outline, faces_from};
use crate::screen::Area;
use crate::shade::{GradientStop, Shade, finite_paint};
use crate::stroke_aa::{self, StrokeStyle};
use crate::tess::{Vertex, far_fill_path, stroke_px, to_path};
use crate::view::View;
use fernim_core::item::{FillRule, Kind, Pixels, VItem};
use fernim_core::scene::Camera;
use fernim_core::timeline::Frame;
use lyon::path::Path;
use lyon::tessellation::{BuffersBuilder, FillOptions, FillTessellator, FillVertex, VertexBuffers};
use std::ops::Range;
use std::sync::Arc;

/// A step in the drawing of a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    /// What follows goes over all that is drawn, whatever its depth.
    NewLayer,
    /// The triangles of these indices, from curves. They are hidden by the depth
    /// that there is, but leave it as it was.
    Flat(Range<u32>),
    /// The triangles of these indices, from meshes. Those that are opaque write their
    /// depth, and the rest are like the flat ones. The depth is that of their place if they
    /// are thin, and otherwise a bit more: see [`BACK`](crate::mesh::BACK). They may be painted
    /// with one or two of the images of the list.
    Mesh {
        range: Range<u32>,
        opaque: bool,
        thin: bool,
        images: Option<[usize; 2]>,
    },
    /// Only the depth of these triangles, which are some of those of [`Command::Mesh`].
    Depth { range: Range<u32>, thin: bool },
    /// The triangles of these indices, with this one of the images of the list. As the
    /// flat ones for the depth.
    Image { range: Range<u32>, image: usize },
    /// These dots. Also as the flat ones.
    Dots(Range<u32>),
    /// What follows is only drawn in this part of the image, or again in all of it.
    Clip(Option<Area>),
    /// This one of the effects of the list, over all that is drawn.
    Effect(usize),
    /// These ones of the list, of which each has some parts before others.
    Crossing(usize),
}

/// The triangles of a frame and the order in which they are drawn, ready for the
/// GPU.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DrawList {
    /// Vertices of all the flat items.
    pub vertices: Vec<Vertex>,
    /// Vertices of all the meshes.
    pub mesh_vertices: Vec<MeshVertex>,
    /// Corners of the images.
    pub image_vertices: Vec<ImageVertex>,
    /// Triangles of any of them, as the commands say.
    pub indices: Vec<u32>,
    /// The dots, which have no indices.
    pub dots: Vec<DotInstance>,
    /// The images that are drawn, each one once.
    pub images: Vec<Arc<Pixels>>,
    /// Colors of the gradients, those of each one together.
    pub stops: Vec<GradientStop>,
    /// What to draw, in order.
    pub commands: Vec<Command>,
    /// Whether something in it writes depth. Without that there is no depth to
    /// compare with, and the frame is drawn without it.
    pub writes_depth: bool,
    /// The lights on the meshes: see `Lamp` in their shader. Each vertex says where its own are.
    pub lights: Vec<[f32; 4]>,
    /// What casts the shadows, also those of what is drawn apart.
    pub shadows: Shadows,
    /// What is drawn apart, before this.
    pub effects: Vec<Effect>,
    /// Items that cross each other.
    pub crossings: Vec<Crossing>,
}

/// The solids of a layer that fade together. One that is on the screen, or that faces the camera,
/// is alone: when it is opaque it hides others by its order, not by its depth.
struct Solids {
    /// That of those in the scene.
    fading: Option<fernim_core::item::Fading>,
    /// The index of each one, and what draws it.
    items: Vec<(usize, Vec<Command>)>,
}

impl Solids {
    /// What draws the item with this index, if it is one of them.
    fn drawn(&self, item: usize) -> Option<&[Command]> {
        let found = self.items.iter().find(|(i, _)| *i == item);
        found.map(|(_, commands)| commands.as_slice())
    }
}

/// What may be in the depth while a layer is drawn.
struct Depths {
    /// What draws the opaque meshes, which are always there.
    opaque: Vec<Command>,
    solids: Vec<Solids>,
    /// Which of the solids are there now.
    now: Option<usize>,
}

impl Depths {
    /// The solids that `item`, with this index, is one of or fades with.
    fn with(&self, index: usize, item: &VItem) -> Option<usize> {
        let mut all = self.solids.iter();
        if mesh::fades_whole(item) {
            return all.position(|s| s.drawn(index).is_some());
        }
        item.fading?;
        all.position(|s| s.fading == item.fading)
    }
}

/// Whether every color, gradient end and opacity of `item` is finite.
pub(crate) fn finite_paints(item: &VItem) -> bool {
    finite_paint(&item.fill.paint)
        && finite_paint(&item.stroke.paint)
        && item.fill.opacity.is_finite()
}

/// Whether `subpath_starts` is safe to slice `points` with: it starts at 0,
/// is strictly ascending, stays within `points`, and every start is a
/// multiple of 4 (a curve boundary).
fn valid_subpath_starts(item: &VItem) -> bool {
    let starts = &item.subpath_starts;
    starts.first() == Some(&0)
        && starts.windows(2).all(|w| w[0] < w[1])
        && starts
            .iter()
            .all(|&s| s <= item.points.len() && s.is_multiple_of(4))
}

/// Whether `item`, without its children, is something that can be drawn: it has a
/// fill or a stroke, every number in it is finite and its subpaths are valid. The points
/// of a mesh may not be finite, but have to be as many as it says, and those of dots
/// neither, if some is. A view is not: see [`DrawList::append_inset`].
pub(crate) fn draws(item: &VItem) -> bool {
    let places_well = faces_from(item).is_none_or(|p| p.is_finite());
    places_well
        && match &item.kind {
            Kind::Curves => draws_curves(item),
            Kind::Mesh(topology) => mesh::draws(item, topology),
            Kind::Image(_) => images::draws(item),
            Kind::Dots { radius } => dots::draws(item, *radius),
            Kind::Glow { factor } => dots::draws_glow(item, *factor),
            _ => false,
        }
}

fn draws_curves(item: &VItem) -> bool {
    (item.has_fill() || item.has_stroke())
        && item.points.len().is_multiple_of(4)
        && item.points.iter().all(|p| p.is_finite())
        && item.stroke.width.is_finite()
        && finite_paints(item)
        && valid_subpath_starts(item)
}

impl DrawList {
    /// Removes everything, keeping the allocations.
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.mesh_vertices.clear();
        self.image_vertices.clear();
        self.indices.clear();
        self.dots.clear();
        self.images.clear();
        self.stops.clear();
        self.commands.clear();
        self.writes_depth = false;
        self.lights.clear();
        self.shadows.clear();
        self.effects.clear();
        self.crossings.clear();
    }

    /// Tessellates `item` (not its children) as seen through `lens` and appends
    /// the fill, then the stroke.
    ///
    /// Of a mesh it appends the triangles whose vertices are all finite, or nothing if it
    /// has not as many points as its topology says. Of an image, its two triangles, and
    /// nothing if a corner is not finite. Of dots, those that are finite and in the view.
    ///
    /// An item with a non-finite color channel, gradient end or opacity adds nothing.
    /// Neither do curves with a non-finite point, a point count that is not a multiple of
    /// 4, or `subpath_starts` that do not start at 0, ascend strictly, stay inside
    /// `points` and fall on curve boundaries (multiples of 4). Nor does an item that lies
    /// entirely outside the view, stroke included, or that faces the camera from a point
    /// that is behind it.
    ///
    /// Curves that go thousands of units away, as next to the pole of a
    /// function, are simplified out there. What is seen does not change.
    ///
    /// Color channels, alphas and fill opacity are clamped to `[0, 1]`:
    /// overshooting easings push them out of range in the middle of normal
    /// animations.
    ///
    /// The stops of a gradient are put in order. A point has the color of its
    /// place between the two ends, in space, from wherever it is seen. If both
    /// ends are the same point, all of the item has the color of the last one.
    ///
    /// An item that is fixed on the screen or that faces the camera is seen as with
    /// the default camera, moved to its place, and all of it has the same depth.
    ///
    /// Each vertex has the depth of the item where it is seen. That of a stroke
    /// that is not flat, or is seen edge-on, is that of its path, and if there is an
    /// opaque mesh in the layer no other is deeper than its path. A fill that is not
    /// flat has that of the nearest plane.
    ///
    /// The fill uses the fill rule of the item, and the stroke its cap and join.
    /// The stroke is drawn `w = max(true px width, 1)` px wide, with its alpha
    /// scaled by the true width when that is below 1 px, and tessellated
    /// `w + 1` px wide so its edge can fade out over the last pixel (see
    /// [`Vertex::aa`]).
    ///
    /// A `lens` with a [window](crate::project::Window) sees the same, and what is not in it
    /// is out of the view.
    ///
    /// If lyon fails on the fill or the stroke, everything this call appended is removed,
    /// including a fill that had succeeded.
    pub fn append_item(&mut self, item: &VItem, lens: &Lens, view: &View) {
        if !draws(item) {
            return;
        }
        let Some(lens) = lens.of(item) else {
            return;
        };
        match &item.kind {
            Kind::Mesh(topology) => return self.append_mesh(item, topology, &lens, view),
            Kind::Image(pixels) => return self.append_image(item, pixels, &lens, view),
            Kind::Dots { radius } => return self.append_dots(item, *radius, &lens, view),
            Kind::Glow { factor } => return self.append_glow(item, *factor, &lens, view),
            _ => {}
        }
        let Some(seen) = lens.project_item(item, view) else {
            return;
        };
        let (v0, i0, s0) = (self.vertices.len(), self.indices.len(), self.stops.len());
        let path = to_path(&seen.outline);
        let fill = seen.fill.as_ref().is_none_or(|look| {
            let regions: Vec<Path> = match &seen.regions {
                Some(regions) => regions.iter().map(to_path).collect(),
                None => far_fill_path(&seen.outline).into_iter().collect(),
            };
            let paths = if seen.regions.is_none() && regions.is_empty() {
                std::slice::from_ref(&path)
            } else {
                &regions
            };
            self.tessellate_fill(paths, item, look, view)
        });
        let stroke = |look| self.tessellate_stroke(&seen.outline, &path, item, look, view);
        if !fill || !seen.stroke.as_ref().is_none_or(stroke) {
            self.vertices.truncate(v0);
            self.indices.truncate(i0);
            self.stops.truncate(s0);
        }
        if let Some(by) = lens.moved() {
            for v in &mut self.vertices[v0..] {
                v.pos[0] += by.x;
                v.pos[1] += by.y;
            }
        }
        self.draw_from(i0, Command::Flat);
    }

    /// Adds the drawing of the indices from `start`, which are new, with this command.
    pub(crate) fn draw_from(&mut self, start: usize, command: impl Fn(Range<u32>) -> Command) {
        // a list with more indices than a `u32` can count is not drawn
        let (start, end) = (start as u32, self.indices.len() as u32);
        if start == end {
            return;
        }
        let last = self.commands.last_mut();
        if let Some(last) = last
            && let Command::Flat(range) | Command::Mesh { range, .. } | Command::Image { range, .. } =
                &*last
            && *last == command(range.clone())
            && range.end == start
        {
            // it goes on
            *last = command(range.start..end);
        } else {
            self.commands.push(command(start..end));
        }
    }

    fn tessellate_fill(&mut self, paths: &[Path], item: &VItem, look: &Look, view: &View) -> bool {
        let opacity = item.fill.opacity.clamp(0.0, 1.0);
        let shade = Shade::fill(&item.fill.paint, look.gradient, opacity, &mut self.stops);
        let mut fill = |path: &Path| {
            self.run(|geo| {
                FillTessellator::new()
                    .tessellate_path(
                        path,
                        &FillOptions::default()
                            .with_tolerance(0.25 * view.px_size())
                            .with_fill_rule(match item.fill.rule {
                                FillRule::NonZero => lyon::path::FillRule::NonZero,
                                FillRule::EvenOdd => lyon::path::FillRule::EvenOdd,
                            }),
                        &mut BuffersBuilder::new(geo, |v: FillVertex| {
                            let p = v.position();
                            let spot = look.depths.spot(p, (0, 0.0));
                            shade.vertex(p, spot, 0.0, [0.0, -1.0])
                        }),
                    )
                    .is_ok()
            })
        };
        paths.iter().all(&mut fill)
    }

    fn tessellate_stroke(
        &mut self,
        outline: &Outline,
        path: &Path,
        item: &VItem,
        look: &Look,
        view: &View,
    ) -> bool {
        let (w, alpha) = stroke_px(view, item.stroke.width);
        let curves = item.points.len() / 4;
        let paint = &item.stroke.paint;
        let style = StrokeStyle {
            shade: Shade::stroke(paint, look.gradient, alpha, curves, &mut self.stops),
            depths: &look.depths,
            cap: item.stroke.cap,
            join: item.stroke.join,
            hw: w / 2.0,
            reach: (w + 1.0) / 2.0,
            px: view.px_size(),
        };
        self.run(|geo| stroke_aa::tessellate(outline, path, &style, geo))
    }

    /// Runs a tessellation into a scratch buffer and appends it with indices
    /// offset, only if it succeeded.
    fn run(&mut self, f: impl FnOnce(&mut VertexBuffers<Vertex, u32>) -> bool) -> bool {
        let mut geo = VertexBuffers::new();
        if !f(&mut geo) {
            return false;
        }
        let offset = self.vertices.len() as u32;
        self.vertices.extend(geo.vertices);
        self.indices
            .extend(geo.indices.into_iter().map(|i| i + offset));
        true
    }

    /// What is drawn for `frame`, seen through its camera.
    pub fn build(frame: &Frame, view: &View) -> Self {
        let mut list = Self::default();
        list.append_frame(frame, view);
        list
    }

    /// Appends every item of `frame` as its camera sees it, what is farther
    /// first.
    pub fn append_frame(&mut self, frame: &Frame, view: &View) {
        let stage = Stage::of(frame, &mut self.shadows);
        self.append_staged(frame, &stage, view);
    }

    /// Like [`append_frame`](Self::append_frame), for something of a frame with these lights.
    pub(crate) fn append_staged(&mut self, frame: &Frame, stage: &Stage, view: &View) {
        let Some(mut lens) = Lens::new(&frame.camera) else {
            return;
        };
        lens.lit = stage.write(&lens, &mut self.lights);
        self.append_items(
            &frame.items,
            &frame.camera,
            lens,
            view,
            |list, item, lens| match &item.kind {
                Kind::View { camera, .. } => {
                    list.append_inset(item, camera, (frame, stage), lens, view)
                }
                Kind::Offscreen(offscreen) => list.append_effect(item, offscreen, stage, view),
                _ => list.append_item(item, lens, view),
            },
        );
    }

    /// Calls `append` with each of `items`, which are in layers, in the order in which
    /// `camera` sees them, and with its `lens`.
    pub(crate) fn append_items(
        &mut self,
        items: &[VItem],
        camera: &Camera,
        mut lens: Lens,
        view: &View,
        append: impl Fn(&mut Self, &VItem, &Lens),
    ) {
        let Order {
            items: order,
            crossing,
        } = draw_order(items, camera);
        let layers = order.chunk_by(|a, b| items[*a].z_index == items[*b].z_index);
        let mut start = 0;
        for (n, layer) in layers.enumerate() {
            let first_of_rest = start + layer.partition_point(|i| is_opaque(&items[*i]));
            start += layer.len();
            if n > 0 {
                self.commands.push(Command::NewLayer);
            }
            // the opaque meshes of a layer are the first
            let first = self.commands.len();
            let (opaque, rest) = layer.split_at(layer.partition_point(|i| is_opaque(&items[*i])));
            for i in opaque {
                lens.over_mesh = true;
                append(self, &items[*i], &lens);
            }
            let mut depths = Depths {
                opaque: self.commands[first..].to_vec(),
                solids: self.append_solids(items, rest, &lens, &append),
                now: None,
            };
            for (at, i) in (first_of_rest..).zip(rest) {
                if let Some(crossed) = crossing.iter().find(|r| r.contains(&at)) {
                    if crossed.start == at {
                        let crossed = &order[crossed.clone()];
                        self.append_crossing(items, crossed, &mut depths, lens, &append, view);
                    }
                    continue;
                }
                let item = &items[*i];
                let solids = depths.with(*i, item);
                // what is fixed on the screen is in front of all, whatever there is
                if mesh::fades_whole(item) || !order::is_fixed(item) {
                    self.change_depth(&mut depths, solids);
                }
                let drawn = solids.and_then(|s| depths.solids[s].drawn(*i));
                if let Some(drawn) = drawn {
                    self.commands.extend_from_slice(drawn);
                    continue;
                }
                lens.over_mesh = !opaque.is_empty() || depths.now.is_some();
                let is_mesh = matches!(item.kind, Kind::Mesh(_)) && mesh::is_in_scene(item);
                if is_mesh && depths.now.is_none() {
                    self.append_folded(item, &lens, &append, view);
                    continue;
                }
                append(self, item, &lens);
                if matches!(item.kind, Kind::View { .. }) {
                    // it cleared the depth
                    depths.now = None;
                }
            }
        }
    }

    /// Appends the triangles of those of `items` with an index in `layer` that are solids that
    /// [fade](mesh::fades_whole), but no command to draw them. Those that fade together are together.
    fn append_solids(
        &mut self,
        items: &[VItem],
        layer: &[usize],
        lens: &Lens,
        append: &impl Fn(&mut Self, &VItem, &Lens),
    ) -> Vec<Solids> {
        let mut all: Vec<Solids> = Vec::new();
        for i in layer.iter().filter(|i| mesh::fades_whole(&items[**i])) {
            let item = &items[*i];
            let before = std::mem::take(&mut self.commands);
            append(self, item, lens);
            let commands = std::mem::replace(&mut self.commands, before);
            if commands.is_empty() {
                continue;
            }
            let fading = item.fading.filter(|_| mesh::is_in_scene(item));
            let together = |s: &&mut Solids| fading.is_some() && s.fading == fading;
            match all.iter_mut().find(together) {
                Some(solids) => solids.items.push((*i, commands)),
                None => all.push(Solids {
                    fading,
                    items: vec![(*i, commands)],
                }),
            }
        }
        all
    }

    /// Appends `item`, a mesh that is seen through. Its triangles are sorted, which is right for
    /// what has two sides, as a ball or the graph of a function. One that has more of them one
    /// over the other may cross itself, as a Klein bottle does.
    fn append_folded(
        &mut self,
        item: &VItem,
        lens: &Lens,
        append: &impl Fn(&mut Self, &VItem, &Lens),
        view: &View,
    ) {
        let before = std::mem::take(&mut self.commands);
        append(self, item, lens);
        let drawn = std::mem::replace(&mut self.commands, before);
        let layers = self.layers(drawn.iter(), view);
        if layers <= 2 {
            self.commands.extend(drawn);
            return;
        }
        self.crossings.push(Crossing {
            drawn: drawn.into_iter().map(|c| (c, None)).collect(),
            wholes: Vec::new(),
            layers,
        });
        let crossing = Command::Crossing(self.crossings.len() - 1);
        self.commands.push(crossing);
    }

    /// Appends those of `items` that these indices say, which cross each other.
    fn append_crossing(
        &mut self,
        items: &[VItem],
        crossed: &[usize],
        depths: &mut Depths,
        mut lens: Lens,
        append: &impl Fn(&mut Self, &VItem, &Lens),
        view: &View,
    ) {
        self.change_depth(depths, None);
        (lens.over_mesh, lens.crossing) = (true, true);
        let before = std::mem::take(&mut self.commands);
        let mut all = Crossing::default();
        // which of the solids of the layer each whole is
        let mut wholes: Vec<usize> = Vec::new();
        for i in crossed {
            let solids = depths.with(*i, &items[*i]);
            let whole = solids.map(|s| {
                let known = wholes.iter().position(|w| *w == s);
                known.unwrap_or_else(|| {
                    wholes.push(s);
                    wholes.len() - 1
                })
            });
            match solids.and_then(|s| depths.solids[s].drawn(*i)) {
                Some(drawn) => self.commands.extend_from_slice(drawn),
                None => append(self, &items[*i], &lens),
            }
            all.drawn
                .extend(self.commands.drain(..).map(|c| (c, whole)));
        }
        for solids in wholes {
            for (_, drawn) in &depths.solids[solids].items {
                self.append_depth(drawn);
            }
            all.wholes.push(std::mem::take(&mut self.commands));
        }
        self.commands = before;
        match &all.drawn[..] {
            [] => {}
            // the others are not seen
            [(command, None)] => self.commands.push(command.clone()),
            _ => {
                all.layers = self.layers(all.drawn.iter().map(|(c, _)| c), view);
                self.crossings.push(all);
                self.commands
                    .push(Command::Crossing(self.crossings.len() - 1));
            }
        }
    }

    /// Leaves in the depth what is opaque and the solids with this index, if there is one.
    ///
    /// All of these are there before any of them is drawn. So of each pixel only the nearest one
    /// is, once, and with the opacity that all of them have what is behind is seen through it.
    fn change_depth(&mut self, depths: &mut Depths, solids: Option<usize>) {
        if solids == depths.now {
            return;
        }
        if depths.now.is_some() {
            self.commands.push(Command::NewLayer);
            self.append_depth(&depths.opaque);
        }
        if let Some(solids) = solids {
            for (_, drawn) in &depths.solids[solids].items {
                self.append_depth(drawn);
            }
        }
        depths.now = solids;
    }

    /// Appends only the depth of what these commands draw.
    fn append_depth(&mut self, commands: &[Command]) {
        let depth = |command: &Command| match command {
            Command::Mesh { range, thin, .. } => Some(Command::Depth {
                range: range.clone(),
                thin: *thin,
            }),
            _ => None,
        };
        self.commands.extend(commands.iter().filter_map(depth));
    }

    /// Whether the GPU gets the same for both: every number bit by bit, and the same images,
    /// not equal ones.
    pub fn is_same(&self, other: &Self) -> bool {
        // every field, so that none is forgotten
        let Self {
            vertices,
            mesh_vertices,
            image_vertices,
            indices,
            dots,
            images,
            stops,
            commands,
            writes_depth,
            lights,
            shadows,
            effects,
            crossings,
        } = self;
        let bits = |row: &[f32; 4]| row.map(f32::to_bits);
        *writes_depth == other.writes_depth
            && same(lights, &other.lights, |a, b| bits(a) == bits(b))
            && shadows.is_same(&other.shadows)
            && *commands == other.commands
            && *crossings == other.crossings
            && same(images, &other.images, Arc::ptr_eq)
            && same(vertices, &other.vertices, |a, b| a.words() == b.words())
            && same(mesh_vertices, &other.mesh_vertices, |a, b| {
                a.words() == b.words()
            })
            && same(image_vertices, &other.image_vertices, |a, b| {
                a.words() == b.words()
            })
            && same(dots, &other.dots, |a, b| a.words() == b.words())
            && same(stops, &other.stops, |a, b| a.words() == b.words())
            && *indices == other.indices
            && same(effects, &other.effects, Effect::is_same)
    }

    /// Appends the [vertices](Vertex::words) to `out`, little-endian.
    pub fn write_vertex_bytes(&self, out: &mut Vec<u8>) {
        write_words(out, self.vertices.iter().map(Vertex::words));
    }

    /// Appends the [vertices of the meshes](MeshVertex::words) to `out`, little-endian.
    pub fn write_mesh_bytes(&self, out: &mut Vec<u8>) {
        write_words(out, self.mesh_vertices.iter().map(MeshVertex::words));
    }

    /// Appends the [corners of the images](ImageVertex::words) to `out`, little-endian.
    pub fn write_image_bytes(&self, out: &mut Vec<u8>) {
        write_words(out, self.image_vertices.iter().map(ImageVertex::words));
    }

    /// Appends the [dots](DotInstance::words) to `out`, little-endian.
    pub fn write_dot_bytes(&self, out: &mut Vec<u8>) {
        write_words(out, self.dots.iter().map(DotInstance::words));
    }

    /// Appends the indices to `out` as little-endian `u32`s.
    pub fn write_index_bytes(&self, out: &mut Vec<u8>) {
        write_words(out, self.indices.iter().map(|i| [*i]));
    }

    /// Appends the lights to `out`, little-endian.
    pub fn write_light_bytes(&self, out: &mut Vec<u8>) {
        write_words(out, self.lights.iter().map(|row| row.map(f32::to_bits)));
    }

    /// Appends the [stops](GradientStop::words) to `out`, little-endian.
    pub fn write_stop_bytes(&self, out: &mut Vec<u8>) {
        write_words(out, self.stops.iter().map(GradientStop::words));
    }
}

fn same<T>(a: &[T], b: &[T], is_same: impl Fn(&T, &T) -> bool) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| is_same(a, b))
}

fn write_words<const N: usize>(out: &mut Vec<u8>, all: impl ExactSizeIterator<Item = [u32; N]>) {
    out.reserve(all.len() * N * 4);
    for word in all.flatten() {
        out.extend_from_slice(&word.to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fernim_core::prelude::*;
    use std::sync::Arc;

    /// A change in any number that the GPU gets makes another drawing, also one that `==`
    /// does not see, as that of the sign of a zero.
    #[test]
    fn any_change_is_another_drawing() {
        let pixels = || Arc::new(Pixels::from_rgba(1, 1, vec![9; 4]).unwrap());
        let one = pixels();
        let list = DrawList {
            vertices: vec![Vertex {
                pos: [0.0; 4],
                color: [0.0; 4],
                aa: [0.0; 2],
                t: 0.0,
                stops: [0; 2],
            }],
            mesh_vertices: vec![MeshVertex {
                clip: [0.0; 4],
                color: [0.0; 4],
                normal: [0.0; 3],
                t: 0.0,
                stops: [0; 2],
                at: [0.0; 3],
                shine: 0.0,
                lit: 0,
                place: [0.0; 2],
            }],
            image_vertices: vec![ImageVertex {
                clip: [0.0; 4],
                place: [0.0; 3],
                opacity: 0.0,
            }],
            indices: vec![0],
            dots: vec![DotInstance {
                clip: [0.0; 4],
                color: [0.0; 4],
                reach: [0.0; 2],
                size: [0.0; 2],
                t: 0.0,
                stops: [0; 2],
                glow: 0.0,
            }],
            images: vec![one.clone()],
            stops: vec![GradientStop {
                color: [0.0; 4],
                at: 0.0,
            }],
            commands: vec![Command::Flat(0..3)],
            writes_depth: false,
            lights: vec![[0.0; 4]],
            shadows: Shadows {
                vertices: vec![[0.0; 4]],
                indices: vec![0],
                layers: vec![[[0.0; 4]; 4]],
            },
            effects: vec![crate::effect::tests::plain()],
            crossings: Vec::new(),
        };
        let other = |change: &dyn Fn(&mut DrawList)| {
            let mut other = list.clone();
            change(&mut other);
            other
        };
        assert!(list.is_same(&other(&|_| {})));
        let changes: [&dyn Fn(&mut DrawList); 48] = [
            &|l| l.vertices[0].pos[3] = -0.0,
            &|l| l.vertices[0].color[3] = -0.0,
            &|l| l.vertices[0].aa[1] = -0.0,
            &|l| l.vertices[0].t = -0.0,
            &|l| l.vertices[0].stops[1] = 1,
            &|l| l.vertices.push(l.vertices[0]),
            &|l| l.mesh_vertices[0].clip[3] = -0.0,
            &|l| l.mesh_vertices[0].color[3] = -0.0,
            &|l| l.mesh_vertices[0].normal[2] = -0.0,
            &|l| l.mesh_vertices[0].t = -0.0,
            &|l| l.mesh_vertices[0].stops[1] = 1,
            &|l| l.mesh_vertices[0].at[2] = -0.0,
            &|l| l.mesh_vertices[0].shine = -0.0,
            &|l| l.mesh_vertices[0].lit = 1,
            &|l| l.mesh_vertices[0].place[1] = -0.0,
            &|l| l.image_vertices[0].clip[3] = -0.0,
            &|l| l.image_vertices[0].place[2] = -0.0,
            &|l| l.image_vertices[0].opacity = -0.0,
            &|l| l.indices[0] = 1,
            &|l| l.dots[0].clip[3] = -0.0,
            &|l| l.dots[0].color[3] = -0.0,
            &|l| l.dots[0].reach[1] = -0.0,
            &|l| l.dots[0].size[1] = -0.0,
            &|l| l.dots[0].t = -0.0,
            &|l| l.dots[0].stops[1] = 1,
            &|l| l.dots[0].glow = -0.0,
            &|l| l.images[0] = pixels(),
            &|l| l.stops[0].color[3] = -0.0,
            &|l| l.stops[0].at = -0.0,
            &|l| l.commands[0] = Command::Flat(0..6),
            &|l| l.commands.push(Command::NewLayer),
            &|l| l.commands.push(Command::Clip(None)),
            &|l| l.writes_depth = true,
            &|l| l.lights[0][3] = -0.0,
            &|l| l.shadows.vertices[0][3] = -0.0,
            &|l| l.shadows.indices[0] = 1,
            &|l| l.shadows.layers[0][3][3] = -0.0,
            &|l| l.images.clear(),
            &|l| l.effects[0].time = -0.0,
            &|l| l.effects[0].amount = 0.5,
            &|l| l.effects[0].params[0] = 1,
            &|l| l.effects[0].source = crate::effect::tests::another(),
            &|l| l.effects[0].background = Color(0.0, 0.0, 0.0, 0.5),
            &|l| l.effects[0].list.indices.push(0),
            &|l| l.effects[0].mask = Some(DrawList::default()),
            &|l| l.effects.clear(),
            &|l| l.commands.push(Command::Effect(0)),
            &|l| l.crossings.push(Crossing::default()),
        ];
        for (i, change) in changes.into_iter().enumerate() {
            let other = other(change);
            assert!(!list.is_same(&other) && !other.is_same(&list), "{i}");
        }
        // it is not equal to itself, but it is drawn the same
        let nan = other(&|l| l.vertices[0].pos[0] = f32::NAN);
        assert!(nan.is_same(&nan.clone()) && !nan.is_same(&list));
    }

    #[test]
    fn layers_are_drawn_apart() {
        let mut sc = Scene::new(SceneConfig::default());
        let square = |z_index, shift| {
            let mut v = Square::new(1.0).fill(BLUE, 1.0).stroke(BLUE, 0.0).build();
            v.z_index = z_index;
            v.root_mut().shift(shift);
            v
        };
        sc.add(square(1, ORIGIN));
        sc.add(square(0, OUT));
        sc.add(square(0, LEFT));
        // out of the view, alone in its layer
        sc.add(square(2, RIGHT * 50.0));
        let frame = sc.finish().frame_at(0.0).unwrap();
        let view = View {
            width: 1920,
            height: 1080,
        };
        let list = DrawList::build(&frame, &view);
        let (flat, new) = (Command::Flat, Command::NewLayer);
        assert_eq!(list.commands, [flat(0..12), new.clone(), flat(12..18), new]);
        // the farthest first
        let left = |from: usize| list.vertices[from].pos[0].min(list.vertices[from + 2].pos[0]);
        assert_eq!([left(0), left(4), left(8)], [-1.5, -0.5, -0.5]);
        let mut again = list.clone();
        again.clear();
        assert_eq!(again, DrawList::default());
    }

    #[test]
    fn a_label_has_the_depth_of_its_place() {
        let at = Vec3::new(1.0, 0.5, -0.7);
        let depths = |place: fn(VItem) -> VItem| {
            let mut sc = Scene::new(SceneConfig::default());
            let mut v = Circle::new(1.0).fill(BLUE, 1.0).build();
            v.root_mut()
                .rotate_axis(1.0, UR.normalize(), ORIGIN)
                .shift(at);
            sc.add(place(v));
            let cam = sc.camera();
            sc.set(cam, |c| (c.theta, c.phi, c.fov) = (0.5, 1.0, 0.7));
            let frame = sc.finish().frame_at(0.0).unwrap();
            let view = View {
                width: 1920,
                height: 1080,
            };
            let list = DrawList::build(&frame, &view);
            let depths = list.vertices.iter().map(|v| v.pos[2]);
            let ends = depths.fold([1.0_f32, 0.0], |[lo, hi], z| [lo.min(z), hi.max(z)]);
            (ends, frame.camera.project(at).unwrap().z)
        };
        let ([lo, hi], center) = depths(|v| v);
        assert!(lo < center && center < hi);
        let ([lo, hi], center) = depths(|v| v.facing());
        assert_eq!((lo, hi), (center, center));
        let ([lo, hi], _) = depths(|v| v.fixed());
        assert_eq!((lo, hi), (1.0, 1.0));
    }
}
