# Nala

Nala is a command-line front end for APT written in Rust. It uses
[`rust-apt`](https://gitlab.com/volian/rust-apt) to work directly with
`libapt-pkg`.

Before you confirm a transaction, Nala groups packages by action so you can
see what it will install, upgrade, or remove. It downloads packages in
parallel and keeps a transaction history you can review with `nala history`.

## Upgrading from Python Nala

Nala 0.18.0 replaced the Python implementation with Rust in Debian Sid.
If you kept a customized `/etc/nala/nala.conf`, follow the
[migration instructions](debian/NEWS) before running Nala. Nala reads
your existing transaction history automatically.

## Features

- Package discovery commands: `list`, `search`, `show`, and `policy`
- Transaction commands: `install`, `remove`, `autoremove`, `update`, and
  `upgrade`
- Upgrade modes for normal, safe, and full upgrades
- Exclusion support for upgrades with glob-style package patterns
- Local `.deb` installation and direct URL package ingestion
- Parallel package downloader with per-domain connection limits
- Hash verification for package downloads before installation
- Proxy support through APT acquire configuration
- Transaction summaries in full, simple, plain, or TUI-backed views
- Transaction history stored as per-entry JSON records
- History inspection, `undo`, `redo`, and targeted or full history clearing
- Mirror selection through `nala fetch`, including automatic and interactive
  TUI modes
- Machine-readable output for package info and policy views
- TOML configuration for Nala behavior, UI mode, units, color mode, and theme
- Shell completion for package names and local `.deb` paths through `clap_complete`
- Generated manpages from the Rust CLI

## Commands

Common command families:

```sh
nala update
nala upgrade
nala install ripgrep
nala install --only-upgrade ripgrep
nala build-dep nala
nala remove ripgrep
nala autoremove
```

`install --only-upgrade` skips requested packages that are not installed. New
dependencies required by an upgrade can still be installed.

`build-dep` accepts source or binary package names, `src:source-name`, explicit
versions (`source-name=version`), releases (`source-name/suite`), local `.dsc`
files and source directories containing `debian/control`. Repository lookups
require enabled, updated `deb-src` entries. `-t` selects the target release;
`--arch-only`, `--indep-only`, `-P profile1,profile2` and `-a host-architecture`
use APT's build-dependency policy. Cross-building requires binary repositories
for that architecture. Build dependencies are manual by default; set
`APT::Get::Build-Dep-Automatic=true` to mark new ones automatic.

Unlike other interactive transactions, `build-dep` only removes unused packages
when explicitly requested with `--autoremove` or APT's `AutomaticRemove` option.
Recommended packages are excluded, matching `apt-get build-dep`.

Package inspection:

```sh
nala list nala
nala search --names apt
nala show nala
nala show ./package.deb
nala policy nala
```

`show` (alias `info`) reads the requested archive's version and metadata. Text
sizes follow the configured units. `--machine` keeps raw Debian control fields:
`Installed-Size` in KiB and `Size` in bytes.

History:

```sh
nala history
nala history last
nala history undo last
nala history redo 12
nala history clear 12
nala history clear --all
```

Mirror selection:

```sh
nala fetch
nala fetch --auto
nala fetch --https-only --country US
```

Most transaction commands accept shared safety and behavior flags such as
`--download-only`, `--simple`, `--update`, `--no-update`, `--assume-yes`,
`--assume-no`, `--purge`, and `--allow-unauthenticated`.

Automatic removal remains enabled for interactive transactions. Under
`--assume-yes`, Nala skips implicit autoremove unless `--autoremove` is also
passed; the explicit `autoremove` and `autopurge` commands are unaffected.

Direct URL installs may include a trailing SHA-256 or SHA-512 digest:

```sh
nala install 'https://example.org/package.deb:HEX_DIGEST'
```

## Configuration

Nala reads a TOML configuration file. See [`nala.conf`](nala.conf) for the
current shape. The built-in defaults are used when the default file is absent;
an existing unreadable or invalid file is reported as an error instead of
being ignored.

Top-level configuration areas:

- `Nala`: transaction behavior such as auto remove, auto update, full upgrade,
  showing upgradable packages, simple summaries, and assume-yes defaults
- `Ui`: output mode and binary or decimal unit formatting
- `Color`: color mode and theme entries for package summaries, progress, and
  warnings

Command-line flags override configuration values for the current invocation.
APT options can be passed through with `-o KEY=VALUE`.
Nala inherits APT's `APT::Install-Recommends` and `APT::Install-Suggests` settings.
Explicit recommends/suggests flags take precedence over APT configuration and
`-o` overrides.

`Color.theme.Regular` and `Color.theme.Highlight` use `fg = "Reset"` by
default, following the terminal's foreground color on light and dark themes.
`Highlight` is bold; `Regular` uses `modifier = ""`. Both can be overridden
with named colors, 256-color indexes, or hex colors in `nala.conf`.

`Ui.mode` defaults to `"Auto"`, which uses enhanced inline views when the
terminal supports them. `"Tui"` enables the optional full-screen interfaces,
while `"Plain"` disables the enhanced terminal UI. `--tui` selects TUI mode for
the current invocation; `--no-tui` returns a configured TUI mode to automatic
inline behavior.

The Debian package manages `/etc/nala/nala.conf` as a conffile. On upgrade,
dpkg replaces an unmodified packaged file automatically and prompts before
replacing local changes. If the old file is kept, compare it with
`/etc/nala/nala.conf.dpkg-dist`; Nala rejects retired and unknown fields.

## Development

The Rust source lives in [`src/`](src/). The original Python source,
documentation, and screenshots are archived in [`legacy/python/`](legacy/python/).

Install system requirements first:

```sh
sudo apt-get install g++ libapt-pkg-dev pkgconf codespell
```

Build and test:

```sh
cargo build
cargo test -- --test-threads 1
```

Useful `just` targets:

```sh
just build
just test
just clippy
just fmt
just check
```

`just check` runs spellcheck, Clippy, `cargo audit`, and nightly rustfmt.
Install the audit tool with `cargo install cargo-audit --locked` or use
`just setup-dev`. CI audits the committed `Cargo.lock` before building packages.
Ubuntu builds use that lockfile. Debian builds resolve crates from Sid.

## Generated Files

The Rust build script generates manpages from the clap parser through
`clap_mangen`, keeping command documentation tied to the same parser that
powers the binary.

## Safety Notes

Package-changing commands require root privileges. Nala checks for root before
operations that modify the system, displays planned changes before committing
them, records applied transactions to history, and reports when the system marks
a reboot as required.

## Links

- Official repository: <https://gitlab.com/volian/nala>
- Issues: <https://gitlab.com/volian/nala/-/issues>
- Releases and package downloads: <https://gitlab.com/volian/nala/-/releases>
- Release workflow: [RELEASING.md](RELEASING.md)
