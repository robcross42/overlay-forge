use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use zeroize::{Zeroize, Zeroizing};

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ItemKind {
    Login,
    Note,
    Secret,
}

impl ItemKind {
    pub fn command(self) -> &'static str {
        match self {
            Self::Login => "password",
            Self::Note => "note",
            Self::Secret => "secret",
        }
    }
    pub fn fields(self) -> &'static [&'static str] {
        match self {
            Self::Login => &[
                "login",
                "email",
                "secondaryLogin",
                "password",
                "url",
                "note",
            ],
            Self::Note | Self::Secret => &["content"],
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ItemRef {
    pub kind: ItemKind,
    pub id: String,
}

impl ItemRef {
    pub fn validate(&self) -> Result<(), String> {
        uuid::Uuid::parse_str(&self.id)
            .map_err(|_| "Select a vault item with a valid Dashlane UUID.")?;
        Ok(())
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CredentialRef {
    pub item: ItemRef,
    pub field: String,
}

impl CredentialRef {
    pub fn validate(&self) -> Result<(), String> {
        self.item.validate()?;
        if !self.item.kind.fields().contains(&self.field.as_str()) {
            return Err("Select a supported field for this vault item.".into());
        }
        Ok(())
    }
}

// A closed consumer registry prevents renderer-supplied module names granting arbitrary access.
#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CredentialConsumer {
    GitHub,
}
impl CredentialConsumer {
    pub fn key(self) -> &'static str {
        match self {
            Self::GitHub => "github",
        }
    }
}

#[derive(Deserialize)]
#[serde(transparent)]
pub struct RawItem(pub BTreeMap<String, Option<String>>);
impl Drop for RawItem {
    fn drop(&mut self) {
        for value in self.0.values_mut().flatten() {
            value.zeroize();
        }
    }
}
impl RawItem {
    pub fn value(&self, field: &str) -> &str {
        self.0.get(field).and_then(Option::as_deref).unwrap_or("")
    }
    pub fn summary(&self, kind: ItemKind) -> Result<ItemSummary, String> {
        let item = ItemRef {
            kind,
            id: self.value("id").to_owned(),
        };
        item.validate()?;
        Ok(ItemSummary {
            item,
            title: self.value("title").chars().take(300).collect(),
            fields: kind
                .fields()
                .iter()
                .filter(|field| !self.value(field).is_empty())
                .map(|field| (*field).to_owned())
                .collect(),
        })
    }
    pub fn reveal(&self, reference: &CredentialRef) -> Result<Zeroizing<String>, String> {
        reference.validate()?;
        if self.value("id") != reference.item.id {
            return Err("The selected vault item is no longer available. Refresh the list.".into());
        }
        let value = self.value(&reference.field);
        if value.is_empty() {
            return Err("The selected item has no value in that field.".into());
        }
        Ok(Zeroizing::new(value.to_owned()))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemSummary {
    pub item: ItemRef,
    pub title: String,
    pub fields: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub items: Vec<ItemSummary>,
    pub matches: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultStatus {
    pub state: VaultState,
    pub message: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum VaultState {
    Ready,
    Locked,
    SignedOut,
}

impl VaultStatus {
    pub fn ready(&self) -> Result<(), String> {
        if self.state == VaultState::Ready {
            Ok(())
        } else {
            Err(self.message.into())
        }
    }
}
