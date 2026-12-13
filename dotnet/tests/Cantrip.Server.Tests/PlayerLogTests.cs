using Cantrip.Protocol;
using Xunit;

namespace Cantrip.Server.Tests;

/// <summary>The log the players read, written for each seat from what that seat was sent.</summary>
public sealed class PlayerLogTests
{
    private const int Owner = 1;
    private static readonly ViewHandle Mountain = new(5);
    private static readonly ViewHandle Plains = new(6);

    /// <summary>
    /// A line's number is its reader's own: a seat's lines are numbered the same whether another seat read the same words
    /// for the same events or other words. Cards their owner put on a library together reach a seat seeing as that owner
    /// (CR 724.4) in the order arranged, and another seat in an order of its own (CR 401.4): numbers shared across the
    /// table would tell that seat whether the two orders were the same.
    /// </summary>
    [Fact]
    public void A_seats_line_numbers_do_not_depend_on_what_another_seat_read()
    {
        static List<(long, string)> ThirdSeat(ViewHandle top, ViewHandle next)
        {
            var log = new PlayerLog();
            log.Write(2, View(2), [(10, Put(top)), (11, Put(next))]);
            return [.. log.Write(3, View(3), [(10, Put(Mountain)), (11, Put(Plains))]).Added.Select(line => (line.Number, line.Text))];
        }

        List<(long, string)> alike = ThirdSeat(Mountain, Plains);
        Assert.Equal([(1L, "Alice puts [Mountain] on top of their library."), (2L, "Alice puts [Plains] on top of their library.")], alike);
        Assert.Equal(alike, ThirdSeat(Plains, Mountain));
    }

    private static PlayerView View(int seat) => new()
    {
        Viewer = seat,
        Players =
        [
            new PlayerSummaryView { Seat = Owner, Name = "Alice", Life = 20, Team = 1 },
            new PlayerSummaryView { Seat = 2, Name = "Bob", Life = 20, Team = 2 },
            new PlayerSummaryView { Seat = 3, Name = "Carol", Life = 20, Team = 3 },
        ],
        Objects =
        [
            new ObjectView { Handle = Mountain, Name = "Mountain", Known = true },
            new ObjectView { Handle = Plains, Name = "Plains", Known = true },
        ],
    };

    private static GameEventView Put(ViewHandle card) => new ObjectMovedEvent
    {
        Object = card,
        From = ZoneKindView.Hand,
        FromOwner = Owner,
        To = ZoneKindView.Library,
        ToOwner = Owner,
        Reason = ZoneChangeReasonView.PutOnLibrary,
    };
}
