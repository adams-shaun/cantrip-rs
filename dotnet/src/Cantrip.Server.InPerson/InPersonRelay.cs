using System.Security.Cryptography;
using System.Text;
using System.Threading.Channels;
using Cantrip.Protocol;
using Cantrip.Protocol.InPerson;
using Cantrip.Server.Rules;

namespace Cantrip.Server.InPerson;

/// <summary>How a relay is set up: who sits where, how a phone's ticket is judged, and the time it keeps.</summary>
public sealed class InPersonRelayOptions
{
    /// <summary>The players' names, by seat from one.</summary>
    public required IReadOnlyList<string> PlayerNames { get; init; }

    /// <summary>
    /// The seat a phone's ticket takes, or zero for none: the event's own judgement (<c>DraftPod.SeatFor</c>), so the
    /// ticket that seats a phone at the table is the one that ties it to its seat here.
    /// </summary>
    public required Func<string, int> SeatForTicket { get; init; }

    /// <summary>
    /// A fresh ticket for a seat (<c>DraftPod.IssueTicket</c>), for a phone come back as a home-screen app by its re-entry
    /// code: the app has storage of its own, so it holds no ticket for the table's connection until it is given one. Null
    /// for a relay that mints no re-entry codes. Safe from any thread.
    /// </summary>
    public Func<int, string>? IssueTicket { get; init; }

    public TimeProvider TimeProvider { get; init; } = TimeProvider.System;

    /// <summary>How long a phone has to say what it made of a tap before the tap goes to the next request.</summary>
    public TimeSpan TapTimeout { get; init; } = TimeSpan.FromSeconds(3);

    /// <summary>Called with anything the relay could not do, for the host's log; never with a credential.</summary>
    public Action<string>? Log { get; init; }
}

/// <summary>A device the relay expects, and whether it is connected: what the setup page shows.</summary>
public sealed record DeviceStatus(string Name, DeviceRole Role, int Seat, int Side, bool Connected);

/// <summary>
/// One connection to the relay, as the relay sees it: what is to be sent down it. The endpoint (<see cref="InPersonSite"/>)
/// writes <see cref="Outbox"/> to its socket and closes the socket once the outbox is complete.
/// </summary>
public sealed class RelayDevice
{
    private readonly Channel<DeviceServerMessage> _outbox = Channel.CreateUnbounded<DeviceServerMessage>(new UnboundedChannelOptions { SingleReader = true });

    internal RelayDevice()
    {
    }

    /// <summary>What the relay sends this device, in order; complete once the relay is done with it.</summary>
    public ChannelReader<DeviceServerMessage> Outbox => _outbox.Reader;

    /// <summary>Who the device was welcomed as, or null before its hello is accepted.</summary>
    internal Identity? As { get; set; }

    internal bool Closed { get; private set; }

    internal void Send(DeviceServerMessage message)
    {
        if (!Closed) _outbox.Writer.TryWrite(message);
    }

    /// <summary>Sends what is still to go, then ends the connection.</summary>
    internal void Close()
    {
        Closed = true;
        _outbox.Writer.TryComplete();
    }
}

/// <summary>A place at the table a device takes: a seat's phone, or a tablet by its token.</summary>
internal sealed class Identity(DeviceRole role, int seat, int side, string name)
{
    public DeviceRole Role { get; } = role;

    public int Seat { get; } = seat;

    public int Side { get; } = side;

    public string Name { get; } = name;

    /// <summary>The resume id and proof of the device's latest welcome; null before its first.</summary>
    public string? ResumeId { get; set; }

    public byte[] Proof { get; set; } = [];

    /// <summary>The hash of the phone's live re-entry code, or null for none: good once.</summary>
    public byte[]? ReentryHash { get; set; }

    /// <summary>The device holding this place now, or null.</summary>
    public RelayDevice? Device { get; set; }
}

/// <summary>
/// In-person play's relay (docs/in-person.md): between the table's game and the devices around it. It is shown every
/// step the game takes (<see cref="IStepObserver"/>, through an <see cref="ObservedRulesFactory"/>), keeps the public
/// projection and the requests outstanding, and:
/// <list type="bullet">
/// <item>sends each tablet the public feed alone - a <see cref="WelcomeMessage"/> for seat zero, each
/// <see cref="StateMessage"/> with the cards the public sees for the first time, each <see cref="EventsMessage"/>, the
/// <see cref="GameOverMessage"/> - never a prompt, a request id or a seat's handle;</item>
/// <item>routes a tablet's tap to the seat with the earliest outstanding request, in that seat's own handle space, and on
/// to the next when that seat's phone did not use it;</item>
/// <item>tells a seat's phone from a tablet by its credentials: the seat's ticket, a tablet token the relay minted, or
/// the resume id and proof of an earlier welcome, compared in constant time; a newer device takes an older one's place.</item>
/// </list>
/// Socket-free and thread-safe: the table thread steps it, the endpoint's connections feed it, and a test drives both
/// with a fake clock.
/// </summary>
public sealed class InPersonRelay : IStepObserver
{
    /// <summary>The most taps waiting on phones at once; an older one is let go to make room.</summary>
    private const int MostTaps = 32;

    private readonly object _gate = new();
    private readonly InPersonRelayOptions _options;
    private readonly List<Identity> _phones = [];
    private readonly List<(byte[] TokenHash, Identity Tablet)> _tablets = [];
    private readonly List<RelayDevice> _devices = [];
    private readonly List<PendingTap> _taps = [];
    private int _nextTap = 1;
    private bool _shut;

    // The game being played, as the public sees it.
    private IRulesHost? _game;
    private PrintedCards _printed = new();
    private PlayerView? _view;
    private long _sequence;
    private GameOverMessage? _over;
    private IReadOnlyDictionary<int, IReadOnlyDictionary<ViewHandle, ViewHandle>> _handles = new Dictionary<int, IReadOnlyDictionary<ViewHandle, ViewHandle>>();
    private List<(int RequestId, int Seat)> _outstanding = [];

    // Where the event stands before its game.
    private TablePhase _phase = TablePhase.Setup;
    private string _line = string.Empty;

    // The grid draft as both players see it, while one is being drafted; and that view as last sent, but for its clock.
    private PublicGridMessage? _grid;
    private byte[] _gridSent = [];

    // Each seat's stops, as its phone last said them: at an in-person table a stop is the table's, every player stopping at it.
    private readonly SortedDictionary<int, SeatStops> _stops = [];

    // Each seat's prompt, as its phone last said it: shown on the tablets, and answered from them.
    private readonly SortedDictionary<int, PromptCard> _prompts = [];

    public InPersonRelay(InPersonRelayOptions options)
    {
        ArgumentNullException.ThrowIfNull(options);
        ArgumentNullException.ThrowIfNull(options.SeatForTicket);
        if (options.PlayerNames.Count < 1)
            throw new ArgumentException("A table has at least one seat.", nameof(options));

        _options = options;
        for (int seat = 1; seat <= options.PlayerNames.Count; seat++)
        {
            _phones.Add(new Identity(DeviceRole.Phone, seat, 0, $"{options.PlayerNames[seat - 1]}'s phone"));
        }
    }

    /// <summary>The players' names, by seat from one.</summary>
    public IReadOnlyList<string> PlayerNames => _options.PlayerNames;

    /// <summary>
    /// Makes a tablet's token: what its QR code holds, which brings a tablet showing <paramref name="side"/> - zero for the
    /// shared board, or the seat whose half it is - to the table. A bearer credential, kept here only as its hash.
    /// </summary>
    public string MintTablet(int side)
    {
        if (side < 0 || side > _options.PlayerNames.Count)
            throw new ArgumentOutOfRangeException(nameof(side), "A tablet shows the shared board or one seat's half.");
        string token = Convert.ToHexString(RandomNumberGenerator.GetBytes(32));
        string name = side == 0 ? "The shared tablet" : $"{_options.PlayerNames[side - 1]}'s tablet";
        lock (_gate)
        {
            _tablets.Add((Hash(token), new Identity(DeviceRole.Tablet, 0, side, name)));
        }

        return token;
    }

    /// <summary>Every device the table expects - each seat's phone, each tablet minted - and whether it is connected.</summary>
    public IReadOnlyList<DeviceStatus> Devices
    {
        get
        {
            lock (_gate)
            {
                return [.. _phones.Concat(_tablets.Select(each => each.Tablet))
                    .Select(identity => new DeviceStatus(identity.Name, identity.Role, identity.Seat, identity.Side, identity.Device is not null))];
            }
        }
    }

    /// <summary>Whether any device has ever been welcomed here: a table nobody has come to is one a host may close.</summary>
    public bool Welcomed { get; private set; }

    /// <summary>Whether any device is connected now.</summary>
    public bool AnyConnected
    {
        get
        {
            lock (_gate) return _phones.Concat(_tablets.Select(each => each.Tablet)).Any(each => each.Device is not null);
        }
    }

    /// <summary>
    /// Whether <paramref name="hello"/> names a place at this table - what a site hosting several tables asks of each, to
    /// know which relay a new connection is for. Nothing changes.
    /// </summary>
    public bool Recognizes(DeviceHelloMessage hello)
    {
        ArgumentNullException.ThrowIfNull(hello);
        lock (_gate) return !_shut && Recognize(hello, out _, out _) is not null;
    }

    /// <summary>The table is closed: every device is told so and let go, and none is let in again.</summary>
    public void CloseAll(string detail)
    {
        lock (_gate)
        {
            _shut = true;
            foreach (Identity phone in _phones)
            {
                phone.ReentryHash = null;
            }

            foreach (RelayDevice device in _devices.ToList())
            {
                Refuse(device, ErrorCode.TableClosed, detail);
                if (device.As is { } identity && identity.Device == device) identity.Device = null;
                device.As = null;
            }
        }
    }

    /// <summary>
    /// Revokes a seat's phone's re-entry code, if it has one that has not been used: a home-screen app added with it opens
    /// to a refusal, and its player scans the setup page's code again.
    /// </summary>
    public void RevokeReentry(int seat)
    {
        lock (_gate)
        {
            if (seat >= 1 && seat <= _phones.Count) _phones[seat - 1].ReentryHash = null;
        }
    }

    /// <summary>A new connection, which says who it is with its first message.</summary>
    public RelayDevice Attach()
    {
        var device = new RelayDevice();
        lock (_gate) _devices.Add(device);
        return device;
    }

    /// <summary>A connection is gone. The place it held waits for the next device to take it.</summary>
    public void Detach(RelayDevice device)
    {
        ArgumentNullException.ThrowIfNull(device);
        lock (_gate)
        {
            _devices.Remove(device);
            device.Close();
            if (device.As is { } identity && identity.Device == device)
            {
                identity.Device = null;
                PhaseChanged();
            }

            device.As = null;
        }
    }

    /// <summary>Something a connection sent.</summary>
    public void Receive(RelayDevice device, DeviceClientMessage message)
    {
        ArgumentNullException.ThrowIfNull(device);
        ArgumentNullException.ThrowIfNull(message);
        lock (_gate)
        {
            if (device.Closed) return;
            switch (message)
            {
                case DeviceHelloMessage hello:
                    Hello(device, hello);
                    break;
                case TableTapMessage tap when device.As is { Role: DeviceRole.Tablet }:
                    TableTap(tap);
                    break;
                case TapResultMessage result when device.As is { Role: DeviceRole.Phone } phone:
                    TapResult(phone.Seat, result);
                    break;
                case ReentryRequestMessage when device.As is { Role: DeviceRole.Phone } phone && _options.IssueTicket is not null:
                    device.Send(new ReentryCodeMessage { Code = MintReentry(phone) });
                    break;
                case TableLineMessage line when device.As is { Role: DeviceRole.Tablet } tablet:
                    TableLine(tablet, line);
                    break;
                case TablePressMessage press when device.As is { Role: DeviceRole.Tablet } tablet:
                    TablePress(tablet, press);
                    break;
                case SeatPromptMessage prompt when device.As is { Role: DeviceRole.Phone } phone:
                    TakePrompt(phone.Seat, prompt.Prompt);
                    break;
                case SeatStopsMessage stops when device.As is { Role: DeviceRole.Phone } phone:
                    TakeStops(phone.Seat, stops);
                    break;
                case { } when device.As is null:
                    Refuse(device, ErrorCode.MembershipRequired, "A device says who it is first.");
                    break;
                default:
                    device.Send(new DeviceErrorMessage { Code = ErrorCode.IllegalAnswer, Detail = $"A {device.As!.Role.ToString().ToLowerInvariant()} does not send that." });
                    break;
            }
        }
    }

    /// <summary>
    /// Where the event stands before its game, for the tablets to show until the first public state: told to them when it
    /// changes. Safe from any thread.
    /// </summary>
    public void Phase(TablePhase phase, string line)
    {
        lock (_gate)
        {
            if (phase == _phase && string.Equals(line, _line, StringComparison.Ordinal)) return;
            _phase = phase;
            _line = line ?? string.Empty;
            PhaseChanged();
        }
    }

    /// <summary>
    /// The grid draft as the event shows it to nobody's seat - both players' view of it, with no pool (<c>ViewFor(0)</c>,
    /// through <see cref="ObservedTableEvent"/>) - or null once no grid is being drafted. On the table's thread. The
    /// tablets are sent what both players see and nothing else (<see cref="PublicGrid"/>), whenever it changes.
    /// </summary>
    public void Drafted(DraftMessage? draft)
    {
        lock (_gate)
        {
            PublicGridMessage? grid = draft is { Format: "grid", PackNumber: > 0 } ? PublicGrid(draft) : null;
            if (grid is null && _grid is null) return;
            grid ??= new PublicGridMessage { Decision = _grid!.Decision, Grids = _grid.Grids, Drafted = _grid.Drafted, LastLine = -1 };

            // The clock counts down on its own between picks: a view that differs only in what is left on it is not news.
            int left = grid.PickLeftMs;
            grid.PickLeftMs = 0;
            byte[] key = MessagePack.MessagePackSerializer.Serialize<DeviceServerMessage>(grid);
            grid.PickLeftMs = left;
            if (key.AsSpan().SequenceEqual(_gridSent)) return;

            _gridSent = key;
            _grid = grid.Grid > 0 ? grid : null;
            foreach (RelayDevice tablet in Tablets())
            {
                tablet.Send(grid);
            }
        }
    }

    /// <summary>
    /// What a tablet is shown of a grid draft: exactly what the remote client shows both seats - the grid, whose pick of
    /// which grid it is, how many cards each has, the last picks in words and the clock - and nothing of either pool, nor
    /// the cube's pick order the draft tells each seat for its bots.
    /// </summary>
    internal PublicGridMessage PublicGrid(DraftMessage draft) => new()
    {
        Decision = draft.Decision,
        Grid = draft.PackNumber,
        Grids = draft.Packs,
        Pick = draft.PickNumber,
        Active = draft.Active,
        Places = [.. draft.Pile],
        Drafted = [.. Enumerable.Range(1, _phones.Count).Select(seat => draft.Seats.FirstOrDefault(each => each.Seat == seat)?.Drafted ?? 0)],
        Recent = [.. draft.Recent],
        RecentCards = [.. draft.RecentCards],
        LastLine = draft.LastLine,
        PickLeftMs = draft.PickLeftMs,
    };

    /// <summary>Lets a tap go on to the next request once its phone has had too long to say what it made of it.</summary>
    public void Tick()
    {
        lock (_gate)
        {
            DateTimeOffset now = _options.TimeProvider.GetUtcNow();
            foreach (PendingTap tap in _taps.Where(tap => tap.Deadline <= now).ToList())
            {
                Route(tap);
            }
        }
    }

    public void Stepped(IRulesHost game, RulesStep step, bool started)
    {
        ArgumentNullException.ThrowIfNull(game);
        ArgumentNullException.ThrowIfNull(step);
        lock (_gate)
        {
            if (started)
            {
                _game = game;
                _printed = new PrintedCards();
                _view = null;
                _sequence = 0;
                _over = null;
                _taps.Clear();
            }
            else if (!ReferenceEquals(game, _game))
            {
                return;
            }

            _outstanding = [.. step.Requests.OrderBy(request => request.RequestId).Select(request => (request.RequestId, request.Seat))];
            if (step.Public is not { } projection)
            {
                _options.Log?.Invoke("A step came without a public view: the game was not dealt with one, so the tablets show nothing of it.");
                return;
            }

            // Stamped with each object's fingerprint already, as the host stamps every view it parses.
            PlayerView view = projection.View;
            List<ObjectView> fresh;
            try
            {
                fresh = _printed.NewlySeen(view, game.Oracle);
            }
            catch (Exception error) when (error is RulesRejectedException or InvalidOperationException or IOException)
            {
                // The rules could not say what a card is: the tablets go without it rather than the table stopping.
                _options.Log?.Invoke($"The public view's cards could not be read: {error.Message}");
                fresh = [];
            }

            _view = view;
            _handles = projection.Handles;
            _sequence = step.Sequence;

            // A question only its player may know of was asked or answered, and nothing on the table has changed.
            if (projection.Silent && !started)
            {
                return;
            }

            List<ServerMessage> feed = [];
            if (started) feed.Add(PublicWelcome());
            feed.Add(new StateMessage { View = view, Printed = fresh });
            if (projection.Events.Count > 0)
            {
                feed.Add(new EventsMessage
                {
                    Events = [.. projection.Events.Select(each => each.View)],
                    Sequences = [.. projection.Events.Select(each => each.Sequence)],
                    Sequence = step.Sequence,
                });
            }

            if (step.Finished && _over is null)
            {
                _over = new GameOverMessage { Outcome = game.Outcome, WinningTeam = game.WinningTeam };
                feed.Add(_over);
            }

            foreach (RelayDevice tablet in Tablets())
            {
                foreach (ServerMessage message in feed)
                {
                    tablet.Send(new PublicFeedMessage { Message = message });
                }
            }
        }
    }

    public void Closed(IRulesHost game)
    {
        lock (_gate)
        {
            if (!ReferenceEquals(game, _game)) return;

            // The board stays on the tablets; there is nothing left to tap for.
            _outstanding = [];
            _taps.Clear();
        }
    }

    private void Hello(RelayDevice device, DeviceHelloMessage hello)
    {
        if (device.As is not null)
        {
            device.Send(new DeviceErrorMessage { Code = ErrorCode.IllegalAnswer, Detail = "This device has already said who it is." });
            return;
        }

        if (_shut)
        {
            Refuse(device, ErrorCode.TableClosed, "This table has closed.");
            return;
        }

        if (hello.InPersonVersion != InPersonProtocol.Version || hello.ProtocolVersion != PlayerView.ProtocolVersion)
        {
            Refuse(device, ErrorCode.ProtocolMismatch,
                $"Expected in-person protocol {InPersonProtocol.Version} and protocol {PlayerView.ProtocolVersion}; this page speaks {hello.InPersonVersion} and {hello.ProtocolVersion}: reload the page.");
            return;
        }

        Identity? identity = Recognize(hello, out bool fresh, out bool reentry);
        if (identity is null)
        {
            Refuse(device, ErrorCode.MembershipRefused, "That code is not for this table, or no longer works: scan the setup page's again.");
            return;
        }

        // A newer device takes the place over: the one there is told so and let go.
        if (identity.Device is { } older && older != device)
        {
            Refuse(older, ErrorCode.MembershipRefused, "Another device has taken this one's place at the table.");
            older.As = null;
        }

        if (fresh)
        {
            identity.ResumeId = Convert.ToHexString(RandomNumberGenerator.GetBytes(16));
            identity.Proof = RandomNumberGenerator.GetBytes(32);

            // A re-entry code is good once; and a place taken anew by its ticket leaves no older credential working.
            identity.ReentryHash = null;
        }

        identity.Device = device;
        device.As = identity;
        Welcomed = true;
        device.Send(new DeviceWelcomeMessage
        {
            Role = identity.Role,
            Seat = identity.Seat,
            Side = identity.Side,
            ResumeId = identity.ResumeId!,
            Proof = identity.Proof,
            PlayerNames = [.. _options.PlayerNames],
            Ticket = reentry ? _options.IssueTicket!(identity.Seat) : null,
        });

        if (identity.Role == DeviceRole.Tablet)
        {
            CatchUp(device);
        }

        if (_stops.Count > 0)
        {
            device.Send(StopsMessage());
        }

        if (identity.Role == DeviceRole.Tablet)
        {
            foreach ((int seat, PromptCard prompt) in _prompts)
            {
                device.Send(new TablePromptMessage { Seat = seat, Prompt = prompt });
            }
        }

        PhaseChanged();
    }

    /// <summary>
    /// Whose place a hello names - by its resume id and proof, else a phone's re-entry code, else its seat ticket, else a
    /// tablet's token - or null for none of this table's. <paramref name="fresh"/> says the place is taken anew, not
    /// resumed; <paramref name="reentry"/> that a re-entry code took it. Changes nothing. Called under the lock.
    /// </summary>
    private Identity? Recognize(DeviceHelloMessage hello, out bool fresh, out bool reentry)
    {
        Identity? identity = null;
        fresh = true;
        reentry = false;
        if (hello.ResumeId is { Length: > 0 } resumeId && hello.Proof is { } proof)
        {
            identity = _phones.Concat(_tablets.Select(each => each.Tablet))
                .FirstOrDefault(each => each.ResumeId is { } id && string.Equals(id, resumeId, StringComparison.Ordinal)
                    && CryptographicOperations.FixedTimeEquals(each.Proof, proof));
            fresh = identity is null;
        }

        if (identity is null && _options.IssueTicket is not null && hello.Reentry is { Length: > 0 } code)
        {
            byte[] presented = Hash(code);
            foreach (Identity phone in _phones)
            {
                // Every phone's compared, so how long the look takes says nothing of which matched, or whether one did.
                if (CryptographicOperations.FixedTimeEquals(phone.ReentryHash ?? Unset, presented)) identity = phone;
            }

            reentry = identity is not null;
        }

        if (identity is null && hello.Ticket is { Length: > 0 } ticket)
        {
            int seat;
            try
            {
                seat = _options.SeatForTicket(ticket);
            }
            catch (FormatException)
            {
                seat = 0;
            }

            identity = seat >= 1 && seat <= _phones.Count ? _phones[seat - 1] : null;
        }

        if (identity is null && hello.Device is { Length: > 0 } token)
        {
            byte[] presented = Hash(token);
            foreach ((byte[] hash, Identity tablet) in _tablets)
            {
                // Every token compared, so how long the look takes says nothing of which one matched.
                if (CryptographicOperations.FixedTimeEquals(hash, presented)) identity = tablet;
            }
        }

        return identity;
    }

    /// <summary>A tablet just welcomed is brought up to date: the game as it stands, or where the event stands before it.</summary>
    private void CatchUp(RelayDevice tablet)
    {
        if (_view is null)
        {
            tablet.Send(PhaseMessage());
            if (_grid is not null) tablet.Send(_grid);
            return;
        }

        tablet.Send(new PublicFeedMessage { Message = PublicWelcome() });
        tablet.Send(new PublicFeedMessage { Message = new StateMessage { View = _view, Printed = [.. _printed.Cards] } });
        tablet.Send(new PublicFeedMessage { Message = new EventsMessage { Sequence = _sequence } });
        if (_over is not null) tablet.Send(new PublicFeedMessage { Message = _over });
    }

    private void TableTap(TableTapMessage tap)
    {
        if (_view is null || _over is not null) return;
        bool player = tap.Object.IsNone;
        if (player ? tap.Player < 1 || tap.Player > _phones.Count : tap.Player != 0) return;

        if (_taps.Count >= MostTaps) _taps.RemoveAt(0);
        var pending = new PendingTap(_nextTap++, tap.Object, tap.Player);
        _taps.Add(pending);
        Route(pending);
    }

    /// <summary>
    /// A row or a column picked on a tablet's grid: handed to the phone of the seat whose pick it is, which picks it as its
    /// own, while the pick it names is the one being made and the line has a card in it. A player's own board picks only
    /// for that player. The table is the judge of the pick; the relay only keeps a tap meant for nobody from going anywhere.
    /// </summary>
    private void TableLine(Identity tablet, TableLineMessage line)
    {
        if (_grid is not { } grid || line.Decision != grid.Decision || line.Line is < 0 or > 5) return;
        int seat = grid.Active;
        if (seat < 1 || seat > _phones.Count || (tablet.Side != 0 && tablet.Side != seat)) return;
        if (!GridPlaces(line.Line).Any(place => place < grid.Places.Count && grid.Places[place].Known)) return;
        if (_phones[seat - 1].Device is not { } phone) return;

        phone.Send(new SeatLineMessage { Decision = line.Decision, Line = line.Line, Take = line.Take });
    }

    /// <summary>
    /// A phone's prompt, kept for its seat and shown on every tablet (docs/in-person.md, "The prompt on the table"). A private
    /// one is kept with nothing in it, whatever the phone sent, so a tablet never shows any of it.
    /// </summary>
    private void TakePrompt(int seat, PromptCard? prompt)
    {
        if (prompt is null || prompt.Rows is null || prompt.Rows.Count > PromptCard.MostRows) return;
        if (prompt.Rows.Any(row => row?.Items is null) || prompt.Rows.Sum(row => row.Items.Count) > PromptCard.MostItems) return;
        if (prompt.Rows.SelectMany(row => row.Items).Any(item => item is null || !Enum.IsDefined(item.Kind))) return;
        int text = (prompt.Title?.Length ?? 0) + (prompt.Detail?.Length ?? 0) + (prompt.Error?.Length ?? 0)
            + prompt.Rows.SelectMany(row => row.Items).Sum(item => item.Text?.Length ?? 0);
        if (text > PromptCard.MostText) return;

        PromptCard kept = prompt.Private
            ? new PromptCard { Version = prompt.Version, Private = true, Asking = prompt.Asking }
            : new PromptCard
            {
                Version = prompt.Version,
                Asking = prompt.Asking,
                Title = prompt.Title ?? string.Empty,
                Detail = prompt.Detail ?? string.Empty,
                Error = prompt.Error ?? string.Empty,
                Rows = [.. prompt.Rows.Select(row => new PromptRow
                {
                    Items = [.. row.Items.Select(item => new PromptItem
                    {
                        Id = item.Id,
                        Kind = item.Kind,
                        Text = item.Text ?? string.Empty,
                        Primary = item.Primary,
                        Enabled = item.Enabled,
                        On = item.On,
                    })],
                })],
            };
        _prompts[seat] = kept;
        foreach (RelayDevice tablet in Tablets())
        {
            tablet.Send(new TablePromptMessage { Seat = seat, Prompt = kept });
        }
    }

    /// <summary>
    /// A button or a toggle of a seat's prompt pressed on a tablet: handed to that seat's phone while the prompt it was
    /// pressed on is still the one the phone last sent, and the item is one that can be pressed. A player's own board
    /// presses only for that player; the table judges whatever the phone answers.
    /// </summary>
    private void TablePress(Identity tablet, TablePressMessage press)
    {
        int seat = press.Seat;
        if (seat < 1 || seat > _phones.Count || (tablet.Side != 0 && tablet.Side != seat)) return;
        if (!_prompts.TryGetValue(seat, out PromptCard? prompt) || prompt.Private || prompt.Version != press.Version) return;
        if (!prompt.Rows.SelectMany(row => row.Items).Any(item => item.Id == press.Item && item.Kind != PromptItemKind.Words && item.Enabled)) return;
        _phones[seat - 1].Device?.Send(new SeatPressMessage { Version = press.Version, Item = press.Item });
    }

    /// <summary>The most steps a seat's stops name on each side of the turn: every step there is, and no more.</summary>
    private static readonly int MostStops = Enum.GetValues<TurnStepView>().Length;

    /// <summary>A phone's stops, kept for its seat and told to every device: the phones stop where anyone does, the tablets show them.</summary>
    private void TakeStops(int seat, SeatStopsMessage stops)
    {
        static List<TurnStepView>? Steps(List<TurnStepView>? steps) =>
            steps is null || steps.Count > MostStops || steps.Any(step => !Enum.IsDefined(step)) ? null : [.. steps.Distinct().Order()];

        if (Steps(stops.Mine) is not { } mine || Steps(stops.Theirs) is not { } theirs) return;
        _stops[seat] = new SeatStops { Seat = seat, Mine = mine, Theirs = theirs };
        TableStopsMessage message = StopsMessage();
        foreach (RelayDevice device in _phones.Concat(_tablets.Select(each => each.Tablet)).Select(each => each.Device).OfType<RelayDevice>().ToList())
        {
            device.Send(message);
        }
    }

    private TableStopsMessage StopsMessage() => new()
    {
        Seats = [.. _stops.Values.Select(each => new SeatStops { Seat = each.Seat, Mine = [.. each.Mine], Theirs = [.. each.Theirs] })],
    };

    /// <summary>The places in the grid of a line: a row, 0 to 2, or a column, 3 to 5.</summary>
    private static IEnumerable<int> GridPlaces(int line) => line < 3
        ? Enumerable.Range(0, 3).Select(column => (line * 3) + column)
        : Enumerable.Range(0, 3).Select(row => (row * 3) + (line - 3));

    private void TapResult(int seat, TapResultMessage result)
    {
        if (_taps.FirstOrDefault(tap => tap.TapId == result.TapId && tap.Seat == seat) is not { } tap) return;
        if (result.Used)
        {
            _taps.Remove(tap);
            return;
        }

        Route(tap);
    }

    /// <summary>
    /// Gives a tap to the earliest outstanding request it has not been offered to whose seat names the object tapped and
    /// has a phone at the table, or lets it go when there is none.
    /// </summary>
    private void Route(PendingTap tap)
    {
        foreach ((int requestId, int seat) in _outstanding)
        {
            if (!tap.Tried.Add(requestId)) continue;
            if (_phones[seat - 1].Device is not { } phone) continue;

            ViewHandle seatHandle = ViewHandle.None;
            if (!tap.Object.IsNone && (!_handles.TryGetValue(seat, out IReadOnlyDictionary<ViewHandle, ViewHandle>? map)
                || !map.TryGetValue(tap.Object, out seatHandle)))
            {
                continue;
            }

            tap.RequestId = requestId;
            tap.Seat = seat;
            tap.Deadline = _options.TimeProvider.GetUtcNow() + _options.TapTimeout;
            phone.Send(new SeatTapMessage { TapId = tap.TapId, RequestId = requestId, Object = seatHandle, Player = tap.Player });
            return;
        }

        _taps.Remove(tap);
    }

    private WelcomeMessage PublicWelcome() => new() { Seat = 0, PlayerNames = [.. _options.PlayerNames] };

    private DevicePhaseMessage PhaseMessage() => new()
    {
        Phase = _phase,
        Line = _line,
        Connected = [.. _phones.Concat(_tablets.Select(each => each.Tablet)).Where(each => each.Device is not null).Select(each => each.Name)],
    };

    private void PhaseChanged()
    {
        DevicePhaseMessage message = PhaseMessage();
        foreach (RelayDevice tablet in Tablets())
        {
            tablet.Send(message);
        }
    }

    private IEnumerable<RelayDevice> Tablets() =>
        _tablets.Select(each => each.Tablet.Device).OfType<RelayDevice>().ToList();

    private static void Refuse(RelayDevice device, ErrorCode code, string detail)
    {
        device.Send(new DeviceErrorMessage { Code = code, Detail = detail });
        device.Close();
    }

    private static byte[] Hash(string token) => SHA256.HashData(Encoding.UTF8.GetBytes(token));

    /// <summary>What a phone with no live re-entry code is compared against: no hash, and as long as one.</summary>
    private static readonly byte[] Unset = new byte[SHA256.HashSizeInBytes];

    /// <summary>
    /// A fresh re-entry code for a seat's phone, for the home-screen app it is about to be added as: 256 bits, kept only as
    /// its hash, replacing any code minted before.
    /// </summary>
    private static string MintReentry(Identity phone)
    {
        string code = Convert.ToHexString(RandomNumberGenerator.GetBytes(32));
        phone.ReentryHash = Hash(code);
        return code;
    }

    private sealed class PendingTap(int tapId, ViewHandle @object, int player)
    {
        public int TapId { get; } = tapId;

        public ViewHandle Object { get; } = @object;

        public int Player { get; } = player;

        /// <summary>The requests it has been offered to.</summary>
        public HashSet<int> Tried { get; } = [];

        public int RequestId { get; set; }

        public int Seat { get; set; }

        public DateTimeOffset Deadline { get; set; } = DateTimeOffset.MaxValue;
    }
}
