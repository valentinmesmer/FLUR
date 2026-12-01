// SPDX-License-Identifier: MIT

//! Identifier newtypes.
//!
//! Every entity id is a distinct type over [`Uuid`] so that a `ResidentId`
//! can never be passed where a `TenantId` is expected. All ids serialize as a
//! plain UUID string, map to a PostgreSQL `uuid` column and display in the
//! hyphenated form.

use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

macro_rules! id_type {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(
            Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord,
            Serialize, Deserialize, sqlx::Type, JsonSchema, ToSchema,
        )]
        #[serde(transparent)]
        #[sqlx(transparent)]
        #[schema(value_type = String, format = Uuid)]
        pub struct $name(Uuid);

        impl $name {
            /// Generates a new random (v4) id.
            #[must_use]
            pub fn new() -> Self {
                Self(Uuid::new_v4())
            }

            /// Wraps an existing UUID.
            #[must_use]
            pub const fn from_uuid(uuid: Uuid) -> Self {
                Self(uuid)
            }

            /// Returns the underlying UUID.
            #[must_use]
            pub const fn as_uuid(&self) -> Uuid {
                self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(&self.0, f)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($name), self.0)
            }
        }

        impl FromStr for $name {
            type Err = uuid::Error;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Uuid::parse_str(s).map(Self)
            }
        }

        impl From<Uuid> for $name {
            fn from(uuid: Uuid) -> Self {
                Self(uuid)
            }
        }

        impl From<$name> for Uuid {
            fn from(id: $name) -> Uuid {
                id.0
            }
        }
    };
}

id_type!(
    /// Identifier of a tenant (a flat / shared household).
    TenantId
);
id_type!(
    /// Identifier of an application user (an identity from the IdP).
    UserId
);
id_type!(
    /// Identifier of a resident (a person living in the flat; not the same as a user).
    ResidentId
);
id_type!(
    /// Identifier of a module instance.
    InstanceId
);
id_type!(
    /// Identifier of a paired kiosk device.
    KioskId
);
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_and_parses_hyphenated_uuid() {
        let id = TenantId::new();
        let text = id.to_string();
        assert_eq!(text.len(), 36);
        assert_eq!(text.parse::<TenantId>().unwrap(), id);
    }

    #[test]
    fn serializes_as_plain_string() {
        let uuid = Uuid::parse_str("67e55044-10b1-426f-9247-bb680e5fe0c8").unwrap();
        let id = ResidentId::from_uuid(uuid);
        assert_eq!(
            serde_json::to_string(&id).unwrap(),
            "\"67e55044-10b1-426f-9247-bb680e5fe0c8\""
        );
        let back: ResidentId =
            serde_json::from_str("\"67e55044-10b1-426f-9247-bb680e5fe0c8\"").unwrap();
        assert_eq!(back, id);
    }

    #[test]
    fn rejects_garbage() {
        assert!(serde_json::from_str::<InstanceId>("\"nope\"").is_err());
        assert!("nope".parse::<KioskId>().is_err());
    }

    #[test]
    fn debug_names_the_type() {
        let id = UserId::from_uuid(Uuid::nil());
        assert_eq!(
            format!("{id:?}"),
            "UserId(00000000-0000-0000-0000-000000000000)"
        );
    }
}
