using Cantrip.Protocol;

namespace Cantrip.Client;

/// <summary>
/// What a cost still owes, whichever prompt is asking for it: paying for a spell, or paying to stop one.
/// <para>
/// The two prompts describe what is left the same way — generic, and one entry per coloured symbol — so the thing
/// that reads them says so once rather than twice.
/// </para>
/// </summary>
public sealed class ManaOwed
{
    private ManaOwed(
        int generic,
        IReadOnlyList<ColorView> colored,
        IReadOnlyList<HybridSymbolView> hybrid,
        int colorless,
        uint snow = 0)
    {
        Generic = generic;
        Colored = colored;
        Hybrid = hybrid;
        Colorless = colorless;
        Snow = snow;
    }

    /// <summary>Generic mana still owed. Any mana at all pays it.</summary>
    public int Generic { get; }

    /// <summary>Coloured symbols still owed, one entry per symbol: <c>{U}{U}</c> is two entries.</summary>
    public IReadOnlyList<ColorView> Colored { get; }

    /// <summary>Hybrid and Phyrexian symbols still owed, each payable with one of its colours (also life, for Phyrexian).</summary>
    public IReadOnlyList<HybridSymbolView> Hybrid { get; }

    /// <summary>
    /// Colorless symbols {C} still owed (CR 107.4c). Only colorless mana pays one, so it is a requirement of its own
    /// rather than part of <see cref="Generic"/>. Always zero for an "unless you pay" cost, whose prompt does not carry it.
    /// </summary>
    public int Colorless { get; }

    /// <summary>Snow symbols require mana produced by a snow source, of any type.</summary>
    public uint Snow { get; }

    /// <summary>Whether anything is owed at all.</summary>
    public bool Any => Generic > 0 || Colored.Count > 0 || Hybrid.Count > 0 || Colorless > 0 || Snow > 0;

    /// <summary>
    /// What the prompt on the board still owes, or null when the prompt is not one that mana is being paid to.
    /// <para>
    /// A spell with {X} that owes nothing is owed one generic: the next mana raises X, and X is generic mana, so a
    /// land tapped for it is chosen on exactly the grounds a land tapped for the rest of the cost would be.
    /// </para>
    /// </summary>
    public static ManaOwed? Of(PromptPayload? prompt) => prompt switch
    {
        // The announcement of X (CR 601.2b) is not a payment: nothing is paid until the targets are chosen.
        PayCostsPromptMessage { AnnouncesXOrKicks: false } pay => OfPayment(pay),
        UnlessPaysPromptMessage unless => new ManaOwed(
            unless.RemainingGeneric,
            unless.RemainingColored,
            unless.RemainingHybrid,
            colorless: 0, snow: unless.RemainingSnow),
        _ => null,
    };

    private static ManaOwed OfPayment(PayCostsPromptMessage pay)
    {
        OwedMana owed = OwedMana.Of(pay);
        return new ManaOwed(
            owed.Generic + (pay.HasX && !pay.ManaAbilities
                && owed.Generic == 0
                && owed.Colored.Count == 0
                && owed.Hybrid.Count == 0
                && owed.Colorless == 0 && owed.Snow == 0 ? 1 : 0),
            owed.Colored,
            owed.Hybrid,
            owed.Colorless, owed.Snow);
    }

    /// <summary>How many remaining symbols a colour could pay, including either half of a hybrid symbol.</summary>
    public int CountOf(ColorView color) =>
        Colored.Count(owed => owed == color) + Hybrid.Count(owed => owed.Accepts(color));
}

/// <summary>
/// What a payment still owes, as requirements a source of mana is matched to: the coloured, hybrid and colorless symbols,
/// and the generic mana any mana pays. X's part that only some mana may pay ("Spend only black mana on X", CR 107.3,
/// 601.2h: <see cref="PayCostsPromptMessage.RemainingX"/>) is no generic mana here: each of it is a symbol of the one type
/// that may pay it, or one the types that may could each pay - so whatever taps a source for this payment, a bot's or the
/// page's, taps one whose mana X can spend. Where X takes one mana of each color at most (Emblazoned Golem), the server
/// drops a color from <see cref="PayCostsPromptMessage.XMana"/> once it has paid X, so what is left asks for the others.
/// </summary>
public sealed record OwedMana(List<ColorView> Colored, int Generic, List<HybridSymbolView> Hybrid, int Colorless, uint Snow)
{
    /// <summary>
    /// What <paramref name="pay"/> owes, less <paramref name="instead"/> of its generic mana that something besides mana pays
    /// (a creature or artifact tapped, a card exiled): X's part first, as the server has it.
    /// </summary>
    public static OwedMana Of(PayCostsPromptMessage pay, int instead = 0)
    {
        ArgumentNullException.ThrowIfNull(pay);
        int generic = Math.Max(0, pay.RemainingGeneric - Math.Max(0, instead));
        int x = Math.Min(Math.Max(0, Math.Min(pay.RemainingX, pay.RemainingGeneric) - Math.Max(0, instead)), generic);
        if (x <= 0 || pay.XMana.Count == 0)
        {
            return new OwedMana(pay.RemainingColored, generic, pay.RemainingHybrid, pay.RemainingColorless, pay.RemainingSnow);
        }

        List<ColorView> colored = [.. pay.RemainingColored];
        List<HybridSymbolView> hybrid = [.. pay.RemainingHybrid];
        int colorless = pay.RemainingColorless;
        List<ColorView> colors = [.. pay.XMana.Where(type => type != ManaTypeView.Colorless).Select(type => (ColorView)(int)type)];
        for (int i = 0; i < x; i++)
        {
            if (pay.XMana.Count == 1 && colors.Count == 1)
            {
                colored.Add(colors[0]);
            }
            else if (pay.XMana.Count == 1)
            {
                colorless++;
            }
            else
            {
                hybrid.Add(new HybridSymbolView { Colors = colors });
            }
        }

        return new OwedMana(colored, generic - x, hybrid, colorless, pay.RemainingSnow);
    }
}

/// <summary>
/// Which mana ability to use when a card with more than one is clicked while a cost is being paid, so the player
/// does not read a menu for a choice that only has one sensible answer.
/// <para>
/// The rule is scarcity. Every mana ability on the board is on the prompt, so the client can count, for each thing the
/// cost still asks for, how many <em>other</em> permanents could supply it. The clicked card is then spent on
/// whichever requirement the rest of the board is least able to cover: a Tundra tapped for {W} when the other lands
/// are Islands, and for {U} when there are Plains to spare.
/// </para>
/// <para>
/// Scarcity is counted as slack — other sources minus symbols owed — so a requirement asked for twice counts as
/// twice as tight. Generic is not ranked by slack against a coloured symbol, though: a card that can pay a symbol
/// pays it, because the source that would have paid it can pay the generic instead. Comparing the two by slack
/// spent the second of five any-colour Moxen on the generic of {3}{G}{G}, with the {G} still owed. Past a symbol
/// the rest of the board is short of, an ability that costs nothing comes before one that costs life or damage,
/// then coloured before generic, the tightest slack, and printed order. Nothing here decides which card to tap.
/// That is the player's click; this only decides what the card they tapped is for.
/// </para>
/// <para>
/// A source is counted for a requirement it could produce the mana for, whatever its mana may then be spent on: a
/// restricted source that cannot in fact pay for this spell is counted as though it could, which makes the colour it
/// produces look one commoner than it is. The server refuses nothing here — every answer this picks is one the
/// menu offered — so the cost of being wrong is a land tapped for the less useful of two colours, and the player
/// can take it back with Undo.
/// </para>
/// </summary>
public static class AutoMana
{
    /// <summary>
    /// The pool mana auto-mana spends without asking when the server asks which mana pays a cost (owner ruling 2026-12-06,
    /// #3857): plain colorless on generic mana - {2}{U}{U} with {U}{U}{U}{R}{R} and three colorless in the pool, the colorless
    /// pays the {2}. Null wherever that is a choice the player could care about, and the player is asked.
    /// <para>
    /// The server asks only where the pool could pay in more than one way (one way it pays by itself). Colorless can pay
    /// nothing but generic mana and {C}, so spending it on generic leaves every colored mana for what only it can pay, and the
    /// rest of the payment is asked as before. It is automatic only where it loses the player nothing:
    /// </para>
    /// <list type="bullet">
    /// <item>generic mana is still owed, and no {C}, no {S} (CR 107.4c, 107.4h) and no X that only some mana may pay (CR 107.3);</item>
    /// <item>the colorless the pool offers is one kind, and plain: no restriction (CR 106.6: Eldrazi Temple's, Mishra's
    /// Workshop's), not from a snow source, not told apart by its source (CR 106.3; mana a "when that mana is spent" ability
    /// rides always is), not spent as though it were another type (CR 609.4b);</item>
    /// <item>nothing besides mana is offered to pay (convoke, improvise, delve, waterbend, life for a Phyrexian symbol);</item>
    /// <item>what is paid for does not count the mana spent on it (<paramref name="countsManaSpent"/>: sunburst, converge,
    /// "if ... mana was spent"), where spending a color on the generic mana may be the point.</item>
    /// </list>
    /// </summary>
    public static ActionOptionMessage? ColorlessForGeneric(PayCostsPromptMessage pay, bool countsManaSpent)
    {
        ArgumentNullException.ThrowIfNull(pay);
        if (pay.ManaAbilities || pay.AnnouncesXOrKicks || pay.SpendsNoMana || pay.AssistStep.Length > 0 || countsManaSpent
            || (pay.RemainingX > 0 && pay.XMana.Count > 0)
            || pay.Options.Exists(option => option.Kind is ActionKindView.TapToPay or ActionKindView.ExileToPay or ActionKindView.PayLifeForSymbol))
        {
            return null;
        }

        OwedMana owed = OwedMana.Of(pay);
        if (owed.Generic <= 0 || owed.Colorless > 0 || owed.Snow > 0)
        {
            return null;
        }

        List<ActionOptionMessage> colorless = pay.Options.FindAll(option => option.Kind == ActionKindView.AssignMana
            && option.Produces.Count > 0 && option.Produces[0] == ManaTypeView.Colorless);
        return colorless is [var only] && Plain(only) ? only : null;

        static bool Plain(ActionOptionMessage option) =>
            option.Filter == ManaSpendFilterView.None && option.Effect == ManaSpendEffectView.None
            && option.SpendSubtypes.Count == 0 && option.SpendManaValue == 0 && option.SpendCard.IsNone
            && option.Source.IsNone && option.SourceWas.Length == 0 && !option.Snow && !option.PaySnow && option.Description.Length == 0;
    }

    /// <summary>
    /// Whether what a payment is for counts the mana spent on it, as its text reads (sunburst, converge, "if ... mana was
    /// spent", CR 702.44a, 702.140a): where it does, which mana pays the generic mana is the player's to choose.
    /// </summary>
    public static bool CountsManaSpent(string text)
    {
        ArgumentNullException.ThrowIfNull(text);
        return text.Contains("spent", StringComparison.OrdinalIgnoreCase) || text.Contains("sunburst", StringComparison.OrdinalIgnoreCase);
    }

    /// <summary>
    /// Whether the life a payment asks besides its mana is more than <paramref name="life"/>, the payer's life total, can pay
    /// (CR 119.4): false where the life total is not known.
    /// </summary>
    public static bool LifeShort(PayCostsPromptMessage prompt, int? life)
    {
        ArgumentNullException.ThrowIfNull(prompt);
        return prompt.Life > 0 && life is { } have && prompt.Life > have;
    }

    /// <summary>
    /// Which of a card's offered rows to take, or null when nothing it offers would pay any part of what is owed and
    /// the player had better be asked. Rows are the menu's rows: one per ability, and one per colour for an ability
    /// that adds mana of any one colour.
    /// </summary>
    /// <param name="rows">What the clicked card offers.</param>
    /// <param name="offered">Everything the prompt offers, which is how the rest of the board is counted.</param>
    /// <param name="owed">What the cost still asks for.</param>
    public static (ActionOptionMessage Option, ColorView? Color)? Pick(
        IReadOnlyList<(ActionOptionMessage Option, ColorView? Color)> rows,
        IReadOnlyList<ActionOptionMessage> offered,
        ManaOwed owed)
    {
        ArgumentNullException.ThrowIfNull(rows);
        ArgumentNullException.ThrowIfNull(offered);
        ArgumentNullException.ThrowIfNull(owed);

        // The clicked card is not one of the other sources. Its own abilities are rivals for the same untap, not
        // spare mana: a Tundra is one mana whichever colour it is tapped for.
        HashSet<int> clicked = [.. rows.Select(row => row.Option.Source.Value)];

        // Rows whose mana is different mana — Arena of Glory's plain {R} beside its {R}{R} that gives a creature haste —
        // are a choice about more than colour, and the player makes it.
        if (rows.Where(row => IsManaAbility(row.Option)).Select(row => (row.Option.Filter, row.Option.Effect, string.Join(",", row.Option.SpendSubtypes), row.Option.SpendManaValue, row.Option.SpendCard)).Distinct().Count() > 1)
        {
            return null;
        }

        (ActionOptionMessage Option, ColorView? Color)? best = null;
        (int Short, int Costly, int Generic, int Slack, int Order) bestRank = default;

        foreach ((ActionOptionMessage option, ColorView? color) in rows)
        {
            if (!IsManaAbility(option))
            {
                continue;
            }

            if (Rank(option, color, offered, owed, clicked) is not { } rank)
            {
                continue;
            }

            if (best is null || rank.CompareTo(bestRank) < 0)
            {
                best = (option, color);
                bestRank = rank;
            }
        }

        return best;
    }

    /// <summary>
    /// Whether this option is an ability that adds mana, as opposed to one that uses the stack. The other side of
    /// the renderer's own "an activation that cannot be taken back", said here so that choosing a mana ability needs
    /// nothing from a window and can be checked on its own.
    /// </summary>
    public static bool IsManaAbility(ActionOptionMessage option)
    {
        ArgumentNullException.ThrowIfNull(option);
        return option.Kind == ActionKindView.ActivateAbility
            && (option.Produces.Count > 0 || option.ProducesOfAnyOneColor > 0 || option.ProducesOfAnyColorEach > 0 || option.ProducesAlternatives.Count > 0);
    }

    /// <summary>
    /// How good a row is, lower being better, or null when it would pay no part of what is owed — a Talisman's
    /// colourless half while only coloured symbols are left.
    /// <para>
    /// A row that can pay a coloured symbol pays it rather than generic, always: whatever else would have paid that
    /// symbol can pay the generic instead, so nothing is lost, and the reverse is not true. Between rows, in order:
    /// a symbol the rest of the board is short of, then the free row over the one costing life or damage, then a
    /// coloured symbol over generic, then the tightest slack, then printed order.
    /// </para>
    /// </summary>
    private static (int Short, int Costly, int Generic, int Slack, int Order)? Rank(
        ActionOptionMessage option,
        ColorView? color,
        IReadOnlyList<ActionOptionMessage> offered,
        ManaOwed owed,
        HashSet<int> clicked)
    {
        // Mana a restriction keeps from paying this cost (CR 106.6) pays none of it: the player is asked instead.
        if (option.PaysNothing)
        {
            return null;
        }

        (int Missing, int Slack, int Order)? fit = null;

        foreach (ColorView symbol in Adds(option, color))
        {
            int wanted = owed.CountOf(symbol);
            if (wanted == 0)
            {
                continue;
            }

            foreach (int requirement in RequirementsPaidBy(owed, symbol))
            {
                (int Missing, int Slack, int Order) here = (
                    MissingAfterPaying(owed, offered, clicked, requirement),
                    Sources(offered, clicked, symbol) - wanted,
                    (int)symbol);

                if (fit is null || here.CompareTo(fit.Value) < 0)
                {
                    fit = here;
                }
            }
        }

        int costly = option.LifeCost + option.DamageToController > 0 ? 1 : 0;
        if (fit is { } colored)
        {
            return (colored.Missing, costly, 0, colored.Slack, colored.Order);
        }

        // A {C} still owed (CR 107.4c) is a symbol like a colour's, which only colorless mana pays: ranked beside the
        // coloured ones rather than as generic, after every colour in printed order.
        if (owed.Colorless > 0 && option.Produces.Contains(ManaTypeView.Colorless))
        {
            int others = offered
                .Where(other => IsManaAbility(other)
                    && !clicked.Contains(other.Source.Value)
                    && other.Produces.Contains(ManaTypeView.Colorless))
                .Select(other => other.Source.Value)
                .Distinct()
                .Count();

            return (0, costly, 0, others - owed.Colorless, (int)ManaTypeView.Colorless);
        }

        if (owed.Snow > 0 && option.Snow)
        {
            int others = offered.Where(other => IsManaAbility(other) && other.Snow
                && !other.PaysNothing && !clicked.Contains(other.Source.Value))
                .Select(other => other.Source.Value).Distinct().Count();
            return (0, costly, 0, others - (int)Math.Min(owed.Snow, int.MaxValue), 6);
        }

        // Every source in play pays generic, so it is only ever the last resort of a row that fits nothing better.
        return owed.Generic > 0
            ? (0, costly, 1, Sources(offered, clicked, color: null) - owed.Generic, 0)
            : null;
    }

    /// <summary>
    /// The requirements a colour can pay. Fixed-colour requirements come first, followed by hybrid symbols, matching
    /// the order used by <see cref="MissingAfterPaying"/>.
    /// </summary>
    private static IEnumerable<int> RequirementsPaidBy(ManaOwed owed, ColorView color)
    {
        for (int i = 0; i < owed.Colored.Count; i++)
        {
            if (owed.Colored[i] == color)
            {
                yield return i;
            }
        }

        for (int i = 0; i < owed.Hybrid.Count; i++)
        {
            if (owed.Hybrid[i].Accepts(color))
            {
                yield return owed.Colored.Count + i;
            }
        }
    }

    /// <summary>
    /// How many coloured or hybrid requirements the other permanents cannot cover after the clicked mana pays one.
    /// Matching matters for overlapping hybrids: beside a red source, green rather than blue must pay one symbol of
    /// <c>{U/R}{U/G}</c>, leaving the red source able to pay the other.
    /// </summary>
    private static int MissingAfterPaying(
        ManaOwed owed,
        IReadOnlyList<ActionOptionMessage> offered,
        HashSet<int> clicked,
        int paidRequirement)
    {
        List<(ColorView First, ColorView? Second)> requirements =
        [
            .. owed.Colored.Select(color => (color, (ColorView?)null)),
            .. owed.Hybrid.Select(symbol =>
                (symbol.Colors[0], symbol.Colors.Count > 1 ? (ColorView?)symbol.Colors[1] : null)),
        ];
        requirements.RemoveAt(paidRequirement);

        List<ActionOptionMessage[]> sources =
        [
            .. offered
                .Where(option => IsManaAbility(option) && !clicked.Contains(option.Source.Value))
                .GroupBy(option => option.Source.Value)
                .Select(group => group.ToArray()),
        ];

        int[] sourceForRequirement = Enumerable.Repeat(-1, requirements.Count).ToArray();
        int covered = 0;
        for (int source = 0; source < sources.Count; source++)
        {
            if (Match(source, new bool[requirements.Count]))
            {
                covered++;
            }
        }

        return requirements.Count - covered;

        bool Match(int source, bool[] seen)
        {
            for (int requirement = 0; requirement < requirements.Count; requirement++)
            {
                if (seen[requirement] || !CanPay(sources[source], requirements[requirement]))
                {
                    continue;
                }

                seen[requirement] = true;
                if (sourceForRequirement[requirement] < 0
                    || Match(sourceForRequirement[requirement], seen))
                {
                    sourceForRequirement[requirement] = source;
                    return true;
                }
            }

            return false;
        }
    }

    private static bool CanPay(
        IReadOnlyList<ActionOptionMessage> source,
        (ColorView First, ColorView? Second) requirement) =>
        source.Any(option => CouldAdd(option, requirement.First)
            || requirement.Second is { } second && CouldAdd(option, second));

    /// <summary>
    /// The colours a row adds. An ability of any one colour adds the colour of its row, and whatever else it adds
    /// besides — a Birds of Paradise is one row per colour, a hypothetical <c>{C}</c> plus any one colour is five.
    /// </summary>
    private static IEnumerable<ColorView> Adds(ActionOptionMessage option, ColorView? color)
    {
        foreach (ManaTypeView type in option.Produces)
        {
            if (type != ManaTypeView.Colorless)
            {
                yield return (ColorView)(int)type;
            }
        }

        if (color is { } chosen && (option.ProducesOfAnyOneColor > 0 || option.ProducesOfAnyColorEach > 0))
        {
            yield return chosen;
        }
    }

    /// <summary>
    /// How many permanents other than the clicked one could pay a requirement: a named colour, or, for null, generic,
    /// which any mana pays. Counted per permanent rather than per ability, because a permanent with two mana
    /// abilities is still only untapped once.
    /// </summary>
    private static int Sources(IReadOnlyList<ActionOptionMessage> offered, HashSet<int> clicked, ColorView? color)
    {
        HashSet<int> sources = [];

        foreach (ActionOptionMessage option in offered)
        {
            if (!IsManaAbility(option) || clicked.Contains(option.Source.Value))
            {
                continue;
            }

            if (color is not { } wanted || CouldAdd(option, wanted))
            {
                sources.Add(option.Source.Value);
            }
        }

        return sources.Count;
    }

    /// <summary>
    /// Whether an ability could add mana of a colour, counting the colours it offers a choice between. The server
    /// always lists those colours, so a choice with none listed is a choice of colorless alone (CR 106.7, a Squandered
    /// Resources candidate that could only add {C}), never "any colour".
    /// </summary>
    private static bool CouldAdd(ActionOptionMessage option, ColorView color) =>
        option.Produces.Contains((ManaTypeView)(int)color)
        || ((option.ProducesOfAnyOneColor > 0 || option.ProducesOfAnyColorEach > 0)
            && option.ColorChoices.Contains(color));
}
