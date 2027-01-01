#![forbid(unsafe_code)]
#![warn(missing_docs)]
//! `fernim-core`: the GPU-free core of fernim, a math animation engine.

pub mod anim;
pub mod coords;
#[cfg(feature = "files")]
pub mod file;
pub mod item;
pub mod math;
pub mod scene;
mod short;
pub mod sound;
pub mod timeline;

/// What a scene is written with. What it leaves out is for items, animations and renderers of
/// your own: it is in the module where it belongs, such as [`anim::Eval`] or [`item::Kind`].
pub mod prelude {
    pub use crate::anim::{
        Add, AnimBuilder, Animation, ApplyWave, Blink, Broadcast, ChangeSpeed, Circumscribe,
        Create, Cycle, DrawBorderThenFill, FadeIn, FadeOut, FadeTransform, Flash, FocusOn,
        GroupExt, GrowFromCenter, GrowFromEdge, GrowFromPoint, Homotopy, Indicate, LaggedStart,
        LaggedStartMap, MoveAlongPath, PhaseFlow, ReplacementTransform, Restore, ShowPassingFlash,
        Succession, Swap, Trace, Transform, TransformFromCopy, TransformMatchingShapes, Uncreate,
        Wait, Wiggle, Write,
    };
    pub use crate::coords::{
        Axes, Axes3D, ComplexPlane, CoordMap, CoordPoint, CoordSystem, Curve, Graph, NumberLine,
        NumberPlane, PolarPlane, RiemannSide, StreamLines, SurfacePlot, VectorField,
    };
    #[cfg(feature = "images")]
    pub use crate::item::Image;
    pub use crate::item::{
        ABP, AmbientLight, Angle, Annulus, AnnulusSector, Arc, ArcBetweenPoints, Arrow, Arrow3D,
        ArrowTip, Brace, BraceItem, Cap, Circ, Circle, ComplexTracker, Cone, Cube, CurvedArrow,
        CurvedDoubleArrow, Cylinder, DashedLine, Difference, DirectionalLight, Dodecahedron, Dot,
        Dot3D, Dots, DoubleArrow, EditExt, Ellipse, Exclusion, FernimBanner, FernimLogo, Fill,
        FillRule, FunctionGraph, GlowDot, Group, Icosahedron, ImageItem, ImplicitFunction,
        Interpolate, Intersection, IntoItem, Item, ItemExt, Join, Layout, Line, Line3D, Network,
        Octahedron, Paint, Param, ParametricFunction, Picture, Pixels, Placement, PointLight,
        Polygon, Polyhedron, Polyline, Rect, Rectangle, RegularPolygon, RightAngle,
        RoundedRectangle, Sector, Shader, Sphere, SpotLight, Square, Star, Stroke, Surface,
        SurroundingRectangle, Tetrahedron, Torus, Tri, Triangle, Union, VItem, ValueTracker,
        Vector, Visual,
    };
    pub use crate::math::color::{Color, color_gradient};
    pub use crate::math::complex::Complex;
    pub use crate::math::consts::*;
    pub use crate::math::expr::Expr;
    pub use crate::math::random::Random;
    pub use crate::math::rate::{
        Rate, double_smooth, ease_in_back, ease_in_bounce, ease_in_circ, ease_in_cubic,
        ease_in_elastic, ease_in_expo, ease_in_out_back, ease_in_out_bounce, ease_in_out_circ,
        ease_in_out_cubic, ease_in_out_elastic, ease_in_out_expo, ease_in_out_quad,
        ease_in_out_quart, ease_in_out_quint, ease_in_out_sine, ease_in_quad, ease_in_quart,
        ease_in_quint, ease_in_sine, ease_out_back, ease_out_bounce, ease_out_circ, ease_out_cubic,
        ease_out_elastic, ease_out_expo, ease_out_quad, ease_out_quart, ease_out_quint,
        ease_out_sine, exponential_decay, linear, lingering, not_quite_there, overshoot,
        running_start, rush_from, rush_into, slow_into, smooth, smoothstep, squish, there_and_back,
        there_and_back_with_pause, wiggle,
    };
    pub use crate::scene::{
        Addable, Camera, FrameEffect, FrameRect, IntoTarget, Light, Mask, OnScene, Redraw, Scene,
        SceneConfig, Target, UpdateCx,
    };
    pub use crate::timeline::{Handle, Slide, SlideEnd};
    pub use crate::vgroup;
    pub use glam::{Mat3, Vec2, Vec3};
}
