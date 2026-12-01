// SPDX-License-Identifier: MIT

//! Pure view-document rules (concept doc `views`, rules V1–V3, V7): no IO,
//! the facts about instances are passed in.

use std::collections::{HashMap, HashSet};

use flur_module_api::{InstanceId, ValidationErrors};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Size of a widget in cells of the four-column grid, named `<width>x<height>`; the module offers
/// some of them, each with its own level of detail.
// The old names (`small`, `medium`, `wide`, `large`, `full`) still read, so stored views keep
// working. To add a size: one variant and one line in `Size::cells`, plus the frontend `TILE_SIZES`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
pub enum Size {
    #[serde(rename = "1x1", alias = "small")]
    /// 1 x 1 cells.
    W1H1,
    #[default]
    #[serde(rename = "2x1", alias = "medium")]
    /// 2 x 1 cells.
    W2H1,
    #[serde(rename = "3x1")]
    /// 3 x 1 cells.
    W3H1,
    #[serde(rename = "4x1", alias = "wide")]
    /// 4 x 1 cells.
    W4H1,
    #[serde(rename = "1x2")]
    /// 1 x 2 cells.
    W1H2,
    #[serde(rename = "2x2", alias = "large")]
    /// 2 x 2 cells.
    W2H2,
    #[serde(rename = "3x2")]
    /// 3 x 2 cells.
    W3H2,
    #[serde(rename = "4x2", alias = "full")]
    /// 4 x 2 cells.
    W4H2,
}

impl Size {
    /// Width and height in cells of the four-column grid.
    #[must_use]
    pub const fn cells(self) -> (u8, u8) {
        match self {
            Self::W1H1 => (1, 1),
            Self::W2H1 => (2, 1),
            Self::W3H1 => (3, 1),
            Self::W4H1 => (4, 1),
            Self::W1H2 => (1, 2),
            Self::W2H2 => (2, 2),
            Self::W3H2 => (3, 2),
            Self::W4H2 => (4, 2),
        }
    }
}

/// Columns of the home screen grid on tablet and larger; below that every widget stands on its own row.
pub const GRID_COLUMNS: u8 = 4;

/// Highest row a widget may start in; far below any realistic layout.
pub const MAX_ROW: u16 = 200;

/// Kiosk color theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    /// Dark between `dark_from` and `dark_to`.
    #[default]
    Auto,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

/// One instance shown in a view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ViewItem {
    /// The instance (of this tenant).
    pub instance_id: InstanceId,
    /// Size of the widget; the module must offer it (the frontend knows the module).
    #[serde(default)]
    pub size: Size,
    /// Column (0-based) of the left edge on the four-column grid. Set together with `row`; without both
    /// the frontend places the widget after the others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub col: Option<u8>,
    /// Row (0-based) of the top edge on the grid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<u16>,
}

/// Kiosk display settings; only the tenant view has them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct KioskSettings {
    /// Color theme.
    #[serde(default)]
    pub theme: Theme,
    /// Start of the dark period, `HH:MM` in the tenant time zone.
    #[serde(default = "default_dark_from")]
    pub dark_from: String,
    /// End of the dark period, `HH:MM` in the tenant time zone.
    #[serde(default = "default_dark_to")]
    pub dark_to: String,
}

fn default_dark_from() -> String {
    "22:00".to_owned()
}

fn default_dark_to() -> String {
    "06:00".to_owned()
}

impl Default for KioskSettings {
    fn default() -> Self {
        Self {
            theme: Theme::Auto,
            dark_from: default_dark_from(),
            dark_to: default_dark_to(),
        }
    }
}

/// The document of a view.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ViewDocument {
    /// The widgets in display order.
    #[serde(default)]
    pub items: Vec<ViewItem>,
    /// Kiosk settings (tenant view only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kiosk: Option<KioskSettings>,
}

/// Which kind of view a document belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewKind {
    /// The tenant view (may carry kiosk settings).
    Tenant,
    /// A personal view.
    Personal,
}

/// Upper bound of items; far above any realistic flat.
pub const MAX_ITEMS: usize = 100;

/// What validation needs to know about the tenant's instances.
pub struct KnownInstances<'a> {
    /// Every instance of the tenant with its enabled flag.
    pub all: &'a HashMap<InstanceId, bool>,
    /// Instances already in the stored document: a disabled instance may stay
    /// (rule V2) but cannot be newly added (rule V1).
    pub already_in_view: &'a HashSet<InstanceId>,
}

fn valid_time(raw: &str) -> bool {
    let Some((hours, minutes)) = raw.split_once(':') else {
        return false;
    };
    raw.len() == 5
        && hours.parse::<u8>().is_ok_and(|h| h < 24)
        && minutes.parse::<u8>().is_ok_and(|m| m < 60)
}

fn check_positions(items: &[ViewItem], errors: &mut ValidationErrors) {
    let mut taken: HashSet<(u8, u16)> = HashSet::new();
    for (index, item) in items.iter().enumerate() {
        let (col, row) = match (item.col, item.row) {
            (None, None) => continue,
            (Some(col), Some(row)) => (col, row),
            _ => {
                errors.push(format!("items[{index}]"), "incomplete");
                continue;
            }
        };
        let (width, height) = item.size.cells();
        if col.saturating_add(width) > GRID_COLUMNS || row > MAX_ROW {
            errors.push(format!("items[{index}]"), "invalid");
            continue;
        }
        let cells: Vec<(u8, u16)> = (0..width)
            .flat_map(|dx| (0..u16::from(height)).map(move |dy| (col + dx, row + dy)))
            .collect();
        if cells.iter().any(|cell| taken.contains(cell)) {
            errors.push(format!("items[{index}]"), "overlap");
            continue;
        }
        taken.extend(cells);
    }
}

/// Validates a submitted document.
///
/// * V1 only instances of this tenant (unknown ids, including those of another tenant → `unknown_instance`) and only enabled ones (`instance_disabled`);
/// * V7 each instance at most once (`duplicate`);
/// * a position needs `col` and `row` together (`incomplete`), inside the grid (`invalid`) and may not overlap another positioned widget (`overlap`);
/// * `kiosk` only in the tenant view (`not_allowed`), times as `HH:MM` (`invalid`);
///
/// # Errors
/// All problems with their JSON paths.
pub fn validate(
    document: &ViewDocument,
    kind: ViewKind,
    known: &KnownInstances<'_>,
) -> Result<(), ValidationErrors> {
    let mut errors = ValidationErrors::new();
    if document.items.len() > MAX_ITEMS {
        errors.push("items", "too_many");
    }
    let mut seen = HashSet::new();
    for (index, item) in document.items.iter().enumerate() {
        let path = format!("items[{index}].instance_id");
        if !seen.insert(item.instance_id) {
            errors.push(path, "duplicate");
            continue;
        }
        match known.all.get(&item.instance_id) {
            None => errors.push(path, "unknown_instance"),
            Some(false) if !known.already_in_view.contains(&item.instance_id) => {
                errors.push(path, "instance_disabled");
            }
            Some(_) => {}
        }
    }
    check_positions(&document.items, &mut errors);
    if let Some(kiosk) = &document.kiosk {
        if kind == ViewKind::Personal {
            errors.push("kiosk", "not_allowed");
        } else {
            if !valid_time(&kiosk.dark_from) {
                errors.push("kiosk.dark_from", "invalid");
            }
            if !valid_time(&kiosk.dark_to) {
                errors.push("kiosk.dark_to", "invalid");
            }
        }
    }
    errors.into_result()
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn item(id: InstanceId) -> ViewItem {
        ViewItem {
            instance_id: id,
            size: Size::W2H1,
            col: None,
            row: None,
        }
    }

    fn check(
        items: Vec<InstanceId>,
        kiosk: Option<KioskSettings>,
        kind: ViewKind,
        known: &[(InstanceId, bool)],
        present: &[InstanceId],
    ) -> Vec<(String, String)> {
        let all: HashMap<_, _> = known.iter().copied().collect();
        let already: HashSet<_> = present.iter().copied().collect();
        let doc = ViewDocument {
            items: items.into_iter().map(item).collect(),
            kiosk,
        };
        match validate(
            &doc,
            kind,
            &KnownInstances {
                all: &all,
                already_in_view: &already,
            },
        ) {
            Ok(()) => Vec::new(),
            Err(e) => e
                .errors()
                .iter()
                .map(|e| (e.path.clone(), e.code.clone()))
                .collect(),
        }
    }

    #[test]
    fn accepts_enabled_known_instances_once() {
        let (a, b) = (InstanceId::new(), InstanceId::new());
        assert!(
            check(
                vec![a, b],
                None,
                ViewKind::Personal,
                &[(a, true), (b, true)],
                &[]
            )
            .is_empty()
        );
    }

    #[test]
    fn rejects_unknown_and_duplicates() {
        let (a, foreign) = (InstanceId::new(), InstanceId::new());
        let errors = check(
            vec![a, a, foreign],
            None,
            ViewKind::Tenant,
            &[(a, true)],
            &[],
        );
        assert_eq!(
            errors,
            [
                ("items[1].instance_id".into(), "duplicate".into()),
                ("items[2].instance_id".into(), "unknown_instance".into())
            ]
        );
    }

    #[test]
    fn a_disabled_instance_may_stay_but_not_be_added() {
        let a = InstanceId::new();
        assert!(check(vec![a], None, ViewKind::Tenant, &[(a, false)], &[a]).is_empty());
        assert_eq!(
            check(vec![a], None, ViewKind::Tenant, &[(a, false)], &[]),
            [(
                "items[0].instance_id".to_owned(),
                "instance_disabled".to_owned()
            )]
        );
    }

    #[rstest]
    #[case("22:00", true)]
    #[case("06:30", true)]
    #[case("24:00", false)]
    #[case("6:00", false)]
    #[case("22:60", false)]
    #[case("noon", false)]
    fn kiosk_times(#[case] value: &str, #[case] valid: bool) {
        let kiosk = KioskSettings {
            dark_from: value.to_owned(),
            ..KioskSettings::default()
        };
        assert_eq!(
            check(vec![], Some(kiosk), ViewKind::Tenant, &[], &[]).is_empty(),
            valid
        );
    }

    #[test]
    fn kiosk_settings_belong_to_the_tenant_view() {
        assert_eq!(
            check(
                vec![],
                Some(KioskSettings::default()),
                ViewKind::Personal,
                &[],
                &[]
            ),
            [("kiosk".to_owned(), "not_allowed".to_owned())]
        );
    }

    fn at(size: Size, col: Option<u8>, row: Option<u16>) -> ViewItem {
        ViewItem {
            instance_id: InstanceId::new(),
            size,
            col,
            row,
        }
    }

    fn positions(items: Vec<ViewItem>) -> Vec<(String, String)> {
        let all: HashMap<_, _> = items.iter().map(|i| (i.instance_id, true)).collect();
        let already = HashSet::new();
        let doc = ViewDocument { items, kiosk: None };
        match validate(
            &doc,
            ViewKind::Personal,
            &KnownInstances {
                all: &all,
                already_in_view: &already,
            },
        ) {
            Ok(()) => Vec::new(),
            Err(e) => e
                .errors()
                .iter()
                .map(|e| (e.path.clone(), e.code.clone()))
                .collect(),
        }
    }

    #[test]
    fn small_medium_and_wide_may_each_stand_on_their_own_row() {
        assert!(
            positions(vec![
                at(Size::W1H1, Some(3), Some(0)),
                at(Size::W2H1, Some(1), Some(1)),
                at(Size::W4H1, Some(0), Some(2)),
            ])
            .is_empty()
        );
    }

    #[rstest]
    #[case(Size::W4H1, 1, 0, "invalid")]
    #[case(Size::W3H1, 2, 0, "invalid")]
    #[case(Size::W3H2, 2, 0, "invalid")]
    #[case(Size::W2H1, 3, 0, "invalid")]
    #[case(Size::W1H1, 4, 0, "invalid")]
    #[case(Size::W1H1, 0, 201, "invalid")]
    fn rejects_positions_outside_the_grid(
        #[case] size: Size,
        #[case] col: u8,
        #[case] row: u16,
        #[case] code: &str,
    ) {
        assert_eq!(
            positions(vec![at(size, Some(col), Some(row))]),
            [("items[0]".to_owned(), code.to_owned())]
        );
    }

    #[test]
    fn rejects_overlap_and_half_positions() {
        assert_eq!(
            positions(vec![
                at(Size::W2H2, Some(0), Some(0)),
                at(Size::W1H1, Some(1), Some(1)),
                at(Size::W1H1, Some(2), Some(1)),
                at(Size::W1H1, Some(0), None),
            ]),
            [
                ("items[1]".to_owned(), "overlap".to_owned()),
                ("items[3]".to_owned(), "incomplete".to_owned())
            ]
        );
    }

    #[rstest]
    #[case("small", Size::W1H1)]
    #[case("medium", Size::W2H1)]
    #[case("wide", Size::W4H1)]
    #[case("large", Size::W2H2)]
    #[case("full", Size::W4H2)]
    #[case("3x1", Size::W3H1)]
    #[case("1x2", Size::W1H2)]
    fn reads_old_and_new_size_names(#[case] name: &str, #[case] size: Size) {
        let parsed: Size = serde_json::from_str(&format!("\"{name}\"")).unwrap();
        assert_eq!(parsed, size);
    }
}
