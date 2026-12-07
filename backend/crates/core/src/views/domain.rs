// SPDX-License-Identifier: MIT

//! Pure view-document rules (concept doc `views`, rules V1–V3, V7): no IO,
//! the facts about instances are passed in.

use std::collections::{HashMap, HashSet};

use flur_module_api::{InstanceId, ValidationErrors};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Size of a widget in cells of the grid, named `<width>x<height>`; the module offers some of
/// them, each with its own level of detail. To add a size: one variant and one line in
/// `Size::cells`, plus the frontend `TILE_SIZES`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
pub enum Size {
    #[serde(rename = "1x1")]
    /// 1 x 1 cells.
    W1H1,
    #[default]
    #[serde(rename = "2x1")]
    /// 2 x 1 cells.
    W2H1,
    #[serde(rename = "3x1")]
    /// 3 x 1 cells.
    W3H1,
    #[serde(rename = "4x1")]
    /// 4 x 1 cells.
    W4H1,
    #[serde(rename = "1x2")]
    /// 1 x 2 cells.
    W1H2,
    #[serde(rename = "2x2")]
    /// 2 x 2 cells.
    W2H2,
    #[serde(rename = "3x2")]
    /// 3 x 2 cells.
    W3H2,
    #[serde(rename = "4x2")]
    /// 4 x 2 cells.
    W4H2,
}

impl Size {
    /// Width and height in cells.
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

/// The layout a view is for: one stored view per layout. Personal views have one per device class
/// (`phone`, `desktop`); the tenant view has `kiosk`. A further kiosk layout (say, tablet portrait)
/// is one variant here, one line in `columns` and `as_str`, and a wider check constraint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    /// Phone screens: a two-column grid.
    Phone,
    /// Computers and tablets: a four-column grid.
    Desktop,
    /// Kiosk devices: a four-column grid.
    Kiosk,
}

impl Layout {
    /// Columns of the layout's grid.
    #[must_use]
    pub const fn columns(self) -> u8 {
        match self {
            Self::Phone => 2,
            Self::Desktop | Self::Kiosk => 4,
        }
    }

    /// The name used in paths and the database.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Phone => "phone",
            Self::Desktop => "desktop",
            Self::Kiosk => "kiosk",
        }
    }

    /// Reads a path segment.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        [Self::Phone, Self::Desktop, Self::Kiosk]
            .into_iter()
            .find(|layout| layout.as_str() == raw)
    }

    /// Whether the tenant view (rather than a personal view) has this layout.
    #[must_use]
    pub const fn is_tenant(self) -> bool {
        matches!(self, Self::Kiosk)
    }
}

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
    /// Column (0-based) of the left edge on the layout's grid.
    pub col: u8,
    /// Row (0-based) of the top edge on the grid.
    pub row: u16,
}

/// Kiosk display settings; only the kiosk layout has them.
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
    /// Kiosk settings (kiosk layout only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kiosk: Option<KioskSettings>,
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

fn check_positions(items: &[ViewItem], layout: Layout, errors: &mut ValidationErrors) {
    let mut taken: HashSet<(u8, u16)> = HashSet::new();
    for (index, item) in items.iter().enumerate() {
        let (width, height) = item.size.cells();
        if item.col.saturating_add(width) > layout.columns() || item.row > MAX_ROW {
            errors.push(format!("items[{index}]"), "invalid");
            continue;
        }
        let cells: Vec<(u8, u16)> = (0..width)
            .flat_map(|dx| (0..u16::from(height)).map(move |dy| (item.col + dx, item.row + dy)))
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
/// * a widget lies inside the layout's grid (`invalid`) and may not overlap another (`overlap`);
/// * `kiosk` only in the kiosk layout (`not_allowed`), times as `HH:MM` (`invalid`);
///
/// # Errors
/// All problems with their JSON paths.
pub fn validate(
    document: &ViewDocument,
    layout: Layout,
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
    check_positions(&document.items, layout, &mut errors);
    if let Some(kiosk) = &document.kiosk {
        if layout != Layout::Kiosk {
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

    fn item(id: InstanceId, row: u16) -> ViewItem {
        ViewItem {
            instance_id: id,
            size: Size::W2H1,
            col: 0,
            row,
        }
    }

    fn run(
        items: Vec<ViewItem>,
        kiosk: Option<KioskSettings>,
        layout: Layout,
        known: &[(InstanceId, bool)],
        present: &[InstanceId],
    ) -> Vec<(String, String)> {
        let all: HashMap<_, _> = known.iter().copied().collect();
        let already: HashSet<_> = present.iter().copied().collect();
        let doc = ViewDocument { items, kiosk };
        match validate(
            &doc,
            layout,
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

    fn check(
        ids: Vec<InstanceId>,
        kiosk: Option<KioskSettings>,
        layout: Layout,
        known: &[(InstanceId, bool)],
        present: &[InstanceId],
    ) -> Vec<(String, String)> {
        let items = ids
            .into_iter()
            .enumerate()
            .map(|(index, id)| item(id, u16::try_from(index).unwrap()))
            .collect();
        run(items, kiosk, layout, known, present)
    }

    #[test]
    fn accepts_enabled_known_instances_once() {
        let (a, b) = (InstanceId::new(), InstanceId::new());
        assert!(
            check(
                vec![a, b],
                None,
                Layout::Desktop,
                &[(a, true), (b, true)],
                &[]
            )
            .is_empty()
        );
    }

    #[test]
    fn rejects_unknown_and_duplicates() {
        let (a, foreign) = (InstanceId::new(), InstanceId::new());
        let errors = check(vec![a, a, foreign], None, Layout::Kiosk, &[(a, true)], &[]);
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
        assert!(check(vec![a], None, Layout::Kiosk, &[(a, false)], &[a]).is_empty());
        assert_eq!(
            check(vec![a], None, Layout::Kiosk, &[(a, false)], &[]),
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
            check(vec![], Some(kiosk), Layout::Kiosk, &[], &[]).is_empty(),
            valid
        );
    }

    #[rstest]
    #[case(Layout::Phone)]
    #[case(Layout::Desktop)]
    fn kiosk_settings_belong_to_the_kiosk_layout(#[case] layout: Layout) {
        assert_eq!(
            check(vec![], Some(KioskSettings::default()), layout, &[], &[]),
            [("kiosk".to_owned(), "not_allowed".to_owned())]
        );
    }

    fn at(size: Size, col: u8, row: u16) -> ViewItem {
        ViewItem {
            instance_id: InstanceId::new(),
            size,
            col,
            row,
        }
    }

    fn positions(layout: Layout, items: Vec<ViewItem>) -> Vec<(String, String)> {
        let all: Vec<_> = items.iter().map(|i| (i.instance_id, true)).collect();
        run(items, None, layout, &all, &[])
    }

    #[test]
    fn small_medium_and_wide_may_each_stand_on_their_own_row() {
        assert!(
            positions(
                Layout::Desktop,
                vec![
                    at(Size::W1H1, 3, 0),
                    at(Size::W2H1, 1, 1),
                    at(Size::W4H1, 0, 2),
                ]
            )
            .is_empty()
        );
    }

    #[test]
    fn a_phone_has_two_columns() {
        assert!(
            positions(
                Layout::Phone,
                vec![at(Size::W1H1, 1, 0), at(Size::W2H2, 0, 1)]
            )
            .is_empty()
        );
    }

    #[rstest]
    #[case(Layout::Desktop, Size::W4H1, 1, 0)]
    #[case(Layout::Desktop, Size::W3H1, 2, 0)]
    #[case(Layout::Desktop, Size::W3H2, 2, 0)]
    #[case(Layout::Desktop, Size::W2H1, 3, 0)]
    #[case(Layout::Desktop, Size::W1H1, 4, 0)]
    #[case(Layout::Desktop, Size::W1H1, 0, 201)]
    #[case(Layout::Phone, Size::W3H1, 0, 0)]
    #[case(Layout::Phone, Size::W4H2, 0, 0)]
    #[case(Layout::Phone, Size::W2H1, 1, 0)]
    #[case(Layout::Phone, Size::W1H1, 2, 0)]
    fn rejects_positions_outside_the_grid(
        #[case] layout: Layout,
        #[case] size: Size,
        #[case] col: u8,
        #[case] row: u16,
    ) {
        assert_eq!(
            positions(layout, vec![at(size, col, row)]),
            [("items[0]".to_owned(), "invalid".to_owned())]
        );
    }

    #[test]
    fn rejects_overlap() {
        assert_eq!(
            positions(
                Layout::Desktop,
                vec![
                    at(Size::W2H2, 0, 0),
                    at(Size::W1H1, 1, 1),
                    at(Size::W1H1, 2, 1),
                ]
            ),
            [("items[1]".to_owned(), "overlap".to_owned())]
        );
    }

    #[rstest]
    #[case("1x1", Size::W1H1)]
    #[case("2x1", Size::W2H1)]
    #[case("3x1", Size::W3H1)]
    #[case("4x1", Size::W4H1)]
    #[case("1x2", Size::W1H2)]
    #[case("2x2", Size::W2H2)]
    #[case("4x2", Size::W4H2)]
    fn reads_size_names(#[case] name: &str, #[case] size: Size) {
        let parsed: Size = serde_json::from_str(&format!("\"{name}\"")).unwrap();
        assert_eq!(parsed, size);
    }

    #[test]
    fn old_size_names_and_missing_positions_no_longer_read() {
        assert!(serde_json::from_str::<Size>("\"medium\"").is_err());
        let id = InstanceId::new();
        assert!(
            serde_json::from_str::<ViewItem>(&format!("{{\"instance_id\":\"{id}\"}}")).is_err()
        );
    }

    #[rstest]
    #[case("phone", Some(Layout::Phone))]
    #[case("desktop", Some(Layout::Desktop))]
    #[case("kiosk", Some(Layout::Kiosk))]
    #[case("tablet", None)]
    fn layout_names(#[case] raw: &str, #[case] layout: Option<Layout>) {
        assert_eq!(Layout::parse(raw), layout);
    }
}
