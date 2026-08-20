# ilgi

A terminal git diff viewer. It shows a file list plus side-by-side old and new panes, with syntax highlighting. Vim motions and conventional keys (arrows, Home/End, PageUp/Down) both work.

## Prerequisites

- Rust (stable; this crate uses edition 2024, so a recent toolchain)
- `git` on your `PATH`

## Run

From a git repository:

```bash
cargo run
```

ilgi runs `git diff` in the current directory, so it shows **unstaged** working-tree changes. Untracked files are ignored. If there is nothing to show, the TUI still opens with **No changes**.

Quit with `q` or `Esc`.

Help and version (no TUI):

```bash
cargo run -- --help
cargo run -- --version
```

After a build, you can also run the binary directly:

```bash
.\target\debug\ilgi.exe
```

To install it on your `PATH`:

```bash
cargo install --path .
ilgi
```

## Navigation

Vim keys and conventional keys work at the same time. Counts apply to both (`10j` or `10` then Down).

| Action | Vim | Conventional |
| --- | --- | --- |
| Move | `h` `j` `k` `l` | arrows |
| Top / bottom | `gg` / `G` | Ctrl-Home / Ctrl-End |
| Line start / end | `0` `^` `$` | Home / End |
| Page | `Ctrl-f` / `Ctrl-b`, `J` / `K` | PageDown / PageUp, Space (down), Shift+Up / Shift+Down |
| Half page | `Ctrl-d` / `Ctrl-u` | |
| Words | `w` `b` `e` | |
| Next / previous hunk | `]c` / `[c` | |
| Switch panes | | Tab / Shift-Tab |
| Scroll focused pane | | mouse wheel |
| Quit | `q` | Esc |

## Tests

Run everything:

```bash
cargo test
```

Run one test by name (substring match):

```bash
cargo test no_args_reads_unstaged_working_tree_diff
```

Show `println!` / `eprintln!` output:

```bash
cargo test -- --nocapture
```

The git integration test creates a temporary repo and calls `git diff` with no extra arguments. If `git` is not on `PATH`, that test skips instead of failing.

## Lint

```bash
cargo clippy --all-targets
```

`--all-targets` covers the binary and tests.

## License

MIT. See [LICENSE](LICENSE).
