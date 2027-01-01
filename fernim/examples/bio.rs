//! A double helix, a gene that becomes a protein, inheritance, a tree of apes and a plant that grows.
//!
//! cargo run --release -p fernim --features bio --example bio -- helix -q preview
//! cargo run --release -p fernim --features bio --example bio -- protein -q preview
//! cargo run --release -p fernim --features bio --example bio -- peas -q preview
//! cargo run --release -p fernim --features bio --example bio -- apes -q preview
//! cargo run --release -p fernim --features bio --example bio -- fern -q preview

use fernim::bio::*;
use fernim::prelude::*;

/// A ladder winds into a double helix, which turns.
#[scene]
fn helix(sc: &mut Scene) {
    let bases = "ATGGCTTGGCACTAAGCTTACGATCGGATCCA";
    let dna = Dna(bases).ladder().scale(0.95).on(sc);
    sc.play(FadeIn(dna));
    sc.play(Wind(dna, 1.0).duration(3.0));
    sc.play(Wind(dna, 1.0).turns(2.0).rate(linear).duration(6.0));
}

/// Each base of a gene is copied to RNA, and each three of them are one piece of a protein.
#[scene]
fn protein(sc: &mut Scene) {
    let gene = "ATGGCTTGGCACTAA";
    let dna = Strand(gene).shift(UP * 2.4).on(sc);
    let rna = Strand(&transcribe(gene)).shift(UP * 0.6).on(sc);
    let names = [("DNA", 2.4), ("RNA", 0.6)].map(|(name, y)| {
        Text(name)
            .font_size(32.0)
            .move_to(LEFT * 6.0 + UP * y)
            .on(sc)
    });
    sc.play((FadeIn(dna), FadeIn(names[0])));
    sc.play((
        LaggedStartMap(FadeIn, rna, 0.3).duration(3.0),
        FadeIn(names[1]),
    ));

    let acids = translate(gene);
    let mut before: Option<Handle<VItem>> = None;
    for (i, acid) in acids.iter().enumerate() {
        let at = sc.get(rna).codon(i);
        let frame = Rect(2.02, 0.76).stroke(WHITE, 5.0).move_to(at).on(sc);
        let bead = Circle(0.62)
            .fill(PURPLE, 1.0)
            .stroke(WHITE, 0.0)
            .move_to(at + DOWN * 2.2);
        let bead = bead.on(sc);
        let name = Text(acid.short())
            .font_size(30.0)
            .move_to(at + DOWN * 2.2)
            .on(sc);
        sc.play((
            Create(frame).duration(0.5),
            GrowFromCenter(bead),
            FadeIn(name),
        ));
        if let Some(before) = before {
            let link = Line(sc.get(before).center(), sc.get(bead).center());
            let link = link.stroke(WHITE, 6.0).z_index(-1).on(sc);
            sc.play((Create(link).duration(0.4), FadeOut(frame).duration(0.4)));
        } else {
            sc.play(FadeOut(frame).duration(0.4));
        }
        before = Some(bead);
    }
    sc.wait(1.0);
}

/// The two genes of the peas of Mendel: nine, three, three and one.
#[scene]
fn peas(sc: &mut Scene) {
    let square = Punnett("AaBb", "AaBb");
    let shown = square.phenotypes();
    let square = square.shift(LEFT * 2.2).on(sc);
    sc.play(LaggedStartMap(FadeIn, square, 0.12).duration(3.5));
    for (i, (genes, count)) in shown.iter().enumerate() {
        let text = Text(format!("{genes}: {count} of 16")).font_size(40.0);
        let text = text.move_to(RIGHT * 4.2 + UP * (1.5 - i as f32)).on(sc);
        sc.play(FadeIn(text).duration(0.5));
    }
    sc.wait(1.0);
}

/// How far apart we are from the other apes, in millions of years.
#[scene]
fn apes(sc: &mut Scene) {
    let tree = "((((Human:6.4,(Chimpanzee:2,Bonobo:2):4.4):2.4,Gorilla:8.8):6.5,Orangutan:15.3):4.9,Gibbon:20.2);";
    let tree = Phylogeny(tree).size(8.0, 5.4).shift(LEFT * 1.6).on(sc);
    sc.play(Create(tree).duration(3.0));
    let [human, chimpanzee] = ["Human", "Chimpanzee"].map(|name| tree.branch(sc, name));
    sc.play((human.anim().color(YELLOW), chimpanzee.anim().color(YELLOW)));
    let years = sc.get(tree).distance("Human", "Chimpanzee") / 2.0;
    let text = Text(format!("{years:.1} million years ago")).font_size(34.0);
    let text = text.color(YELLOW).to_edge(DL, 0.3).on(sc);
    sc.play(FadeIn(text));
    sc.wait(1.0);
}

/// Two rules, again and again.
#[scene]
fn fern(sc: &mut Scene) {
    let plant = Plant("X")
        .rule('X', "F+[[X]-X]-F[-FX]+X")
        .rule('F', "FF")
        .angle(25.0);
    let mut now = plant.clone().steps(1).on(sc);
    sc.play(Create(now).duration(0.8));
    for steps in 2..=6 {
        let next = plant.clone().steps(steps).on(sc);
        sc.play((FadeOut(now).duration(0.5), FadeIn(next).duration(0.5)));
        sc.wait(0.4);
        now = next;
    }
    sc.wait(1.0);
}

fn main() {
    fernim::run();
}
