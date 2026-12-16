//! Exact identities for objects used in paying costs.

/// Provenance of one separately announced component of a spell's total cost.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CostOrigin {
    /// The locked-in combined mana cost, after cost changes and reductions.
    ManaTotal,
    CastingWay,
    PrintedAdditional,
    PermissionAdditional,
    AdditionalChoice(usize),
    Optional,
    Kicker(usize),
    Modal(usize),
    Targets,
    GrantedOptional(usize),
    /// An additional cost a static ability of this permanent applies to the spell or ability (CR 118.8, 601.2f).
    Imposed(crate::ObjectId),
}

/// The part of a cost an object paid. `Part` names a part that is a rule of its own by its place among the cost's
/// (`cantrip_api::pay::PayParts`) - an object that paid for mana (convoke's creature, delve's card) by its part's place among
/// those that pay for the mana total's (`CostOrigin::ManaTotal`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CostPart { Part(usize), Choose }

/// Immutable provenance shared by a recorded cost-object event and history queries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CostReceiptDetails {
    /// Which of the costs paid together it paid (CR 601.2f): a spell's or an ability's own (`CostOrigin::CastingWay`) or one added
    /// to it. None for a cost paid as something resolves and a cost to attack or block, each paid alone.
    pub origin: Option<CostOrigin>,
    pub part: CostPart,
}
