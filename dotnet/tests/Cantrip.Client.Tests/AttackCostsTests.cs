using Cantrip.Protocol;
using Xunit;

namespace Cantrip.Client.Tests;

/// <summary>
/// What a bot declares once its declaration before was taken back unpaid (CR 508.1j, 734.1): only attacks that cost
/// nothing, so a seat that answers alike each time does not make the same one forever.
/// </summary>
public sealed class AttackCostsTests
{
    private static readonly ViewHandle Elf = new(3);
    private static readonly ViewHandle Knight = new(4);

    private static DeclareAttackersPromptMessage Prompt(bool takenBack) => new()
    {
        Player = 1,
        Eligible = [Elf, Knight],
        AttackablePlayers = [2],
        Costs = [new AttackCostMessage { Attacker = Elf, TargetPlayer = 2, Nonmana = "sacrifice a land" }],
        CanPay = 0,
        TakenBack = takenBack,
    };

    private static List<AttackMessage> Both() =>
    [
        new AttackMessage { Attacker = Elf, TargetPlayer = 2 },
        new AttackMessage { Attacker = Knight, TargetPlayer = 2 },
    ];

    [Fact]
    public void Permanents_to_sacrifice_are_left_to_the_hosts_verdict()
    {
        Assert.Equal(2, AttackCosts.Within(Prompt(takenBack: false), Both(), 0).Count);
    }

    [Fact]
    public void After_a_declaration_taken_back_only_what_costs_nothing_is_declared()
    {
        AttackMessage kept = Assert.Single(AttackCosts.Within(Prompt(takenBack: true), Both(), int.MaxValue));
        Assert.Equal(Knight, kept.Attacker);
    }

    /// <summary>
    /// Each attack costs {1}: the Elf's attack Sphere of Safety's {X} (CR 107.3c), the Knight's Propaganda-like {1}. The seat
    /// has no unrestricted mana and four for "costs that contain {X}" (Rosheen Meanderer's, CR 106.6), which pays a total
    /// with the Elf's attack in it, all of it (CR 508.1h), and no total without.
    /// </summary>
    private static DeclareAttackersPromptMessage Taxed(bool knightPaysX) => new()
    {
        Player = 1,
        Eligible = [Elf, Knight],
        AttackablePlayers = [2],
        Costs =
        [
            new AttackCostMessage { Attacker = Elf, TargetPlayer = 2, Cost = "{1}", ManaValue = 1, Generic = 1, ContainsX = true },
            new AttackCostMessage { Attacker = Knight, TargetPlayer = 2, Cost = "{1}", ManaValue = 1, Generic = 1, ContainsX = knightPaysX },
        ],
        CanPay = 0,
        CanPayCosts = 0,
        CanPayXCosts = 4,
    };

    [Fact]
    public void Mana_for_costs_with_x_pays_a_total_that_contains_x_all_of_it()
    {
        Assert.Equal(2, AttackCosts.Within(Taxed(knightPaysX: false), Both()).Count);
    }

    [Fact]
    public void Mana_for_costs_with_x_pays_no_total_without_x()
    {
        Assert.Empty(AttackCosts.Within(Taxed(knightPaysX: false), [new AttackMessage { Attacker = Knight, TargetPlayer = 2 }]));
    }

    [Fact]
    public void Of_two_equally_costly_attacks_the_one_without_x_is_dropped_first()
    {
        DeclareAttackersPromptMessage prompt = Taxed(knightPaysX: false);
        prompt.CanPayXCosts = 1;
        // Elf first: dropping the costliest in order would drop it, leave a total without {X}, and then the Knight too.
        AttackMessage kept = Assert.Single(AttackCosts.Within(prompt, Both()));
        Assert.Equal(Elf, kept.Attacker);
    }

    [Fact]
    public void The_unrestricted_amount_is_kept_for_a_seat_that_reads_it()
    {
        Assert.Empty(AttackCosts.Within(Taxed(knightPaysX: true), Both(), 0));
    }

    [Fact]
    public void Unknown_mana_trims_nothing()
    {
        DeclareAttackersPromptMessage prompt = Taxed(knightPaysX: false);
        prompt.CanPayCosts = -1;
        prompt.CanPayXCosts = -1;
        Assert.Single(AttackCosts.Within(prompt, [new AttackMessage { Attacker = Knight, TargetPlayer = 2 }]));
    }
}
