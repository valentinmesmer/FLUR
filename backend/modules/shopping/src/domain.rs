// SPDX-License-Identifier: MIT

//! Pure rules of the shopping list (concept doc `module-shopping`, rules SH1 and SH2). No IO.

use flur_module_api::ValidationErrors;

/// Longest item name in characters.
pub const MAX_NAME_CHARS: usize = 100;

/// An item name as it is stored: trimmed and between 1 and [`MAX_NAME_CHARS`] characters (SH1).
///
/// # Errors
/// `required` for an empty name, `out_of_range` for a too long one, both at path `name`.
pub fn check_name(input: &str) -> Result<String, ValidationErrors> {
    let name = input.trim();
    if name.is_empty() {
        return Err(ValidationErrors::single("name", "required"));
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(ValidationErrors::single("name", "out_of_range"));
    }
    Ok(name.to_owned())
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case("Milch", Ok("Milch"))]
    #[case("  Hafermilch \n", Ok("Hafermilch"))]
    #[case("", Err("required"))]
    #[case("   ", Err("required"))]
    fn names_are_trimmed_and_required(#[case] input: &str, #[case] expected: Result<&str, &str>) {
        match (check_name(input), expected) {
            (Ok(name), Ok(want)) => assert_eq!(name, want),
            (Err(errors), Err(code)) => {
                assert_eq!(errors.errors()[0].path, "name");
                assert_eq!(errors.errors()[0].code, code);
            }
            (got, want) => panic!("{got:?} is not {want:?}"),
        }
    }

    #[test]
    fn the_longest_name_is_one_hundred_characters() {
        assert!(check_name(&"ä".repeat(MAX_NAME_CHARS)).is_ok());
        let errors = check_name(&"ä".repeat(MAX_NAME_CHARS + 1)).unwrap_err();
        assert_eq!(errors.errors()[0].code, "out_of_range");
    }
}
