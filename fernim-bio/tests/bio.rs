//! What genes say, what children may be, and that what is drawn is what it should.

use fernim_bio::{
    Dna, Phylogeny, PhylogenyHandleExt, Plant, Punnett, Strand, Wind, complement, transcribe,
    translate,
};
use fernim_core::prelude::*;

fn near(a: f32, b: f32, by: f32) {
    assert!((a - b).abs() <= by, "{a} is not {b}");
}

fn protein(gene: &str) -> String {
    translate(gene).iter().map(|a| a.letter()).collect()
}

#[test]
fn the_genetic_code() {
    // the start of human insulin, and the end of a gene
    assert_eq!(
        protein("ATGGCCCTGTGGATGCGCCTCCTGCCCCTGCTGGCG"),
        "MALWMRLLPLLA"
    );
    assert_eq!(protein("AUG UGA GGG"), "M");
    assert_eq!(protein("AUGGC"), "M");
    assert_eq!(protein(""), "");
    // how many ways there are to write each amino acid
    let mut ways = std::collections::BTreeMap::new();
    for a in "UCAG".chars() {
        for b in "UCAG".chars() {
            for c in "UCAG".chars() {
                let letters = protein(&format!("{a}{b}{c}"));
                *ways.entry(letters).or_insert(0) += 1;
            }
        }
    }
    assert_eq!(ways.len(), 21);
    let known = [
        ("L", 6),
        ("S", 6),
        ("R", 6),
        ("M", 1),
        ("W", 1),
        ("I", 3),
        ("", 3),
        ("G", 4),
    ];
    for (acid, n) in known {
        assert_eq!(ways[acid], n, "{acid:?}");
    }
    assert_eq!(translate("UGG")[0].short(), "Trp");
}

#[test]
fn strands() {
    assert_eq!(complement("AT GC"), "TACG");
    assert_eq!(complement(&complement("ATGGCAT")), "ATGGCAT");
    assert_eq!(transcribe("gattaca"), "GAUUACA");
    let strand = Strand("AUGGCU");
    assert_eq!(strand.root().children.len(), 6);
    near(strand.codon(0).x + strand.codon(1).x, 0.0, 1e-5);
    near(strand.codon(1).x - strand.codon(0).x, 3.0 * 0.68, 1e-5);
}

#[test]
#[should_panic(expected = "a base is A, C, G and T, or U in RNA, not 'X'")]
fn not_a_base() {
    let _ = Strand("ATX");
}

#[test]
#[should_panic(expected = "there is no codon 2")]
fn not_a_codon() {
    let _ = Strand("ATGATGA").codon(2);
}

/// The height of the ends of a pair, that of the upper strand first.
fn pair(dna: &Dna, i: usize) -> (f32, f32) {
    let halves = &dna.root().children[1].children[i].children;
    let end = |v: &VItem| v.points.last().unwrap().y;
    (end(&halves[0]), end(&halves[1]))
}

#[test]
fn a_helix() {
    let text = "ATGGCTTGGCACTAAATGGCT"; // 21: two turns
    let dna = Dna(text);
    assert_eq!(dna.bases(), text);
    near(pair(&dna, 10).0, 1.0, 1e-5);
    for i in 0..21 {
        let (a, b) = pair(&dna, i);
        near(a, -b, 1e-5);
        let turned = std::f32::consts::TAU * (i as f32 - 10.0) / 10.5;
        near(a, turned.cos(), 1e-4);
    }
    let ladder = Dna(text).ladder();
    assert!((0..21).all(|i| pair(&ladder, i) == (1.0, -1.0)));
    // each piece of a strand is behind or in front, and not both
    let pieces = |v: &VItem| {
        v.children
            .iter()
            .map(|p| p.points.is_empty())
            .collect::<Vec<_>>()
    };
    let root = dna.root();
    let (behind, front) = (pieces(&root.children[0]), pieces(&root.children[2]));
    assert!(behind.iter().zip(&front).all(|(a, b)| a != b));
    let hidden = behind.iter().filter(|b| **b).count();
    near(hidden as f32 / behind.len() as f32, 0.5, 0.05);
}

#[test]
fn a_helix_unwinds_where_it_is() {
    let mut sc = Scene::new(SceneConfig::default());
    let dna = Dna("ATGGCTTGGCA").scale(0.5).shift(UP * 2.0).on(&mut sc);
    sc.play(Wind(dna, 0.0).turns(1.0));
    let now = sc.get(dna);
    for i in 0..11 {
        let (a, b) = pair(now, i);
        near(a, 2.5, 1e-4);
        near(b, 1.5, 1e-4);
    }
    sc.play(Wind(dna, 1.0).turns(0.5));
    near(pair(sc.get(dna), 5).0, 1.5, 1e-4);
}

#[test]
fn two_genes() {
    let square = Punnett("AaBb", "AaBb");
    let shown: Vec<(String, usize)> = square.phenotypes();
    let shown: Vec<(&str, usize)> = shown.iter().map(|(a, n)| (&a[..], *n)).collect();
    assert_eq!(shown, [("AB", 9), ("Ab", 3), ("aB", 3), ("ab", 1)]);
    assert_eq!(square.genotypes().len(), 9);
    assert_eq!(square.root().children.len(), 4 + 4 + 16);
    let test = Punnett("Aa", "aa");
    assert_eq!(
        test.genotypes(),
        [("Aa".to_string(), 2), ("aa".to_string(), 2)]
    );
    // it does not matter how a parent is written
    assert_eq!(Punnett("aA", "aa").genotypes().len(), 2);
}

#[test]
#[should_panic(expected = "two parents have the same genes")]
fn parents_with_other_genes() {
    let _ = Punnett("Aa", "Bb");
}

const APES: &str = "(((Human:6,Chimpanzee:6):2,Gorilla:8)African_apes:5,Orangutan:13);";

#[test]
fn a_tree() {
    let apes = Phylogeny(APES);
    assert_eq!(
        apes.leaves(),
        ["Human", "Chimpanzee", "Gorilla", "Orangutan"]
    );
    near(apes.distance("Human", "Chimpanzee"), 12.0, 1e-5);
    near(apes.distance("Human", "Orangutan"), 26.0, 1e-5);
    near(apes.distance("African apes", "Human"), 8.0, 1e-5);
    // all of them live now
    let end = |i: usize| *apes.root().children[i].points.last().unwrap();
    for leaf in [0, 1, 3, 5] {
        near(end(leaf).x, 3.5, 1e-4);
    }
    near(end(2).x, 3.5 - 7.0 * 6.0 / 13.0, 1e-4);
    // without lengths they end at the same place too
    let plain = Phylogeny("((A,B),(C,(D,E)))");
    for i in plain
        .root()
        .children
        .iter()
        .filter(|v| v.children.len() == 1)
    {
        near(i.points.last().unwrap().x, 3.5, 1e-4);
    }
    near(plain.distance("A", "E"), 5.0, 1e-5);
    let mut sc = Scene::new(SceneConfig::default());
    let apes = apes.on(&mut sc);
    let human = apes.branch(&sc, "Human");
    sc.play(human.anim().stroke(RED, 9.0));
    near(sc.get(apes).root().children[0].stroke.width, 9.0, 1e-5);
}

#[test]
fn a_text_that_is_not_a_tree() {
    for (text, expected) in [
        ("((A,B)", "a parenthesis is not closed at character 6"),
        (
            "(A,B))",
            "there is something that is not expected at character 5",
        ),
        ("(A,,B)", "there is no name at character 3"),
        ("(A:x,B)", "there is no length at character 3"),
        ("(A:-1,B)", "there is no length at character 3"),
        ("(A,B);C", "there is something after the end at character 6"),
        ("(A,B)(C,D)", "a comma is missing at character 5"),
        ("A", "there is only one name at character 0"),
        ("", "there is no name at character 0"),
    ] {
        let error = std::panic::catch_unwind(|| Phylogeny(text)).unwrap_err();
        let error = error.downcast_ref::<String>().unwrap();
        assert!(error.contains(expected), "{text}: {error}");
    }
}

#[test]
fn plants() {
    // the first L-system, that of algae: as many letters as the numbers of Fibonacci
    let algae = |n| Plant("A").rule('A', "AB").rule('B', "A").steps(n).text();
    assert_eq!(algae(3), "ABAAB");
    let lengths: Vec<usize> = (0..8).map(|n| algae(n).len()).collect();
    assert_eq!(lengths, [1, 2, 3, 5, 8, 13, 21, 34]);

    // three sides of Koch, which are closed
    let koch = Plant("F--F--F").rule('F', "F+F--F+F").angle(60.0).steps(3);
    let line = &koch.root().children[0];
    assert_eq!(line.points.len() / 4, 3 * 64);
    assert!(line.points[0].distance(*line.points.last().unwrap()) < 1e-3);
    near(line.height(), 6.0, 1e-3);

    // a branch starts where it left the trunk
    let one = Plant("F[+F]F").angle(90.0);
    assert_eq!(one.root().children.len(), 2);
    let (trunk, branch) = (&one.root().children[0], &one.root().children[1]);
    assert_eq!(trunk.subpath_ranges().len(), 2);
    near(branch.points[0].y, 0.0, 1e-4);
    assert!(branch.points[3].x < branch.points[0].x - 1.0);
}

#[test]
#[should_panic(expected = "grows to more than")]
fn a_plant_that_is_too_large() {
    let _ = Plant("F").rule('F', "FFFFFFFF").steps(9);
}
