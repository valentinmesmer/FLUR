// SPDX-License-Identifier: MIT

//! The only place where module types are listed in the backend.
//!
//! Append one `.register::<…>()` line per module crate (and the crate
//! dependency in `Cargo.toml`). `FLUR_ENABLED_MODULES` can restrict the set at
//! runtime; compiled in ≠ enabled (concept doc `module-system`).

use flur_module_api::ModuleRegistry;

/// All compiled-in module types.
#[must_use]
pub fn registry() -> ModuleRegistry {
    ModuleRegistry::new()
        .register::<flur_module_mvg::MvgModule>()
        .register::<flur_module_weather::WeatherModule>()
        .register::<flur_module_transit::TransitModule>()
        .register::<flur_module_shopping::ShoppingModule>()
        .register::<flur_module_chores::ChoresModule>()
        .register::<flur_module_calendar::CalendarModule>()
        .register::<flur_module_expenses::ExpensesModule>()
        .register::<flur_module_analytics::AnalyticsModule>()
    // .register::<flur_module_…>()   <- append here
}

/// Applies `FLUR_ENABLED_MODULES`.
///
/// # Errors
/// Names that are not compiled in (a typo should stop the server, not silently disable a module).
pub fn restrict(
    registry: ModuleRegistry,
    enabled: Option<&[String]>,
) -> Result<ModuleRegistry, UnknownModules> {
    let Some(enabled) = enabled else {
        return Ok(registry);
    };
    let unknown: Vec<String> = enabled
        .iter()
        .filter(|name| registry.get(name).is_none())
        .cloned()
        .collect();
    if !unknown.is_empty() {
        return Err(UnknownModules(unknown));
    }
    Ok(registry.retain(|descriptor| enabled.iter().any(|name| name == descriptor.module_type())))
}

/// `FLUR_ENABLED_MODULES` names module types that are not compiled in.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("FLUR_ENABLED_MODULES names unknown module types: {}", .0.join(", "))]
pub struct UnknownModules(pub Vec<String>);

#[cfg(test)]
mod tests {
    use flur_module_api::doc_support::DocModule;

    use super::*;

    fn with_doc() -> ModuleRegistry {
        ModuleRegistry::new().register::<DocModule>()
    }

    #[test]
    fn no_restriction_keeps_everything() {
        assert_eq!(restrict(with_doc(), None).unwrap().types(), ["doc"]);
    }

    #[test]
    fn restriction_filters_and_rejects_typos() {
        let none: [String; 0] = [];
        assert!(restrict(with_doc(), Some(&none)).unwrap().is_empty());
        assert_eq!(
            restrict(with_doc(), Some(&["doc".to_owned()]))
                .unwrap()
                .types(),
            ["doc"]
        );
        assert_eq!(
            restrict(with_doc(), Some(&["dox".to_owned()])).unwrap_err(),
            UnknownModules(vec!["dox".to_owned()])
        );
    }

    #[test]
    fn the_shipped_registry_builds() {
        let _ = registry();
    }
}
