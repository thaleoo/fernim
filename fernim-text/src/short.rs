//! The constructors without `::new`: `Tex("x")` is `Tex::new("x")`.
#![allow(non_snake_case)]

use crate::*;
use fernim_core::scene::IntoTarget;

macro_rules! short {
    ($($name:ident $([$($g:tt)*])? ($($arg:ident: $ty:ty),*) -> $out:ty;)*) => {$(
        #[doc = concat!("Short for [`", stringify!($name), "::new`].")]
        #[must_use = "it does nothing until it is played or added to a scene"]
        #[track_caller]
        pub fn $name $(<$($g)*>)? ($($arg: $ty),*) -> $out {
            <$out>::new($($arg),*)
        }
    )*};
}

short! {
    Tex (src: impl Into<String>) -> Tex;
    Text (src: impl Into<String>) -> Text;
    DecimalNumber (value: impl Into<f64>) -> DecimalNumber;
    AddTextLetterByLetter [T: HasPieces] (h: impl IntoTarget<Item = T>) -> AddTextLetterByLetter<T>;
    RemoveTextLetterByLetter [T: HasPieces] (
        h: impl IntoTarget<Item = T>
    ) -> RemoveTextLetterByLetter<T>;
    TransformMatchingStrings (
        a: impl IntoTarget<Item: HasPieces>,
        b: impl IntoTarget<Item: HasPieces>
    ) -> TransformMatchingStrings;
}
