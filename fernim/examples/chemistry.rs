//! Molecules, flat and in space, orbitals, an atom that gives an electron to another, a reaction that
//! is balanced and the table of the elements.
//!
//! cargo run --release -p fernim --features chemistry --example chemistry -- molecules -q preview
//! cargo run --release -p fernim --features chemistry --example chemistry -- salt -q preview
//! cargo run --release -p fernim --features chemistry --example chemistry -- fire -q preview
//! cargo run --release -p fernim --features chemistry --example chemistry -- elements -q preview
//! cargo run --release -p fernim --features chemistry --example chemistry -- space -q preview
//! cargo run --release -p fernim --features chemistry --example chemistry -- mirror -q preview
//! cargo run --release -p fernim --features chemistry --example chemistry -- orbitals -q preview
//! cargo run --release -p fernim --features chemistry --example chemistry -- carbon -q preview
//! cargo run --release -p fernim --features chemistry --example chemistry -- hydrogen -q preview
//! cargo run --release -p fernim --features chemistry --example chemistry -- cloud -q preview

use fernim::chemistry::*;
use fernim::prelude::*;

/// Some that are known, from how they are written in a line.
#[scene]
fn molecules(sc: &mut Scene) {
    let all = [
        ("Caffeine", "CN1C=NC2=C1C(=O)N(C(=O)N2C)C"),
        ("Aspirin", "CC(=O)Oc1ccccc1C(=O)O"),
        ("Testosterone", "CC12CCC3C(CCC4=CC(=O)CCC34C)C1CCC2O"),
        ("Glucose", "OCC1OC(O)C(O)C(O)C1O"),
    ];
    for (name, smiles) in all {
        let molecule = Molecule(smiles).colored().bond_length(0.92);
        let formula: Formula = molecule.formula().parse().unwrap();
        let mass = Tex(format!(
            "{} quad {:.1} \"g/mol\"",
            formula.tex(),
            molecule.mass()
        ));
        let mass = mass.color(GRAY).to_edge(DOWN, 0.5).on(sc);
        let title = Text(name).to_edge(UP, 0.5).on(sc);
        let written = Text(smiles)
            .font_size(26.0)
            .color(GRAY)
            .next_to(title, DOWN, 0.2)
            .on(sc);
        let molecule = molecule.shift(DOWN * 0.4).on(sc);
        sc.play((FadeIn(title), FadeIn(written)));
        sc.play((Create(molecule).duration(2.0), FadeIn(mass)));
        sc.wait(1.2);
        sc.play((
            FadeOut(title),
            FadeOut(written),
            FadeOut(molecule),
            FadeOut(mass),
        ));
    }
}

/// The electron that sodium has alone goes to the place that chlorine has free.
#[scene]
fn salt(sc: &mut Scene) {
    let sodium = BohrAtom("Na").shift(LEFT * 3.4).on(sc);
    let chlorine = BohrAtom("Cl").shift(RIGHT * 3.4).on(sc);
    sc.play((Create(sodium).duration(2.0), Create(chlorine).duration(2.0)));
    sc.play(Indicate(sodium.electron(2, 0)));
    // the eighth place of the third shell of chlorine
    let free = BohrAtom::ion("Cl", &[2, 8, 8]).shift(RIGHT * 3.4);
    let place = free.root().children[2].children[2].children[7].center();
    let jump = sodium.electron(2, 0).anim().move_to(place).duration(1.6);
    let open = (0..7).map(|k| {
        let to = free.root().children[2].children[2].children[k].center();
        chlorine.electron(2, k).anim().move_to(to).duration(1.6)
    });
    sc.play((jump, open.collect::<Vec<_>>()));
    // now the electron is one of chlorine
    let ion = BohrAtom::ion("Na", &[2, 8]).shift(LEFT * 3.4);
    let (ion, chloride) = (sc.add(ion), sc.add(free));
    sc.remove(chlorine);
    sc.play(FadeOut(sodium));
    let signs = [(ion, "Na^+"), (chloride, "Cl^-")].map(|(atom, ion)| {
        let ion: Formula = ion.parse().unwrap();
        Tex(ion.tex()).font_size(56.0).next_to(atom, UP, 0.3).on(sc)
    });
    sc.play(signs.map(FadeIn));
    sc.play((
        ion.anim().shift(RIGHT * 0.8),
        signs[0].anim().shift(RIGHT * 0.8),
    ));
    sc.wait(1.0);
}

/// As it is and balanced, with how many atoms there are of each element.
#[scene]
fn fire(sc: &mut Scene) {
    let reaction: Reaction = "C3H8 + O2 -> CO2 + H2O".parse().unwrap();
    let balanced = reaction.balanced().unwrap();
    let before = Tex(reaction.tex()).font_size(64.0).shift(UP * 1.2).on(sc);
    let after = Tex(balanced.tex()).font_size(64.0).shift(UP * 1.2).on(sc);
    let propane = Molecule("CCC").letters().colored().bond_length(1.6);
    let propane = propane.shift(DOWN * 1.4).on(sc);
    sc.play(Write(before));
    sc.play(Create(propane).duration(1.5));
    sc.wait(0.6);
    sc.play(TransformMatchingStrings(before, after));
    let count = |side: &[(usize, Formula)], symbol: &str| -> usize {
        let element = Element::new(symbol);
        side.iter().map(|(n, f)| n * f.count(element)).sum()
    };
    let rows = ["C", "H", "O"].map(|e| {
        let sides = [&balanced.reagents, &balanced.products].map(|side| count(side, e));
        [e.to_string(), sides[0].to_string(), sides[1].to_string()]
    });
    let table = Table(rows).shift(DOWN * 1.4).on(sc);
    sc.play((FadeOut(propane), FadeIn(table).shift(UP * 0.3)));
    sc.wait(1.5);
}

/// The table, one family after another, and one element of it.
#[scene]
fn elements(sc: &mut Scene) {
    let table = PeriodicTable().on(sc);
    let all = Element::all().map(|e| FadeIn(table.element(e.symbol())).scale(0.5));
    sc.play(LaggedStart(all.collect::<Vec<_>>(), 0.05).duration(3.0));
    for family in [Family::Alkali, Family::Halogen, Family::NobleGas] {
        let of = Element::all().filter(|e| e.family() == family);
        let of = of.map(|e| Indicate(table.element(e.symbol())));
        sc.play(of.collect::<Vec<_>>());
    }
    sc.play(FadeOut(table));
    let gold = BohrAtom("Au").on(sc);
    sc.play(Create(gold).duration(2.0));
    let turns = (0..6).map(|k| {
        let turn = if k % 2 == 0 { 0.25 } else { -0.25 };
        gold.electrons(k)
            .anim()
            .rotate_about(TAU * turn, ORIGIN)
            .duration(3.0)
            .rate(linear)
    });
    sc.play(turns.collect::<Vec<_>>());
    sc.wait(0.5);
}

/// Almost from the front, with some perspective.
fn front() -> Camera {
    Camera::default()
        .orbit(25.0 * DEGREES, 72.0 * DEGREES)
        .fov(30.0 * DEGREES)
}

/// `3d_xy`, as it is written in a book.
fn written(name: &str) -> Tex {
    let (n, rest) = name.split_at(1);
    let (kind, way) = rest.split_at(1);
    let way = way.trim_start_matches('_').replace("xy", "x y");
    let way = way.replace("xz", "x z").replace("yz", "y z");
    let name = match way.as_str() {
        "" => format!("{n} upright({kind})"),
        way => format!("{n} upright({kind})_({way})"),
    };
    Tex(name).font_size(40.0).color(GRAY)
}

/// Each one turns, and then the three ways to draw one.
#[scene]
fn space(sc: &mut Scene) {
    sc.set_camera(front());
    let all = [
        ("Water", "O", 1.9),
        ("Caffeine", "CN1C=NC2=C1C(=O)N(C(=O)N2C)C", 0.62),
        ("Testosterone", "CC12CCC3C(CCC4=CC(=O)CCC34C)C1CCC2O", 0.5),
    ];
    for (name, smiles, unit) in all {
        let title = Text(name).to_edge(UP, 0.5).fixed().on(sc);
        let molecule = Molecule3D(smiles).unit(unit);
        let formula: Formula = molecule.formula().parse().unwrap();
        let formula = Tex(formula.tex()).color(GRAY).to_edge(DOWN, 0.5).fixed();
        let formula = formula.on(sc);
        let molecule = molecule.rotate_axis(35.0 * DEGREES, RIGHT, ORIGIN).on(sc);
        sc.play((FadeIn(title), FadeIn(formula), FadeIn(molecule).scale(0.4)));
        let turn = molecule.anim().rotate_axis(TAU, OUT, ORIGIN);
        sc.play(turn.duration(4.0).rate(linear));
        sc.play((FadeOut(title), FadeOut(formula), FadeOut(molecule)));
    }
    let benzene = Molecule3D("c1ccccc1").unit(0.62);
    let ways = [
        ("balls and rods", benzene.clone()),
        ("sticks", benzene.clone().sticks()),
        ("space filling", benzene.space_filling()),
    ];
    let mut shown = Vec::new();
    for ((name, way), x) in ways.into_iter().zip([-4.6, 0.0, 4.6]) {
        let name = Text(name).font_size(34.0).to_edge(DOWN, 0.8);
        let name = name.shift(RIGHT * x).fixed().on(sc);
        // to the right of what is seen, which is not that of the scene
        let (sin, cos) = (25.0 * DEGREES).sin_cos();
        let place = Vec3::new(cos, sin, 0.0) * x;
        let way = way.move_to(place).on(sc);
        shown.push((way, place));
        sc.play((FadeIn(name).duration(0.6), FadeIn(way).duration(0.6)));
    }
    let turns = shown.into_iter().map(|(way, place)| {
        let axis = Vec3::new(0.3, 0.2, 1.0);
        way.anim().rotate_axis(TAU, axis, place).duration(5.0)
    });
    sc.play(turns.collect::<Vec<_>>());
    sc.wait(0.5);
}

/// The two of alanine have the same atoms joined in the same way, and no turn makes one of the other.
#[scene]
fn mirror(sc: &mut Scene) {
    sc.set_camera(
        Camera::default()
            .orbit(0.0, 80.0 * DEGREES)
            .fov(30.0 * DEGREES),
    );
    let title = Text("Alanine").to_edge(UP, 0.5).fixed().on(sc);
    let left = Molecule3D("C[C@@H](C(=O)O)N").unit(0.85);
    let right = left.clone().mirrored().shift(RIGHT * 3.2).on(sc);
    let left = left.shift(LEFT * 3.2).on(sc);
    let glass = Rectangle(0.04, 4.6).fill(GRAY, 0.6).stroke(GRAY, 0.0);
    let glass = glass.rotate_axis(PI / 2.0, RIGHT, ORIGIN).on(sc);
    let names = [("L", LEFT), ("D", RIGHT)].map(|(name, side)| {
        let name = Text(name).font_size(56.0).color(GRAY);
        name.move_to(side * 3.2 + DOWN * 3.2).fixed().on(sc)
    });
    sc.play((FadeIn(title), FadeIn(left), names.map(FadeIn)));
    sc.play((FadeIn(glass), FadeIn(right)));
    let turn = |of: Handle<Molecule3D>, by: f32, at: Vec3| {
        let turn = of.anim().rotate_axis(by, OUT, at);
        turn.duration(5.0)
    };
    sc.play((turn(left, TAU, LEFT * 3.2), turn(right, -TAU, RIGHT * 3.2)));
    sc.wait(0.6);
}

/// Some of each kind, with where the wave is positive in blue and negative in orange.
#[scene]
fn orbitals(sc: &mut Scene) {
    sc.set_camera(front());
    let rows = [
        ["1s", "2s", "2p_x", "2p_z"],
        ["3p_z", "3d_z^2", "3d_xy", "3d_x^2-y^2"],
        ["4f_z^3", "4f_xyz", "4d_xz", "4f_x^3-3xy^2"],
    ];
    for row in rows {
        let mut shown = Vec::new();
        for (name, x) in row.into_iter().zip([-5.1, -1.7, 1.7, 5.1]) {
            let (sin, cos) = (25.0 * DEGREES).sin_cos();
            let place = Vec3::new(cos, sin, 0.0) * x;
            let orbital = Orbital(name).on(sc);
            sc.set(orbital, |o| {
                o.scale(0.8).move_to(place);
            });
            let name = written(name).move_to(RIGHT * x + DOWN * 2.6);
            let name = name.fixed().on(sc);
            shown.push((orbital, place, name));
        }
        let come = shown
            .iter()
            .map(|(o, _, name)| (FadeIn(*o).scale(0.3), FadeIn(*name)));
        sc.play(LaggedStart(come.collect::<Vec<_>>(), 0.2));
        let turns = shown.iter().map(|(o, place, _)| {
            let turn = o.anim().rotate_axis(TAU, OUT, *place);
            turn.duration(4.0).rate(linear)
        });
        sc.play(turns.collect::<Vec<_>>());
        let go = shown
            .iter()
            .map(|(o, _, name)| (FadeOut(*o), FadeOut(*name)));
        sc.play(go.collect::<Vec<_>>());
    }
}

/// One orbital s and three p of carbon make four that are the same, and each one points to a hydrogen
/// of methane.
#[scene]
fn carbon(sc: &mut Scene) {
    sc.set_camera(front());
    let parts = [("2s", -4.8), ("2p_x", -1.6), ("2p_y", 1.6), ("2p_z", 4.8)];
    let (sin, cos) = (25.0 * DEGREES).sin_cos();
    let right = Vec3::new(cos, sin, 0.0);
    let own = parts.map(|(name, x)| {
        let orbital = Orbital(name).unit(0.17).on(sc);
        sc.set(orbital, |o| {
            o.move_to(right * x);
        });
        let name = written(name).move_to(RIGHT * x + DOWN * 2.4);
        (orbital, name.fixed().on(sc))
    });
    sc.play(own.map(|(orbital, name)| (FadeIn(orbital).scale(0.5), FadeIn(name))));
    sc.wait(0.6);
    sc.play(own.map(|(orbital, name)| (orbital.anim().move_to(ORIGIN), FadeOut(name))));
    let ways = [
        ((1.0, 1.0, 1.0), BLUE),
        ((1.0, -1.0, -1.0), GREEN),
        ((-1.0, 1.0, -1.0), YELLOW),
        ((-1.0, -1.0, 1.0), PINK),
    ];
    let hybrids = ways.map(|((x, y, z), color)| {
        let mix = [(-1.0, "2s"), (x, "2p_x"), (y, "2p_y"), (z, "2p_z")];
        let hybrid = Orbital::mix(mix.map(|(much, name)| (much, Orbital(name))));
        // less than what is usual, so that they are seen apart
        let hybrid = hybrid.holds(0.35).unit(0.36);
        hybrid.colors(color, color.lerp(BLACK, 0.5)).on(sc)
    });
    let title = Tex("4 times upright(\"sp\")^3")
        .to_edge(UP, 0.5)
        .fixed()
        .on(sc);
    sc.play((
        own.map(|(orbital, _)| FadeOut(orbital)),
        hybrids.map(FadeIn),
        FadeIn(title),
    ));
    sc.play(sc.camera().anim().orbit_by(PI, 0.0).duration(4.0));
    let hydrogens = ways.map(|((x, y, z), _)| {
        let hydrogen = Dot3D(Vec3::new(x, y, z) * 1.25).radius(0.4);
        hydrogen.color(WHITE).shine(0.4).on(sc)
    });
    let methane = Tex(r#"upright("CH")_4"#).to_edge(UP, 0.5).fixed().on(sc);
    sc.play((
        LaggedStart(hydrogens.map(|h| FadeIn(h).scale(0.2)), 0.2),
        ReplacementTransform(title, methane),
    ));
    sc.play(sc.camera().anim().orbit_by(PI, 0.0).duration(4.0));
    sc.wait(0.4);
}

/// Two atoms of hydrogen come near. The sum of their orbitals has the electrons between them, and the
/// difference has none there.
#[scene]
fn hydrogen(sc: &mut Scene) {
    sc.set_camera(
        Camera::default()
            .orbit(0.0, 78.0 * DEGREES)
            .fov(30.0 * DEGREES),
    );
    let apart = ValueTracker(9.0).on(sc); // in radii of Bohr
    for (sign, name, up) in [(1.0, "sigma", 1.7), (-1.0, "sigma^*", -1.7)] {
        let both = move |cx: &mut UpdateCx| {
            let half = cx.value(apart) / 2.0;
            let [a, b] = [-half, half].map(|x| Orbital("1s").at((x, 0.0, 0.0)));
            let both = Orbital::mix([(1.0, a), (sign, b)]).unit(0.5).opacity(0.6);
            let nuclei = [-half, half].map(|x| Dot3D(RIGHT * x * 0.5).radius(0.07));
            Group((both.build(), Group(nuclei))).shift(OUT * up)
        };
        let both = Redraw(both).on(sc);
        let name = Tex(name).font_size(56.0).move_to(LEFT * 5.6 + UP * up);
        let name = name.fixed().on(sc);
        sc.play((FadeIn(both), FadeIn(name)));
    }
    sc.play(apart.anim().value(1.4).duration(5.0));
    sc.play(sc.camera().anim().orbit_by(PI, 0.0).duration(3.0));
    sc.wait(0.5);
}

/// Where the electron is found, one time after another, and the surface that has nine of every ten.
#[scene]
fn cloud(sc: &mut Scene) {
    sc.set_camera(front());
    let orbital = Orbital("3d_z^2").unit(0.15);
    let title = written("3d_z^2").to_edge(UP, 0.5).fixed().on(sc);
    let times = ValueTracker(1.0).on(sc);
    let of = orbital.clone();
    let dots = Redraw(move |cx| of.cloud(cx.value(times) as usize, &mut Random(4))).on(sc);
    sc.play((FadeIn(title), FadeIn(dots)));
    let more = times.anim().value(12_000.0).duration(6.0);
    let turn = sc.camera().anim().orbit_by(PI, 0.0);
    sc.play((more.rate(rush_into), turn.duration(6.0)));
    let surface = orbital.opacity(0.35).on(sc);
    sc.play(FadeIn(surface));
    sc.play(sc.camera().anim().orbit_by(PI, 0.0).duration(4.0));
    sc.wait(0.4);
}

fn main() {
    fernim::run();
}
