//! The mana a player could have: what their mana abilities make (`yields`), all there is to pay with (`available`), whether it
//! pays a cost (`search`), and what mana may pay which symbol (`spending`).

pub(crate) mod available;
pub(crate) mod unsure;
pub(crate) mod search;
pub(crate) mod spending;
pub(crate) mod yields;
