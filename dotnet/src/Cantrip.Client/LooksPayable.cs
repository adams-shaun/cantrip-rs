using Cantrip.Protocol;

namespace Cantrip.Client;

/// <summary>
/// Whether an option of a priority looks payable to its seat: the client's own naive look, for lighting plays up and for
/// the seats that try only what looks payable. Every play the rules let be begun is offered whatever it costs, and an
/// unpayable one is cancelled as it is paid (CR 601.2h, 734.1), so this gates nothing; it is presentation, worked out here
/// from what the seat knows (the owner's decision of 2026-12-15, <c>docs/engine-design.md</c>, "Payments as parts"): the option's cost as the
/// engine sends it (<see cref="ActionOptionMessage.Cost"/>, <see cref="ActionOptionMessage.LifeCost"/>), the prompt's own
/// mana abilities, and the seat's view.
/// <para>
/// Each part is one step against the board as it stands: the mana against the pool and one activation of each other
/// source's mana ability, no order and no chains (a mana ability that costs mana is no source); the life against the life
/// total, a Phyrexian symbol no source pays paid with 2 more; the source untapped and not summoning sick for {T}; enough
/// permanents, untapped ones, cards in hand or graveyard, energy or counters on the source for the rest. Anything that takes
/// more than one step to pay is not accounted for, by the owner's ruling: such a play may come out unlit, and can still be
/// tried.
/// </para>
/// </summary>
public static class LooksPayable
{
    /// <summary>
    /// Marks every option of <paramref name="prompt"/> (<see cref="ActionOptionMessage.Affordable"/>): a priority's by
    /// <see cref="Of"/>, any other prompt's as payable.
    /// </summary>
    public static void Judge(PromptPayload? prompt, PlayerView? view)
    {
        switch (prompt)
        {
            case PriorityPromptMessage priority:
                foreach (ActionOptionMessage option in priority.Options)
                {
                    option.Affordable = Of(option, priority.Options, view, priority.Player);
                }

                break;
            case PayCostsPromptMessage pay:
                Payable(pay.Options);
                break;
            case UnlessPaysPromptMessage unless:
                Payable(unless.Options);
                break;
            case ActivateManaAbilityPromptMessage activate:
                Payable(activate.Options);
                break;
        }

        static void Payable(List<ActionOptionMessage> options) => options.ForEach(option => option.Affordable = true);
    }

    /// <summary>
    /// Whether <paramref name="option"/>, one of <paramref name="offered"/>, looks payable to <paramref name="player"/> on
    /// <paramref name="view"/>. True where the view says nothing of the player.
    /// </summary>
    public static bool Of(ActionOptionMessage option, IReadOnlyList<ActionOptionMessage> offered, PlayerView? view, int player)
    {
        ArgumentNullException.ThrowIfNull(option);
        ArgumentNullException.ThrowIfNull(offered);
        if (view?.Players.Find(p => p.Seat == player) is not { } payer)
        {
            return true;
        }

        OptionCostView cost = option.Cost;
        ObjectView? source = option.Source.IsNone ? null : view.Objects.Find(o => o.Handle == option.Source);
        return Others(cost, source, view, payer)
            && Mana(option, cost, offered, payer) is { } phyrexianLife
            && option.LifeCost + phyrexianLife <= payer.Life;
    }

    /// <summary>Each part of the cost but its mana and life, one step against the view.</summary>
    private static bool Others(OptionCostView cost, ObjectView? source, PlayerView view, PlayerSummaryView payer)
    {
        if (cost.Tap && source is { Zone: ZoneKindView.Battlefield } && (source.Tapped || source.SummoningSick))
        {
            return false;
        }

        List<ObjectView> mine = view.Objects.FindAll(o => o.Zone == ZoneKindView.Battlefield && o.Controller == payer.Seat);
        if (mine.Count < cost.Permanents || mine.Count(o => !o.Tapped && (!cost.Tap || o != source)) < cost.TapPermanents)
        {
            return false;
        }

        int inHand = payer.HandCount - (source is { Zone: ZoneKindView.Hand } ? 1 : 0);
        int inGraveyard = (view.Zones.Find(z => z.Kind == ZoneKindView.Graveyard && z.Owner == payer.Seat)?.Count ?? 0)
            - (source is { Zone: ZoneKindView.Graveyard } ? 1 : 0);
        return inHand >= cost.Discards + cost.ExileFromHand
            && inGraveyard >= cost.ExileFromGraveyard
            && payer.Energy >= cost.Energy
            && (cost.Counters == 0 || (source?.Counters.Find(c => c.Name == cost.Counter)?.Count ?? 0) >= cost.Counters);
    }

    /// <summary>
    /// Whether the cost's mana is covered by the pool and one activation of each other mana source the prompt offers, and
    /// the life its Phyrexian symbols then take; null where it is not covered.
    /// </summary>
    private static int? Mana(ActionOptionMessage option, OptionCostView cost, IReadOnlyList<ActionOptionMessage> offered, PlayerSummaryView payer)
    {
        int generic = cost.Generic + cost.Snow;
        if (generic == 0 && cost.Colored.Count == 0 && cost.Hybrid.Count == 0 && cost.Colorless == 0)
        {
            return 0;
        }

        // What there is to pay with: each unit of pool mana, and each source's units, as the types each may be.
        List<int> units = [];
        for (int type = 0; type < Math.Min(payer.Mana.Length, 6); type++)
        {
            units.AddRange(Enumerable.Repeat(1 << type, Math.Max(0, payer.Mana[type])));
        }

        // The option's own source is no source where the option taps it, or is itself one of its mana abilities.
        bool ownSource = cost.Tap || AutoMana.IsManaAbility(option);
        List<ActionOptionMessage> sources = [.. offered.Where(other => other != option && AutoMana.IsManaAbility(other) && !other.PaysNothing
            && !CostsMana(other.Cost) && !(ownSource && !option.Source.IsNone && other.Source == option.Source))];
        foreach (IGrouping<int, ActionOptionMessage> group in sources.Select((other, i) => (other, i))
            .GroupBy(pair => pair.other.Source.IsNone ? -1 - pair.i : pair.other.Source.Value, pair => pair.other))
        {
            List<List<int>> yields = [.. group.Select(Units).Where(yield => yield.Count > 0)];
            if (yields.Count == 0)
            {
                continue;
            }

            // One activation of the source: one unit of any of the types its abilities add, or its biggest ability's units.
            units.AddRange(yields.TrueForAll(yield => yield.Count == 1)
                ? [yields.Aggregate(0, (mask, yield) => mask | yield[0])]
                : yields.MaxBy(yield => yield.Count)!);
        }

        // The symbols only some mana pays, matched to the units; then the generic mana from what is left; then each Phyrexian
        // symbol from what is left after that, or 2 life.
        List<int> symbols = [.. cost.Colored.Select(color => 1 << (int)color)];
        symbols.AddRange(Enumerable.Repeat(1 << (int)ManaTypeView.Colorless, cost.Colorless));
        symbols.AddRange(cost.Hybrid.Where(h => h.LifeCost == 0).Select(Mask));
        int[] matched = Match(symbols, units);
        if (matched.Count(unit => unit >= 0) < symbols.Count)
        {
            return null;
        }

        List<int> left = [.. units.Where((_, i) => !matched.Contains(i))];
        if (left.Count < generic)
        {
            return null;
        }

        List<int> spare = [.. left.Skip(generic)];
        int life = 0;
        foreach (HybridSymbolView phyrexian in cost.Hybrid.Where(h => h.LifeCost > 0))
        {
            int at = spare.FindIndex(unit => (unit & Mask(phyrexian)) != 0);
            if (at >= 0)
            {
                spare.RemoveAt(at);
            }
            else
            {
                life += phyrexian.LifeCost;
            }
        }

        return life;
    }

    /// <summary>Whether a mana ability's own cost takes mana: a step before its own, which this look does not take.</summary>
    private static bool CostsMana(OptionCostView cost) =>
        cost.Generic > 0 || cost.Colored.Count > 0 || cost.Hybrid.Count > 0 || cost.Colorless > 0 || cost.Snow > 0;

    /// <summary>The units of mana one activation of a mana ability adds, each as the types it may be.</summary>
    private static List<int> Units(ActionOptionMessage ability)
    {
        int choices = ability.ColorChoices.Aggregate(0, (mask, color) => mask | (1 << (int)color));
        if (ability.ProducesAlternatives.Count > 0)
        {
            return [.. ability.ProducesAlternatives.MaxBy(bundle => bundle.Count)!.Select(type => 1 << (int)type)];
        }

        List<int> units = [.. ability.Produces.Select(type => 1 << (int)type)];
        if (choices != 0)
        {
            units.AddRange(Enumerable.Repeat(choices, ability.ProducesOfAnyOneColor + ability.ProducesOfAnyColorEach));
        }

        return units;
    }

    private static int Mask(HybridSymbolView symbol) => symbol.Colors.Aggregate(0, (mask, color) => mask | (1 << (int)color));

    /// <summary>
    /// The unit each symbol is paid with (an index into <paramref name="units"/>, or -1), in a largest matching of symbols to
    /// units that may pay them (augmenting paths): a {W/U} beside a {U} takes the Plains, not the only Island.
    /// </summary>
    private static int[] Match(List<int> symbols, List<int> units)
    {
        int[] unitOf = [.. Enumerable.Repeat(-1, symbols.Count)];
        int[] symbolOf = [.. Enumerable.Repeat(-1, units.Count)];
        for (int symbol = 0; symbol < symbols.Count; symbol++)
        {
            Augment(symbol, new bool[units.Count]);
        }

        return unitOf;

        bool Augment(int symbol, bool[] seen)
        {
            for (int unit = 0; unit < units.Count; unit++)
            {
                if (seen[unit] || (units[unit] & symbols[symbol]) == 0)
                {
                    continue;
                }

                seen[unit] = true;
                if (symbolOf[unit] < 0 || Augment(symbolOf[unit], seen))
                {
                    symbolOf[unit] = symbol;
                    unitOf[symbol] = unit;
                    return true;
                }
            }

            return false;
        }
    }
}
