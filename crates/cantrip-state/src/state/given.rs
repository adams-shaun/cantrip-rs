//! Which abilities an object has are the ones an effect gave it at first, and which are others it had again after it lost
//! those (CR 607.5). See `GivenAbility`.

use super::*;

/// An ability an effect gave an object, which something of the game remembers: an activation or a triggering a limit counts
/// (CR 113.2c), a card exiled with it or a choice it made (CR 607.2), a state trigger held back (CR 603.8). Lost and had
/// again, it is another ability: "that link only lasts as long as [it] has those abilities. If it loses the abilities and then
/// regains them, the link is lost" (CR 607.5; Thranduil, the Elvenking's ruling of 2026-06-29, Conspicuous Snoop's of
/// 2020-06-23). Nothing else the game keeps says so: the layers work out which abilities an object has now, no event says it
/// lost one, and the effect that gives it - a static ability's, which goes on - is the same before and after. So this is
/// present rules state, kept as it changes, as a World's interval is (`Obj::world_since`, CR 704.5k).
///
/// An ability is kept here from the first time it is used, and with it the others the effect gives the object out of the same
/// text, which are linked to it: they end together. One nothing remembers may come and go unseen, as nothing can tell. With no
/// `ability` it stands for those of the text its object did not have then: had later, they are others than the effect's first.
///
/// The text a copy effect gives a permanent is kept as one (`by` is `AcquiredBy::Copy`): its abilities are linked for as long
/// as it copies that object (Nascent Metamorph's ruling of 2020-04-17), whatever takes them meanwhile. So is the text a card
/// entered with as a copy (Clone), once another copy effect covers it (`by` is `Acquired::OWN`): what its card prints is another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GivenAbility {
    pub holder: ObjectId,
    /// The card whose text it is, as linked abilities know it (`Linked::text`).
    pub text: CardId,
    /// The effect that gives it, as it is named before any of it was lost (`GameState::named`).
    pub by: Acquired,
    pub ability: Option<AbilityRef>,
    /// The timestamp at which the one before ended, which names the one had since; 0 for the effect's first.
    pub since: u32,
    pub had: bool,
}

impl GivenAbility {
    /// The ability had since the last one ended, or that will be had next.
    fn name(&self) -> Acquired {
        match self.by.by {
            _ if self.since == 0 => self.by,
            AcquiredBy::Own => Acquired { by: AcquiredBy::Copy, stamp: self.since, ..self.by },
            AcquiredBy::Copy | AcquiredBy::Grant => Acquired { stamp: self.since, ..self.by },
        }
    }
}

impl GameState {
    /// The abilities of `text` that the effect `by` gives `holder`, where they are kept (`given`).
    fn given_by<'a>(&'a self, holder: ObjectId, text: CardId, by: &'a Acquired) -> impl Iterator<Item = &'a GivenAbility> {
        self.given.iter().filter(move |g| g.holder == holder && g.by == *by && (g.text == text || by.by == AcquiredBy::Copy))
    }

    /// How linked abilities and limits know `ability`, which the effect `by` gives `holder` out of `text`: by that
    /// effect, or, where the object lost it and has it again, by when the one before ended.
    pub fn named(&self, holder: ObjectId, text: CardId, by: Acquired, ability: AbilityRef) -> Acquired {
        if self.given.is_empty() {
            return by;
        }
        self.given_by(holder, text, &by)
            .find(|g| g.ability == Some(ability))
            .or_else(|| self.given_by(holder, text, &by).find(|g| g.ability.is_none()))
            .map_or(by, GivenAbility::name)
    }

    /// Whether the abilities of `text` named `name` that `holder` was given are kept already.
    pub fn is_given(&self, holder: ObjectId, text: CardId, name: Acquired) -> bool {
        self.given.iter().any(|g| g.holder == holder && (g.text == text || name.by == AcquiredBy::Copy) && (g.by == name || g.name() == name))
    }

    /// Whether the effect `by` could still give an ability: what makes it, and what it lends from, is there. One that has ended
    /// never comes back (CR 400.7, 611.2a), and what it gave needs no name any more.
    pub fn still_gives(&self, by: Acquired) -> bool {
        let there = |id: ObjectId| id == ObjectId::NONE || (self.obj(id).became.is_none() && !self.obj(id).zone.is(ZoneKind::Gone));
        there(by.source)
            && there(by.donor)
            && (by.stamp == 0 || self.effects.iter().any(|e| e.timestamp == by.stamp && matches!(e.kind, EffectKind::AddAbility(_) | EffectKind::RestoreCopy(_))))
    }

    pub fn set_given(&mut self, given: Vec<GivenAbility>) {
        let old = std::mem::replace(&mut self.given, given);
        self.log(Undo::GivenSet(old));
    }

    /// How `id` has the abilities of `text`, a text it has now (CR 607.5, 707.2): by the latest copy effect still on it, which
    /// made its copiable values what they are (`EffectKind::RestoreCopy`), or as its own. What an ability of that text is
    /// linked by (`Linked::acquired`); an ability an effect granted it is not of that text. A copy effect that another covered for a
    /// while is another than it was (`GivenAbility`), the one a card entered by too, but what is printed on a card merged with it is not.
    pub fn copy_acquired(&self, id: ObjectId, text: CardId) -> Acquired {
        let by = self.copied_by(id);
        if self.given.is_empty() {
            return by;
        }
        let Some(kept) = self.given.iter().find(|g| g.holder == id && g.by == by) else { return by };
        let merged = |m: &Merge| m.parts.iter().any(|p| p.card == text || p.copy.map_or(p.face, |c| c.card) == text);
        if by == Acquired::OWN && self.merge_of(id).is_some_and(merged) { by } else { kept.name() }
    }

    /// The copy effect that gives `id` the text it has, by its timestamp, or its own text.
    pub fn copied_by(&self, id: ObjectId) -> Acquired {
        self.effects
            .iter()
            .filter(|e| e.affected == id && matches!(e.kind, EffectKind::RestoreCopy(_)))
            .map(|e| e.timestamp)
            .max()
            .map_or(Acquired::OWN, |stamp| Acquired { by: AcquiredBy::Copy, stamp, ..Acquired::OWN })
    }
}
