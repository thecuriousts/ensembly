use crate::Checked;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    Prepared,
    Submitted,
    Interview,
    Rejected,
    Withdrawn,
    SilentClosed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct LedgerRow {
    pub company: String,
    pub role: String,
    pub link: String,
    /// Optional application-form URL (e.g. `…/application`); `link` stays the canonical posting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub apply_url: Option<String>,
    pub status: Status,
    /// Absent, null, or blank on a row written before a sent status required a time.
    /// Readers do not invent a timestamp. A new append still requires a time or
    /// `submit_time_unknown: true`.
    #[serde(default)]
    pub submit_time: Option<String>,
    /// `true` when the application was sent but the time was never recorded (then `submit_time` is null). Absent otherwise; never `false`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub submit_time_unknown: Option<bool>,
    pub cv_version: String,
    /// Optional Linear issue id: `KSP-` plus digits. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ksp_id: Option<String>,
}

/// When a sent application went out. Read from `submit_time` and `submit_time_unknown`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubmitTime {
    Known(String),
    Unknown,
}

impl LedgerRow {
    /// `None` when the status was never sent and no time is recorded.
    pub fn submit_time(&self) -> Option<SubmitTime> {
        match (&self.submit_time, self.submit_time_unknown) {
            (Some(t), _) => Some(SubmitTime::Known(t.clone())),
            (None, Some(true)) => Some(SubmitTime::Unknown),
            (None, _) if allows_null_submit_time(self.status) => None,
            (None, _) => Some(SubmitTime::Unknown),
        }
    }
}

impl crate::wire::WireDecode for LedgerRow {}

impl Checked for LedgerRow {
    /// Legacy rows: an empty or missing time on a sent status reads as unknown. No time is invented.
    fn normalize(mut self) -> Self {
        if self
            .submit_time
            .as_deref()
            .is_some_and(|t| t.trim().is_empty())
        {
            self.submit_time = None;
        }
        if self.submit_time.is_none()
            && self.submit_time_unknown.is_none()
            && !allows_null_submit_time(self.status)
        {
            self.submit_time_unknown = Some(true);
        }
        self
    }

    fn check(&self) -> Result<(), String> {
        check_ksp_id(self.ksp_id.as_deref())?;
        check_row_submit_time(self)
    }
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Prepared => "prepared",
            Status::Submitted => "submitted",
            Status::Interview => "interview",
            Status::Rejected => "rejected",
            Status::Withdrawn => "withdrawn",
            Status::SilentClosed => "silent-closed",
        }
    }
}

impl Status {
    /// Map a hiring-mail watch status. Unknown values are an error, never a guess.
    pub fn from_watch_status(s: &str) -> Result<Status, String> {
        match s {
            "rejected" => Ok(Status::Rejected),
            "waiting" | "parked" => Ok(Status::Submitted),
            other => Err(format!(
                "watch status {other:?} has no ledger status; known: rejected, waiting, parked"
            )),
        }
    }
}

fn allows_null_submit_time(status: Status) -> bool {
    matches!(status, Status::Prepared | Status::Withdrawn)
}

fn reject_bad_unknown_flag(
    status: Status,
    time: Option<&str>,
    flag: Option<bool>,
) -> Result<(), String> {
    if flag == Some(false) {
        return Err("submit_time_unknown is either true or absent".into());
    }
    if time.is_some() && flag == Some(true) {
        return Err("submit_time_unknown: true needs submit_time null".into());
    }
    if time.is_none() && flag == Some(true) && allows_null_submit_time(status) {
        let name = status.as_str();
        return Err(format!(
            "submit_time_unknown is only for sent statuses; {name} already allows a null submit_time"
        ));
    }
    Ok(())
}

pub fn check_submit_time(t: &str) -> Result<(), String> {
    crate::url::check_submit_time(t)
}

/// Absent is valid. A present id is `KSP-` plus one or more digits.
pub fn check_ksp_id(id: Option<&str>) -> Result<(), String> {
    match id {
        None => Ok(()),
        Some(id) if ksp_id_well_formed(id) => Ok(()),
        Some(id) => Err(format!("ksp_id {id:?} does not match ^KSP-[0-9]+$")),
    }
}

fn ksp_id_well_formed(id: &str) -> bool {
    let Some(digits) = id.strip_prefix("KSP-") else {
        return false;
    };
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

pub fn check_row_submit_time(r: &LedgerRow) -> Result<(), String> {
    let time = r.submit_time.as_deref();
    reject_bad_unknown_flag(r.status, time, r.submit_time_unknown)?;
    if let Some(t) = time {
        return check_submit_time(t);
    }
    if r.submit_time_unknown == Some(true) || allows_null_submit_time(r.status) {
        Ok(())
    } else {
        let name = r.status.as_str();
        Err(format!(
            "submit_time is required when status is {name} (if it was never recorded, set submit_time_unknown: true)"
        ))
    }
}

#[cfg(test)]
#[derive(schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LedgerRowLine {
    #[serde(flatten)]
    _body: LedgerRow,
    #[serde(rename = "v")]
    _v: crate::version_one::VersionOne,
}
