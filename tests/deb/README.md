# Debian integration tests

These tests run the built Nala binary against real APT and dpkg state in a
disposable Debian Sid environment. Package fixtures use ordinary `DEBIAN/`
directories under `packages/` and are built into temporary `.deb` files.

- `run` checks text/JSON package and global policy against an installed-only
  status database, then checks that APT and Nala reject unsatisfiable dependency
  alternatives and select a valid fallback recommendation. It also checks local
  archive information against conflicting cached metadata, human size units,
  raw machine fields, unprivileged lookup and missing/corrupt archive errors.
  The only-upgrade cases compare installed, versioned and virtual targets with
  APT, skipping absent requests while allowing newly required dependencies.
  The build-dep cases compare installs and removals with APT for source and
  binary names, local source trees, and `.dsc` files. On APT 2.x the comparison
  uses `apt-get --only-source` for Nala's `src:` prefix.
- `history/run` exercises conversion, package lifecycle, replay, clearing, and
  failure handling against an offline APT repository and real dpkg state.
  It also checks build-dep history and automatic/manual marks, including
  `--assume-no` and `--download-only` runs.
- `term/run` installs the whiptail fixture in tmux, resizes the terminal while
  the dialog is open, and verifies that output resumes at column zero.

Run `just debtest`, `just history-test`, or `just term-test` from the
repository root. GitLab CI runs the same scripts against the packaged binary:
unoptimized on branches and optimized with LTO on tags.

The install bridge uses level-triggered polling so queued output and EOF stay
readable. It drains terminal output and checks the child exit status before
returning to history recording and post-install hooks.
Non-terminal stdin goes directly to the dpkg child, preserving piped input and
EOF. A conffile prompt without available input fails; explicit conffile options
still control whether locally modified files are kept or replaced. Interactive
terminal input continues through the PTY, including Ctrl-C and dialog input.

CI also reruns unit tests with a German locale and `tests/empty-apt.conf`,
which hides the builder's installed packages and APT indexes. Cache tests
must supply their own fixtures; output assertions must use translated labels.
Debian package builds run tests serially because APT and logging have global
state. To run the same check after a strict Debian build, reconfigure first
because `scripts/deb-build` restores the upstream lockfile:

```sh
dh_auto_configure --buildsystem cargo
LC_ALL=de_DE.UTF-8 APT_CONFIG="$PWD/tests/empty-apt.conf" \
  dh_auto_test --buildsystem cargo -- test -- --test-threads 1
```

Run `just sid` for an interactive Sid shell with Nala's strict Debian build
dependencies installed. Its `target` directory belongs to the source bind
mount, so `just deb-release` can perform a clean package build.
