//! From DNA to RNA, and from there to a protein.

/// The bases of a text of DNA or RNA, without spaces, in capitals.
#[track_caller]
pub(crate) fn bases(text: &str) -> Vec<char> {
    let mut out = Vec::new();
    for c in text.chars().filter(|c| !c.is_whitespace()) {
        let base = c.to_ascii_uppercase();
        assert!(
            matches!(base, 'A' | 'T' | 'U' | 'G' | 'C'),
            "fernim: a base is A, C, G and T, or U in RNA, not {c:?}"
        );
        out.push(base);
    }
    out
}

/// The base that is in front of another one in DNA.
pub(crate) fn pair(base: char) -> char {
    match base {
        'A' => 'T',
        'T' | 'U' => 'A',
        'G' => 'C',
        _ => 'G',
    }
}

/// The other strand of some DNA, base by base: what is in front of each one.
///
/// ```
/// assert_eq!(fernim_bio::complement("ATGC"), "TACG");
/// ```
///
/// # Panics
///
/// If there is something that is not a base, as [`transcribe`] and [`translate`].
#[track_caller]
pub fn complement(dna: &str) -> String {
    bases(dna).into_iter().map(pair).collect()
}

/// The RNA with the same message as this DNA: with U where it has T.
///
/// ```
/// assert_eq!(fernim_bio::transcribe("ATG TAA"), "AUGUAA");
/// ```
#[track_caller]
pub fn transcribe(dna: &str) -> String {
    let rna = |base| if base == 'T' { 'U' } else { base };
    bases(dna).into_iter().map(rna).collect()
}

/// An amino acid, one of the 20 that proteins are made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Acid(char);

/// The letter of each amino acid, that of three letters, and its name.
const ACIDS: [(char, &str, &str); 20] = [
    ('A', "Ala", "alanine"),
    ('R', "Arg", "arginine"),
    ('N', "Asn", "asparagine"),
    ('D', "Asp", "aspartic acid"),
    ('C', "Cys", "cysteine"),
    ('E', "Glu", "glutamic acid"),
    ('Q', "Gln", "glutamine"),
    ('G', "Gly", "glycine"),
    ('H', "His", "histidine"),
    ('I', "Ile", "isoleucine"),
    ('L', "Leu", "leucine"),
    ('K', "Lys", "lysine"),
    ('M', "Met", "methionine"),
    ('F', "Phe", "phenylalanine"),
    ('P', "Pro", "proline"),
    ('S', "Ser", "serine"),
    ('T', "Thr", "threonine"),
    ('W', "Trp", "tryptophan"),
    ('Y', "Tyr", "tyrosine"),
    ('V', "Val", "valine"),
];

/// What each three bases mean, with the first, the second and the third in the order U, C, A, G. A star is
/// where a protein ends.
const CODE: &[u8; 64] = b"FFLLSSSSYY**CC*WLLLLPPPPHHQQRRRRIIIMTTTTNNKKSSRRVVVVAAAADDEEGGGG";

impl Acid {
    fn row(self) -> (char, &'static str, &'static str) {
        let found = ACIDS.iter().find(|a| a.0 == self.0);
        found.copied().unwrap_or(ACIDS[0])
    }

    /// Its letter, such as `'M'`.
    pub fn letter(self) -> char {
        self.0
    }

    /// Its three letters, such as `"Met"`.
    pub fn short(self) -> &'static str {
        self.row().1
    }

    /// Its name, such as `"methionine"`.
    pub fn name(self) -> &'static str {
        self.row().2
    }
}

/// The protein of a gene, of DNA or of RNA: an amino acid for each three bases from the first one, up to
/// those where it ends. What is left at the end without three bases is not read.
///
/// ```
/// let acids = fernim_bio::translate("AUG UUU UAA GGG");
/// let letters: String = acids.iter().map(|a| a.letter()).collect();
/// assert_eq!(letters, "MF");
/// ```
#[track_caller]
pub fn translate(gene: &str) -> Vec<Acid> {
    let place = |base: &char| match base {
        'U' | 'T' => 0,
        'C' => 1,
        'A' => 2,
        _ => 3,
    };
    let bases = bases(gene);
    let codons = bases.chunks_exact(3);
    let letters = codons.map(|c| CODE[c.iter().fold(0, |sum, b| sum * 4 + place(b))] as char);
    letters
        .take_while(|letter| *letter != '*')
        .map(Acid)
        .collect()
}
