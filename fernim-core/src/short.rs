//! The constructors without `::new`: `Circle(1.0)` is `Circle::new(1.0)`.
//!
//! Each one is declared in the module that defines its type, so that whatever `use` gives
//! the type also gives the function.

macro_rules! short {
    ($(
        $(#[must_use = $unused:literal])?
        $name:ident $([$($g:tt)*])? ($($arg:ident: $ty:ty),*) -> $out:ty;
    )*) => {$(
        #[doc = concat!("Short for [`", stringify!($name), "::new`].")]
        #[allow(non_snake_case)]
        #[track_caller]
        #[must_use = $crate::short::unused!($($unused)?)]
        pub fn $name $(<$($g)*>)? ($($arg: $ty),*) -> $out {
            <$out>::new($($arg),*)
        }
    )*};
}
pub(crate) use short;

/// The message for a function whose result is not used: its own, or the usual one.
macro_rules! unused {
    () => {
        "it does nothing until it is played or added to a scene"
    };
    ($own:literal) => {
        $own
    };
}
pub(crate) use unused;

/// Calls the macro `$each` with the names of the types of the tuples of 2 to 12.
macro_rules! tuples {
    ($each:ident) => {
        $each!(A, B);
        $each!(A, B, C);
        $each!(A, B, C, D);
        $each!(A, B, C, D, E);
        $each!(A, B, C, D, E, F);
        $each!(A, B, C, D, E, F, G);
        $each!(A, B, C, D, E, F, G, H);
        $each!(A, B, C, D, E, F, G, H, I);
        $each!(A, B, C, D, E, F, G, H, I, J);
        $each!(A, B, C, D, E, F, G, H, I, J, K);
        $each!(A, B, C, D, E, F, G, H, I, J, K, L);
    };
}
pub(crate) use tuples;
