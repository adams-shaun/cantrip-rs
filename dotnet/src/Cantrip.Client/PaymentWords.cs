using Cantrip.Protocol;

namespace Cantrip.Client;

/// <summary>
/// A payment's words for what it pays for, as <see cref="PayCostsPromptMessage.PaysFor"/> names it: a spell being cast (CR
/// 601.2), an activated ability being activated (CR 602.2), a face-down permanent being turned face up (CR 116.2b) or another
/// special action (CR 116.2) - so no caption says something is cast that is not. Shared by the web page and the language
/// model's seat. The words name a card only by the name the caller passes: the page passes none a face-down permanent's view
/// does not show (its dock may be shown to the table), the language model's seat - which the table never sees - what its own
/// view says it really is.
/// </summary>
public static class PaymentWords
{
    /// <summary>What a mana ability that gains life does for a cost whose life is short (CR 601.2g-h, 119.4).</summary>
    public const string GainLifeFirst = "activate a mana ability that gains life first";

    /// <summary>
    /// What a payment's caption calls what it pays for (<see cref="PayCostsPromptMessage.Spell"/>), as the view shows it: its
    /// name, or for a face-down object, which has none as it is (CR 708.2), what it is to everyone - a spell on the stack (CR
    /// 708.4: a card cast face down) or a permanent on the battlefield (one being turned face up) - never what it really is:
    /// the dock may be shown to the table.
    /// </summary>
    public static string Subject(ObjectView? paidFor) => paidFor switch
    {
        { Name.Length: > 0 } named => named.Name,
        { FaceDown: true, Zone: ZoneKindView.Stack } => "the face-down spell",
        { FaceDown: true } => "the face-down permanent",
        _ => "the spell",
    };

    /// <summary>
    /// Why the life a cost asks besides its mana can't be paid now (CR 119.4): more than the player has, or not payable for
    /// another reason.
    /// </summary>
    public static string LifeShortOf(PayCostsPromptMessage prompt, int have)
    {
        ArgumentNullException.ThrowIfNull(prompt);
        return have < prompt.Life
            ? $"the {prompt.Life} life is more than your {have}"
            : $"you can't pay the {prompt.Life} life now";
    }

    /// <summary>
    /// The caption of a payment whose mana is covered while the life it asks is short (CR 601.2g-h), for anything but an
    /// attack or a block (which say their own): its title, its line, and what Done leads to - the payment refuses the life and
    /// what it pays for is taken back (CR 601.2h, 734.1). An X cost says the X it is paid at (CR 601.2b, 602.2b):
    /// <paramref name="announcedX"/>, the one the page announced for it, where it knows it.
    /// </summary>
    public static (string Title, string Detail, string Undone) LifeShort(PayCostsPromptMessage prompt, string name, int have, int? announcedX)
    {
        ArgumentNullException.ThrowIfNull(prompt);
        Words words = For(prompt, name);
        string x = !prompt.HasX
            ? string.Empty
            : announcedX is { } announced
                ? $"  ·  {words.Done} with X = {announced}"
                : $"  ·  {words.Done} with the X announced";
        return ($"Pay for {name}", $"your pool covers {prompt.Total}{x}  ·  {LifeShortOf(prompt, have)}  ·  {GainLifeFirst}  ·  Done takes {words.It} back", $"{words.It} is taken back");
    }

    /// <summary>
    /// What a page says of an action it took at priority that came straight back (<see cref="Cantrip.Client.TakenBack.CameBack(GameClient)"/>, CR
    /// 601.2h, 734.1), named <paramref name="name"/>: what was taken back, and why - the life it costs where that is more than
    /// <paramref name="life"/>, the player's (CR 119.4), else that its costs couldn't all be paid, which is all the seat is
    /// told - then <paramref name="windowFirst"/>, where the page passes one: how the player has the window for mana abilities
    /// asked next time (CR 601.2g), which auto-mana leaves out when the pool covers the mana, so as to activate one first (The
    /// Great Henge's, gaining the life a cost asks besides).
    /// </summary>
    public static string TakenBack(ActionOptionMessage option, string name, int? life, string? windowFirst)
    {
        ArgumentNullException.ThrowIfNull(option);
        string what = option.Kind switch
        {
            ActionKindView.CastSpell => $"{(option.SpellName.Length > 0 ? option.SpellName : name)} was taken back",
            ActionKindView.ActivateAbility => $"The activation of {name} was taken back",
            _ => $"{name}: the action was taken back",
        };
        string why = life is { } have && option.LifeCost > have
            ? $"its {option.LifeCost} life is more than your {have}"
            : "its costs couldn't all be paid";
        return windowFirst is { Length: > 0 } how
            ? $"{what}: {why}  ·  {how} to activate a mana ability first"
            : $"{what}: {why}";
    }

    /// <summary>
    /// The confirming button of a payment with X:"Cast with X = 2", "Activate with X = 2", "Turn face up with X = 1", "Take
    /// the action with X = 1", "Pay with X = 1".
    /// </summary>
    public static string ConfirmX(PayCostsPromptMessage prompt)
    {
        ArgumentNullException.ThrowIfNull(prompt);
        return $"{For(prompt, string.Empty).Do} with X = {prompt.X}";
    }

    /// <summary>
    /// What the player is doing as the payment asks: "You are casting Fireball", "You are activating an ability of Krumar
    /// Initiate", "You are turning Aurelia's Vindicator face up".
    /// </summary>
    public static string Doing(PayCostsPromptMessage prompt, string name)
    {
        ArgumentNullException.ThrowIfNull(prompt);
        return For(prompt, name).Doing;
    }

    /// <summary>
    /// A payment's words: how what it pays for is done (with X), what the button does, what giving it up takes back, and what
    /// the player is doing.
    /// </summary>
    private readonly record struct Words(string Done, string Do, string It, string Doing);

    private static Words For(PayCostsPromptMessage prompt, string name) => prompt.PaysFor switch
    {
        PaysForKinds.Cast => new("cast", "Cast", name, $"You are casting {name}"),
        PaysForKinds.Activation => new("activated", "Activate", "the activation", $"You are activating an ability of {name}"),
        PaysForKinds.TurnFaceUp => new("turned face up", "Turn face up", "turning it face up", $"You are turning {name} face up"),
        PaysForKinds.SpecialAction => new("taken", "Take the action", "the action", $"You are taking a special action with {name}"),
        _ => new("paid", "Pay", "the payment", $"You are paying a cost of {name}"),
    };
}
