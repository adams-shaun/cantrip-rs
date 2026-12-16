//! Paying from the pool without being told (`AutoPay`): the scenario runner's payment, which the AI player
//! (`cantrip_ai::pay::pay`) pays with first too. `auto_pay` is told what a line says (`PayPlan`) and answers one payment
//! question at a time.

use std::collections::VecDeque;

use crate::*;

/// Pool mana a payment spends: its kind, its restriction (CR 106.6), and the name of the source that produced it, for
/// mana of one kind from several sources.
/// A `Spend:` item: the mana, its restriction, the source it is told apart by, what that source was and wasn't as it produced
/// it (`Snow`, `NonSnow`, `Cave`), whether it pays {S}, whether a "when that mana is spent" ability rides it (`Riding` /
/// `NonRiding`, CR 603.7a: the first rider offered), and the type it is spent as though it were (`W as R`, CR 609.4b:
/// `ActionOption::spend_as`), none for as itself.
pub type Spend = (Mana, Option<ManaRestriction>, Option<String>, SourceWas, Option<bool>, Option<bool>, Option<Mana>);

/// What a `Spend:` item says the source of its mana was as it produced it (CR 106.3), and what it says it was not; nothing
/// said is either.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SourceWas {
    pub is: SourceKinds,
    pub not: SourceKinds,
}

impl SourceWas {
    /// Whether mana of a source that was `kinds` is what the item says.
    pub fn fits(self, kinds: SourceKinds) -> bool {
        self.is.among(kinds) == self.is && self.not.among(kinds).is_empty()
    }
}

/// What a payment is told to do beyond paying what is owed from the pool: the X or kicker count to announce, the pool
/// mana to spend first, and how many cards Delve exiles from the graveyard, the first offered each time (CR 702.66a).
/// (The creatures a scenario line's `Convoke:` taps are the scenario runner's to name, as its other objects are.)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PayPlan {
    pub x: Option<u32>,
    pub spend: VecDeque<Spend>,
    pub delve: u32,
}

impl PayPlan {
    pub fn new(x: Option<u32>, spend: VecDeque<Spend>) -> PayPlan {
        PayPlan { x, spend, delve: 0 }
    }
}

/// Whether `mana` pays any of what is `owed`.
pub fn pays(owed: &ManaCost, mana: Mana) -> bool {
    owed.plain_generic() > 0
        || owed.x_part() > 0 && owed.x_mana.may_pay(mana)
        || owed.symbols[mana as usize] > 0
        || owed.hybrid.find(|(a, b)| a == mana || b == mana).is_some()
}

/// One answer towards paying a `PayCosts` request from the pool, as `plan` says (`AutoPay`): the X announced, then
/// Delve, then `Spend:`, then any pool mana that pays what is owed, then confirming. `None` where it has nothing to answer
/// with (more mana is needed); an error where the plan names what is not offered.
pub fn auto_pay(
    game: &Game,
    request: &Request,
    plan: &mut PayPlan,
) -> Result<Option<Answer>, String> {
    let RequestKind::PayCosts {
        remaining,
        options,
        announcing,
        x,
        most,
        least,
        ..
    } = &request.kind
    else {
        return Ok(None);
    };
    let offers = |kind: ActionKind| options.iter().find(|o| o.kind == kind);
    if *announcing {
        // X, or how many times it is kicked, announced in one answer within what the question allows; a plan that says
        // none announces the value the question starts at, as a page does: the least it may be (an X that can't be 0 is
        // 1), or the X a reduction already announced pays for ("{2} less for each card exiled this way", `PayRule::less`).
        let want = plan.x.map_or(*x, u32::from);
        return Ok((*least..=*most).contains(&want).then_some(Answer::Announce(want)));
    }
    // Delve exiles that many cards from the graveyard, the first offered each time: what pays the cost instead of mana (CR
    // 601.2h).
    if plan.delve > 0
        && let Some(o) = options.iter().find(|o| o.kind == ActionKind::ExileToPay)
    {
        plan.delve -= 1;
        return Ok(Some(Answer::Act(Action::of(o))));
    }
    let assign: Vec<&ActionOption> = options
        .iter()
        .filter(|o| o.kind == ActionKind::AssignMana)
        .collect();
    if !assign.is_empty()
        && let Some(wanted) = plan.spend.pop_front()
    {
        let from = |o: &ActionOption| o.source.map(|s| game.known_name(s).to_string());
        return match assign.iter().find(|o| {
            (o.mana, o.restriction, o.spend_as) == (Some(wanted.0), wanted.1, wanted.6)
                // An option names what its source was of the kinds the payment tells apart alone, and whether it was snow.
                && wanted.3.fits(if o.snow { o.kinds.and(SourceKinds::of(SourceKind::Snow)) } else { o.kinds })
                // Mana told apart by what its source was alone, and not by whose it is, is named by that: a bare `C` is the
                // mana nothing tells apart.
                && (o.source.is_some() || o.kinds.is_empty() || !wanted.3.is.among(o.kinds).is_empty())
                && wanted.4.is_none_or(|pay_snow| pay_snow == o.pay_snow)
                // An option says which delayed ability rides its mana, if one does (`ActionOption::rider`): `Riding` takes the
                // first of a source's riders offered.
                && wanted.5.is_none_or(|riding| riding == (o.rider != 0))
                && from(o).map(|n| n.to_ascii_lowercase())
                    == wanted.2.as_ref().map(|n| n.to_ascii_lowercase())
        }) {
            Some(o) => Ok(Some(Answer::Act(Action::of(o)))),
            None => Err(format!(
                "Spend: names {wanted:?}, but the pool mana offered is {:?}",
                assign.iter().map(|o| (o.mana, o.kinds, from(o))).collect::<Vec<_>>()
            )),
        };
    }
    if remaining.snow > 0 || assign.iter().any(|o| o.snow) {
        let viable = game.viable_pool_assignments(request.player, remaining, options);
        return Ok(viable.first().map(|&i| Answer::Act(Action::of(&options[i]))));
    }
    if !remaining.is_zero()
        && let Some(o) = assign
            .iter()
            // A unit offered as though it were another type pays as that type (CR 609.4b).
            .find(|o| o.mana.is_some_and(|m| pays(remaining, o.spend_as.unwrap_or(m))))
    {
        return Ok(Some(Answer::Act(Action::of(o))));
    }
    if let Some(o) = offers(ActionKind::ConfirmCasting) {
        return Ok(Some(Answer::Act(Action::of(o))));
    }
    Ok(None)
}
