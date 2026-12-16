#!/usr/bin/env python3
"""Compare isolated build-dep plans with APT; never run a real transaction."""
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

nala = str(Path(sys.argv[1]).resolve())
arch = subprocess.check_output(["dpkg", "--print-architecture"], text=True).strip()
foreign = "amd64" if arch != "amd64" else "arm64"


def run(command, env):
    return subprocess.run(command, env=env, text=True, stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT, timeout=30)


with tempfile.TemporaryDirectory(prefix="nala-build-dep-") as temporary:
    base = Path(temporary)
    base.chmod(0o755)
    cases = [
        ("default", f"missing | builder (>= 2), native [{arch}]", []),
        ("arch-only", "builder", ["--arch-only"]),
        ("indep-only", "builder", ["--indep-only"]),
        ("profile", "builder, profile <stage1>, normal <!stage1>", ["-P", "stage1"]),
        ("virtual", "virtual-tool (>= 2)", []),
        ("automatic-autoremove", "builder", ["--autoremove"]),
        ("cross-build", f"builder, native [{foreign}]", ["-a", foreign]),
        ("source-releases", "builder", []),
        ("only-source", "builder", ["--only-source"]),
        ("missing", "nonexistent-build-tool", []),
        ("empty", "", []),
        ("malformed", "builder (>=", []),
    ]
    apt_major = int(subprocess.check_output(["apt-get", "--version"], text=True).split()[1].split('.')[0])
    if apt_major >= 3:
        cases.append(("solver-3.0", "builder", []))
    binaries = [("build-essential", "1", ""), ("builder", "2", "Depends: indirect\nRecommends: unwanted\n"),
                ("indirect", "1", ""), ("native", "1", ""), ("arch-tool", "1", ""),
                ("docs", "1", ""), ("profile", "1", ""), ("normal", "1", ""),
                ("provider", "2", "Provides: virtual-tool (= 2)\n"), ("unwanted", "1", ""),
                ("scope-output", "1+b1", "Source: scope-source (1)\n")]
    for name, depends, flags in cases:
        root = base / name
        repo = root / "repo"
        repo.mkdir(parents=True)
        root.chmod(0o755)
        repo.chmod(0o755)
        (root / "lists/partial").mkdir(parents=True)
        (root / "archives/partial").mkdir(parents=True)
        (root / "status").write_text(f"Package: old-conflict\nStatus: install ok installed\nArchitecture: {arch}\nVersion: 1\nDescription: fixture\n\n")
        (root / "extended_states").touch()
        (repo / "Packages").write_text("".join(
            f"Package: {package}\nVersion: {version}\nArchitecture: {foreign if name == 'cross-build' and package != 'build-essential' else arch}\n{extra}Filename: {package}.deb\nSize: 1\nSHA256: {'0' * 64}\nDescription: fixture\n\n"
            for package, version, extra in binaries))
        source = ("Package: scope-source\nBinary: scope-output\nVersion: 1\nArchitecture: any\nMaintainer: Fixture <fixture@example.invalid>\n"
                  + (f"Build-Depends: {depends}\n" if depends else "")
                  + f"Build-Depends-Indep: docs\nBuild-Depends-Arch: arch-tool\nBuild-Conflicts: old-conflict\nDirectory: .\nFiles:\n {'0' * 32} 1 fixture.dsc\n\n")
        (repo / "Sources").write_text(source)
        (root / "sources.list").write_text(f"deb [trusted=yes] file:{repo} ./\ndeb-src [trusted=yes] file:{repo} ./\n")
        if name == "source-releases":
            (repo / "Release").write_text(f"Suite: stable\nCodename: stable\nArchitectures: {arch}\n")
            next_repo = root / "next"
            next_repo.mkdir()
            (next_repo / "Release").write_text(f"Suite: next\nCodename: next\nArchitectures: {arch}\n")
            (next_repo / "Sources").write_text(source.replace("Version: 1\n", "Version: 2\n").replace("Build-Depends: builder", "Build-Depends: normal"))
            (next_repo / "Packages").write_text((repo / "Packages").read_text().replace("Version: 1+b1\n", "Version: 2+b1\n").replace("Source: scope-source (1)", "Source: scope-source (2)"))
            with (root / "sources.list").open("a") as output:
                output.write(f"deb [trusted=yes] file:{next_repo} ./\ndeb-src [trusted=yes] file:{next_repo} ./\n")
        config = root / "apt.conf"
        config.write_text(
            "".join(f'{key} "{value}";\n' for key, value in [
                ("Dir::State::status", root / "status"), ("Dir::State::extended_states", root / "extended_states"),
                ("Dir::State::lists", root / "lists"), ("Dir::Cache::archives", root / "archives"),
                ("Dir::Cache::pkgcache", ""), ("Dir::Cache::srcpkgcache", ""),
                ("Dir::Etc::sourcelist", root / "sources.list"), ("Dir::Etc::sourceparts", "-"),
                ("APT::Architecture", arch), ("APT::Solver", "internal"), ("APT::Sandbox::User", "root")])
            + '#clear APT::Build-Essential;\nAPT::Build-Essential { "build-essential"; };\n')
        if name == "automatic-autoremove":
            with config.open("a") as output:
                output.write('APT::Get::Build-Dep-Automatic "true";\nAPT::Get::AutomaticRemove "true";\n')
        if name == "cross-build":
            with config.open("a") as output:
                output.write(f'APT::Architectures {{ "{arch}"; "{foreign}"; }};\n')
        if name == "solver-3.0":
            with config.open("a") as output:
                output.write('APT::Solver "3.0";\n')
        env = dict(os.environ, APT_CONFIG=str(config), LC_ALL="C.UTF-8")
        updated = run(["apt-get", "update", "-qq"], env)
        assert updated.returncode == 0, updated.stdout
        targets = ["scope-source", "src:scope-source", "scope-output", "scope-source=1",
                   f"scope-output:{foreign if name == 'cross-build' else arch}"]
        # Local source trees and .dsc files use the same libapt parser.
        tree = root / "tree"
        (tree / "debian").mkdir(parents=True)
        control = source.replace("Package: scope-source", "Source: scope-source", 1)
        # Source trees normally carry the version in debian/changelog.
        tree_control = control.replace("Version: 1\n", "")
        (tree / "debian/control").write_text(tree_control + "Package: scope-output\nArchitecture: any\nDescription: fixture\n")
        dsc = root / "fixture.dsc"
        dsc.write_text(control)
        targets.extend([str(tree), str(dsc)])
        requests = [(target, flags) for target in targets]
        if name == "source-releases":
            requests.extend((target, flags) for target in ["scope-source/stable", "scope-source/next", "scope-output/stable", "scope-output=2"])
            requests.append(("scope-source", ["-t", "stable"]))
        for target, target_flags in requests:
            apt_target = target
            apt_flags = [flag for flag in target_flags if flag != "--autoremove"]
            # APT 2.x needs --only-source for Nala's src: shorthand.
            if apt_major < 3 and target.startswith("src:"):
                apt_target = target.removeprefix("src:")
                if "--only-source" not in apt_flags:
                    apt_flags.append("--only-source")
            apt = run(["apt-get", "-s", "build-dep", apt_target, *apt_flags], env)
            result = run([nala, "--no-tui", "--color", "never", "build-dep", "--no-update",
                          "--simple", "--assume-no", target, *target_flags], env)
            assert result.returncode == 1, (name, target, result.stdout)
            if apt.returncode:
                assert "User refused confirmation" not in result.stdout, (name, target, result.stdout, apt.stdout)
                assert "Nothing to do." not in result.stdout, (name, target, result.stdout, apt.stdout)
                continue
            if target == str(tree):
                assert "Installing build dependencies for scope-source\n" in result.stdout, result.stdout
            expected = set(re.findall(r"^(Inst|Remv) (\S+)", apt.stdout, re.M))
            actual = set()
            for heading, packages in re.findall(r"^(Install|Remove|Upgrade|Downgrade): \d+\n  ([^\n]+)", result.stdout, re.M):
                action = "Remv" if heading == "Remove" else "Inst"
                actual.update((action, package) for package in packages.split(", "))
            assert actual == expected, (name, target, expected, actual, result.stdout, apt.stdout)
            assert "User refused confirmation" in result.stdout, result.stdout
        print(f"PASS: build-dep {name}: APT plan, source/binary names, version, .dsc and source tree")
