use std::collections::HashSet;
use std::fmt::Write;
use std::path::Path;

use anyhow::{Result, bail, ensure};
use rust_apt::records::{BuildDepType, BuildDependency, SourceRecord};
use rust_apt::util::{cmp_versions, show_broken_pkg};
use rust_apt::{Cache, DepType};

use crate::cli::commands::BuildDep;
use crate::config::Config;
use crate::libnala::{cache_with_policy, validate_policy};
use crate::{debug, info, t};

fn select_source(
	cache: &Cache,
	config: &Config,
	request: &str,
	arch_only: bool,
) -> Result<SourceRecord> {
	let only_source =
		request.starts_with("src:") || config.apt.bool("APT::Get::Only-Source", false);
	let request_name = request.strip_prefix("src:").unwrap_or(request);
	let (name, release) = request_name.rsplit_once('/').map_or(
		(request_name, config.apt.find("APT::Default-Release", "")),
		|(name, release)| (name, release.to_string()),
	);
	let (name, requested_version) = name.split_once('=').unwrap_or((name, ""));
	ensure!(!name.is_empty(), "Invalid source package: {request}");
	ensure!(
		!name.contains(':') || cache.get(name).is_some(),
		"Unable to find package for the requested architecture: {name}"
	);
	let mut source_name = name.split(':').next().unwrap().to_string();
	let mut source_version = requested_version.to_string();
	if !only_source && let Some(package) = cache.get(name) {
		// Prefer exact versions, then APT's prefix matching, then the policy
		// candidate.
		let selected = [false, true].into_iter().find_map(|fuzzy| {
			package.versions().find(|version| {
				if name.contains(':') && requested_version.is_empty() && release.is_empty() {
					return true;
				}
				if !requested_version.is_empty() {
					return if fuzzy {
						version.version().starts_with(requested_version)
					} else {
						cmp_versions(version.version(), requested_version).is_eq()
					};
				}
				!release.is_empty()
					&& version.package_files().any(|file| {
						file.archive() == Some(release.as_str())
							|| file.codename() == Some(release.as_str())
					})
			})
		});
		ensure!(
			selected.is_some() || !name.contains(':'),
			"Unable to find the requested package version or release: {request}"
		);
		if let Some(version) = selected {
			source_name = version.source_name().to_string();
			source_version = version.source_version().to_string();
		} else if let Some(version) = package.candidate() {
			source_name = version.source_name().to_string();
			if source_version.is_empty() && version.source_version() != version.version() {
				source_version = version.source_version().to_string();
			}
		}
	}

	let records = cache.source_records()?;
	records.restart();
	let mut selected: Option<SourceRecord> = None;
	while let Some(record) =
		records.lookup(source_name.clone(), only_source || source_name != name)?
	{
		debug!(
			"Source match: {request}: {} {} against {source_name} {source_version}",
			record.package(),
			record.version()
		);
		if !source_version.is_empty() && !cmp_versions(&record.version(), &source_version).is_eq() {
			continue;
		}
		if requested_version.is_empty()
			&& !release.is_empty()
			&& !record.matches_release(cache, &release)
		{
			continue;
		}
		if selected
			.as_ref()
			.is_none_or(|best| cmp_versions(&record.version(), &best.version).is_gt())
		{
			selected = Some(SourceRecord {
				package: record.package(),
				version: record.version(),
				dependencies: record.build_dependencies(arch_only)?,
			});
		}
	}
	selected.ok_or_else(|| anyhow::anyhow!(t!("build-dep-source-missing", "package" => request)))
}

fn dependency_stanza(
	name: &str,
	arch: &str,
	dependencies: &[BuildDependency],
	indep_only: bool,
) -> String {
	let mut depends = String::new();
	let mut conflicts = String::new();
	for dep in dependencies {
		if indep_only
			&& matches!(
				dep.kind,
				BuildDepType::BuildDependArch | BuildDepType::BuildConflictArch
			) {
			continue;
		}
		let field = if matches!(
			dep.kind,
			BuildDepType::BuildConflict
				| BuildDepType::BuildConflictIndep
				| BuildDepType::BuildConflictArch
		) {
			&mut conflicts
		} else {
			&mut depends
		};
		field.push_str(&dep.package);
		if !dep.version.is_empty() {
			write!(field, " ({} {})", dep.comparison, dep.version).unwrap();
		}
		field.push_str(if dep.or_next { " | " } else { ", " });
	}
	let mut stanza = format!("Package: {name}\nVersion: 1\nArchitecture: {arch}\n");
	for (field, value) in [("Depends", depends), ("Conflicts", conflicts)] {
		if !value.is_empty() {
			writeln!(stanza, "{field}: {}", value.trim_end_matches(", ")).unwrap();
		}
	}
	stanza.push('\n');
	stanza
}

pub async fn build_dep(config: &mut Config, args: &BuildDep) -> Result<()> {
	config.apt.set("APT::Install-Recommends", "false");
	for (enabled, key) in [
		(args.arch_only, "APT::Get::Arch-Only"),
		(args.indep_only, "APT::Get::Indep-Only"),
		(args.only_source, "APT::Get::Only-Source"),
	] {
		if enabled {
			config.apt.set(key, "true");
		}
	}
	if let Some(arch) = &args.host_architecture {
		config.apt.set("APT::Get::Host-Architecture", arch);
	}
	if !args.build_profiles.is_empty() {
		config.apt.clear("APT::Build-Profiles");
		config.apt.set_vector(
			"APT::Build-Profiles",
			&args.build_profiles.iter().map(String::as_str).collect(),
		);
	}
	let native_arch = config.apt.find("APT::Architecture", "");
	let host_arch = config.apt.find("APT::Get::Host-Architecture", &native_arch);
	ensure!(
		!host_arch.is_empty()
			&& host_arch
				.chars()
				.all(|c| c.is_ascii_alphanumeric() || c == '-'),
		"Invalid host architecture: {host_arch}"
	);
	let arch_only = config.apt.bool("APT::Get::Arch-Only", false);
	let indep_only = config.apt.bool("APT::Get::Indep-Only", false);
	ensure!(
		!(arch_only && indep_only),
		"--arch-only and --indep-only cannot be combined"
	);

	let mut stanzas = String::new();
	let mut roots = Vec::new();
	{
		let cache = cache_with_policy(&[])?;
		// Architecture restrictions apply to the build host, not the running
		// machine.
		config.apt.set("APT::Architecture", &host_arch);
		let result = (|| -> Result<()> {
			for (index, request) in args.pkg_names.iter().enumerate() {
				let path = Path::new(request);
				let record = if path.is_dir() || request.ends_with(".dsc") {
					SourceRecord::from_file(request, arch_only)?
				} else {
					select_source(&cache, config, request, arch_only)?
				};
				let package = if record.version.is_empty() {
					record.package
				} else {
					format!("{} ({})", record.package, record.version)
				};
				info!("{}", t!("build-dep-selected", "package" => &package));
				let name = format!("nala-builddeps-{index}");
				ensure!(
					cache.get(&name).is_none(),
					"Reserved build-dependency package name exists: {name}"
				);
				stanzas.push_str(&dependency_stanza(
					&name,
					&host_arch,
					&record.dependencies,
					indep_only,
				));
				let release = request
					.rsplit_once('/')
					.filter(|_| !path.is_dir() && !request.ends_with(".dsc"))
					.map_or(String::new(), |(_, release)| release.to_string());
				roots.push((format!("{name}:{host_arch}"), release));
			}
			Ok(())
		})();
		config.apt.set("APT::Architecture", &native_arch);
		result?;

		let essentials = config
			.apt
			.find_vector("APT::Build-Essential")
			.into_iter()
			.filter(|name| !name.is_empty())
			.map(|package| BuildDependency {
				package,
				version: String::new(),
				comparison: String::new(),
				kind: BuildDepType::BuildDepend,
				or_next: false,
			})
			.collect::<Vec<_>>();
		let name = "nala-builddeps-essentials";
		ensure!(
			cache.get(name).is_none(),
			"Reserved build-dependency package name exists: {name}"
		);
		stanzas.push_str(&dependency_stanza(name, &native_arch, &essentials, false));
		roots.push((format!("{name}:{native_arch}"), String::new()));
	}

	let cache = Cache::with_package_records::<&str>(&[], &stanzas)?;
	validate_policy(&cache)?;
	for (name, release) in &roots {
		let root = cache
			.get(name)
			.ok_or_else(|| anyhow::anyhow!("Missing build-dependency root: {name}"))?;
		let version = root
			.versions()
			.next()
			.ok_or_else(|| anyhow::anyhow!("Missing build-dependency version: {name}"))?;
		if release.is_empty() {
			version.set_candidate();
		} else if !version.set_candidate_release(release)? {
			debug!(
				"Incomplete candidate selection for {name}/{release}; checking with the resolver"
			);
		}
	}
	{
		let _group = cache.depcache().action_group_guard();
		for (name, _) in &roots {
			let root = cache.get(name).unwrap();
			root.protect();
			if !root.mark_install(true, true) && !root.mark_install(false, true) {
				if let Some(broken) = show_broken_pkg(&cache, &root, false) {
					eprintln!("{broken}");
				}
				bail!("{}", t!("build-dep-unsatisfied"));
			}
		}
	}
	if let Err(error) = cache.resolve(true) {
		for package in cache.iter() {
			if let Some(broken) = show_broken_pkg(&cache, &package, false) {
				eprintln!("{broken}");
			}
		}
		return Err(error.into());
	}
	let automatic = config.apt.bool("APT::Get::Build-Dep-Automatic", false)
		|| config.apt.bool("APT::Get::Mark-Auto", false);
	for (name, _) in &roots {
		let root = cache.get(name).unwrap();
		if !automatic
			&& let Some(version) = root.install_version()
			&& let Some(groups) = version.depends_map().get(&DepType::Depends)
		{
			for dependency in groups.iter().flat_map(|group| group.iter()) {
				for version in dependency.all_targets() {
					let package = version.parent();
					if package
						.install_version()
						.is_some_and(|installed| installed == version)
					{
						package.mark_auto(false);
					}
				}
			}
		}
	}
	let transient = roots.into_iter().map(|(name, _)| name).collect::<Vec<_>>();
	crate::summary::commit_with_display_rows(cache, config, &HashSet::new(), &transient, |_| {
		Vec::new()
	})
	.await
}
