use cantrip_api::*;
use cantrip_mechanics::replacements::an_opponent_would_mill;
use cantrip_oracle as oracle;

/// "... they mill twice that many cards instead" (CR 614.1a). Each such effect applies once to an event (CR 614.5), so a
/// second Bruvac doubles again (four times as many).
fn twice_that_many(_: &dyn Query, _: &Asker, proposal: &mut Proposal) {
    if let Proposal::Mill(m) = proposal {
        m.count *= 2;
    }
}

pub static CARD: CardDef = CardDef {
    replacements: &[replacement(ReplacementKind::Mill, an_opponent_would_mill, twice_that_many, "mills twice that many cards instead")],
    ..oracle::BRUVAC_THE_GRANDILOQUENT
};
