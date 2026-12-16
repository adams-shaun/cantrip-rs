use cantrip_api::*;

// The predicate must reject a zero proposal left by an earlier replacement, so it cannot
// create another replacement choice or draw instruction for an event that no longer exists.
struct UnusedQuery;
impl Query for UnusedQuery {
    fn words(&self, _: ObjectId) -> Words { unreachable!() }
    fn others_text(&self) -> OthersText<'_> { OthersText::NONE }
    fn can_attach_to(&self, _: ObjectId, _: ObjectId) -> bool { unreachable!() }
    fn enchanting_forbidden(&self, _: ObjectId, _: ObjectId, _: bool) -> bool { unreachable!() }
        fn ability_giver(&self, _: &Asker) -> Option<ObjectId> { unreachable!() }
        fn can_untap(&self, _: ObjectId) -> bool { unreachable!() }
        fn goaders(&self, _: ObjectId) -> Vec<PlayerId> { unreachable!() }
        fn colorless_as_damage_source(&self, _: ObjectId, _: ColorSet) -> bool { unreachable!() }
        fn has_granted_way(&self, _: ObjectId) -> bool { unreachable!() }
    fn state(&self) -> &GameState { panic!("predicate does not inspect state") }
    fn card(&self, _: CardId) -> &'static CardDef { panic!("unused") }
    fn card_table(&self) -> &CardTable { panic!("unused") }
    fn chars(&self, _: ObjectId) -> Chars { panic!("unused") }
    fn token_chars(&self, _: CardId, _: Option<Copiable>) -> Chars { panic!("unused") }
    fn lost_all_abilities(&self, _: ObjectId) -> bool { panic!("unused") }
    fn card_id(&self, _: &'static CardDef) -> CardId { panic!("unused") }
    fn events(&self) -> &[Record] { panic!("unused") }
    fn linked_card(&self, _: CardId) -> CardId { panic!("unused") }
    fn names_its_source(&self, _: Waiting) -> bool { panic!("unused") }
    fn text_linked(&self, _: ObjectId) -> Linked { panic!("unused") }
    fn can_target(&self, _: &Asker, _: Target) -> bool { panic!("unused") }
}

#[test]
fn only_positive_life_gains_of_the_controller_are_replaced() {
    let card = cantrip_cards::all().into_iter().find(|card| card.name == "Lich").unwrap();
    let applies = card.replacements[0].applies;
    let me = PlayerId(0);
    // Lich's replacement effect, by its place in the text: the query reads nothing of it.
    let asker = Asker::ability(ObjectId(0), me, AbilityInstance::new(AbilityRef::rule(CardId(0), 0), Acquired::OWN), None);
    let event = |player, amount| Proposal::LifeChange(LifeChange::of(player, amount));
    assert!(applies(&UnusedQuery, &asker, &event(me, 1)));
    assert!(!applies(&UnusedQuery, &asker, &event(me, 0)));
    assert!(!applies(&UnusedQuery, &asker, &event(me, -1)));
    assert!(!applies(&UnusedQuery, &asker, &event(PlayerId(1), 1)));
}
