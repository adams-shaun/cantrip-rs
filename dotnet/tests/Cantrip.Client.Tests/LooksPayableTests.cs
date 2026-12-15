using Cantrip.Protocol;
using Xunit;
using static Cantrip.Client.Tests.TacticsBoard;

namespace Cantrip.Client.Tests;

/// <summary>
/// The client's own naive look at whether a play looks payable (<see cref="LooksPayable"/>): each part of its cost, as the
/// engine sends it, one step against the pool, the prompt's mana abilities and the view - and nothing that takes more.
/// </summary>
public sealed class LooksPayableTests
{
    private static ActionOptionMessage Mana(int source, params ManaTypeView[] makes) =>
        new() { Kind = ActionKindView.ActivateAbility, Source = Handle(source), Produces = [.. makes], Cost = new() { Tap = true } };

    private static ActionOptionMessage Cast(int source, OptionCostView cost, int life = 0) =>
        new() { Kind = ActionKindView.CastSpell, Source = Handle(source), Cost = cost, LifeCost = life };

    private static OptionCostView Costing(int generic = 0, params ColorView[] colored) => new() { Generic = generic, Colored = [.. colored] };

    private static readonly ObjectView Bolt = InHand(10, "Lightning Bolt", CardTypeView.Instant, 1);

    private static bool Looks(ActionOptionMessage option, IEnumerable<ObjectView> objects, IEnumerable<ActionOptionMessage> sources, int life = 20, int[]? pool = null)
    {
        PlayerView view = View([.. objects], life, 20, Me, TurnStepView.PrecombatMain, 5);
        if (pool is not null)
        {
            view.Players[0].Mana = pool;
        }

        return LooksPayable.Of(option, [option, .. sources], view, Me);
    }

    [Fact]
    public void Mana_is_the_pool_and_one_activation_of_each_source_the_prompt_offers()
    {
        ActionOptionMessage bolt = Cast(10, Costing(0, ColorView.Red));
        Assert.True(Looks(bolt, [Land(1), Bolt], [Mana(1, ManaTypeView.Red)]));
        Assert.False(Looks(bolt, [Land(1, "Island"), Bolt], [Mana(1, ManaTypeView.Blue)]));
        Assert.True(Looks(bolt, [Bolt], [], pool: [0, 0, 0, 1, 0, 0]));

        // Two abilities of one land are one activation: a Tundra pays {W} or {U}, not both.
        ActionOptionMessage both = Cast(10, Costing(0, ColorView.White, ColorView.Blue));
        Assert.False(Looks(both, [Land(1, "Tundra"), Bolt], [Mana(1, ManaTypeView.White), Mana(1, ManaTypeView.Blue)]));
        Assert.True(Looks(both, [Land(1, "Tundra"), Land(2, "Plains"), Bolt], [Mana(1, ManaTypeView.White), Mana(1, ManaTypeView.Blue), Mana(2, ManaTypeView.White)]));

        // Generic mana from what the colored symbols leave.
        Assert.False(Looks(Cast(10, Costing(1, ColorView.Red)), [Land(1), Bolt], [Mana(1, ManaTypeView.Red)]));
        Assert.True(Looks(Cast(10, Costing(1, ColorView.Red)), [Land(1), Land(2, "Island"), Bolt], [Mana(1, ManaTypeView.Red), Mana(2, ManaTypeView.Blue)]));
    }

    [Fact]
    public void Hybrid_symbols_are_matched_so_the_one_land_that_pays_a_plain_symbol_is_left_for_it()
    {
        ActionOptionMessage cast = Cast(10, new() { Colored = [ColorView.Blue], Hybrid = [new() { Colors = [ColorView.White, ColorView.Blue] }] });
        Assert.True(Looks(cast, [Land(1, "Island"), Land(2, "Plains"), Bolt], [Mana(1, ManaTypeView.Blue), Mana(2, ManaTypeView.White)]));
        Assert.False(Looks(cast, [Land(1, "Plains"), Land(2, "Plains"), Bolt], [Mana(1, ManaTypeView.White), Mana(2, ManaTypeView.White)]));
    }

    [Fact]
    public void A_mana_ability_that_costs_mana_is_no_source_and_no_chain_is_followed()
    {
        ActionOptionMessage signet = Mana(2, ManaTypeView.White, ManaTypeView.Blue);
        signet.Cost = new() { Generic = 1, Tap = true };
        ActionOptionMessage cast = Cast(10, Costing(0, ColorView.White, ColorView.Blue));
        Assert.False(Looks(cast, [Land(1, "Wastes"), Bolt], [Mana(1, ManaTypeView.Colorless), signet]));

        // The Signet itself looks payable with the land beside it.
        Assert.True(LooksPayable.Of(signet, [signet, Mana(1, ManaTypeView.Colorless)], View([Land(1, "Wastes")], 20, 20, Me, TurnStepView.PrecombatMain, 5), Me));
    }

    [Fact]
    public void A_tap_ability_wants_its_source_untapped_and_not_summoning_sick_and_pays_none_of_its_own_mana()
    {
        ObjectView elf = Creature(5, "Llanowar Elves", 1, 1);
        ActionOptionMessage pump = new() { Kind = ActionKindView.ActivateAbility, Source = Handle(5), AbilityIndex = 1, Cost = new() { Generic = 1, Tap = true } };
        Assert.False(Looks(pump, [elf], [Mana(5, ManaTypeView.Green)]));
        Assert.True(Looks(pump, [elf, Land(1, "Forest")], [Mana(5, ManaTypeView.Green), Mana(1, ManaTypeView.Green)]));

        ObjectView sick = Creature(5, "Llanowar Elves", 1, 1);
        sick.SummoningSick = true;
        Assert.False(Looks(pump, [sick, Land(1, "Forest")], [Mana(1, ManaTypeView.Green)]));
        Assert.False(Looks(pump, [Creature(5, "Llanowar Elves", 1, 1, tapped: true), Land(1, "Forest")], [Mana(1, ManaTypeView.Green)]));
    }

    [Fact]
    public void Each_other_part_is_one_count_against_the_view()
    {
        // Sacrifice a permanent, discard a card (not the one cast), exile cards from the graveyard, energy, counters.
        Assert.False(Looks(Cast(10, new() { Permanents = 1 }), [Bolt], []));
        Assert.True(Looks(Cast(10, new() { Permanents = 1 }), [Bolt, Creature(5, "Bear", 2, 2)], []));
        Assert.False(Looks(Cast(10, new() { Discards = 1 }), [Bolt], []));
        Assert.True(Looks(Cast(10, new() { Discards = 1 }), [Bolt, InHand(11, "Island", CardTypeView.Land, 0)], []));
        Assert.False(Looks(Cast(10, new() { TapPermanents = 1 }), [Bolt, Creature(5, "Bear", 2, 2, tapped: true)], []));

        ObjectView walker = Creature(6, "Walker", 0, 0);
        walker.Counters = [new() { Name = "loyalty", Count = 2 }];
        ActionOptionMessage minus = new() { Kind = ActionKindView.ActivateAbility, Source = Handle(6), Cost = new() { Counter = "loyalty", Counters = 3 } };
        Assert.False(Looks(minus, [walker], []));
        minus.Cost.Counters = 2;
        Assert.True(Looks(minus, [walker], []));
    }

    [Fact]
    public void Life_is_the_life_total_and_a_phyrexian_symbol_no_source_pays_takes_two_more()
    {
        Assert.False(Looks(Cast(10, new(), life: 4), [Bolt], [], life: 3));
        Assert.True(Looks(Cast(10, new(), life: 3), [Bolt], [], life: 3));

        ActionOptionMessage dismember = Cast(10, new() { Generic = 1, Hybrid = [new() { Colors = [ColorView.Black], LifeCost = 2 }, new() { Colors = [ColorView.Black], LifeCost = 2 }] });
        Assert.True(Looks(dismember, [Land(1, "Swamp"), Bolt], [Mana(1, ManaTypeView.Black)], life: 4));
        Assert.False(Looks(dismember, [Land(1, "Swamp"), Bolt], [Mana(1, ManaTypeView.Black)], life: 3));
        Assert.True(Looks(dismember, [Land(1, "Swamp"), Land(2, "Swamp"), Bolt], [Mana(1, ManaTypeView.Black), Mana(2, ManaTypeView.Black)], life: 2));
    }

    [Fact]
    public void The_client_judges_a_priority_as_it_arrives_and_every_other_prompts_options_look_payable()
    {
        var table = new Table([Land(1, "Island"), Bolt]);
        ActionOptionMessage bolt = Cast(10, Costing(0, ColorView.Red));
        ActionOptionMessage island = Mana(1, ManaTypeView.Blue);
        table.Ask(7, new PriorityPromptMessage { Player = Me, Options = [bolt, island] });
        Assert.False(bolt.Affordable);
        Assert.True(island.Affordable);

        // A Mountain comes: judged again on the view as it now is.
        table.Show([Land(1, "Island"), Land(2), Bolt]);
        Assert.False(bolt.Affordable, "the prompt still offers no Mountain");
        ActionOptionMessage mountain = Mana(2, ManaTypeView.Red);
        table.Ask(8, new PriorityPromptMessage { Player = Me, Options = [bolt, island, mountain] });
        Assert.True(bolt.Affordable);

        ActionOptionMessage cancel = new() { Kind = ActionKindView.CancelCasting };
        table.Ask(9, new PayCostsPromptMessage { Player = Me, Options = [cancel] });
        Assert.True(cancel.Affordable);
    }
}
