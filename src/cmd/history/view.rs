use std::collections::HashMap;

use time::format_description::well_known::Rfc3339;
use time::macros::format_description;
use time::{OffsetDateTime, UtcOffset};

use super::model::HistoryEntry;
use crate::cmd::Operation;
use crate::config::Config;
use crate::libnala::PackageTransition;
use crate::tui::summary::SummaryRow;
use crate::{t, table};

impl HistoryEntry {
	/// Formats a stored UTC timestamp for local display, or returns the raw value.
	pub(super) fn format_timestamp(timestamp: &str) -> String {
		let format = format_description!(
			"[year]-[month]-[day] [hour]:[minute]:[second] \
			 [offset_hour sign:mandatory]:[offset_minute]"
		);
		OffsetDateTime::parse(timestamp, &Rfc3339)
			.ok()
			.and_then(|date| date.checked_to_offset(UtcOffset::local_offset_at(date).ok()?))
			.and_then(|date| date.format(format).ok())
			.unwrap_or_else(|| timestamp.to_string())
	}

	/// Builds the plain history list table from stored entries.
	pub(super) fn list_table(entries: &[Self]) -> comfy_table::Table {
		let headers = [
			t!("history-id"),
			t!("history-command"),
			t!("history-date-time"),
			t!("history-requested-by"),
			t!("history-altered"),
		];
		let header_refs = headers.iter().map(String::as_str).collect::<Vec<_>>();
		let mut table = table::get_table(&header_refs);

		for entry in entries {
			let date_time = Self::format_timestamp(&entry.started_at);
			let altered = entry.altered().count();
			let row: Vec<&dyn std::fmt::Display> = vec![
				&entry.id,
				&entry.command,
				&date_time,
				&entry.requested_by,
				&altered,
			];
			table.add_row(row);
		}

		table
	}

	/// Regroups the stored package rows by operation for display.
	pub(super) fn grouped_packages(&self) -> HashMap<Operation, Vec<&PackageTransition>> {
		let mut pkg_set: HashMap<Operation, Vec<&PackageTransition>> = HashMap::new();

		for pkg in &self.packages {
			pkg_set.entry(pkg.operation).or_default().push(pkg);
		}

		pkg_set
	}

	/// Prints a plain-text detail view for this history entry.
	pub(super) fn print_detail(&self, config: &Config) {
		let requested_targets = if self.requested_targets.is_empty() {
			t!("none")
		} else {
			self.requested_targets.join(", ")
		};

		println!("{}: {}", t!("history-id"), self.id);
		println!("{}: {}", t!("history-status"), self.status.label());
		println!("{}: {}", t!("history-command"), self.command);
		println!(
			"{}: {}",
			t!("history-requested-by"),
			self.requested_by
		);
		println!(
			"{}: {}",
			t!("history-started"),
			Self::format_timestamp(&self.started_at)
		);
		println!(
			"{}: {}",
			t!("history-finished"),
			Self::format_timestamp(&self.finished_at)
		);
		println!(
			"{}: {requested_targets}",
			t!("history-targets")
		);
		println!("{}: {}", t!("history-altered"), self.altered().count());

		let pkg_set = self.grouped_packages();
		if pkg_set.is_empty() {
			return;
		}

		for operation in Operation::to_vec() {
			let Some(packages) = pkg_set.get(&operation) else {
				continue;
			};
			let rows = packages
				.iter()
				.map(|package| SummaryRow::new(package))
				.collect::<Vec<_>>();

			println!();
			println!("{} ({})", operation.label(), packages.len());

			let mut table = table::get_table(&rows[0].headers());

			table.add_rows(rows.iter().map(|row| row.items(config)));
			println!("{table}");
		}
	}
}
