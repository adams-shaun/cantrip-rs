using System.Runtime.CompilerServices;
using Cantrip.Protocol;

namespace Cantrip.Client;

/// <summary>
/// Costs to attack (CR 508.1d, 508.1h-j: "creatures can't attack you unless their controller pays {2} for each ..."), for
/// a seat a bot answers: keeping a declaration within the mana there is to pay for it, and remembering a payment given up.
/// <para>
/// A declaration whose cost is not paid is taken back and asked again (CR 734), so a bot that declared an attack it could
/// not pay for, and declared it again, would never get past the step. Each bot therefore trims its attack to the mana the
/// prompt says it could pay, and once a seat has given up paying for an attack it declares only what costs nothing for the
/// rest of that turn.
/// </para>
/// <para>
/// Permanents an attack costs (Flooded Woodlands' "sacrifices a land ... for each green creature ... that's attacking",
/// <see cref="AttackCostMessage.Nonmana"/>) are shared by the attacks, and asked of nobody before they are paid, so they are
/// not trimmed here: the host's verdict refuses a declaration short of them (CR 508.1j) and offers no attack it can't spare
/// them for, and <see cref="GameClient.Answer"/> settles every declaration with it, mending one refused from what may be
/// added - no seat can send one that can't be paid. A payment can still be left unpayable by what a seat does while
/// paying (a land sacrificed for mana, a creature to enlist tapped for mana); the declaration asked again then says it
/// was taken back (<see cref="DeclareAttackersPromptMessage.TakenBack"/>), and <see cref="Within"/> declares only what
/// costs nothing. The optional costs asked between the declaration and its payment are declined while it costs something
/// (<see cref="DeclinesOptional"/>), so they spend nothing it was judged payable with.
/// </para>
/// </summary>
public static class AttackCosts
{
    private static readonly ConditionalWeakTable<GameClient, StrongBox<int>> GaveUp = new();

    /// <summary>
    /// Notes the answer a seat gives to a payment: giving up a cost to attack means that turn's declarations are to cost
    /// nothing.
    /// </summary>
    public static void Answered(GameClient client, PayCostsPromptMessage prompt, TakeActionAnswer answer)
    {
        ArgumentNullException.ThrowIfNull(client);
        ArgumentNullException.ThrowIfNull(prompt);
        ArgumentNullException.ThrowIfNull(answer);

        if (prompt.Attackers.Count > 0 && answer.Kind == ActionKindView.CancelCasting)
        {
            GaveUp.AddOrUpdate(client, new StrongBox<int>(client.View?.Turn ?? 0));
        }
    }

    /// <summary>
    /// The unrestricted mana this seat has to pay its attack with (<see cref="DeclareAttackersPromptMessage.CanPay"/>): none
    /// once it gave a payment for one up this turn.
    /// </summary>
    public static int Mana(GameClient client, DeclareAttackersPromptMessage prompt)
    {
        ArgumentNullException.ThrowIfNull(client);
        ArgumentNullException.ThrowIfNull(prompt);

        return GaveUpThisTurn(client) ? 0 : Known(prompt.CanPay);
    }

    /// <summary>
    /// The mana this seat has to pay declaring <paramref name="attacks"/> with (CR 508.1h-j): the restricted mana that may
    /// pay that total counted, by whether some cost in it contains {X} (<see cref="DeclareAttackersPromptMessage.CanPayFor"/>);
    /// none once it gave a payment for one up this turn.
    /// </summary>
    public static int Mana(GameClient client, DeclareAttackersPromptMessage prompt, IEnumerable<AttackMessage> attacks)
    {
        ArgumentNullException.ThrowIfNull(client);
        ArgumentNullException.ThrowIfNull(prompt);
        ArgumentNullException.ThrowIfNull(attacks);

        return GaveUpThisTurn(client) ? 0 : Known(prompt.CanPayFor(attacks));
    }

    /// <summary>
    /// <paramref name="attacks"/> kept within the mana the seat has for each declaration, and the answer to
    /// <paramref name="prompt"/> settled so that it is sent only once the host has judged it payable.
    /// <para>
    /// First within the prompt's advice (<see cref="Mana(GameClient, DeclareAttackersPromptMessage, IEnumerable{AttackMessage})"/>),
    /// as <see cref="Within(DeclareAttackersPromptMessage, List{AttackMessage}, int, Func{ViewHandle, bool}?)"/> keeps them
    /// within one amount: the mana before anything attacks, which no declaration has more of, so nothing it drops could have
    /// been paid for. Then exactly: attacking taps creatures whose mana that counts (CR 508.1f), so the answer is settled with
    /// the host's verdict on the declaration itself (<see cref="GameClient.KeepAttacksWithinMana"/>,
    /// <see cref="AttackVerdictView.Payable"/>), giving up an attack at a time until the host says it could be paid. A
    /// declaration this seat sends is one the host has just judged payable, one the host could not judge
    /// (<see cref="AttackVerdictView.Unjudged"/>), or one that costs no mana.
    /// </para>
    /// </summary>
    public static List<AttackMessage> Within(GameClient client, DeclareAttackersPromptMessage prompt, List<AttackMessage> attacks)
    {
        ArgumentNullException.ThrowIfNull(client);
        ArgumentNullException.ThrowIfNull(prompt);

        client.KeepAttacksWithinMana(prompt);
        List<AttackMessage> kept = Within(prompt, attacks, some => Mana(client, prompt, some), null, byX: true);

        // What it may then be asked to pay besides is declined while this costs something (DeclinesOptional).
        if (prompt.TotalCost(kept) > 0 || prompt.TotalNonmanaText(kept).Length > 0)
        {
            Costing.AddOrUpdate(client, new StrongBox<int>(client.View?.Turn ?? 0));
        }
        else
        {
            Costing.Remove(client);
        }

        return kept;
    }

    /// <summary>The turn in which a seat last kept a declaration within its mana that costs something to attack.</summary>
    private static readonly ConditionalWeakTable<GameClient, StrongBox<int>> Costing = new();

    /// <summary>
    /// Whether a seat that keeps its attacks within its mana declines <paramref name="prompt"/>, an optional cost to attack it
    /// is asked once its declaration is made and before the costs are paid (CR 508.1g): enlist's tap of a creature that isn't
    /// attacking (CR 702.154a), while the declaration it last kept within its mana, this turn, costs something to attack.
    /// <para>
    /// That declaration was sent once the host had judged it payable (<see cref="Within(GameClient, DeclareAttackersPromptMessage, List{AttackMessage})"/>),
    /// but before any optional cost was chosen: a creature tapped to enlist may be one whose mana - or whose tapping for
    /// another permanent's mana ability - the payment needs, and the declaration would then be taken back (CR 508.1j, 734.1).
    /// The host can't judge the declaration again with the choice in it, so the seat keeps what its payment was judged with.
    /// Exert (CR 701.43d) taps and spends nothing, and is not declined.
    /// </para>
    /// </summary>
    public static bool DeclinesOptional(GameClient client, ChooseCardsPromptMessage prompt)
    {
        ArgumentNullException.ThrowIfNull(client);
        ArgumentNullException.ThrowIfNull(prompt);

        return prompt.Purpose == CardChoicePurposeView.Enlist
            && Costing.TryGetValue(client, out StrongBox<int>? turn) && turn.Value == (client.View?.Turn ?? 0);
    }

    /// <summary>
    /// <paramref name="attacks"/> kept within the mana the prompt says could pay each declaration
    /// (<see cref="DeclareAttackersPromptMessage.CanPayFor"/>), for a seat that has given no payment up.
    /// </summary>
    public static List<AttackMessage> Within(DeclareAttackersPromptMessage prompt, List<AttackMessage> attacks)
    {
        ArgumentNullException.ThrowIfNull(prompt);

        return Within(prompt, attacks, kept => Known(prompt.CanPayFor(kept)), null, byX: true);
    }

    private static bool GaveUpThisTurn(GameClient client) =>
        GaveUp.TryGetValue(client, out StrongBox<int>? turn) && turn.Value == (client.View?.Turn ?? 0);

    /// <summary>The prompt's -1, "not known", as no limit.</summary>
    private static int Known(int mana) => mana < 0 ? int.MaxValue : mana;

    /// <summary>
    /// <paramref name="attacks"/> kept within <paramref name="mana"/>: a creature that must attack goes where attacking
    /// costs nothing - a cost is never a requirement (CR 508.1d) - and while the rest still cost more than that, the
    /// costliest attack of a creature that need not attack is dropped. A creature attacking that taps for mana and has no
    /// vigilance (<paramref name="makesMana"/>) is mana that will not be there (CR 508.1f).
    /// </summary>
    public static List<AttackMessage> Within(
        DeclareAttackersPromptMessage prompt, List<AttackMessage> attacks, int mana, Func<ViewHandle, bool>? makesMana = null) =>
        Within(prompt, attacks, _ => mana, makesMana, byX: false);

    /// <summary>
    /// The same, within <paramref name="mana"/> of each declaration kept: what could pay its total, which restricted mana
    /// may make depend on what is in it (CR 106.6, 508.1h). <paramref name="byX"/>: of the costliest attacks, one whose cost
    /// has no {X} is dropped first, since an {X} kept in the total lets mana for "costs that contain {X}" pay all of it.
    /// </summary>
    private static List<AttackMessage> Within(
        DeclareAttackersPromptMessage prompt, List<AttackMessage> attacks, Func<List<AttackMessage>, int> mana, Func<ViewHandle, bool>? makesMana, bool byX)
    {
        ArgumentNullException.ThrowIfNull(prompt);
        ArgumentNullException.ThrowIfNull(attacks);

        if (prompt.Costs.Count == 0)
        {
            return attacks;
        }

        List<AttackMessage> kept = [.. attacks];

        // The declaration before was taken back unpaid (CR 508.1j, 734.1): whatever left it so would leave the same one so
        // again, so only what costs nothing is declared now - a creature that must attack where that is free, any other
        // costly attack dropped. Nothing is then left to pay, and the step goes on.
        if (prompt.TakenBack)
        {
            return [.. kept
                .Select(attack => prompt.CostOf(attack) is not null && prompt.SuggestedFor(attack.Attacker) is { } free && prompt.CostOf(free) is null ? free : attack)
                .Where(attack => prompt.CostOf(attack) is null)];
        }

        for (int i = 0; i < kept.Count; i++)
        {
            AttackMessage attack = kept[i];
            // A creature the engine's own declaration has attack for nothing goes there rather than pay (CR 508.1d).
            if (prompt.CostOf(attack) is not null && prompt.SuggestedFor(attack.Attacker) is { } free && prompt.CostOf(free) is null)
            {
                kept[i] = free;
            }
        }

        int Have()
        {
            int most = mana(kept);
            return most == int.MaxValue ? int.MaxValue : most - kept.Count(attack => makesMana?.Invoke(attack.Attacker) ?? false);
        }

        while (prompt.TotalCost(kept) > Have())
        {
            AttackMessage? costliest = kept
                .Where(attack => prompt.CostOf(attack) is not null
                    && !prompt.IsRequired(attack.Attacker))
                .OrderByDescending(attack => prompt.CostOf(attack)!.ManaValue)
                .ThenBy(attack => byX && prompt.CostOf(attack)!.ContainsX)
                .FirstOrDefault();
            if (costliest is null)
            {
                break;
            }

            kept.Remove(costliest);
        }

        return kept;
    }
}
