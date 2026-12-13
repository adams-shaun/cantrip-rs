using Cantrip.Protocol;
using Xunit;

namespace Cantrip.Client.Tests;

/// <summary>
/// An action the engine offers but cannot pay for (issue #3320: Phlage's escape with too few other cards beside an untapped
/// Battlefield Forge, whose mana ability's damage is not worked out ahead of the payment) is taken back as it is paid
/// (CR 601.2h, 734.1), and the seat is asked the same priority again with nothing told. A bot seat does not announce it again
/// until something is told (<see cref="TakenBack"/>), where it went round thousands of times a step before.
/// </summary>
public sealed class TakenBackTests
{
    private static readonly ViewHandle Phlage = new(7);

    private static PriorityPromptMessage Escape() => new()
    {
        Player = TacticsBoard.Me,
        Options =
        [
            new ActionOptionMessage
            {
                Kind = ActionKindView.CastSpell,
                Source = Phlage,
                AbilityIndex = 1,
                OptionId = 1,
                Affordable = true,
                Description = "Escape—{R}{R}{W}{W}, Exile five other cards from your graveyard",
            },
        ],
    };

    [Fact]
    public void An_auto_played_seat_does_not_announce_a_cast_taken_back_again_until_something_is_told()
    {
        var table = new TacticsBoard.Table([]);
        table.Tell(40);
        int asked = 100;

        AnswerPayload Ask()
        {
            table.Ask(++asked, Escape());
            Assert.True(AutoPlay.Act(table.Client));
            return table.Sent.OfType<AnswerMessage>().Last().Answer;
        }

        Assert.Equal(ActionKindView.CastSpell, Assert.IsType<TakeActionAnswer>(Ask()).Kind);

        // Taken back: the same priority, nothing told. It passes, however often it is asked.
        for (int i = 0; i < 5; i++)
        {
            Assert.IsType<PassAnswer>(Ask());
        }

        // Something happened (a land played, a mana ability activated): one more try.
        table.Tell(41);
        Assert.Equal(ActionKindView.CastSpell, Assert.IsType<TakeActionAnswer>(Ask()).Kind);
        Assert.IsType<PassAnswer>(Ask());
    }

    [Fact]
    public void An_auto_played_seat_casts_again_after_a_cast_that_was_made()
    {
        var table = new TacticsBoard.Table([]);
        table.Tell(40);
        table.Ask(101, Escape());
        Assert.True(AutoPlay.Act(table.Client));

        // The cast was made: its events are told before the seat is asked again.
        table.Tell(45);
        table.Ask(102, Escape());
        Assert.True(AutoPlay.Act(table.Client));
        Assert.Equal(ActionKindView.CastSpell, Assert.IsType<TakeActionAnswer>(table.Sent.OfType<AnswerMessage>().Last().Answer).Kind);
    }

    /// <summary>
    /// A person's page takes the action as a bot does, and is asked the same priority again with nothing told: it is told the
    /// action came back (for the dock to say so, with what the answer said of auto-mana), and only then - not where something
    /// was told since, another answer was sent since (a question of the action's own, given up), or the same question is asked
    /// again (a refused answer, a resumed connection).
    /// </summary>
    [Fact]
    public void A_page_is_told_the_action_it_took_came_straight_back_and_nothing_else()
    {
        var table = new TacticsBoard.Table([]);
        table.Tell(40);

        void Take(int request, bool manualMana)
        {
            table.Ask(request, Escape());
            ActionOptionMessage option = Escape().Options[0];
            TakenBack.Taking(table.Client, option, manualMana);
            table.Client.Answer(new TakeActionAnswer { Kind = option.Kind, Source = option.Source, AbilityIndex = option.AbilityIndex, OptionId = option.OptionId, ManualMana = manualMana });
        }

        // Nothing asked yet since the answer.
        Take(101, manualMana: false);
        Assert.Null(TakenBack.CameBack(table.Client));

        // The same priority, a new question, nothing told: taken back.
        table.Ask(102, Escape());
        TakenBack.Took took = Assert.IsType<TakenBack.Took>(TakenBack.CameBack(table.Client));
        Assert.Equal(Phlage, took.Option.Source);
        Assert.False(took.ManualMana);

        // Taken again without auto-mana, and back again: said with that.
        Take(102, manualMana: true);
        table.Ask(103, Escape());
        Assert.True(TakenBack.CameBack(table.Client)?.ManualMana);

        // Something told since: the cast was made, or something else happened.
        Take(103, manualMana: false);
        table.Tell(41);
        table.Ask(104, Escape());
        Assert.Null(TakenBack.CameBack(table.Client));

        // The action asked a question of its own, which was answered (given up): not the rules' take-back.
        Take(104, manualMana: false);
        table.Ask(105, new PayCostsPromptMessage { Player = TacticsBoard.Me, ManaAbilities = true });
        table.Client.Answer(new CancelAnnouncementAnswer());
        table.Ask(106, Escape());
        Assert.Null(TakenBack.CameBack(table.Client));

        // The answer's own question asked again (refused, or a resumed connection): not taken back.
        Take(106, manualMana: false);
        table.Ask(106, Escape());
        Assert.Null(TakenBack.CameBack(table.Client));
    }

    [Fact]
    public void A_random_seat_does_not_draw_a_cast_taken_back_again_until_something_is_told()
    {
        var table = new TacticsBoard.Table([]);
        table.Tell(40);
        var seat = new RandomPlay(seed: 3320);
        int asked = 100;

        AnswerPayload Ask()
        {
            table.Ask(++asked, Escape());
            Assert.True(seat.Act(table.Client));
            return table.Sent.OfType<AnswerMessage>().Last().Answer;
        }

        // Passing is a draw too: asked until it draws the cast.
        int tries = 0;
        while (Ask() is not TakeActionAnswer)
        {
            Assert.True(++tries < 100, "the cast is drawn");
        }

        for (int i = 0; i < 20; i++)
        {
            Assert.IsType<PassAnswer>(Ask());
        }

        table.Tell(41);
        tries = 0;
        while (Ask() is not TakeActionAnswer)
        {
            Assert.True(++tries < 100, "the cast is drawn again once something is told");
        }
    }
}
