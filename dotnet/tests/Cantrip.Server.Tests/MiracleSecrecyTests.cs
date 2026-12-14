using System.Text.Json;
using Cantrip.Client;
using Cantrip.Core;
using Cantrip.Protocol;
using Cantrip.Server.Rules;
using Xunit;
using Xunit.Abstractions;

namespace Cantrip.Server.Tests;

/// <summary>
/// A player asked whether to reveal a card for its miracle cost (CR 702.94a) looks, to every other seat, like one who has
/// stopped in their draw step, or who is still thinking about the last question they were asked (docs/host-protocol.md, "A
/// question nobody else may know of"; issue #3523). Each test plays one game twice from decks in a known order, differing
/// only in the card seat 1 draws, and compares everything another seat is sent - views, events, log, clocks, prompts - message
/// by message, each with the moment it came.
/// <para>
/// Time is a fake the test moves, and the clocks are looked at after every answer as a table's pump does. It deals through
/// the real host, so it skips, saying so, when that has not been built.
/// </para>
/// </summary>
public sealed class MiracleSecrecyTests(ITestOutputHelper output)
{
    /// <summary>How long the player asked thinks.</summary>
    private static readonly TimeSpan Thought = TimeSpan.FromSeconds(20);

    private const string Miracle = "Reforge the Soul";

    private sealed class Clock : TimeProvider
    {
        private DateTimeOffset _now = new(2026, 12, 13, 0, 0, 0, TimeSpan.Zero);
        public override DateTimeOffset GetUtcNow() => _now;
        public void Advance(TimeSpan duration) => _now += duration;
    }

    /// <summary>One game as a seat's answers drive it.</summary>
    private sealed class Table : IDisposable
    {
        private readonly Clock _clock = new();
        private readonly MatchClocks _clocks;
        private readonly DateTimeOffset _dealt;
        private readonly Dictionary<int, PromptMessage> _asked = [];

        public Table(NativeHostProcess process, string[] hand, string drawn, int seats)
        {
            List<RulesSeat> dealt = [new("Ann", [.. hand, drawn, .. Enumerable.Repeat("Island", 52)])];
            for (int seat = 2; seat <= seats; seat++)
            {
                dealt.Add(new($"Seat {seat}", [.. Enumerable.Repeat("Forest", 60)]));
            }

            Session = new GameSession(new NativeRulesHostFactory(process)
                .Create(dealt, 1, new RulesGameOptions { MinimumDeckSize = 60, Shuffle = false, FirstPlayer = 1 }));
            _dealt = _clock.GetUtcNow();
            _clocks = new MatchClocks(Session.Seats.ToDictionary(seat => seat.Value, _ => TimeSpan.FromHours(1)), _dealt);
            Session.Start();
            Deliver();
        }

        public GameSession Session { get; }

        /// <summary>Everything each seat was sent, in order, as it reads on the wire, each with when it came.</summary>
        public Dictionary<int, List<string>> Sent { get; } = [];

        public Dictionary<int, List<ServerMessage>> Messages { get; } = [];

        /// <summary>The question outstanding.</summary>
        public PromptMessage Asked => Assert.Single(_asked).Value;

        public int AskedSeat => Assert.Single(_asked).Key;

        public PlayerView View(int seat) => Messages[seat].OfType<StateMessage>().Last().View;

        public void Think() => _clock.Advance(Thought);

        public void Answer(AnswerPayload answer)
        {
            (int seat, PromptMessage asked) = Assert.Single(_asked);
            _asked.Clear();
            Session.Submit(new PlayerId(seat), new AnswerMessage { RequestId = asked.RequestId, Answer = answer });
            Deliver();
        }

        /// <summary>Plays on with the simplest answers until <paramref name="there"/>.</summary>
        public void PlayUntil(Func<Table, bool> there)
        {
            for (int answers = 0; !there(this); answers++)
            {
                Assert.True(answers < 200, $"the game never got there: seat {AskedSeat} is asked {Asked.Prompt.GetType().Name}");
                Answer(Asked.Prompt switch
                {
                    PriorityPromptMessage => new PassAnswer(),
                    PayCostsPromptMessage pay => AutoPlay.Pay(pay),
                    { } other => other.Default(),
                });
            }
        }

        public void Take(ActionKindView kind, string name)
        {
            PriorityPromptMessage priority = Assert.IsType<PriorityPromptMessage>(Asked.Prompt);
            ActionOptionMessage option = priority.Options.First(each => each.Kind == kind
                && View(AskedSeat).Objects.Any(card => card.Handle == each.Source && card.Name == name));
            Answer(TakeActionAnswer.Take(option));
        }

        /// <summary>What a table's pump does after an answer: the mailboxes, then the clocks where whose runs changed.</summary>
        private void Deliver()
        {
            foreach (PlayerId seat in Session.Seats)
            {
                foreach (ServerMessage message in Session.Drain(seat))
                {
                    Note(seat.Value, message);
                }
            }

            if (_clocks.Tick(_clock.GetUtcNow(), Session.WaitingOn, Session.Courtesies).Changed)
            {
                foreach (PlayerId seat in Session.Seats)
                {
                    Note(seat.Value, _clocks.Message());
                }
            }
        }

        private void Note(int seat, ServerMessage message)
        {
            Assert.IsNotType<ErrorMessage>(message);
            if (message is PromptMessage prompt)
            {
                _asked[seat] = prompt;
            }

            (Messages.TryGetValue(seat, out List<ServerMessage>? kept) ? kept : Messages[seat] = []).Add(message);
            (Sent.TryGetValue(seat, out List<string>? sent) ? sent : Sent[seat] = [])
                .Add($"{_clock.GetUtcNow() - _dealt} {Wire(message)}");
        }

        /// <summary>
        /// A message as JSON. A request's number is left out: the engine counts every question of the game, so one more is one
        /// more, as it is after any cast begun and taken back.
        /// </summary>
        public static string Wire(ServerMessage message) => message is PromptMessage prompt
            ? $"PromptMessage {JsonSerializer.Serialize(prompt.Prompt, ProtocolJson.Options)} {prompt.MayCancel} {prompt.ForSeat}"
            : $"{message.GetType().Name} {JsonSerializer.Serialize(message, message.GetType(), ProtocolJson.Options)}";

        public void Dispose() => Session.Dispose();
    }

    private static bool AskedForMiracle(Table table) => table.Asked.Prompt is MayPromptMessage { Verb: "RevealForMiracle" };

    private static bool PriorityIn(Table table, int turn, TurnStepView step, int seat) =>
        table.AskedSeat == seat && table.Asked.Prompt is PriorityPromptMessage && table.View(seat).Turn == turn && table.View(seat).Step == step;

    private NativeHostProcess? Host()
    {
        string binary = NativeHostProcess.Locate();
        if (File.Exists(binary))
        {
            return NativeHostProcess.Start(binary);
        }

        output.WriteLine($"Skipped: no cantrip-native-host at {binary}. Build it with `cargo build --profile cards -p cantrip-host`.");
        return null;
    }

    /// <summary>Every other seat was sent the same at both tables, message by message and moment by moment.</summary>
    private static void AssertAlike(Table stopped, Table asked)
    {
        foreach (PlayerId seat in stopped.Session.Seats.Where(seat => seat.Value != 1))
        {
            List<string> one = stopped.Sent[seat.Value];
            List<string> other = asked.Sent[seat.Value];
            for (int at = 0; at < Math.Min(one.Count, other.Count); at++)
            {
                Assert.True(one[at] == other[at], $"seat {seat.Value}, message {at}:\nat a stop:  {Cut(one[at])}\nat miracle: {Cut(other[at])}");
            }

            Assert.Equal(one.Count, other.Count);
        }

        static string Cut(string text) => text.Length > 1500 ? text[..1500] + "..." : text;
    }

    /// <summary>The answer to a scry that leaves every card on top.</summary>
    private static CardsDistributedAnswer KeptOnTop(Table table)
    {
        DistributeCardsPromptMessage scry = Assert.IsType<DistributeCardsPromptMessage>(table.Asked.Prompt);
        return new CardsDistributedAnswer
        {
            Placements = [.. scry.Destinations.Select(each => each.Kind == CardDestinationKindView.LibraryTop ? scry.Cards.ToList() : [])],
        };
    }

    private static readonly string[] Lands = [.. Enumerable.Repeat("Island", 7)];

    /// <summary>The turn's draw: the one asked about miracle looks as one who has stopped in the draw step, while they think and after.</summary>
    [Theory]
    [InlineData(2)]
    [InlineData(3)]
    public void Asked_in_the_draw_step_a_seat_looks_to_the_others_as_one_stopped_there(int seats)
    {
        using NativeHostProcess? process = Host();
        if (process is null) return;
        using var stopped = new Table(process, Lands, "Island", seats);
        using var asked = new Table(process, Lands, Miracle, seats);
        int turn = seats == 2 ? 3 : 1;

        stopped.PlayUntil(table => PriorityIn(table, turn, TurnStepView.Draw, 1));
        asked.PlayUntil(AskedForMiracle);
        AssertAlike(stopped, asked);
        PlayerView seen = asked.View(2);
        Assert.Equal((TurnStepView.Draw, 1), (seen.Step, seen.PriorityPlayer));

        // A seat that comes back to the table meanwhile is brought up to the same.
        stopped.Session.Resynchronize(new PlayerId(2));
        asked.Session.Resynchronize(new PlayerId(2));
        Assert.Equal(stopped.Session.Drain(new PlayerId(2)).Select(Table.Wire), asked.Session.Drain(new PlayerId(2)).Select(Table.Wire));

        // One thinks and passes; the other thinks, keeps the card hidden, and has no stop in the draw step.
        stopped.Think();
        stopped.Answer(new PassAnswer());
        asked.Think();
        asked.Answer(new MayChosenAnswer { Accept = false });
        Assert.True(PriorityIn(asked, turn, TurnStepView.Draw, 1));
        asked.Answer(new PassAnswer());
        AssertAlike(stopped, asked);

        stopped.PlayUntil(table => PriorityIn(table, turn + 1, TurnStepView.Upkeep, 2));
        asked.PlayUntil(table => PriorityIn(table, turn + 1, TurnStepView.Upkeep, 2));
        AssertAlike(stopped, asked);
    }

    /// <summary>
    /// Outside the draw step, after a question of the same resolution: seat 1 casts Opt in another's upkeep, and thinking about
    /// the miracle card it draws looks like thinking about the scry.
    /// </summary>
    [Fact]
    public void Asked_after_another_question_a_seat_looks_to_the_others_as_still_answering_that()
    {
        using NativeHostProcess? process = Host();
        if (process is null) return;
        string[] hand = ["Opt", .. Enumerable.Repeat("Island", 6)];
        using var stopped = new Table(process, hand, "Island", 2);
        using var asked = new Table(process, hand, Miracle, 2);
        foreach (Table table in (Table[])[stopped, asked])
        {
            table.PlayUntil(each => PriorityIn(each, 1, TurnStepView.PrecombatMain, 1));
            table.Take(ActionKindView.PlayLand, "Island");
            table.PlayUntil(each => PriorityIn(each, 2, TurnStepView.Upkeep, 1));
            table.Take(ActionKindView.CastSpell, "Opt");
            table.PlayUntil(each => each.AskedSeat == 1 && each.Asked.Prompt is DistributeCardsPromptMessage);
        }

        AssertAlike(stopped, asked);

        // Both keep the card on top: one thinks before, the other answers at once and thinks about the card drawn.
        stopped.Think();
        stopped.Answer(KeptOnTop(stopped));
        asked.Answer(KeptOnTop(asked));
        Assert.True(AskedForMiracle(asked));
        asked.Think();
        asked.Answer(new MayChosenAnswer { Accept = false });
        AssertAlike(stopped, asked);
        stopped.PlayUntil(table => PriorityIn(table, 2, TurnStepView.Draw, 2));
        asked.PlayUntil(table => PriorityIn(table, 2, TurnStepView.Draw, 2));
        AssertAlike(stopped, asked);
    }

    /// <summary>Revealed, the card and its trigger are everyone's at once, and the draw is told once.</summary>
    [Fact]
    public void A_card_revealed_for_miracle_is_told_to_every_seat_after_the_draw()
    {
        using NativeHostProcess? process = Host();
        if (process is null) return;
        using var table = new Table(process, Lands, Miracle, 2);
        table.PlayUntil(AskedForMiracle);
        table.Answer(new MayChosenAnswer { Accept = true });

        List<EventsMessage> heard = [.. table.Messages[2].OfType<EventsMessage>()];
        CardsRevealedEvent revealed = Assert.Single(heard[^1].Events.OfType<CardsRevealedEvent>());
        Assert.Equal(1, revealed.Player);
        Assert.Single(heard[^1].Events.OfType<AbilityActivatedEvent>());
        Assert.Empty(heard[^1].Events.OfType<ObjectMovedEvent>());
        Assert.Single(heard[^2].Events.OfType<ObjectMovedEvent>());
        Assert.Contains(table.View(2).Objects, card => card.Name == Miracle && card.Zone == ZoneKindView.Hand);
        List<long> numbers = [.. heard.SelectMany(message => message.Sequences)];
        Assert.Equal(numbers.Distinct().Order(), numbers);
    }

    /// <summary>A game resumed from its answers, the last of them one nobody else was told of, still brings every seat up to date.</summary>
    [Fact]
    public void A_game_resumed_from_the_answer_to_a_miracle_question_is_told_whole()
    {
        using NativeHostProcess? process = Host();
        if (process is null) return;
        RulesSeat[] seats = [new("Ann", [.. Lands, Miracle, .. Enumerable.Repeat("Island", 52)]), new("Bob", [.. Enumerable.Repeat("Forest", 60)])];
        var options = new RulesGameOptions { MinimumDeckSize = 60, Shuffle = false, FirstPlayer = 1 };
        using var played = new Table(process, Lands, Miracle, 2);
        played.PlayUntil(AskedForMiracle);
        played.Answer(new MayChosenAnswer { Accept = false });

        using var resumed = new GameSession(NativeRulesHost.NewGame(process, seats, 1, options, history: played.Session.Rules.History));
        resumed.Start();
        IReadOnlyList<ServerMessage> told = resumed.Drain(new PlayerId(2));
        PlayerView view = Assert.Single(told.OfType<StateMessage>()).View;
        Assert.Equal((3, TurnStepView.Draw, 1), (view.Turn, view.Step, view.PriorityPlayer));
        Assert.Equal(
            played.Messages[2].OfType<EventsMessage>().SelectMany(message => message.Sequences),
            Assert.Single(told.OfType<EventsMessage>()).Sequences);
    }
}
