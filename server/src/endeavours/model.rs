use super::{invalid, Result};
use serde::{Deserialize, Serialize};
use time::{macros::format_description, Date, PrimitiveDateTime};

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
pub enum Command {
    Read,
    Pending,
    Grant {
        email: String,
        enabled: bool,
    },
    Workspace {
        id: Option<String>,
        title: String,
        shared: bool,
        archived: bool,
    },
    Save {
        workspace: String,
        existing: Option<Version>,
        draft: Draft,
    },
    Snooze {
        item: Version,
    },
    Post {
        workspace: String,
        body: String,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Version {
    pub id: String,
    pub revision: i64,
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Task,
    Milestone,
    Event,
    Notice,
    Contact,
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Open,
    Started,
    Waiting,
    Done,
    Canceled,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    pub kind: Kind,
    pub title: String,
    pub planned: String,
    pub due: String,
    pub step: String,
    pub link: String,
    pub notes: String,
    pub status: Status,
    pub shared: bool,
}

pub fn title(value: &str) -> Result<&str> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > 160 || value.contains(char::is_control) {
        return Err(invalid("Enter a title of 1–160 characters."));
    }
    Ok(value)
}

// Local wall times and date-only values are stored without UTC conversion.
fn valid_date(value: &str) -> bool {
    match value.len() {
        0 => true,
        10 => Date::parse(value, format_description!("[year]-[month]-[day]")).is_ok(),
        16 => PrimitiveDateTime::parse(
            value,
            format_description!("[year]-[month]-[day]T[hour]:[minute]"),
        )
        .is_ok(),
        _ => false,
    }
}

impl Draft {
    pub fn family_contribution(&self) -> bool {
        matches!(self.kind, Kind::Event | Kind::Notice)
            && self.shared
            && self.notes.is_empty()
            && self.link.is_empty()
            && self.due.is_empty()
            && self.status == Status::Open
    }

    pub fn validate(&mut self) -> Result<()> {
        self.title = title(&self.title)?.to_owned();
        if self.step.chars().count() > 500 || self.notes.chars().count() > 4000 {
            return Err(invalid("Shorten the details or private notes."));
        }
        if !valid_date(&self.planned) || !valid_date(&self.due) {
            return Err(invalid("Check the date and time."));
        }
        if matches!(self.kind, Kind::Event | Kind::Notice) && self.planned.is_empty() {
            return Err(invalid("Choose a calendar date."));
        }
        if self.kind == Kind::Contact
            && (!self.planned.is_empty() || !self.due.is_empty() || self.status != Status::Open)
        {
            return Err(invalid("Contacts cannot be scheduled."));
        }
        if !self.link.is_empty() {
            let url = reqwest::Url::parse(self.link.trim())
                .map_err(|_| invalid("Enter an absolute HTTPS link."))?;
            if self.kind != Kind::Contact
                || self.link.len() > 2048
                || url.scheme() != "https"
                || !url.has_host()
                || !url.username().is_empty()
                || url.password().is_some()
            {
                return Err(invalid(
                    "Use a public HTTPS contact link without credentials.",
                ));
            }
            self.link = url.to_string();
        }
        Ok(())
    }
}
