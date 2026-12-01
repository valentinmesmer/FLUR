// SPDX-License-Identifier: MIT

//! The pure rules of the module, without IO (concept doc `module-expenses`): validating an entry
//! and splitting it into shares (rules EX1–EX6), balances and statistics (EX7) and the settlement
//! (EX8).
//!
//! Amounts are integers in minor units everywhere.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;
use flur_module_api::{ResidentId, ValidationErrors};
use serde::{Deserialize, Serialize};

/// Largest amount of an entry in minor units (1 000 000,00).
pub const MAX_AMOUNT_CENTS: i64 = 100_000_000;
/// Longest title in characters.
pub const MAX_TITLE_CHARS: usize = 80;
/// Most entries of one instance (rule EX11).
pub const MAX_ENTRIES: i64 = 10_000;

/// What an entry is (rule EX2). Stored as text, so a new kind needs no migration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ExpensesKind)]
pub enum Kind {
    /// Somebody paid for something that is split between residents.
    Expense,
    /// Somebody paid somebody else back.
    Transfer,
    /// Somebody received money that belongs to several residents (a deposit refund). The mirror
    /// image of an expense: `payer_id` is the receiver.
    Income,
}

impl Kind {
    /// The key stored in the database.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Expense => "expense",
            Self::Transfer => "transfer",
            Self::Income => "income",
        }
    }

    /// The kind of a stored key, `None` for a key this version does not know.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "expense" => Some(Self::Expense),
            "transfer" => Some(Self::Transfer),
            "income" => Some(Self::Income),
            _ => None,
        }
    }
}

/// How the amount is split (rule EX2); kept so that the dialog reopens in the same mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ExpensesSplit)]
pub enum Split {
    /// Equally among chosen residents.
    Equal,
    /// An exact amount per resident.
    Amounts,
    /// Proportionally to a weight per resident ("2 parts").
    Shares,
}

impl Split {
    /// The key stored in the database.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Equal => "equal",
            Self::Amounts => "amounts",
            Self::Shares => "shares",
        }
    }

    /// The split of a stored key, `None` for a key this version does not know.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "equal" => Some(Self::Equal),
            "amounts" => Some(Self::Amounts),
            "shares" => Some(Self::Shares),
            _ => None,
        }
    }
}

/// What an expense or income was for (rule EX12). Stored as text, so a new category needs no
/// migration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ExpensesCategory)]
pub enum Category {
    /// Food and drinks.
    Groceries,
    /// Cleaning, furniture, things for the flat.
    Household,
    /// Rent.
    Rent,
    /// Electricity, internet, heating.
    Utilities,
    /// Going out, trips, hobbies.
    Leisure,
    /// Tickets, fuel.
    Transport,
    /// Anything else.
    Other,
}

impl Category {
    /// The key stored in the database.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Groceries => "groceries",
            Self::Household => "household",
            Self::Rent => "rent",
            Self::Utilities => "utilities",
            Self::Leisure => "leisure",
            Self::Transport => "transport",
            Self::Other => "other",
        }
    }

    /// The category of a stored key, `None` for a key this version does not know.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "groceries" => Some(Self::Groceries),
            "household" => Some(Self::Household),
            "rent" => Some(Self::Rent),
            "utilities" => Some(Self::Utilities),
            "leisure" => Some(Self::Leisure),
            "transport" => Some(Self::Transport),
            "other" => Some(Self::Other),
            _ => None,
        }
    }
}

/// Smallest and largest weight of a resident in a `split: shares` (rule EX4a).
pub const WEIGHT_RANGE: std::ops::RangeInclusive<i32> = 1..=100;

/// A resident's weight in a split by shares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = ExpensesWeight)]
pub struct Weight {
    /// The resident.
    pub resident_id: ResidentId,
    /// Their number of parts, 1 to 100.
    pub weight: i32,
}

/// A stored, resolved share of a resident.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryShare {
    /// The resident.
    pub resident_id: ResidentId,
    /// Their part in minor units.
    pub amount_cents: i64,
    /// Their number of parts (`split: shares` only), so that the dialog reopens in that mode.
    pub weight: Option<i32>,
}

/// An exact share of a resident.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = ExpensesShare)]
pub struct Share {
    /// The resident.
    pub resident_id: ResidentId,
    /// Their part in minor units, at least 0.
    pub amount_cents: i64,
}

/// What a caller sends for an entry, before any check.
#[derive(Debug, Clone)]
pub struct Input {
    /// Expense or transfer.
    pub kind: Kind,
    /// The text; required for an expense.
    pub title: Option<String>,
    /// The whole amount in minor units.
    pub amount_cents: i64,
    /// Who paid.
    pub payer_id: ResidentId,
    /// The day, in the flat's time zone.
    pub spent_on: NaiveDate,
    /// How it is split.
    pub split: Split,
    /// Residents sharing equally (`split: equal`).
    pub participants: Option<Vec<ResidentId>>,
    /// Exact shares (`split: amounts`).
    pub shares: Option<Vec<Share>>,
    /// Weights (`split: shares`).
    pub weights: Option<Vec<Weight>>,
    /// Optional category of an expense or income.
    pub category: Option<Category>,
}

/// A checked entry with its shares resolved to amounts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    /// Expense or transfer.
    pub kind: Kind,
    /// The trimmed text, `None` when there is none.
    pub title: Option<String>,
    /// The whole amount in minor units.
    pub amount_cents: i64,
    /// Who paid.
    pub payer: ResidentId,
    /// The day.
    pub spent_on: NaiveDate,
    /// How it was split.
    pub split: Split,
    /// Optional category.
    pub category: Option<Category>,
    /// The resolved shares; they add up to `amount_cents`.
    pub shares: Vec<EntryShare>,
}

/// Divides `amount` into `n` parts that add up exactly: every part gets `amount / n`, the first
/// `amount % n` parts one cent more (rule EX4).
///
/// # Panics
/// Never for `n` that fits an `i64`; `n == 0` yields no parts.
#[must_use]
pub fn equal_shares(amount: i64, n: usize) -> Vec<i64> {
    let Ok(count) = i64::try_from(n) else {
        return Vec::new();
    };
    if count == 0 {
        return Vec::new();
    }
    let (base, rest) = (amount / count, amount % count);
    (0..count).map(|i| base + i64::from(i < rest)).collect()
}

/// Divides `amount` proportionally to `weights`: every part gets `amount * weight / sum`, rounded
/// down, then the leftover cents go one each to the first parts (rule EX4a).
#[must_use]
pub fn weighted_shares(amount: i64, weights: &[i64]) -> Vec<i64> {
    let total: i64 = weights.iter().sum();
    if total <= 0 {
        return Vec::new();
    }
    let mut parts: Vec<i64> = weights
        .iter()
        .map(|weight| amount * weight / total)
        .collect();
    let rest = usize::try_from(amount - parts.iter().sum::<i64>()).unwrap_or(0);
    for part in parts.iter_mut().take(rest) {
        *part += 1;
    }
    parts
}

/// Checks an entry and resolves its shares (rules EX1–EX6).
///
/// `residents` are all residents of the tenant in the order `(entry_date, id)`, also those who
/// moved out; the remainder cents of an equal split go to the first participants in that order.
///
/// # Errors
/// All violations with their paths: `out_of_range`, `required`, `duplicate`, `not_allowed`,
/// `unknown_resident`, `split_mismatch`, `invalid_transfer`.
pub fn resolve(input: Input, residents: &[ResidentId]) -> Result<Draft, ValidationErrors> {
    let mut errors = ValidationErrors::new();
    if !(1..=MAX_AMOUNT_CENTS).contains(&input.amount_cents) {
        errors.push("amount_cents", "out_of_range");
    }
    let title = check_title(input.kind, input.title.as_deref(), &mut errors);
    if !residents.contains(&input.payer_id) {
        errors.push("payer_id", "unknown_resident");
    }
    if input.kind == Kind::Transfer && input.category.is_some() {
        errors.push("category", "not_allowed");
    }
    if input.split != Split::Shares && input.weights.is_some() {
        errors.push("weights", "not_allowed");
    }
    let shares = match input.split {
        Split::Equal => equal_split(&input, residents, &mut errors),
        Split::Amounts => exact_split(&input, residents, &mut errors),
        Split::Shares => weighted_split(&input, residents, &mut errors),
    };
    if input.kind == Kind::Transfer {
        let valid = input.split == Split::Amounts
            && matches!(
                input.shares.as_deref(),
                Some([share]) if share.resident_id != input.payer_id
                    && share.amount_cents == input.amount_cents
            );
        if !valid {
            errors.push("shares", "invalid_transfer");
        }
    }
    errors.into_result()?;
    Ok(Draft {
        kind: input.kind,
        title,
        amount_cents: input.amount_cents,
        payer: input.payer_id,
        spent_on: input.spent_on,
        split: input.split,
        category: input.category,
        shares,
    })
}

fn check_title(kind: Kind, title: Option<&str>, errors: &mut ValidationErrors) -> Option<String> {
    let text = title.map(str::trim).filter(|text| !text.is_empty());
    match text {
        None if kind != Kind::Transfer => errors.push("title", "required"),
        Some(text) if text.chars().count() > MAX_TITLE_CHARS => {
            errors.push("title", "out_of_range");
        }
        _ => {}
    }
    text.map(str::to_owned)
}

fn equal_split(
    input: &Input,
    residents: &[ResidentId],
    errors: &mut ValidationErrors,
) -> Vec<EntryShare> {
    if input.shares.is_some() {
        errors.push("shares", "not_allowed");
    }
    let participants = input.participants.as_deref().unwrap_or_default();
    if participants.is_empty() {
        errors.push("participants", "required");
        return Vec::new();
    }
    let mut seen = BTreeSet::new();
    for (index, resident) in participants.iter().enumerate() {
        if !seen.insert(*resident) {
            errors.push(format!("participants[{index}]"), "duplicate");
        } else if !residents.contains(resident) {
            errors.push(format!("participants[{index}]"), "unknown_resident");
        }
    }
    // Resident order, not request order, so that the result is deterministic (rule EX4).
    let ordered: Vec<ResidentId> = residents
        .iter()
        .copied()
        .filter(|resident| seen.contains(resident))
        .collect();
    let amounts = equal_shares(input.amount_cents, ordered.len());
    ordered
        .into_iter()
        .zip(amounts)
        .map(|(resident_id, amount_cents)| EntryShare {
            resident_id,
            amount_cents,
            weight: None,
        })
        .collect()
}

fn weighted_split(
    input: &Input,
    residents: &[ResidentId],
    errors: &mut ValidationErrors,
) -> Vec<EntryShare> {
    if input.shares.is_some() {
        errors.push("shares", "not_allowed");
    }
    if input.participants.is_some() {
        errors.push("participants", "not_allowed");
    }
    let weights = input.weights.as_deref().unwrap_or_default();
    if weights.is_empty() {
        errors.push("weights", "required");
        return Vec::new();
    }
    let mut seen = BTreeSet::new();
    for (index, entry) in weights.iter().enumerate() {
        let at = format!("weights[{index}]");
        if !seen.insert(entry.resident_id) {
            errors.push(format!("{at}.resident_id"), "duplicate");
        } else if !residents.contains(&entry.resident_id) {
            errors.push(format!("{at}.resident_id"), "unknown_resident");
        }
        if !WEIGHT_RANGE.contains(&entry.weight) {
            errors.push(format!("{at}.weight"), "out_of_range");
        }
    }
    // Resident order, not request order, so that the remainder cents are deterministic.
    let ordered: Vec<Weight> = residents
        .iter()
        .filter_map(|resident| weights.iter().find(|entry| entry.resident_id == *resident))
        .copied()
        .collect();
    let parts: Vec<i64> = ordered
        .iter()
        .map(|entry| i64::from(entry.weight))
        .collect();
    ordered
        .into_iter()
        .zip(weighted_shares(input.amount_cents, &parts))
        .map(|(entry, amount_cents)| EntryShare {
            resident_id: entry.resident_id,
            amount_cents,
            weight: Some(entry.weight),
        })
        .collect()
}

fn exact_split(
    input: &Input,
    residents: &[ResidentId],
    errors: &mut ValidationErrors,
) -> Vec<EntryShare> {
    if input.participants.is_some() {
        errors.push("participants", "not_allowed");
    }
    let shares = input.shares.clone().unwrap_or_default();
    if shares.is_empty() {
        errors.push("shares", "required");
        return Vec::new();
    }
    let mut seen = BTreeSet::new();
    let mut sum: i64 = 0;
    let mut in_range = true;
    for (index, share) in shares.iter().enumerate() {
        let at = format!("shares[{index}]");
        if !seen.insert(share.resident_id) {
            errors.push(format!("{at}.resident_id"), "duplicate");
        } else if !residents.contains(&share.resident_id) {
            errors.push(format!("{at}.resident_id"), "unknown_resident");
        }
        if (0..=MAX_AMOUNT_CENTS).contains(&share.amount_cents) {
            sum += share.amount_cents;
        } else {
            in_range = false;
            errors.push(format!("{at}.amount_cents"), "out_of_range");
        }
    }
    if in_range && sum != input.amount_cents {
        errors.push("shares", "split_mismatch");
    }
    shares
        .into_iter()
        .map(|share| EntryShare {
            resident_id: share.resident_id,
            amount_cents: share.amount_cents,
            weight: None,
        })
        .collect()
}

/// What a resident paid and what the shares of their entries of one kind add up to, over all
/// entries of an instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Flow {
    /// The resident.
    pub resident: ResidentId,
    /// The kind of the entries.
    pub kind: Kind,
    /// Sum of the amounts they paid (for an income: received).
    pub paid: i64,
    /// Sum of their shares.
    pub owed: i64,
}

/// The balance of a resident and their statistics: positive gets money back, negative owes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Balance {
    /// The resident.
    pub resident: ResidentId,
    /// Paid minus shares in minor units; an income counts the other way round (rule EX7).
    pub cents: i64,
    /// Sum of the expenses they paid (statistics, rule EX13).
    pub paid: i64,
    /// Sum of their shares of expenses (statistics, rule EX13).
    pub share: i64,
}

/// Rule V3 ([residents](../../../../support/docs/concept/residents.md#who-is-shown)): a resident
/// is listed while they live in the flat, and after that for as long as something is open for
/// them, a balance other than 0.
#[must_use]
pub fn listed(balance: &Balance, present: bool) -> bool {
    present || balance.cents != 0
}

/// Balances of the residents with any flow, ordered by resident id. They add up to 0 when the
/// flows come from consistent entries (rule EX7).
#[must_use]
pub fn balances(flows: &[Flow]) -> Vec<Balance> {
    let mut map = BTreeMap::<ResidentId, Balance>::new();
    for flow in flows {
        let balance = map.entry(flow.resident).or_insert(Balance {
            resident: flow.resident,
            cents: 0,
            paid: 0,
            share: 0,
        });
        match flow.kind {
            Kind::Expense | Kind::Transfer => balance.cents += flow.paid - flow.owed,
            Kind::Income => balance.cents += flow.owed - flow.paid,
        }
        if flow.kind == Kind::Expense {
            balance.paid += flow.paid;
            balance.share += flow.owed;
        }
    }
    map.into_values().collect()
}

/// One payment that settles part of the debts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settlement {
    /// Who pays.
    pub from: ResidentId,
    /// Who receives.
    pub to: ResidentId,
    /// In minor units, at least 1.
    pub cents: i64,
}

/// The short list of payments that evens out all balances (rule EX8): the largest debtor pays the
/// largest creditor as much as both can, until nobody owes anything. At most `n − 1` payments,
/// deterministic (ties by resident id).
#[must_use]
pub fn settle(balances: &[Balance]) -> Vec<Settlement> {
    let mut debtors: Vec<(ResidentId, i64)> = balances
        .iter()
        .filter(|balance| balance.cents < 0)
        .map(|balance| (balance.resident, -balance.cents))
        .collect();
    let mut creditors: Vec<(ResidentId, i64)> = balances
        .iter()
        .filter(|balance| balance.cents > 0)
        .map(|balance| (balance.resident, balance.cents))
        .collect();
    let order =
        |list: &mut Vec<(ResidentId, i64)>| list.sort_by_key(|&(id, cents)| (Reverse(cents), id));
    order(&mut debtors);
    order(&mut creditors);

    let mut payments = Vec::new();
    while let (Some(debtor), Some(creditor)) =
        (debtors.first().copied(), creditors.first().copied())
    {
        let cents = debtor.1.min(creditor.1);
        payments.push(Settlement {
            from: debtor.0,
            to: creditor.0,
            cents,
        });
        for (list, who) in [(&mut debtors, debtor), (&mut creditors, creditor)] {
            if who.1 == cents {
                list.remove(0);
            } else if let Some(first) = list.first_mut() {
                first.1 -= cents;
            }
            order(list);
        }
    }
    payments
}

#[cfg(test)]
mod tests {
    use rstest::rstest;
    use uuid::Uuid;

    use super::*;

    fn id(n: u128) -> ResidentId {
        ResidentId::from_uuid(Uuid::from_u128(n))
    }

    /// V3, golden cases VG3 and VG4 of the residents concept.
    #[rstest]
    #[case::present_and_even(true, 0, true)]
    #[case::present_in_debt(true, -300, true)]
    #[case::moved_out_in_debt(false, -300, true)]
    #[case::moved_out_owed(false, 300, true)]
    #[case::moved_out_even(false, 0, false)]
    fn listed_while_present_or_open(#[case] present: bool, #[case] cents: i64, #[case] want: bool) {
        let balance = Balance {
            resident: id(A),
            cents,
            paid: 0,
            share: 0,
        };
        assert_eq!(listed(&balance, present), want);
    }

    const A: u128 = 1;
    const B: u128 = 2;
    const C: u128 = 3;
    const D: u128 = 4;

    fn flat() -> Vec<ResidentId> {
        vec![id(A), id(B), id(C)]
    }

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 21).unwrap()
    }

    fn expense(amount: i64, payer: u128, split: Split) -> Input {
        Input {
            kind: Kind::Expense,
            title: Some("Einkauf".to_owned()),
            amount_cents: amount,
            payer_id: id(payer),
            spent_on: day(),
            split,
            participants: None,
            shares: None,
            weights: None,
            category: None,
        }
    }

    fn weighted(amount: i64, weights: &[(u128, i32)]) -> Input {
        Input {
            weights: Some(
                weights
                    .iter()
                    .map(|&(n, weight)| Weight {
                        resident_id: id(n),
                        weight,
                    })
                    .collect(),
            ),
            ..expense(amount, A, Split::Shares)
        }
    }

    fn equal(amount: i64, participants: &[u128]) -> Input {
        Input {
            participants: Some(participants.iter().map(|n| id(*n)).collect()),
            ..expense(amount, A, Split::Equal)
        }
    }

    fn amounts(amount: i64, shares: &[(u128, i64)]) -> Input {
        Input {
            shares: Some(
                shares
                    .iter()
                    .map(|&(n, amount_cents)| Share {
                        resident_id: id(n),
                        amount_cents,
                    })
                    .collect(),
            ),
            ..expense(amount, A, Split::Amounts)
        }
    }

    fn cents(draft: &Draft) -> Vec<(ResidentId, i64)> {
        draft
            .shares
            .iter()
            .map(|share| (share.resident_id, share.amount_cents))
            .collect()
    }

    /// EG1, EG2 and the sum invariant of rule EX4.
    #[rstest]
    #[case(1000, 3, vec![334, 333, 333])]
    #[case(1, 2, vec![1, 0])]
    #[case(1000, 4, vec![250, 250, 250, 250])]
    #[case(5, 5, vec![1, 1, 1, 1, 1])]
    #[case(7, 1, vec![7])]
    fn equal_shares_give_the_remainder_to_the_first(
        #[case] amount: i64,
        #[case] n: usize,
        #[case] expected: Vec<i64>,
    ) {
        let shares = equal_shares(amount, n);
        assert_eq!(shares, expected);
        assert_eq!(shares.iter().sum::<i64>(), amount);
    }

    #[test]
    fn nobody_to_share_with_yields_no_parts() {
        assert!(equal_shares(100, 0).is_empty());
    }

    /// EG1: the remainder goes to the first participant in resident order, not request order.
    #[test]
    fn eg1_equal_split_follows_the_resident_order() {
        let draft = resolve(equal(1000, &[C, A, B]), &flat()).unwrap();
        assert_eq!(cents(&draft), [(id(A), 334), (id(B), 333), (id(C), 333)]);
        assert_eq!(draft.split, Split::Equal);
    }

    /// EG2.
    #[test]
    fn eg2_one_cent_between_two() {
        let draft = resolve(equal(1, &[B, A]), &flat()).unwrap();
        assert_eq!(cents(&draft), [(id(A), 1), (id(B), 0)]);
    }

    /// EG3.
    #[test]
    fn eg3_amounts_must_add_up() {
        let errors = resolve(amounts(1000, &[(A, 500), (B, 400)]), &flat()).unwrap_err();
        assert_eq!(errors.errors()[0].path, "shares");
        assert_eq!(errors.errors()[0].code, "split_mismatch");
        let ok = resolve(amounts(1000, &[(A, 500), (B, 500), (C, 0)]), &flat()).unwrap();
        assert_eq!(ok.shares.len(), 3);
    }

    /// EG9.
    #[test]
    fn eg9_a_transfer_to_the_payer_is_invalid() {
        let transfer =
            |payer: u128, to: u128, amount: i64, shares: Option<Vec<(u128, i64)>>| Input {
                kind: Kind::Transfer,
                title: None,
                payer_id: id(payer),
                ..amounts(amount, &shares.unwrap_or_else(|| vec![(to, amount)]))
            };
        let code = |input: Input| {
            let errors = resolve(input, &flat()).unwrap_err();
            (
                errors.errors()[0].path.clone(),
                errors.errors()[0].code.to_string(),
            )
        };
        let invalid = ("shares".to_owned(), "invalid_transfer".to_owned());
        assert_eq!(code(transfer(A, A, 1000, None)), invalid);
        // Two shares, or a share that is not the full amount.
        assert_eq!(
            code(transfer(A, B, 1000, Some(vec![(B, 500), (C, 500)]))),
            invalid
        );
        assert_eq!(
            code(Input {
                amount_cents: 1000,
                ..transfer(A, B, 500, None)
            }),
            ("shares".to_owned(), "split_mismatch".to_owned())
        );
        let ok = resolve(transfer(B, A, 1000, None), &flat()).unwrap();
        assert_eq!(
            (ok.kind, ok.title.clone(), cents(&ok)),
            (Kind::Transfer, None, vec![(id(A), 1000)])
        );
        // A transfer cannot be split equally.
        let equal_transfer = Input {
            kind: Kind::Transfer,
            ..equal(1000, &[B])
        };
        assert_eq!(code(equal_transfer), invalid);
    }

    /// EG11 on the pure level: residents the tenant does not have.
    #[test]
    fn eg11_unknown_residents_are_rejected_with_their_path() {
        let stranger = 99;
        let paths = |input: Input| -> Vec<(String, String)> {
            resolve(input, &flat())
                .unwrap_err()
                .errors()
                .iter()
                .map(|e| (e.path.clone(), e.code.to_string()))
                .collect()
        };
        let unknown = |path: &str| (path.to_owned(), "unknown_resident".to_owned());
        assert_eq!(
            paths(Input {
                payer_id: id(stranger),
                ..equal(1000, &[A])
            }),
            [unknown("payer_id")]
        );
        assert_eq!(
            paths(equal(1000, &[A, stranger])),
            [unknown("participants[1]")]
        );
        assert_eq!(
            paths(amounts(1000, &[(A, 500), (stranger, 500)])),
            [unknown("shares[1].resident_id")]
        );
    }

    #[rstest]
    #[case(0, false)]
    #[case(-5, false)]
    #[case(1, true)]
    #[case(MAX_AMOUNT_CENTS, true)]
    #[case(MAX_AMOUNT_CENTS + 1, false)]
    fn amount_is_between_one_cent_and_one_million(#[case] amount: i64, #[case] ok: bool) {
        assert_eq!(resolve(equal(amount, &[A]), &flat()).is_ok(), ok);
    }

    #[test]
    fn title_rules_depend_on_the_kind() {
        let titled = |title: Option<&str>| Input {
            title: title.map(str::to_owned),
            ..equal(100, &[A])
        };
        let code = |input: Input| {
            resolve(input, &flat()).unwrap_err().errors()[0]
                .code
                .to_string()
        };
        assert_eq!(code(titled(None)), "required");
        assert_eq!(code(titled(Some("   "))), "required");
        assert_eq!(code(titled(Some(&"x".repeat(81)))), "out_of_range");
        assert!(resolve(titled(Some(&"x".repeat(80))), &flat()).is_ok());
        let trimmed = resolve(titled(Some("  Pizza ")), &flat()).unwrap();
        assert_eq!(trimmed.title.as_deref(), Some("Pizza"));
    }

    #[test]
    fn duplicates_and_missing_or_foreign_fields_are_rejected() {
        let code = |input: Input| {
            let errors = resolve(input, &flat()).unwrap_err();
            (
                errors.errors()[0].path.clone(),
                errors.errors()[0].code.to_string(),
            )
        };
        assert_eq!(
            code(equal(100, &[A, A])),
            ("participants[1]".to_owned(), "duplicate".to_owned())
        );
        assert_eq!(
            code(amounts(100, &[(A, 50), (A, 50)])),
            ("shares[1].resident_id".to_owned(), "duplicate".to_owned())
        );
        assert_eq!(
            code(equal(100, &[])),
            ("participants".to_owned(), "required".to_owned())
        );
        assert_eq!(
            code(expense(100, A, Split::Amounts)),
            ("shares".to_owned(), "required".to_owned())
        );
        assert_eq!(
            code(Input {
                shares: amounts(100, &[(A, 100)]).shares,
                ..equal(100, &[A])
            }),
            ("shares".to_owned(), "not_allowed".to_owned())
        );
        assert_eq!(
            code(amounts(100, &[(A, 150), (B, -50)])),
            (
                "shares[1].amount_cents".to_owned(),
                "out_of_range".to_owned()
            )
        );
    }

    /// Kind, payer (receiver of an income), amount and shares of an entry.
    type Spec<'a> = (Kind, u128, i64, &'a [(u128, i64)]);

    /// What the aggregate query of the store returns: one flow per resident and kind.
    fn flows(entries: &[Spec]) -> Vec<Flow> {
        let mut map = std::collections::BTreeMap::<(ResidentId, &'static str), Flow>::new();
        for &(kind, payer, amount, shares) in entries {
            let mut add = |resident: u128, paid: i64, owed: i64| {
                let flow = map.entry((id(resident), kind.key())).or_insert(Flow {
                    resident: id(resident),
                    kind,
                    paid: 0,
                    owed: 0,
                });
                flow.paid += paid;
                flow.owed += owed;
            };
            add(payer, amount, 0);
            for &(resident, share) in shares {
                add(resident, 0, share);
            }
        }
        map.into_values().collect()
    }

    fn cents_of(balances: &[Balance]) -> Vec<(ResidentId, i64)> {
        balances.iter().map(|b| (b.resident, b.cents)).collect()
    }

    /// EG4, EG5 and EG10.
    #[test]
    fn eg4_eg5_eg10_balances_follow_the_entries_and_add_up_to_zero() {
        let groceries: Spec = (Kind::Expense, A, 3000, &[(A, 1000), (B, 1000), (C, 1000)]);
        let result = balances(&flows(&[groceries]));
        assert_eq!(
            cents_of(&result),
            [(id(A), 2000), (id(B), -1000), (id(C), -1000)]
        );
        assert_eq!(result.iter().map(|b| b.cents).sum::<i64>(), 0);

        let paid_back: Spec = (Kind::Transfer, B, 1000, &[(A, 1000)]);
        let result = balances(&flows(&[groceries, paid_back]));
        assert_eq!(
            cents_of(&result),
            [(id(A), 1000), (id(B), 0), (id(C), -1000)]
        );
        assert_eq!(result.iter().map(|b| b.cents).sum::<i64>(), 0);
    }

    fn balance(entries: &[(u128, i64)]) -> Vec<Balance> {
        entries
            .iter()
            .map(|&(n, cents)| Balance {
                resident: id(n),
                cents,
                paid: 0,
                share: 0,
            })
            .collect()
    }

    fn payments(list: &[Settlement]) -> Vec<(ResidentId, ResidentId, i64)> {
        list.iter().map(|s| (s.from, s.to, s.cents)).collect()
    }

    /// EG6.
    #[test]
    fn eg6_two_debtors_pay_the_creditor() {
        let result = settle(&balance(&[(A, 2000), (B, -1000), (C, -1000)]));
        assert_eq!(
            payments(&result),
            [(id(B), id(A), 1000), (id(C), id(A), 1000)]
        );
    }

    /// EG7.
    #[test]
    fn eg7_the_largest_debtor_pays_the_largest_creditor_first() {
        let result = settle(&balance(&[(A, 1500), (B, 500), (C, -1200), (D, -800)]));
        assert_eq!(
            payments(&result),
            [
                (id(C), id(A), 1200),
                (id(D), id(B), 500),
                (id(D), id(A), 300)
            ]
        );
        assert!(result.len() < 4);
    }

    /// EG8.
    #[test]
    fn eg8_nothing_to_settle_when_everybody_is_even() {
        assert!(settle(&balance(&[(A, 0), (B, 0)])).is_empty());
        assert!(settle(&[]).is_empty());
    }

    #[test]
    fn settling_evens_out_every_balance_with_at_most_n_minus_one_payments() {
        let input = balance(&[(1, 700), (2, -300), (3, 50), (4, -450), (5, 120), (6, -120)]);
        let result = settle(&input);
        assert!(result.len() < input.len());
        let mut net: std::collections::BTreeMap<ResidentId, i64> =
            input.iter().map(|b| (b.resident, b.cents)).collect();
        for payment in &result {
            assert!(payment.cents >= 1);
            *net.get_mut(&payment.from).unwrap() += payment.cents;
            *net.get_mut(&payment.to).unwrap() -= payment.cents;
        }
        assert!(net.values().all(|&cents| cents == 0));
        // Deterministic: the same input gives the same list.
        assert_eq!(settle(&input), result);
    }

    /// EG12: weights 2:1 of 10,00 give 6,67 / 3,33, the leftover cent goes to the first.
    #[rstest]
    #[case(1000, &[2, 1], vec![667, 333])]
    #[case(1000, &[1, 1, 1], vec![334, 333, 333])]
    #[case(1000, &[3, 1], vec![750, 250])]
    #[case(1, &[1, 1], vec![1, 0])]
    #[case(100, &[1, 1, 1, 1, 1, 1, 1], vec![15, 15, 14, 14, 14, 14, 14])]
    #[case(1000, &[100, 1], vec![991, 9])]
    fn weighted_shares_add_up_and_give_the_rest_to_the_first(
        #[case] amount: i64,
        #[case] weights: &[i64],
        #[case] expected: Vec<i64>,
    ) {
        let shares = weighted_shares(amount, weights);
        assert_eq!(shares, expected);
        assert_eq!(shares.iter().sum::<i64>(), amount);
    }

    #[test]
    fn eg12_a_split_by_shares_keeps_the_weights_and_follows_the_resident_order() {
        let draft = resolve(weighted(1000, &[(B, 1), (A, 2)]), &flat()).unwrap();
        assert_eq!(cents(&draft), [(id(A), 667), (id(B), 333)]);
        assert_eq!(
            draft.shares.iter().map(|s| s.weight).collect::<Vec<_>>(),
            [Some(2), Some(1)]
        );
        assert_eq!(draft.split, Split::Shares);
        // A resident left out of the weights gets nothing.
        let two = resolve(weighted(900, &[(A, 1), (C, 2)]), &flat()).unwrap();
        assert_eq!(cents(&two), [(id(A), 300), (id(C), 600)]);
    }

    #[test]
    fn weights_are_checked() {
        let code = |input: Input| {
            let errors = resolve(input, &flat()).unwrap_err();
            (
                errors.errors()[0].path.clone(),
                errors.errors()[0].code.to_string(),
            )
        };
        let error = |path: &str, code: &str| (path.to_owned(), code.to_owned());
        assert_eq!(code(weighted(100, &[])), error("weights", "required"));
        assert_eq!(
            code(expense(100, A, Split::Shares)),
            error("weights", "required")
        );
        assert_eq!(
            code(weighted(100, &[(A, 0)])),
            error("weights[0].weight", "out_of_range")
        );
        assert_eq!(
            code(weighted(100, &[(A, 101)])),
            error("weights[0].weight", "out_of_range")
        );
        assert_eq!(
            code(weighted(100, &[(A, 1), (A, 1)])),
            error("weights[1].resident_id", "duplicate")
        );
        assert_eq!(
            code(weighted(100, &[(A, 1), (99, 1)])),
            error("weights[1].resident_id", "unknown_resident")
        );
        // Weights belong to `split: shares` only; shares and participants must not come along.
        assert_eq!(
            code(Input {
                weights: weighted(100, &[(A, 1)]).weights,
                ..equal(100, &[A])
            }),
            error("weights", "not_allowed")
        );
        assert_eq!(
            code(Input {
                shares: amounts(100, &[(A, 100)]).shares,
                ..weighted(100, &[(A, 1)])
            }),
            error("shares", "not_allowed")
        );
        assert_eq!(
            code(Input {
                participants: equal(100, &[A]).participants,
                ..weighted(100, &[(A, 1)])
            }),
            error("participants", "not_allowed")
        );
        assert!(resolve(weighted(100, &[(A, 100)]), &flat()).is_ok());
    }

    /// An income needs a title like an expense; a transfer takes no category.
    #[test]
    fn income_and_category_rules() {
        let income = Input {
            kind: Kind::Income,
            title: None,
            category: Some(Category::Household),
            ..equal(1000, &[A, B])
        };
        let errors = resolve(income.clone(), &flat()).unwrap_err();
        assert_eq!(errors.errors()[0].path, "title");
        let titled = Input {
            title: Some("Kaution zurück".to_owned()),
            ..income
        };
        let draft = resolve(titled, &flat()).unwrap();
        assert_eq!(draft.kind, Kind::Income);
        assert_eq!(draft.category, Some(Category::Household));
        assert_eq!(cents(&draft), [(id(A), 500), (id(B), 500)]);

        let transfer = Input {
            kind: Kind::Transfer,
            title: None,
            category: Some(Category::Other),
            ..amounts(1000, &[(B, 1000)])
        };
        let errors = resolve(transfer, &flat()).unwrap_err();
        assert_eq!(errors.errors()[0].path, "category");
        assert_eq!(errors.errors()[0].code, "not_allowed");
    }

    #[test]
    fn category_and_kind_keys_round_trip() {
        for category in [
            Category::Groceries,
            Category::Household,
            Category::Rent,
            Category::Utilities,
            Category::Leisure,
            Category::Transport,
            Category::Other,
        ] {
            assert_eq!(Category::from_key(category.key()), Some(category));
        }
        assert_eq!(Category::from_key("pets"), None);
        for kind in [Kind::Expense, Kind::Transfer, Kind::Income] {
            assert_eq!(Kind::from_key(kind.key()), Some(kind));
        }
        for split in [Split::Equal, Split::Amounts, Split::Shares] {
            assert_eq!(Split::from_key(split.key()), Some(split));
        }
    }

    /// EG13: an income of 90,00 received by A for A, B, C: A -60, B +30, C +30 on its own.
    #[test]
    fn eg13_an_income_is_the_mirror_image_of_an_expense() {
        let refund: Spec = (Kind::Income, A, 9000, &[(A, 3000), (B, 3000), (C, 3000)]);
        let result = balances(&flows(&[refund]));
        assert_eq!(
            cents_of(&result),
            [(id(A), -6000), (id(B), 3000), (id(C), 3000)]
        );
        // Whoever holds the money owes the others their parts.
        assert_eq!(
            payments(&settle(&result)),
            [(id(A), id(B), 3000), (id(A), id(C), 3000)]
        );
        // An income is not an expense: no statistics.
        assert!(result.iter().all(|b| b.paid == 0 && b.share == 0));
    }

    /// EG14: mixed kinds still add up to zero; statistics count expenses only.
    #[test]
    fn eg14_mixed_kinds_add_up_to_zero_and_statistics_count_expenses() {
        let entries: [Spec; 4] = [
            (Kind::Expense, A, 3000, &[(A, 1000), (B, 1000), (C, 1000)]),
            (Kind::Expense, B, 1000, &[(A, 500), (B, 500)]),
            (Kind::Income, C, 600, &[(A, 200), (B, 200), (C, 200)]),
            (Kind::Transfer, B, 700, &[(A, 700)]),
        ];
        let result = balances(&flows(&entries));
        assert_eq!(result.iter().map(|b| b.cents).sum::<i64>(), 0);
        // A: +3000 -1000 -500 +200 -700 = 1000 ... paid 3000, share 1500
        let of = |n: u128| *result.iter().find(|b| b.resident == id(n)).unwrap();
        assert_eq!((of(A).cents, of(A).paid, of(A).share), (1000, 3000, 1500));
        // B: -1000 +1000 -500 +200 +700 = 400, paid 1000, share 1500
        assert_eq!((of(B).cents, of(B).paid, of(B).share), (400, 1000, 1500));
        // C: -1000 -600 +200 = -1400, paid 0, share 1000
        assert_eq!((of(C).cents, of(C).paid, of(C).share), (-1400, 0, 1000));
        let net: i64 = entries
            .iter()
            .filter(|spec| spec.0 == Kind::Expense)
            .map(|spec| spec.2)
            .sum();
        assert_eq!(net, 4000);
        assert_eq!(result.iter().map(|b| b.paid).sum::<i64>(), net);
        assert_eq!(result.iter().map(|b| b.share).sum::<i64>(), net);
    }
}
