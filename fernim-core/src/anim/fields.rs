//! How the animations of the library say what they are in a file. Without the feature `files`,
//! nothing.

/// How the fields of an animation of the library are written: those that it always has, and then
/// those with a default, which are left out if they are that. The method of each of those that are
/// `checked` refuses what makes no sense.
macro_rules! fields {
    ($name:ident $([$($g:ident),+])? { $($key:literal: $field:ident),* $(,)? }
     $($opt:literal: $optional:ident = $default:expr),* $(,)? $(; checked $($check:ident),+)?) => {
        #[cfg(feature = "files")]
        impl $(<$($g: $crate::item::Visual),+>)? $crate::file::Fielded for $name $(<$($g),+>)? {
            const NAME: &'static str = stringify!($name);
            fn write(
                &self,
                to: &mut $crate::file::Fields,
            ) -> Result<(), $crate::file::NotSaved> {
                $(to.put($key, &self.$field)?;)*
                $(to.put_unless($opt, &self.$optional, &$default)?;)*
                Ok(())
            }
            fn read(from: &mut $crate::file::Fields) -> Result<Self, String> {
                let out = Self {
                    $($field: from.take($key)?,)*
                    $($optional: from.or($opt, $default)?,)*
                };
                $($(
                    let value = out.$check;
                    let out = out.$check(value);
                )+)?
                Ok(out)
            }
        }
    };
}
pub(crate) use fields;

/// Says how it is written, inside of the `impl Animation` of something with [`fields`].
macro_rules! written {
    () => {
        #[cfg(feature = "files")]
        fn written(&self) -> $crate::file::Written {
            $crate::file::write(self)
        }
    };
}
pub(crate) use written;

/// Says that an item goes to another state as its [`Interpolate`](crate::item::Interpolate) says,
/// inside of its `impl Item`.
macro_rules! mixed {
    () => {
        fn mixed(&self, other: &Self, t: f32) -> Option<Self> {
            Some($crate::item::Interpolate::interpolate(self, other, t))
        }
    };
}
pub(crate) use mixed;

/// Says how an item that is a [`Visual`](crate::item::Visual) is saved, inside of its `impl Item`.
macro_rules! saved_visual {
    () => {
        #[cfg(feature = "files")]
        fn saved(&self) -> Result<$crate::file::Description, $crate::file::NotSaved> {
            $crate::item::Visual::describe(self)
        }

        #[cfg(feature = "files")]
        fn drawn(&self) -> Option<&$crate::item::VItem> {
            Some($crate::item::Visual::root(self))
        }
    };
}
pub(crate) use saved_visual;
