//! [`struct@Circuit`].

use crate::solve::{Equations, History, Method, Solved, run, steps};
use crate::symbols;
use fernim_core::item::{Circle, IntoPaint, Kept, Paint, VItem};
use fernim_core::math::color::Color;
use fernim_core::math::consts::{WHITE, YELLOW};
use fernim_core::scene::Target;
use fernim_core::timeline::Handle;
use fernim_macros::Visual;
use glam::{Vec2, Vec3};

/// The children of the root.
pub(crate) const PARTS: usize = 0;
pub(crate) const CHARGES: usize = 1;
/// Only there after [`Circuit::joints`].
const JOINTS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kind {
    Wire,
    /// In volts.
    Battery(f64),
    /// In ohms.
    Resistor(f64),
    Lamp(f64),
    /// In farads.
    Capacitor(f64),
    /// In henries.
    Inductor(f64),
    /// Whether it is closed.
    Switch(bool),
    Alternating {
        volts: f64,
        hertz: f64,
    },
    Diode,
    Led(Color),
    /// From its collector to its emitter.
    Transistor {
        gain: f64,
        is_pnp: bool,
    },
}

impl Kind {
    /// Whether it shines when there is a current.
    pub(crate) fn shines(self) -> bool {
        matches!(self, Self::Lamp(_) | Self::Led(_))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Part {
    pub kind: Kind,
    pub from: [f32; 2],
    pub to: [f32; 2],
    /// Only a transistor has it.
    pub base: Option<[f32; 2]>,
}

/// An electric circuit, with its parts between points of the plane.
///
/// ```
/// use fernim_circuits::Circuit;
///
/// // two resistors side by side
/// let circuit = Circuit()
///     .battery((0.0, 0.0), (0.0, 2.0), 12.0)
///     .wire((0.0, 2.0), (4.0, 2.0))
///     .resistor((2.0, 2.0), (2.0, 0.0), 100.0)
///     .resistor((4.0, 2.0), (4.0, 0.0), 50.0)
///     .wire((4.0, 0.0), (0.0, 0.0));
/// // nothing goes to the first one: a wire is joined to others only at its ends
/// assert_eq!(circuit.solve().current(2).round(), 0.0);
/// assert!((circuit.solve().current(3) - 0.24).abs() < 1e-6);
/// ```
///
/// Two parts are joined if they end at the same point. They are numbered from 0 on, in the order in
/// which they are added. The first point of a battery is its negative end, and the current of a part is
/// positive when it goes from its first point to the second one.
///
/// It keeps what its capacitors and inductors have, and [`Flow`](struct@crate::Flow) goes on from
/// there.
#[derive(Clone, Debug, Visual)]
#[visual(crate = fernim_core)]
#[must_use = "it does nothing until it is played or added to a scene"]
pub struct Circuit {
    pub(crate) parts: Vec<Part>,
    /// What each part has now, which only counts for capacitors and inductors.
    pub(crate) state: Solved,
    /// How many charges have gone through each part, and into its base.
    pub(crate) passed: Vec<[f64; 2]>,
    pub(crate) charge: Paint,
    color: Color,
    width: f32,
    /// Its marks are the origin, and one unit of it to the right and up.
    pub(crate) root: VItem,
}

impl Default for Circuit {
    fn default() -> Self {
        Self::new()
    }
}

/// What is drawn of one without parts.
pub(crate) fn blank() -> VItem {
    let mut root = VItem::group(vec![VItem::group(Vec::new()); 2]);
    root.marks = vec![Vec3::ZERO, Vec3::X, Vec3::Y];
    root
}

impl Circuit {
    /// One without parts.
    pub fn new() -> Self {
        Self {
            parts: Vec::new(),
            state: Solved {
                currents: Vec::new(),
                voltages: Vec::new(),
                bases: Vec::new(),
                time: 0.0,
            },
            passed: Vec::new(),
            charge: YELLOW.into_paint(),
            color: WHITE,
            width: 4.0,
            root: Kept::redrawn(&VItem::empty(), blank()),
        }
    }

    #[track_caller]
    fn part(self, kind: Kind, from: (f32, f32), to: (f32, f32)) -> Self {
        self.with_base(kind, from, to, None)
    }

    #[track_caller]
    fn with_base(
        mut self,
        kind: Kind,
        from: (f32, f32),
        to: (f32, f32),
        base: Option<(f32, f32)>,
    ) -> Self {
        let long = (to.0 - from.0).hypot(to.1 - from.1);
        assert!(
            long.is_finite() && long > 1e-3,
            "fernim: a part of a circuit goes from a point to another one, not from {from:?} to {to:?}"
        );
        let (amount, unit) = match kind {
            Kind::Battery(x) => (x.abs() + 1.0, "volts"),
            Kind::Resistor(x) | Kind::Lamp(x) => (x, "ohms"),
            Kind::Capacitor(x) => (x, "farads"),
            Kind::Inductor(x) => (x, "henries"),
            Kind::Alternating { volts, hertz } => {
                assert!(
                    hertz.is_finite() && hertz > 0.0,
                    "fernim: a source cannot alternate {hertz} times in a second"
                );
                (volts.abs() + 1.0, "volts")
            }
            Kind::Transistor { gain, .. } => (gain, "of gain"),
            Kind::Wire | Kind::Switch(_) | Kind::Diode | Kind::Led(_) => (1.0, ""),
        };
        assert!(
            amount.is_finite() && amount > 0.0,
            "fernim: a part of a circuit cannot have {amount} {unit}"
        );
        self.parts.push(Part {
            kind,
            from: from.into(),
            to: to.into(),
            base: base.map(Into::into),
        });
        self.state.currents.push(0.0);
        self.state.voltages.push(0.0);
        self.state.bases.push([0.0; 2]);
        self.passed.push([0.0; 2]);
        self.redraw()
    }

    /// Joins two points.
    ///
    /// # Panics
    ///
    /// If they are the same.
    #[track_caller]
    pub fn wire(self, from: (f32, f32), to: (f32, f32)) -> Self {
        self.part(Kind::Wire, from, to)
    }

    /// Joins some points, one after another, with a wire for each two of them.
    ///
    /// # Panics
    ///
    /// If one is the same as the next one.
    #[track_caller]
    pub fn wires(self, points: impl IntoIterator<Item = (f32, f32)>) -> Self {
        let points: Vec<_> = points.into_iter().collect();
        let mut all = self;
        for pair in points.windows(2) {
            all = all.wire(pair[0], pair[1]);
        }
        all
    }

    /// A battery of these volts, from its negative end to the positive one.
    ///
    /// # Panics
    ///
    /// If both ends are the same, or the volts are not finite.
    #[track_caller]
    pub fn battery(self, minus: (f32, f32), plus: (f32, f32), volts: f64) -> Self {
        self.part(Kind::Battery(volts), minus, plus)
    }

    /// A source that alternates between `volts` and minus as many, `hertz` times in a second. It starts
    /// from 0, with its second point as the positive end.
    ///
    /// [`solve`](Self::solve) takes it as its mean, which is 0 V. [`run`](Self::run) has what it does:
    ///
    /// ```
    /// use fernim_circuits::Circuit;
    ///
    /// // a diode lets only one half of each wave through
    /// let circuit = Circuit()
    ///     .alternating((0.0, 0.0), (0.0, 2.0), 10.0, 1.0)
    ///     .diode((0.0, 2.0), (2.0, 2.0))
    ///     .resistor((2.0, 2.0), (2.0, 0.0), 100.0)
    ///     .wire((2.0, 0.0), (0.0, 0.0));
    /// let volts = circuit.run(1.0).voltage(2);
    /// assert!(volts(0.25) > 9.0 && volts(0.75).abs() < 1e-3);
    /// ```
    ///
    /// # Panics
    ///
    /// If both ends are the same, the volts are not finite, or `hertz` is not positive and finite.
    #[track_caller]
    pub fn alternating(self, from: (f32, f32), to: (f32, f32), volts: f64, hertz: f64) -> Self {
        self.part(Kind::Alternating { volts, hertz }, from, to)
    }

    /// A diode, which lets the current go only from its first point to the second one. It takes some
    /// 0.7 V.
    ///
    /// # Panics
    ///
    /// If both ends are the same.
    #[track_caller]
    pub fn diode(self, from: (f32, f32), to: (f32, f32)) -> Self {
        self.part(Kind::Diode, from, to)
    }

    /// A diode that shines with this color while there is a current. It takes some 2 V, and needs a
    /// resistor beside it, as a real one.
    ///
    /// # Panics
    ///
    /// If both ends are the same.
    #[track_caller]
    pub fn led(self, from: (f32, f32), to: (f32, f32), color: Color) -> Self {
        self.part(Kind::Led(color), from, to)
    }

    /// A transistor of type NPN: a little current from its base to its emitter lets another one,
    /// `gain` times as large at most, go from its collector to its emitter.
    ///
    /// It is drawn between its collector and its emitter, and its base is best beside the middle of
    /// both.
    ///
    /// ```
    /// use fernim_circuits::Circuit;
    ///
    /// let circuit = Circuit()
    ///     .battery((-4.0, -2.0), (-4.0, 2.0), 9.0)
    ///     .resistor((-4.0, 2.0), (0.0, 2.0), 100.0)
    ///     .npn((-1.0, 0.0), (0.0, 2.0), (0.0, -2.0), 100.0) // 2
    ///     .wire((0.0, -2.0), (-4.0, -2.0))
    ///     .resistor((-4.0, 2.0), (-1.0, 0.0), 100_000.0);
    /// let now = circuit.solve();
    /// assert!((now.current(2) / now.base_current(2) - 100.0).abs() < 0.01);
    /// ```
    ///
    /// # Panics
    ///
    /// If its collector and its emitter are the same, or the gain is not positive and finite.
    #[track_caller]
    pub fn npn(
        self,
        base: (f32, f32),
        collector: (f32, f32),
        emitter: (f32, f32),
        gain: f64,
    ) -> Self {
        let is_pnp = false;
        self.with_base(
            Kind::Transistor { gain, is_pnp },
            collector,
            emitter,
            Some(base),
        )
    }

    /// A transistor of type PNP, where all currents go the other way: into its emitter, and out of its
    /// base and its collector. The rest is as in [`npn`](Self::npn).
    ///
    /// # Panics
    ///
    /// If its collector and its emitter are the same, or the gain is not positive and finite.
    #[track_caller]
    pub fn pnp(
        self,
        base: (f32, f32),
        collector: (f32, f32),
        emitter: (f32, f32),
        gain: f64,
    ) -> Self {
        let is_pnp = true;
        self.with_base(
            Kind::Transistor { gain, is_pnp },
            collector,
            emitter,
            Some(base),
        )
    }

    /// A resistor of these ohms.
    ///
    /// # Panics
    ///
    /// If both ends are the same, or the ohms are not positive and finite.
    #[track_caller]
    pub fn resistor(self, from: (f32, f32), to: (f32, f32), ohms: f64) -> Self {
        self.part(Kind::Resistor(ohms), from, to)
    }

    /// A lamp of these ohms, which shines while there is a current.
    ///
    /// # Panics
    ///
    /// If both ends are the same, or the ohms are not positive and finite.
    #[track_caller]
    pub fn lamp(self, from: (f32, f32), to: (f32, f32), ohms: f64) -> Self {
        self.part(Kind::Lamp(ohms), from, to)
    }

    /// A capacitor of these farads, without charge.
    ///
    /// # Panics
    ///
    /// If both ends are the same, or the farads are not positive and finite.
    #[track_caller]
    pub fn capacitor(self, from: (f32, f32), to: (f32, f32), farads: f64) -> Self {
        self.part(Kind::Capacitor(farads), from, to)
    }

    /// An inductor of these henries, without current.
    ///
    /// # Panics
    ///
    /// If both ends are the same, or the henries are not positive and finite.
    #[track_caller]
    pub fn inductor(self, from: (f32, f32), to: (f32, f32), henries: f64) -> Self {
        self.part(Kind::Inductor(henries), from, to)
    }

    /// A switch, open or closed. [`Toggle`](struct@crate::Toggle) changes it.
    ///
    /// # Panics
    ///
    /// If both ends are the same.
    #[track_caller]
    pub fn switch(self, from: (f32, f32), to: (f32, f32), is_closed: bool) -> Self {
        self.part(Kind::Switch(is_closed), from, to)
    }

    /// Sets the color of the lines and how wide they are, in pixels at 1080p (default white and 4).
    pub fn ink(mut self, color: Color, width: f32) -> Self {
        (self.color, self.width) = (color, width);
        self.redraw()
    }

    /// Sets the paint of the charges (default yellow).
    pub fn charge_paint(mut self, paint: impl IntoPaint) -> Self {
        self.charge = paint.into_paint();
        self
    }

    /// Draws a dot where three parts or more are joined, so that they are not taken for two that only
    /// cross. It also counts for those that are added later.
    pub fn joints(mut self) -> Self {
        if self.root.children.len() == JOINTS {
            self.root.children.push(VItem::group(Vec::new()));
        }
        self.redraw()
    }

    /// The points where three parts or more end.
    fn joined(&self) -> Vec<Vec2> {
        let ends = |p: &Part| [Some(p.from), Some(p.to), p.base].into_iter().flatten();
        let all: Vec<Vec2> = self.parts.iter().flat_map(ends).map(Vec2::from).collect();
        let mut out: Vec<Vec2> = Vec::new();
        for p in &all {
            let is_near = |q: &&Vec2| q.distance(*p) < 1e-3;
            if all.iter().filter(is_near).count() > 2 && !out.iter().any(|q| is_near(&q)) {
                out.push(*p);
            }
        }
        out
    }

    /// Draws all of it again. What was done to the item is done to the new drawing.
    fn redraw(mut self) -> Self {
        let parts = self.parts.iter();
        let parts = parts.map(|part| symbols::draw(part, self.color, self.width));
        let mut root = blank();
        root.children[PARTS] = VItem::group(parts.collect());
        if self.root.children.len() > JOINTS {
            let dots = self.joined().into_iter().map(|p| {
                let dot = Circle::new(0.075).fill(self.color, 1.0);
                let mut dot = dot.stroke(self.color, 0.0).build();
                dot.shift(p.extend(0.0));
                dot
            });
            root.children.push(VItem::group(dots.collect()));
        }
        self.root = Kept::redrawn(&self.root, root);
        self
    }

    /// A point of the circuit, in the scene.
    pub(crate) fn place(&self, p: Vec2) -> Option<Vec3> {
        let &[origin, right, up] = self.root.marks.first_chunk()?;
        Some(origin + (right - origin) * p.x + (up - origin) * p.y)
    }

    /// How many parts there are.
    pub fn len(&self) -> usize {
        self.parts.len()
    }

    /// Whether it has no parts.
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    /// Whether a switch is closed. `None` if the part is not a switch.
    pub fn is_closed(&self, part: usize) -> Option<bool> {
        match self.parts.get(part)?.kind {
            Kind::Switch(is_closed) => Some(is_closed),
            _ => None,
        }
    }

    /// The currents and voltages when nothing changes any more: there is no current in the capacitors,
    /// and no voltage in the inductors. A source that alternates counts as its mean, 0 V.
    pub fn solve(&self) -> Solved {
        Equations::new(&self.parts, Method::Rest).solve(&self.state, self.state.time)
    }

    /// What there is now, after what has been played.
    pub fn now(&self) -> &Solved {
        &self.state
    }

    /// How the currents and voltages change for some seconds from now on, for a graph.
    ///
    /// ```
    /// use fernim_circuits::Circuit;
    ///
    /// // a capacitor that is charged: 1 second is what R times C are
    /// let circuit = Circuit()
    ///     .battery((0.0, 0.0), (0.0, 2.0), 5.0)
    ///     .resistor((0.0, 2.0), (2.0, 2.0), 1000.0)
    ///     .capacitor((2.0, 2.0), (2.0, 0.0), 0.001)
    ///     .wire((2.0, 0.0), (0.0, 0.0));
    /// let volts = circuit.run(5.0).voltage(2);
    /// assert!((volts(1.0) - 5.0 * (1.0 - (-1.0_f32).exp())).abs() < 1e-3);
    /// ```
    ///
    /// # Panics
    ///
    /// If `seconds` is not positive and finite.
    #[track_caller]
    pub fn run(&self, seconds: f64) -> History {
        assert!(
            seconds.is_finite() && seconds > 0.0,
            "fernim: a circuit runs for some seconds, got {seconds}"
        );
        let count = steps(&self.parts, seconds).max(2000);
        run(&self.parts, &self.state, seconds, count)
    }
}

/// The parts of a [`Circuit`](struct@Circuit) in a scene.
pub trait CircuitHandleExt {
    /// The drawing of a part, from 0 on, in the order in which they were added.
    fn part_at(self, i: usize) -> Target<VItem>;
}

impl CircuitHandleExt for Handle<Circuit> {
    fn part_at(self, i: usize) -> Target<VItem> {
        self.part(&[PARTS, i])
    }
}

/// [`Circuit::new`] without `::new`: one without parts.
#[allow(non_snake_case)]
pub fn Circuit() -> Circuit {
    Circuit::new()
}
