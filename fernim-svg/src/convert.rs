use crate::SvgError;
#[cfg(feature = "files")]
use crate::saved::{Change, SvgData};
use fernim_core::item::{FillRule, IntoPaint, Item, Paint, RenderList, VItem, Visual};
use fernim_core::math::color::Color;
use fernim_core::math::consts::TRANSPARENT;
use fernim_core::scene::{FRAME_HEIGHT, FrameRect};
use glam::{DMat2, DVec2, Vec3};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use usvg::tiny_skia_path::PathSegment;

/// Height in world units of an item built without `.height` / `.width`.
const DEFAULT_HEIGHT: f32 = 2.0;
/// Output height in pixels that stroke widths are expressed against.
const STROKE_REF_PX: f32 = 1080.0;
/// Deepest element nesting accepted. usvg recurses once per level: with its own
/// limit of 1024, a debug build overflows the 2 MB stack of a spawned thread.
const MAX_DEPTH: u32 = 256;

/// An SVG document converted into a [`VItem`] tree.
///
/// See the [crate docs](crate) for what is supported and what is ignored.
///
/// The item is sized and centered by the bounding box of its *content*, not by
/// the document's `viewBox`, so an export with a
/// large page and a small drawing still comes out 2 units tall and centered.
/// The cost is that several SVGs cut from one document do not keep their
/// relative placement.
///
/// ```
/// use fernim_core::prelude::*;
/// use fernim_svg::SvgItem;
///
/// let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10">
///     <path id="t" d="M1 9 L9 9 L5 1 Z" fill="#336699"/>
/// </svg>"##;
/// let item = SvgItem::from_str(svg)?;
/// let triangle = item.part("t").unwrap();
/// assert_eq!(triangle.points.len(), 12);
/// # Ok::<(), fernim_svg::SvgError>(())
/// ```
#[derive(Clone, Debug)]
pub struct SvgItem {
    root: VItem,
    ids: HashMap<String, Vec<usize>>,
    /// Where it comes from and what was done to it with the methods below, for a file.
    #[cfg(feature = "files")]
    pub(crate) data: Arc<SvgData>,
}

impl SvgItem {
    /// Parses and converts an SVG document.
    ///
    /// Returns [`SvgError::Parse`] if the XML is malformed or usvg rejects the
    /// document (for example, it has no valid size, or its elements are nested
    /// more than 256 levels deep).
    // inherent, so that it can be called without importing `FromStr`
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(svg: &str) -> Result<Self, SvgError> {
        let opts = usvg::Options {
            fontdb: system_fontdb(),
            max_depth: MAX_DEPTH,
            // Images are not drawn, so never open the files they name.
            image_href_resolver: usvg::ImageHrefResolver {
                resolve_data: Box::new(|_, _, _| None),
                resolve_string: Box::new(|_, _| None),
            },
            ..usvg::Options::default()
        };
        let tree = usvg::Tree::from_str(svg, &opts).map_err(|e| SvgError::Parse(e.to_string()))?;
        #[allow(unused_mut)]
        let mut item = convert_tree(&tree);
        #[cfg(feature = "files")]
        {
            item.data = Arc::new(SvgData::of_text(svg));
        }
        Ok(item)
    }

    /// Reads, parses and converts the SVG file at `path`.
    ///
    /// Returns [`SvgError::Io`] with the path if it cannot be read.
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self, SvgError> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path).map_err(|source| SvgError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        #[allow(unused_mut)]
        let mut item = Self::from_str(&text)?;
        #[cfg(feature = "files")]
        {
            item.data = Arc::new(SvgData::of_file(path));
        }
        Ok(item)
    }

    /// Resizes the item so the content is `height` world units tall,
    /// keeping the aspect ratio. Its center stays where it is, and stroke widths scale with it.
    pub fn height(mut self, height: f32) -> Self {
        let current = self.extent().y;
        if current > f32::EPSILON {
            self.rescale(height / current);
        }
        #[cfg(feature = "files")]
        Arc::make_mut(&mut self.data).then(Change::Height(height));
        self
    }

    /// Resizes the item so the content is `width` world units wide, keeping
    /// the aspect ratio. Overrides a previous [`height`](Self::height).
    pub fn width(mut self, width: f32) -> Self {
        let current = self.extent().x;
        if current > f32::EPSILON {
            self.rescale(width / current);
        }
        #[cfg(feature = "files")]
        Arc::make_mut(&mut self.data).then(Change::Width(width));
        self
    }

    /// Puts an outline of this paint and width behind all the shapes, to see
    /// them over a drawing: see
    /// [`VItem::backdrop`](VItem#structfield.backdrop). Call it after
    /// [`height`](Self::height) or [`width`](Self::width), which resize it with
    /// the strokes.
    #[track_caller]
    pub fn backdrop(mut self, paint: impl IntoPaint, width: f32) -> Self {
        let paint = paint.into_paint();
        #[cfg(feature = "files")]
        Arc::make_mut(&mut self.data).then(Change::Backdrop(paint.clone(), width));
        self.root.backdrop(paint, width);
        self
    }

    /// Maps each element `id` of the SVG to the index path of its node in the
    /// tree: `[0, 2]` is the third child of the first child of the root.
    ///
    /// Elements that produced no node (empty shapes, images) have no entry.
    /// If an id appears twice, the first one wins.
    pub fn ids(&self) -> &HashMap<String, Vec<usize>> {
        &self.ids
    }

    /// The node of the element with this `id`, if it exists.
    pub fn part(&self, id: &str) -> Option<&VItem> {
        let mut node = &self.root;
        for &i in self.ids.get(id)? {
            node = node.own_children().get(i)?;
        }
        Some(node)
    }

    /// Size of the bounding box as the tree is now; zero if there is nothing.
    fn extent(&self) -> Vec3 {
        let bounds = self.root.bounding_box();
        bounds.map_or(Vec3::ZERO, |(min, max)| max - min)
    }

    fn rescale(&mut self, factor: f32) {
        self.root.scale(factor);
        scale_strokes(&mut self.root, factor);
    }
}

fn scale_strokes(v: &mut VItem, factor: f32) {
    v.stroke.width *= factor;
    if let Some(b) = &mut v.backdrop {
        b.width *= factor;
    }
    for c in &mut v.children {
        scale_strokes(c, factor);
    }
}

impl std::str::FromStr for SvgItem {
    type Err = SvgError;

    fn from_str(svg: &str) -> Result<Self, SvgError> {
        SvgItem::from_str(svg)
    }
}

impl Item for SvgItem {
    fn place_in(&mut self, frame: FrameRect) {
        self.place_root_in(frame);
    }

    fn render(&self, out: &mut RenderList) {
        out.push(&self.root);
    }

    #[cfg(feature = "files")]
    fn saved(&self) -> Result<fernim_core::file::Description, fernim_core::file::NotSaved> {
        self.describe()
    }

    #[cfg(feature = "files")]
    fn drawn(&self) -> Option<&VItem> {
        Some(self.root())
    }

    #[cfg(feature = "files")]
    fn pieces(
        &self,
        how: &str,
        what: &fernim_core::file::Value,
    ) -> Result<Vec<Vec<usize>>, String> {
        crate::select::pieces(self, how, what)
    }
}

impl Visual for SvgItem {
    #[cfg(feature = "files")]
    fn describe(&self) -> Result<fernim_core::file::Description, fernim_core::file::NotSaved> {
        crate::saved::describe(&self.data, &self.root)
    }

    fn root(&self) -> &VItem {
        &self.root
    }
    fn root_mut(&mut self) -> &mut VItem {
        &mut self.root
    }
}

impl From<SvgItem> for VItem {
    fn from(item: SvgItem) -> VItem {
        #[allow(unused_mut)]
        let mut root = item.root;
        #[cfg(feature = "files")]
        fernim_core::file::remember_before(&mut root, Arc::unwrap_or_clone(item.data));
        root
    }
}

/// System fonts, scanned once per process on the first parse.
fn system_fontdb() -> Arc<usvg::fontdb::Database> {
    static DB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_system_fonts();
        Arc::new(db)
    })
    .clone()
}

/// Index paths of the elements that have an `id`.
type Ids = HashMap<String, Vec<usize>>;

fn convert_tree(tree: &usvg::Tree) -> SvgItem {
    // Convert in document units (y flipped, no recentring); the final size and
    // center come from the content bounding box afterwards.
    let mut ids = Ids::new();
    let mut root = VItem::empty();
    root.stroke.width = 0.0;
    convert_children(tree.root(), 1.0, &mut Vec::new(), &mut ids, &mut root);

    if let Some((min, max)) = root.bounding_box() {
        let extent = max - min;
        let scale = if extent.y > f32::EPSILON {
            DEFAULT_HEIGHT / extent.y
        } else {
            1.0
        };
        let center = (min + max) * 0.5;
        place(&mut root, center, scale);
    }
    SvgItem {
        root,
        ids,
        #[cfg(feature = "files")]
        data: Arc::default(),
    }
}

/// Moves `center` to the origin, scales by `scale` and converts stroke widths
/// from world units to pixels at 1080 output height.
fn place(v: &mut VItem, center: Vec3, scale: f32) {
    v.map_points(&|p| (p - center) * scale);
    scale_strokes(v, scale * (STROKE_REF_PX / FRAME_HEIGHT));
}

/// Converts the children of `group` into children of `out`, registering ids
/// under `trail` (the index path of `out`).
fn convert_children(
    group: &usvg::Group,
    opacity: f32,
    trail: &mut Vec<usize>,
    ids: &mut Ids,
    out: &mut VItem,
) {
    for node in group.children() {
        let converted = match node {
            usvg::Node::Group(g) => Some(group_item(g, opacity, trail, ids, out.children.len())),
            usvg::Node::Text(t) => Some(group_item(
                t.flattened(),
                opacity,
                trail,
                ids,
                out.children.len(),
            )),
            usvg::Node::Path(p) => path_item(p, opacity),
            // Raster images are not supported.
            usvg::Node::Image(_) => None,
        };
        let Some(item) = converted else { continue };
        let id = node.id();
        if !id.is_empty() {
            let mut path = trail.clone();
            path.push(out.children.len());
            ids.entry(id.to_string()).or_insert(path);
        }
        out.children.push(item);
    }
}

fn group_item(
    group: &usvg::Group,
    parent_opacity: f32,
    trail: &mut Vec<usize>,
    ids: &mut Ids,
    index: usize,
) -> VItem {
    let mut item = VItem::empty();
    item.stroke.width = 0.0;
    trail.push(index);
    let opacity = parent_opacity * group.opacity().get();
    convert_children(group, opacity, trail, ids, &mut item);
    trail.pop();
    item
}

fn path_item(path: &usvg::Path, opacity: f32) -> Option<VItem> {
    let t = path.abs_transform();
    // Apply the absolute transform and flip y (document y points down).
    let map = |p: usvg::tiny_skia_path::Point| {
        Vec3::new(
            t.sx * p.x + t.kx * p.y + t.tx,
            -(t.ky * p.x + t.sy * p.y + t.ty),
            0.0,
        )
    };

    let mut v = VItem::empty();
    let mut start = Vec3::ZERO;
    let mut open = false;
    for seg in path.data().segments() {
        match seg {
            PathSegment::MoveTo(p) => {
                if open {
                    v.finish_path();
                }
                start = map(p);
                v.start_new_path(start);
                open = true;
            }
            PathSegment::LineTo(p) => {
                v.add_line_to(map(p));
            }
            PathSegment::QuadTo(c, e) => {
                let a = v.points.last().copied().unwrap_or(start);
                let (c, e) = (map(c), map(e));
                v.add_cubic_bezier_curve_to(
                    a + (c - a) * (2.0 / 3.0),
                    e + (c - e) * (2.0 / 3.0),
                    e,
                );
            }
            PathSegment::CubicTo(c1, c2, e) => {
                v.add_cubic_bezier_curve_to(map(c1), map(c2), map(e));
            }
            PathSegment::Close => {
                v.close_path(start);
                open = false;
            }
        }
    }
    if open {
        v.finish_path();
    }
    if v.points.is_empty() {
        return None;
    }

    v.fill.paint = TRANSPARENT.into();
    v.fill.opacity = 0.0;
    if let Some(fill) = path.fill() {
        if let Some(paint) = convert_paint(fill.paint(), t) {
            v.fill.paint = paint;
            v.fill.opacity = fill.opacity().get() * opacity;
        }
        v.fill.rule = match fill.rule() {
            usvg::FillRule::NonZero => FillRule::NonZero,
            usvg::FillRule::EvenOdd => FillRule::EvenOdd,
        };
    }

    v.stroke.width = 0.0;
    if let Some(stroke) = path.stroke()
        && let Some(mut paint) = convert_paint(stroke.paint(), t)
    {
        // Linear scale of the transform; `place` converts to pixels later.
        let linear = (t.sx * t.sy - t.kx * t.ky).abs().sqrt();
        paint.scale_alpha(stroke.opacity().get() * opacity);
        v.stroke.paint = paint;
        v.stroke.width = stroke.width().get() * linear;
    }
    Some(v)
}

/// The paint of a path with the absolute transform `t`. Radial gradients use
/// their first stop and patterns paint nothing.
fn convert_paint(paint: &usvg::Paint, t: usvg::Transform) -> Option<Paint> {
    match paint {
        usvg::Paint::Color(c) => Some(color(*c, 1.0).into()),
        usvg::Paint::LinearGradient(g) => Some(linear(g, t)),
        usvg::Paint::RadialGradient(g) => {
            let s = g.stops().first()?;
            Some(color(s.color(), s.opacity().get()).into())
        }
        usvg::Paint::Pattern(_) => None,
    }
}

fn color(c: usvg::Color, alpha: f32) -> Color {
    Color(
        f32::from(c.red) / 255.0,
        f32::from(c.green) / 255.0,
        f32::from(c.blue) / 255.0,
        alpha,
    )
}

/// A linear gradient of a path with the absolute transform `t`.
///
/// usvg has already put the box of the shape in the transform of the gradient.
/// A transform that skews does not keep the stripes at right angles to the line
/// between the ends, so the second end is moved to where they are.
fn linear(g: &usvg::LinearGradient, t: usvg::Transform) -> Paint {
    let stops = g.stops().iter();
    let mut stops = stops.map(|s| (s.offset().get(), color(s.color(), s.opacity().get())));

    let matrix = |t: usvg::Transform| {
        let [sx, ky, kx, sy] = [t.sx, t.ky, t.kx, t.sy].map(f64::from);
        let offset = DVec2::new(t.tx.into(), t.ty.into());
        (DMat2::from_cols_array(&[sx, ky, kx, sy]), offset)
    };
    let ((outer, outer_offset), (inner, inner_offset)) = (matrix(t), matrix(g.transform()));
    let flip = DMat2::from_diagonal(DVec2::new(1.0, -1.0));
    let whole = flip * outer * inner;
    let start = DVec2::new(g.x1().into(), g.y1().into());
    let along = DVec2::new(g.x2().into(), g.y2().into()) - start;
    let from = whole * start + flip * (outer * inner_offset + outer_offset);
    // how fast the position in the gradient grows in each direction
    let slope = whole.inverse().transpose() * along / along.length_squared();
    let to = from + slope / slope.length_squared();

    if from.is_finite() && to.is_finite() {
        let point = |p: DVec2| p.as_vec2().extend(0.0);
        return Paint::linear(point(from), point(to), stops);
    }
    // the ends are the same point, or the transform leaves no area
    let last = stops.next_back().map_or(TRANSPARENT, |s| s.1);
    last.into()
}

/// The drawing of the SVG file at `path`: [`SvgItem::from_file`], for a file that has to be there.
///
/// ```no_run
/// use fernim_core::prelude::*;
/// use fernim_svg::Svg;
///
/// let mut sc = Scene::new(SceneConfig::default());
/// sc.play(DrawBorderThenFill(Svg("logo.svg").height(4.0)));
/// ```
///
/// # Panics
///
/// If it cannot be read, with the path and the line that asks for it. To do something else then,
/// use [`SvgItem::from_file`].
#[allow(non_snake_case)]
#[track_caller]
#[must_use = "it does nothing until it is played or added to a scene"]
pub fn Svg(path: impl AsRef<Path>) -> SvgItem {
    let path = path.as_ref();
    match SvgItem::from_file(path) {
        Ok(svg) => svg,
        Err(e) => panic!("fernim: no drawing from {}: {e}", path.display()),
    }
}
