# Snippets for VS Code and Zed

In a Rust file, write the first word, and accept what the editor offers:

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

[`vscode`](vscode) and [`zed`](zed) are an extension with them for each editor. To have them from
here:

**VS Code.** `npx @vscode/vsce package` in `editors/vscode` makes a `.vsix`, and
`code --install-extension fernim-snippets-0.1.0.vsix` installs it.

**Zed.** Run `zed: install dev extension` from the command palette, and choose the folder
`editors/zed`.

**Without an extension**, copy the file to the folder of your editor:

```sh
# VS Code, on Linux
mkdir -p ~/.config/Code/User/snippets
cp -n editors/vscode/snippets/rust.json ~/.config/Code/User/snippets/

# Zed, on Linux and macOS
mkdir -p ~/.config/zed/snippets
cp -n editors/zed/snippets/rust.json ~/.config/zed/snippets/
```

The folder of VS Code is `~/Library/Application Support/Code/User/snippets` on macOS and
`%APPDATA%\Code\User\snippets` on Windows. With `-n`, `cp` leaves alone a `rust.json` that is there
already: put these in it by hand. With the extension too, each one would be offered twice.

Both files are the same. `cargo test -p fernim --test snippets` checks that, and that what is in them
compiles.
