use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::cli::HistorySelector;
use crate::config::Config;
use crate::libnala::{Operation, PackageTransition};
use crate::{t, util};

/// Schema version for on-disk package transaction history entries.
pub const HISTORY_SCHEMA_VERSION: u32 = 1;

/// Outcome state recorded for a stored history entry.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum HistoryStatus {
	#[default]
	Unknown,
	Applied,
}

impl HistoryStatus {
	pub fn label(self) -> String {
		match self {
			Self::Unknown => t!("unknown"),
			Self::Applied => t!("history-status-applied"),
		}
	}
}

/// Stored package transaction record written by the history command path.
#[derive(Debug, Serialize, Deserialize)]
pub struct HistoryEntry {
	pub schema_version: u32,
	pub id: u32,
	pub started_at: String,
	pub finished_at: String,
	pub status: HistoryStatus,
	pub requested_by: String,
	pub command: String,
	pub requested_targets: Vec<String>,
	pub(super) packages: Vec<PackageTransition>,
}

impl HistoryEntry {
	/// Builds a successful package transaction entry using the current CLI context.
	pub fn applied(
		config: &Config,
		id: u32,
		started_at: OffsetDateTime,
		packages: Vec<PackageTransition>,
	) -> anyhow::Result<Self> {
		let (uid, username) = util::get_user();
		Ok(Self {
			schema_version: HISTORY_SCHEMA_VERSION,
			id,
			started_at: started_at.format(&Rfc3339)?,
			finished_at: OffsetDateTime::now_utc().format(&Rfc3339)?,
			status: HistoryStatus::Applied,
			requested_by: format!("{username} ({uid})"),
			command: std::env::args().skip(1).collect::<Vec<String>>().join(" "),
			requested_targets: config
				.get_vec(crate::config::keys::PKG_NAMES)
				.cloned()
				.unwrap_or_default(),
			packages,
		})
	}

	/// Returns the package rows that changed system state.
	pub fn altered(&self) -> impl Iterator<Item = &PackageTransition> {
		self.packages
			.iter()
			.filter(|package| package.operation != Operation::Held)
	}

	/// Returns package rows supported by history undo and redo.
	pub(super) fn replayable(&self) -> impl Iterator<Item = &PackageTransition> {
		self.packages
			.iter()
			.filter(|package| package.operation.is_replayable())
	}

	/// Selects a stored history entry by durable transaction ID or the latest
	/// available record.
	pub fn find_selector<'a>(
		entries: &'a [Self],
		selector: &HistorySelector,
	) -> anyhow::Result<&'a Self> {
		match selector {
			HistorySelector::Last => entries
				.iter()
				.max_by_key(|entry| entry.id)
				.ok_or_else(|| anyhow::anyhow!(t!("history-empty"))),
			HistorySelector::Id(id) => entries
				.iter()
				.find(|entry| entry.id == *id)
				.ok_or_else(|| anyhow::anyhow!(t!("history-not-found", "id" => id))),
		}
	}
}
