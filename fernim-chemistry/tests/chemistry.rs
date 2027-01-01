//! Molecules against their known formulas and masses, how they are laid out, and reactions.

use fernim_chemistry::*;
use fernim_core::prelude::*;

const KNOWN: [(&str, &str, f64); 21] = [
    ("O", "H2O", 18.015),
    ("CCO", "C2H6O", 46.069),
    ("CC(=O)O", "C2H4O2", 60.052),
    ("c1ccccc1", "C6H6", 78.114),
    ("C1=CC=CC=C1", "C6H6", 78.114),
    ("CC(=O)Oc1ccccc1C(=O)O", "C9H8O4", 180.159),
    ("CN1C=NC2=C1C(=O)N(C(=O)N2C)C", "C8H10N4O2", 194.194),
    ("Cn1cnc2c1c(=O)n(C)c(=O)n2C", "C8H10N4O2", 194.194),
    ("c1ccc2ccccc2c1", "C10H8", 128.174),
    ("c1cc[nH]c1", "C4H5N", 67.091),
    ("c1ccncc1", "C5H5N", 79.102),
    ("c1ccsc1", "C4H4S", 84.136),
    ("C#N", "CHN", 27.026),
    ("O=C=O", "CO2", 44.009),
    ("OCC1OC(O)C(O)C(O)C1O", "C6H12O6", 180.156),
    ("OS(=O)(=O)O", "H2O4S", 98.072),
    ("[Na+].[Cl-]", "ClNa", 58.44),
    ("C1CC2CCC1C2", "C7H12", 96.173),
    ("CC(C)Cc1ccc(cc1)C(C)C(=O)O", "C13H18O2", 206.285),
    ("CC12CCC3C(CCC4=CC(=O)CCC34C)C1CCC2O", "C19H28O2", 288.431),
    ("C1CCC2(CC1)CCCC2", "C10H18", 138.254),
];

#[test]
fn formulas_and_masses() {
    for (smiles, formula, mass) in KNOWN {
        let molecule = Molecule(smiles);
        assert_eq!(molecule.formula(), formula, "{smiles}");
        assert!(
            (molecule.mass() - mass).abs() < 0.01,
            "{smiles}: {}",
            molecule.mass()
        );
    }
}

/// Where the atoms are, from the ends of the bonds, as no carbon has a letter.
fn ends(molecule: &Molecule) -> Vec<[Vec3; 2]> {
    let bonds = &molecule.root().children[0].children;
    let ends = |v: &VItem| {
        [
            v.children[0].points[0],
            *v.children[0].points.last().unwrap(),
        ]
    };
    bonds.iter().map(ends).collect()
}

#[test]
fn bonds_are_as_long_and_atoms_do_not_meet() {
    // only with carbons, so that no line is cut by a letter
    let all = [
        "CCCCCC",
        "CC(C)(C)C",
        "c1ccccc1",
        "c1ccc2ccccc2c1",
        "c1ccc2cc3ccccc3cc2c1",
        "CC(C)Cc1ccc(cc1)C(C)CC",
        "CC12CCC3C(CCC4=CC(C)CCC34C)C1CCC2C",
        "C1CCC2(CC1)CCCC2",
        "CC#CC",
        "C=C=C",
        "C1CC1C1CCC1",
        "CC1=C(C)C(C)=C(C)C(C)=C1C",
        "C1CCCCCCC1",
    ];
    for smiles in all {
        let molecule = Molecule(smiles).ink(WHITE);
        let mut at: Vec<Option<Vec3>> = vec![None; molecule.atoms().len()];
        for (bond, ends) in molecule.bonds().iter().zip(ends(&molecule)) {
            // those that are double out of a ring are at the side
            for (i, end) in bond.atoms.into_iter().zip(ends) {
                let there = at[i].get_or_insert(end);
                assert!(there.distance(end) < 0.16, "{smiles}: {i}");
            }
            let long = ends[0].distance(ends[1]);
            assert!((long - 1.0).abs() < 1e-3, "{smiles}: {bond:?} is {long}");
        }
        let at: Vec<Vec3> = at.into_iter().flatten().collect();
        for (i, a) in at.iter().enumerate() {
            for (j, b) in at.iter().enumerate().skip(i + 1) {
                assert!(
                    a.distance(*b) > 0.6,
                    "{smiles}: {i} and {j} are {}",
                    a.distance(*b)
                );
            }
        }
    }
}

/// A chain goes up and down, and what is around a triple bond is in a line.
#[test]
fn angles() {
    let chain = Molecule("CCCCC");
    let at: Vec<Vec3> = ends(&chain).iter().map(|e| e[1]).collect();
    let far = ends(&chain)[0][0].distance(at[3]);
    assert!((far - 2.0 * 3.0_f32.sqrt()).abs() < 1e-3, "{far}");
    let straight = Molecule("CC#CC");
    assert!(ends(&straight)[0][0].distance(ends(&straight)[2][1]) > 2.999);
}

#[test]
fn double_bonds_of_rings() {
    let double = |smiles| {
        let molecule = Molecule(smiles);
        let bonds = molecule.bonds().iter();
        bonds.filter(|b| b.kind == BondKind::Double).count()
    };
    assert_eq!(double("c1ccccc1"), 3);
    assert_eq!(double("c1ccc2ccccc2c1"), 5);
    assert_eq!(double("c1cc[nH]c1"), 2);
    assert_eq!(double("c1ccc(-c2ccccc2)cc1"), 6);
    assert_eq!(double("O=c1cc[nH]cc1"), 3);
    // no atom has two of them but for the ones that say so
    let naphthalene = Molecule("c1ccc2ccccc2c1");
    for i in 0..10 {
        let of = naphthalene.bonds().iter().filter(|b| b.atoms.contains(&i));
        assert_eq!(of.filter(|b| b.kind == BondKind::Double).count(), 1);
    }
}

#[test]
fn what_is_not_a_molecule() {
    for (smiles, why, at) in [
        ("", "there are no atoms", 1),
        ("CC(", "`(` without its `)`", 3),
        ("CC)", "`)` without its `(`", 3),
        ("C1CC", "a ring that is not closed", 2),
        ("C[Xx]", "that is not an atom", 2),
        ("C[Na", "`[` without its `]`", 2),
        ("CXC", "that is not an atom, or it goes in `[]`", 2),
        ("C11", "a ring needs three atoms", 3),
        ("C%1", "`%` takes two digits", 2),
        ("cé", "that is not an atom, or it goes in `[]`", 2),
        ("1C", "a ring starts at an atom", 1),
    ] {
        let error = smiles.parse::<Molecule>().unwrap_err().to_string();
        let want = format!("`{smiles}` is not a molecule in SMILES: {why}, at character {at}");
        assert_eq!(error, want);
    }
    assert!("c1cccc1".parse::<Molecule>().is_err());
}

#[test]
fn letters_and_charges() {
    let salt = Molecule("[Na+].[Cl-]");
    assert_eq!(salt.atoms()[0].charge, 1);
    let atoms = &salt.root().children[1].children;
    assert!(atoms[0].right().x < atoms[1].left().x);
    let plain = Molecule("CCO");
    let shown = |m: &Molecule| {
        m.root().children[1]
            .children
            .iter()
            .filter(|a| !a.children.is_empty())
            .count()
    };
    assert_eq!((shown(&plain), shown(&plain.clone().letters())), (1, 3));
    let small = plain.clone().bond_length(0.5);
    assert!((small.root().width() * 2.0 - plain.root().width()).abs() < 0.05);
    // a single carbon would be nothing
    assert_eq!(shown(&Molecule("C")), 1);
    let red = Molecule("CCO").colored();
    let oxygen = &red.root().children[1].children[2].children[0];
    let color = Element::new("O").color();
    assert!(
        oxygen
            .family()
            .iter()
            .any(|v| v.fill.paint.color() == color)
    );
}

#[test]
fn elements() {
    let of = Element::new;
    for (symbol, number, period, group) in [
        ("H", 1, 1, Some(1)),
        ("He", 2, 1, Some(18)),
        ("B", 5, 2, Some(13)),
        ("Sc", 21, 4, Some(3)),
        ("Ga", 31, 4, Some(13)),
        ("La", 57, 6, None),
        ("Yb", 70, 6, None),
        ("Lu", 71, 6, Some(3)),
        ("Hf", 72, 6, Some(4)),
        ("Au", 79, 6, Some(11)),
        ("Og", 118, 7, Some(18)),
    ] {
        let e = of(symbol);
        assert_eq!(
            (e.number(), e.period(), e.group()),
            (number, period, group),
            "{symbol}"
        );
    }
    for element in Element::all() {
        assert_eq!(
            element.shells().iter().sum::<usize>(),
            element.number(),
            "{element}"
        );
        // palladium is the only one without electrons in the shell of its row
        let rows = element.period() - usize::from(element.symbol() == "Pd");
        assert_eq!(element.shells().len(), rows, "{element}");
    }
    assert_eq!(of("Cu").shells(), [2, 8, 18, 1]);
    assert_eq!(of("U").shells(), [2, 8, 18, 32, 21, 9, 2]);
    assert_eq!(Element::find("Xx"), None);
    // no two of them in the same place
    let table = PeriodicTable();
    let at: Vec<Vec3> = table
        .root()
        .children
        .iter()
        .map(|c| c.children[0].center())
        .collect();
    assert_eq!(at.len(), 118);
    for (i, a) in at.iter().enumerate() {
        assert!(
            at[i + 1..].iter().all(|b| a.distance(*b) > 0.7),
            "{}",
            i + 1
        );
    }
    assert!(
        table.root().width() < 13.1 && table.root().height() < 7.6,
        "{}",
        table.root().height()
    );
}

#[test]
fn reactions() {
    for (text, balanced) in [
        ("H2 + O2 -> H2O", "2 H2 + O2 -> 2 H2O"),
        ("Fe + O2 -> Fe2O3", "4 Fe + 3 O2 -> 2 Fe2O3"),
        ("C2H6O + O2 -> CO2 + H2O", "C2H6O + 3 O2 -> 2 CO2 + 3 H2O"),
        (
            "CO2 + H2O -> C6H12O6 + O2",
            "6 CO2 + 6 H2O -> C6H12O6 + 6 O2",
        ),
        (
            "Al + CuSO4 -> Al2(SO4)3 + Cu",
            "2 Al + 3 CuSO4 -> Al2(SO4)3 + 3 Cu",
        ),
        (
            "KMnO4 + HCl -> KCl + MnCl2 + H2O + Cl2",
            "2 KMnO4 + 16 HCl -> 2 KCl + 2 MnCl2 + 8 H2O + 5 Cl2",
        ),
        (
            "MnO4^- + Fe^2+ + H^+ -> Mn^2+ + Fe^3+ + H2O",
            "MnO4^- + 5 Fe^2+ + 8 H^+ -> Mn^2+ + 5 Fe^3+ + 4 H2O",
        ),
    ] {
        let reaction: Reaction = text.parse().unwrap();
        let done = reaction.balanced().unwrap();
        assert_eq!(done.to_string(), balanced);
        assert!(done.is_balanced() && !reaction.is_balanced());
        assert_eq!(done.balanced().unwrap(), done);
    }
    let error = |text: &str| {
        text.parse::<Reaction>()
            .and_then(|r| r.balanced())
            .unwrap_err()
            .to_string()
    };
    assert_eq!(error("H2 -> O2"), "`H2 -> O2` cannot be balanced");
    assert!(error("C + O2 -> CO + CO2").contains("more than one way"));
    assert_eq!(error("H2 + O2"), "`H2 + O2` has no `->`");
    assert_eq!(
        error("H2 + Xx -> H"),
        "`Xx` is not a formula: there is no `Xx`"
    );
    assert_eq!(
        error("H2( -> H"),
        "`H2(` is not a formula: `(` without its `)`"
    );
    let sulfate: Formula = "SO4^2-".parse().unwrap();
    assert_eq!(
        (sulfate.charge(), sulfate.tex()),
        (-2, "\"SO\"_4^(2minus)".to_string())
    );
    // Typst takes all of them
    let all: Reaction = "MnO4^- + Ca(OH)2 -> Fe^3+".parse().unwrap();
    assert!(
        fernim_text::Tex::try_new(all.tex()).is_ok(),
        "{}",
        all.tex()
    );
}

#[test]
fn atoms_of_bohr() {
    let mut sc = Scene::new(SceneConfig::default());
    let atom = sc.add(BohrAtom("Cl"));
    let electrons = |k: usize| sc.get(atom).root().children[2].children[k].children.len();
    assert_eq!([0, 1, 2].map(electrons), [2, 8, 7]);
    let ion = BohrAtom::ion("Cl", &[2, 8, 8]);
    assert_eq!(ion.element(), Element::new("Cl"));
    assert_eq!(ion.root().children[2].children[2].children.len(), 8);
    sc.play(atom.electron(2, 0).anim().shift(UP));
    sc.play(atom.nucleus().anim().scale(1.2));
    sc.play(atom.shell(1).anim().stroke_color(RED));
}

#[test]
fn selenium_and_arsenic_in_a_ring() {
    for (smiles, formula) in [("c1cc[se]c1", "C4H4Se"), ("c1cc[as]cc1", "C5H5As")] {
        let molecule: Molecule = smiles.parse().unwrap();
        assert_eq!(molecule.formula(), formula, "{smiles}");
    }
}
