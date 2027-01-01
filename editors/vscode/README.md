# Fernim snippets

Snippets for [fernim](https://github.com/thaleoo/fernim), which makes math animations written in
Rust. In a Rust file, write the first word and accept what VS Code offers:

| Write | For |
| --- | --- |
| `fscene` | a program with a scene |
| `f3d` | a scene with a surface, and a camera that goes around it |
| `fobject` | an object of your own, with `#[derive(Visual)]` |
| `fanim` | an animation of your own |
| `fredraw` | a `Redraw` that follows a tracker |
| `ftext` | text that is written |
| `fformula` | a formula that becomes another one |
| `faxes` | axes with a curve |
| `fcamera` | the camera goes to an item, and back |
| `fslide` | where a slide starts, with its notes |
| `flogo` | the logo of fernim |

`Tab` goes from each thing to fill in to the next one. A name that is several times is changed in all
of them at once.

All but `fscene` go in a file that has `use fernim::prelude::*;`, and those that play something go
inside a scene, where there is a `sc`. What `fcamera` looks at is an item that you have already, such
as the `curve` of `faxes`.
