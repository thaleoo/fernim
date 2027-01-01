//! Molecules in space against the lengths and the angles that were measured, and orbitals against what
//! is known of hydrogen.

use fernim_chemistry::*;
use fernim_core::prelude::*;

/// The least and the greatest angle at an atom, in degrees.
fn angles(molecule: &Molecule3D, at: usize) -> (f32, f32) {
    let near: Vec<usize> = (molecule.bonds().iter())
        .filter(|b| b.atoms.contains(&at))
        .map(|b| b.atoms[0] + b.atoms[1] - at)
        .collect();
    let mut all = Vec::new();
    for (k, a) in near.iter().enumerate() {
        all.extend(
            near[..k]
                .iter()
                .map(|b| molecule.angle(*a, at, *b) / DEGREES),
        );
    }
    let least = all.iter().copied().fold(f32::MAX, f32::min);
    (least, all.into_iter().fold(0.0, f32::max))
}

/// Any way in space, as likely as any other.
fn direction(random: &mut Random) -> Vec3 {
    let mut one = || random.normal(0.0, 1.0);
    Vec3::new(one(), one(), one()).normalize()
}

/// How far the atoms are from the plane that is nearest to some of them.
fn thick(molecule: &Molecule3D, atoms: std::ops::Range<usize>) -> f32 {
    let at = &molecule.places()[atoms];
    let middle = at.iter().sum::<Vec3>() / at.len() as f32;
    // the way in which it is the thinnest, from many
    let mut random = Random(3);
    let far = |way: Vec3| (at.iter().map(|p| (*p - middle).dot(way).abs())).fold(0.0, f32::max);
    let mut best = Vec3::Z;
    for step in 0..6000 {
        let by = direction(&mut random) * if step < 2000 { 1.0 } else { 0.05 };
        let way = (best + by).normalize();
        if far(way) < far(best) {
            best = way;
        }
    }
    far(best)
}

#[test]
fn the_shape_is_that_of_the_pairs() {
    // SMILES, the center, and the least and the greatest angle that were measured or are ideal
    for (smiles, at, least, most) in [
        ("C", 0, 109.47, 109.47),
        ("O", 0, 104.5, 104.5),
        ("N", 0, 106.7, 106.7),
        ("O=C=O", 1, 180.0, 180.0),
        ("C#N", 0, 180.0, 180.0),
        ("O=S=O", 1, 119.0, 119.0),
        ("FB(F)F", 1, 120.0, 120.0),
        ("C=C", 0, 117.4, 121.3),
        ("[NH4+]", 0, 109.47, 109.47),
        ("[OH3+]", 0, 107.0, 110.0),
        ("O=S(=O)([O-])[O-]", 1, 109.47, 109.47),
        ("FP(F)(F)(F)F", 1, 90.0, 180.0),
        ("FS(F)(F)(F)(F)F", 1, 90.0, 180.0),
        ("F[Xe](F)(F)F", 1, 90.0, 180.0),
        ("FCl(F)F", 1, 90.0, 180.0),
        ("CC", 0, 109.47, 109.47),
    ] {
        let smiles = smiles.replace("FCl(", "F[Cl](");
        let (a, b) = angles(&Molecule3D(&smiles), at);
        assert!((a - least).abs() < 4.0, "{smiles}: {a} is not {least}");
        assert!((b - most).abs() < 5.0, "{smiles}: {b} is not {most}");
    }
}

#[test]
fn the_bonds_are_as_long_as_they_are() {
    for (smiles, a, b, measured) in [
        ("CC", 0, 1, 1.54),
        ("C=C", 0, 1, 1.34),
        ("C#C", 0, 1, 1.20),
        ("c1ccccc1", 0, 1, 1.39),
        ("c1ccccc1", 1, 2, 1.39),
        ("CO", 0, 1, 1.43),
        ("C=O", 0, 1, 1.21),
        ("C", 0, 1, 1.09),
        ("O", 0, 1, 0.96),
        ("[H][H]", 0, 1, 0.74),
        ("ClC", 0, 1, 1.78),
        ("FS(F)(F)(F)(F)F", 0, 1, 1.56),
    ] {
        let found = Molecule3D(smiles).distance(a, b);
        assert!(
            (found - measured).abs() < 0.13,
            "{smiles}: {found} is not {measured}"
        );
    }
}

#[test]
fn rings_and_flat_parts() {
    let coffee = Molecule3D("CN1C=NC2=C1C(=O)N(C(=O)N2C)C");
    assert_eq!(
        (&coffee.formula()[..], coffee.atoms().len()),
        ("C8H10N4O2", 24)
    );
    assert!((coffee.mass() - 194.19).abs() < 0.02);
    // all but the hydrogens
    assert!(thick(&coffee, 0..14) < 0.12, "{}", thick(&coffee, 0..14));
    assert!(thick(&Molecule3D("c1ccccc1"), 0..12) < 0.03);
    // the amide of a peptide
    let amide = Molecule3D("CC(=O)NC");
    assert!(thick(&amide, 0..5) < 0.08);
    // cyclohexane is a chair: its atoms go up and down in turns
    let ring = Molecule3D("C1CCCCC1");
    let at = ring.places();
    let middle = at[..6].iter().sum::<Vec3>() / 6.0;
    let axis = (0..6).map(|i| (at[i] - middle).cross(at[(i + 1) % 6] - middle));
    let axis = axis.sum::<Vec3>().normalize();
    let up: Vec<f32> = (0..6).map(|i| (at[i] - middle).dot(axis)).collect();
    for i in 0..6 {
        assert!(up[i] * up[(i + 1) % 6] < 0.0, "{up:?}");
        assert!((0.15..0.35).contains(&up[i].abs()), "{up:?}");
    }
    // the hydrogens of ethane are not in front of each other
    let ethane = Molecule3D("CC");
    let at = ethane.places();
    let axis = (at[1] - at[0]).normalize();
    let turn = |i: usize, c: usize| (at[i] - at[c]).reject_from_normalized(axis);
    for a in 2..5 {
        for b in 5..8 {
            let angle = turn(a, 0).angle_between(turn(b, 1)) / DEGREES;
            assert!(angle > 45.0, "{angle}");
        }
    }
}

/// No two atoms that are not joined are in the same place, and all the bonds have their length.
#[test]
fn larger_ones_are_not_tangled() {
    for smiles in [
        "CC(=O)Oc1ccccc1C(=O)O",
        "CC12CCC3C(CCC4=CC(=O)CCC34C)C1CCC2O",
        "OC[C@H]1OC(O)[C@H](O)[C@@H](O)[C@@H]1O",
        "C1CC2CCC1C2",
        "CCCCCCCCCCCC",
        "C1CC1",
        "C12C3C4C1C5C4C3C25",
    ] {
        let molecule = Molecule3D(smiles);
        let n = molecule.atoms().len();
        for a in 0..n {
            for b in 0..a {
                let far = molecule.distance(a, b);
                match molecule.bond_between(a, b) {
                    Some(k) => {
                        let ends = molecule.bonds()[k]
                            .atoms
                            .map(|i| molecule.atoms()[i].element);
                        let whole = ends[0].radius() + ends[1].radius();
                        let part = far / whole;
                        assert!((0.8..1.12).contains(&part), "{smiles} {a} {b}: {part}");
                    }
                    None => assert!(far > 1.4, "{smiles} {a} {b}: {far}"),
                }
            }
        }
    }
}

/// `@` says which of the two mirror images it is.
#[test]
fn the_hands_of_a_molecule() {
    // looking from the nitrogen, the hydrogen, the methyl and the acid go counterclockwise
    let side = |smiles: &str| {
        let one = Molecule3D(smiles);
        let at = one.places();
        let center = (0..at.len())
            .position(|i| {
                one.bonds().iter().filter(|b| b.atoms.contains(&i)).count() == 4
                    && one.bonds().iter().any(|b| {
                        b.atoms.contains(&i) && {
                            let other = b.atoms[0] + b.atoms[1] - i;
                            one.atoms()[other].element.symbol() == "N"
                        }
                    })
            })
            .unwrap();
        let near: Vec<usize> = (one.bonds().iter())
            .filter(|b| b.atoms.contains(&center))
            .map(|b| b.atoms[0] + b.atoms[1] - center)
            .collect();
        let find = |f: &dyn Fn(usize) -> bool| near.iter().copied().find(|i| f(*i)).unwrap();
        let has_oxygen = |i: usize| {
            one.bonds().iter().any(|b| {
                b.atoms.contains(&i)
                    && one.atoms()[b.atoms[0] + b.atoms[1] - i].element.symbol() == "O"
            })
        };
        let is = |i: usize, symbol: &str| one.atoms()[i].element.symbol() == symbol;
        let n = find(&|i| is(i, "N"));
        let acid = find(&|i| is(i, "C") && has_oxygen(i));
        let methyl = find(&|i| is(i, "C") && !has_oxygen(i));
        // from the side away from the hydrogen: the nitrogen, the acid and the methyl
        let [n, acid, methyl] = [n, acid, methyl].map(|i| at[i] - at[center]);
        n.cross(acid).dot(methyl)
    };
    // the alanine of proteins is `S`: N, the acid and the methyl go counterclockwise if the hydrogen is
    // behind, so their volume is positive
    for left in [
        "C[C@H](N)C(=O)O",
        "N[C@@H](C)C(=O)O",
        "OC(=O)[C@@H](N)C",
        "[C@H](N)(C)C(=O)O",
    ] {
        assert!(side(left) > 1.0, "{left}");
    }
    for right in ["C[C@@H](N)C(=O)O", "N[C@H](C)C(=O)O"] {
        assert!(side(right) < -1.0, "{right}");
    }
}

/// `/` and `\` say what is on the same side of a double bond.
#[test]
fn the_sides_of_a_double_bond() {
    let far = |smiles: &str| Molecule3D(smiles).distance(0, 3);
    for apart in ["F/C=C/F", "F\\C=C\\F", "FC=CF", "CC=CC"] {
        assert!(far(apart) > 3.2, "{apart}: {}", far(apart));
    }
    for together in ["F/C=C\\F", "F\\C=C/F", "C/C=C\\C"] {
        assert!(far(together) < 3.2, "{together}: {}", far(together));
    }
}

#[test]
fn how_they_are_drawn() {
    let mut sc = Scene::new(SceneConfig::default());
    let water = sc.add(Molecule3D("O").unit(2.0));
    let part = |sc: &mut Scene, target: Target<VItem>| {
        let h = sc.resolve(target);
        sc.get(h).clone()
    };
    let oxygen = part(&mut sc, water.atom(0));
    assert!((oxygen.width() - 2.0 * 2.0 * 0.27 * 1.52).abs() < 0.02);
    assert_eq!(oxygen.fill.paint.color(), Element::new("O").color());
    assert!((oxygen.center() - sc.get(water).places()[0] * 2.0).length() < 1e-3);
    let bond = part(&mut sc, water.bond(1));
    assert_eq!(bond.children.len(), 2); // each half with a color
    let lines = |smiles: &str| {
        Molecule3D(smiles).root().children[0].children[0]
            .children
            .len()
    };
    assert_eq!([lines("CC"), lines("C=C"), lines("C#C")], [2, 4, 6]);
    let bare = Molecule3D("CO").no_hydrogens();
    let seen = |v: &VItem| v.family().iter().filter(|v| !v.points.is_empty()).count();
    assert_eq!(seen(bare.root()), 2 + 2);
    let filled = Molecule3D("C").space_filling();
    assert_eq!(seen(filled.root()), 5);
    assert!(filled.root().width() > Molecule3D("C").root().width() * 1.3);
}

const FORMALDEHYDE: &str = "formaldehyde

by hand
  4  3  0  0  0  0  0  0  0  0999 V2000
    0.0000    0.0000    0.0000 C   0  0  0  0  0  0
    1.2100    0.0000    0.0000 O   0  0  0  0  0  0
   -0.5900    0.9400    0.0000 H   0  0  0  0  0  0
   -0.5900   -0.9400    0.0000 H   0  0  0  0  0  0
  1  2  2  0
  1  3  1  0
  1  4  1  0
M  END
$$$$
";

#[test]
fn from_a_file() {
    let one = Molecule3D::from_mol(FORMALDEHYDE).unwrap();
    assert_eq!((&one.formula()[..], one.bonds().len()), ("CH2O", 3));
    assert_eq!(one.bonds()[0].kind, BondKind::Double);
    assert!((one.distance(0, 1) - 1.21).abs() < 1e-4);
    assert!(one.places().iter().sum::<Vec3>().length() < 1e-4);
    let charged = FORMALDEHYDE.replace("M  END", "M  CHG  2   1   1   2  -1\nM  END");
    let charged = Molecule3D::from_mol(&charged).unwrap();
    assert_eq!([0, 1, 2].map(|i| charged.atoms()[i].charge), [1, -1, 0]);

    let pdb = "\
HEADER    A TEST
ATOM      1  N   GLY A   1       0.000   0.000   0.000  1.00  0.00           N
ATOM      2  CA AGLY A   1       1.460   0.000   0.000  0.50  0.00           C
ATOM      3  CA BGLY A   1       1.400   0.300   0.000  0.50  0.00           C
ATOM      4  C   GLY A   1       2.010   1.420   0.000  1.00  0.00
ATOM      5  O   GLY A   1       1.250   2.390   0.000  1.00  0.00           O
HETATM    6 CA    CA A   2      10.000   0.000   0.000  1.00  0.00          CA
HETATM    7  O   HOH A   3      20.000   0.000   0.000  1.00  0.00           O
CONECT    4    5    5
ENDMDL
ATOM      1  N   GLY A   1       9.000   9.000   9.000  1.00  0.00           N
";
    let one = Molecule3D::from_pdb(pdb).unwrap();
    let symbols: Vec<&str> = one.atoms().iter().map(|a| a.element.symbol()).collect();
    assert_eq!(symbols, ["N", "C", "C", "O", "Ca"]);
    let bonds: Vec<_> = one.bonds().iter().map(|b| (b.atoms, b.kind)).collect();
    let single = BondKind::Single;
    let expected = [
        ([0, 1], single),
        ([1, 2], single),
        ([2, 3], BondKind::Double),
    ];
    assert_eq!(bonds, expected);
}

#[test]
fn what_is_wrong_in_a_file() {
    let error = |r: Result<Molecule3D, MoleculeError>| r.unwrap_err().to_string();
    let wrong = FORMALDEHYDE.replace("  1  3  1  0", "  1  9  1  0");
    assert_eq!(
        error(Molecule3D::from_mol(&wrong)),
        "that is not a molecule in MOL: that is not a bond between two of its atoms, at line 10"
    );
    assert_eq!(
        error(Molecule3D::from_xyz("2\n\nH 0 0 0\nQq 0 0 1\n")),
        "that is not a molecule in XYZ: there is no such element, at line 4"
    );
    assert!(error(Molecule3D::from_mol("")).contains("how many atoms"));
    assert!(error(Molecule3D::from_pdb("nothing")).contains("there are no atoms"));
    assert!(error(Molecule3D::open("no/such.pdb")).contains("no/such.pdb"));
    assert!(error(Molecule3D::open("a.txt")).contains("must end in mol"));
    // whatever is in it, there is no panic
    let mut random = Random(5);
    for text in [FORMALDEHYDE, "3\nwater\nO 0 0 0\nH 1 0 0\nH 0 1 0\n"] {
        for _ in 0..400 {
            let mut bytes = text.as_bytes().to_vec();
            for _ in 0..3 {
                let at = random.integer(0..bytes.len() as i64) as usize;
                bytes[at] = random.integer(32..127) as u8;
            }
            let text = String::from_utf8(bytes).unwrap();
            let _ = Molecule3D::from_mol(&text);
            let _ = Molecule3D::from_xyz(&text);
            let _ = Molecule3D::from_pdb(&text);
        }
    }
    // letters of more than a byte
    let _ = Molecule3D::from_pdb("ATOM  éééééééééééééééééééééééééééééééééééééééééééééé");
}

/// All the chance of each orbital is 1, any two have nothing in common, and their energies are apart.
#[test]
fn the_waves_of_hydrogen() {
    let names = [
        "1s",
        "2s",
        "2p_x",
        "2p_y",
        "2p_z",
        "3s",
        "3p_z",
        "3d_z2",
        "3d_xz",
        "3d_yz",
        "3d_x2-y2",
        "3d_xy",
        "4f_z3",
        "4f_xyz",
        "4f_x3-3xy2",
        "4f_3x2y-y3",
        "4f_xz2",
        "4f_yz2",
        "4f_zx2-zy2",
    ];
    // points at random with a known density, for the sums over all the space
    let mut random = Random(9);
    let mut points = Vec::new();
    let scale = 7.0_f32;
    for _ in 0..60_000 {
        // the sum of three waits is as r^2 e^(-r)
        let r = (0..3)
            .map(|_| -random.uniform(1e-6..=1.0).ln())
            .sum::<f32>()
            * scale;
        let density = (-r / scale).exp() / (8.0 * PI * scale.powi(3));
        points.push((direction(&mut random) * r, density));
    }
    let waves: Vec<Vec<f32>> = names
        .iter()
        .map(|name| {
            let orbital = Orbital(name);
            points.iter().map(|p| orbital.value(p.0)).collect()
        })
        .collect();
    for (i, a) in waves.iter().enumerate() {
        for (j, b) in waves.iter().enumerate().take(i + 1) {
            let each = points.iter().zip(a.iter().zip(b));
            let sum: f64 = each.map(|(p, (a, b))| f64::from(a * b / p.1)).sum();
            let common = sum / points.len() as f64;
            let expected = f64::from(u8::from(i == j));
            let wrong = (common - expected).abs();
            assert!(wrong < 0.06, "{} and {}: {common}", names[i], names[j]);
        }
    }
}

#[test]
fn known_values_of_hydrogen() {
    let near = |a: f32, b: f32| assert!((a - b).abs() < 2e-4 * b.abs().max(1.0), "{a} is not {b}");
    let one = Orbital("1s");
    near(one.value(ORIGIN), 1.0 / PI.sqrt());
    near(one.value((0.0, 2.0, 0.0)), (-2.0_f32).exp() / PI.sqrt());
    // the second one is zero two radii away
    near(Orbital("2s").value((2.0, 0.0, 0.0)), 0.0);
    // z e^(-r/2) / (4 sqrt(2 pi))
    near(
        Orbital("2p_z").value((0.0, 1.0, 2.0)),
        2.0 * (-5.0_f32.sqrt() / 2.0).exp() / (4.0 * TAU.sqrt()),
    );
    // the signs are those of the names
    assert!(Orbital("2px").value(RIGHT) > 0.0 && Orbital("2p_y").value(UP) > 0.0);
    let xy = Orbital("3d_xy");
    assert!(xy.value((1.0, 1.0, 0.0)) > 0.0 && xy.value((-1.0, 1.0, 0.0)) < 0.0);
    assert!(Orbital("3dx2-y2").value(RIGHT) > 0.0 && Orbital("3dx2-y2").value(UP) < 0.0);
    // the chance by distance: all of it is 1, and the mean is that of the formula
    for (name, mean) in [
        ("1s", 1.5),
        ("2s", 6.0),
        ("2p_x", 5.0),
        ("3d_xy", 10.5),
        ("4s", 24.0),
    ] {
        let chance = Orbital(name).radial();
        let steps = (0..12_000).map(|i| (i as f32 + 0.5) * 0.01);
        let sums = steps.fold((0.0, 0.0), |s, r| {
            let p = chance(r) * 0.01;
            (s.0 + p, s.1 + p * r)
        });
        assert!((sums.0 - 1.0).abs() < 1e-3, "{name}: {}", sums.0);
        assert!((sums.1 - mean).abs() < 0.01 * mean, "{name}: {}", sums.1);
    }
}

/// The surface of `1s` is a ball, and what is inside is what it should be.
#[test]
fn the_surface_of_an_orbital() {
    let ball = Orbital("1s").unit(1.0).build();
    // the radius with 0.9 inside: 1 - e^(-2r)(1 + 2r + 2r^2)
    for p in &ball.children[0].points {
        assert!((p.length() - 2.661).abs() < 0.05, "{}", p.length());
    }
    assert!(ball.children[1].points.is_empty());
    // the two lobes are mirror images, and closed
    let p = Orbital("2p_z").build();
    assert!((p.length_over_dim(2) - 3.5).abs() < 0.02);
    let [up, down] = [0, 1].map(|i| &p.children[i]);
    assert!(up.points.iter().all(|p| p.z > 0.0) && down.points.iter().all(|p| p.z < 0.0));
    let height = [up, down].map(|v| v.length_over_dim(2));
    assert!((height[0] - height[1]).abs() < 0.01);
    for v in [up, down] {
        let fernim_core::item::Kind::Mesh(topology) = &v.kind else {
            panic!("that is not a mesh");
        };
        let mut sides = std::collections::HashMap::new();
        let mut volume = 0.0;
        for t in topology.triangles() {
            for k in 0..3 {
                *sides.entry((t[k], t[(k + 1) % 3])).or_insert(0) += 1;
            }
            let [a, b, c] = t.map(|i| v.points[i as usize]);
            volume += a.cross(b).dot(c) / 6.0;
        }
        // each side is also that of another triangle, the other way
        assert!(
            sides
                .iter()
                .all(|((a, b), n)| *n == 1 && sides.contains_key(&(*b, *a)))
        );
        assert!(volume > 0.0, "{volume}"); // its outside is out
    }
}

#[test]
fn hybrids_and_bonds() {
    let mix =
        |parts: [(f32, &str); 4]| Orbital::mix(parts.map(|(much, name)| (much, Orbital(name))));
    // the four of carbon have nothing in common
    let signs = [
        [1.0, 1.0, 1.0],
        [1.0, -1.0, -1.0],
        [-1.0, 1.0, -1.0],
        [-1.0, -1.0, 1.0],
    ];
    let four = signs.map(|[x, y, z]| mix([(1.0, "2s"), (x, "2p_x"), (y, "2p_y"), (z, "2p_z")]));
    let far = Vec3::ONE.normalize() * 4.0;
    let values = four.map(|o| o.value(-far).abs().max(o.value(far).abs()));
    assert!(values[1..].iter().all(|v| *v < values[0]), "{values:?}");
    // the chance of a mix by distance is 1 too
    let one = mix([(1.0, "2s"), (1.0, "2p_x"), (0.0, "2p_y"), (0.0, "2p_z")]).radial();
    let all: f32 = (0..4000).map(|i| one(i as f32 * 0.01) * 0.01).sum();
    assert!((all - 1.0).abs() < 1e-3);
    // two hydrogens: what they share is known, e^(-R)(1 + R + R^2/3)
    let r = 1.4_f32;
    let [a, b] = [-r / 2.0, r / 2.0].map(|x| Orbital("1s").at((x, 0.0, 0.0)));
    let bond = Orbital::mix([(1.0, a.clone()), (1.0, b.clone())]);
    let shared = (-r).exp() * (1.0 + r + r * r / 3.0);
    let expected = 2.0 * a.value(ORIGIN) / (2.0 + 2.0 * shared).sqrt();
    assert!((bond.value(ORIGIN) - expected).abs() < 2e-3);
    let anti = Orbital::mix([(1.0, a), (-1.0, b)]).build();
    assert!(anti.children.iter().all(|v| !v.points.is_empty()));
}

#[test]
fn clouds() {
    let cloud = Orbital("2p_x").unit(1.0).cloud(4000, &mut Random(2));
    let far: f32 = cloud.points.iter().map(|p| p.length()).sum::<f32>() / 4000.0;
    assert!((far - 5.0).abs() < 0.15, "{far}");
    // a third of the square is along each axis for a ball, and here 3/5 along its own
    let part = cloud.points.iter().map(|p| p.x * p.x / p.length_squared());
    assert!((part.sum::<f32>() / 4000.0 - 0.6).abs() < 0.02);
    let Paint::PerPoint(colors) = &cloud.fill.paint else {
        panic!("each dot has a color");
    };
    for (i, p) in cloud.points.iter().enumerate() {
        assert_eq!(colors[i] == BLUE, p.x > 0.0);
    }
    assert_eq!(cloud, Orbital("2p_x").unit(1.0).cloud(4000, &mut Random(2)));
}

#[test]
fn names_of_orbitals() {
    for wrong in [
        "", "s", "1p_x", "3f_z3", "2p", "2p_w", "0s", "12s", "3d_xyz",
    ] {
        assert!(wrong.parse::<Orbital>().is_err(), "{wrong}");
    }
    assert_eq!(Orbital("3d_z^2"), Orbital("3dz2"));
    let error = "2q".parse::<Orbital>().unwrap_err().to_string();
    assert!(error.contains("`2q`"));
}

/// The least and the greatest corner of all of its points.
fn corners(v: &VItem) -> (Vec3, Vec3) {
    let family = v.family();
    let mut points = family.iter().flat_map(|v| v.points.iter());
    let first = *points.next().unwrap();
    points.fold((first, first), |(a, b), p| (a.min(*p), b.max(*p)))
}

#[test]
fn a_cloud_is_where_its_surface_is() {
    let carbon = |name| Orbital(name).at((-2.0, 0.0, 0.0));
    let bond = [
        (0.5, carbon("2s")),
        (0.7, carbon("2p_x")),
        (1.0, Orbital("1s").at((2.0, 0.0, 0.0))),
    ];
    for (name, orbital) in [("2p_z", Orbital("2p_z")), ("bond", Orbital::mix(bond))] {
        // how large a radius of Bohr is in each one
        let orbital = orbital.resolution(28);
        let one = orbital.clone().unit(1.0);
        let wide = |v: &VItem| {
            let (a, b) = corners(v);
            (b - a).x
        };
        let cloud = |o: &Orbital| o.cloud(3000, &mut Random(1));
        let surface = wide(&orbital.clone().build()) / wide(&one.clone().build());
        let dots = wide(&cloud(&orbital)) / wide(&cloud(&one));
        assert!(
            (surface - dots).abs() < 0.01 * surface,
            "{name}: {surface}, {dots}"
        );
        // most of the dots are inside of the surface, as `holds` says
        let (a, b) = corners(&one.clone().build());
        let dots = cloud(&one);
        let is_in = |p: &&Vec3| p.cmpge(a - 0.1).all() && p.cmple(b + 0.1).all();
        let inside = dots.points.iter().filter(is_in).count();
        assert!(inside > 2700, "{name}: {inside} of 3000");
    }
}
