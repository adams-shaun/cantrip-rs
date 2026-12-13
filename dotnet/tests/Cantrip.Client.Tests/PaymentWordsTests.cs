using Cantrip.Protocol;
using Xunit;

namespace Cantrip.Client.Tests;

/// <summary>
/// A payment's words say what it pays for: a spell being cast (CR 601.2), an activated ability being activated (CR 602.2:
/// Krumar Initiate's "{X}{B}, {T}, Pay X life"), a face-down permanent being turned face up (CR 116.2b: Aurelia's
/// Vindicator's "Disguise {X}{3}{W}") or another special action (CR 116.2) - never "cast" for what is not cast.
/// </summary>
public sealed class PaymentWordsTests
{
    private static PayCostsPromptMessage Short(string paysFor, int x = 2) =>
        new() { Total = "{X}{2}{B}", HasX = true, X = x, Life = 2, ManaAbilities = true, PaysFor = paysFor };

    [Fact]
    public void A_spell_short_of_life_is_cast_with_its_x_and_taken_back_by_name()
    {
        (string title, string detail, string undone) = PaymentWords.LifeShort(Short(PaysForKinds.Cast), "Disintegrate", 1, 2);

        Assert.Equal("Pay for Disintegrate", title);
        Assert.Equal(
            "your pool covers {X}{2}{B}  ·  cast with X = 2  ·  the 2 life is more than your 1  ·  activate a mana ability that gains life first  ·  Done takes Disintegrate back",
            detail);
        Assert.Equal("Disintegrate is taken back", undone);
    }

    [Fact]
    public void An_ability_short_of_life_is_activated_with_its_x_and_the_activation_is_taken_back()
    {
        (string title, string detail, string undone) = PaymentWords.LifeShort(Short(PaysForKinds.Activation), "Krumar Initiate", 1, 2);

        Assert.Equal("Pay for Krumar Initiate", title);
        Assert.Equal(
            "your pool covers {X}{2}{B}  ·  activated with X = 2  ·  the 2 life is more than your 1  ·  activate a mana ability that gains life first  ·  Done takes the activation back",
            detail);
        Assert.Equal("the activation is taken back", undone);
        Assert.DoesNotContain("cast", detail, StringComparison.Ordinal);
    }

    [Fact]
    public void Turning_face_up_short_of_life_is_turned_face_up_with_its_x_and_taken_back_as_that()
    {
        (_, string detail, string undone) = PaymentWords.LifeShort(Short(PaysForKinds.TurnFaceUp, x: 1), "the face-down permanent", 1, 1);

        Assert.Equal(
            "your pool covers {X}{2}{B}  ·  turned face up with X = 1  ·  the 2 life is more than your 1  ·  activate a mana ability that gains life first  ·  Done takes turning it face up back",
            detail);
        Assert.Equal("turning it face up is taken back", undone);
    }

    [Fact]
    public void Another_special_action_short_of_life_takes_the_action_back()
    {
        (_, string detail, string undone) = PaymentWords.LifeShort(Short(PaysForKinds.SpecialAction, x: 1), "Source", 1, 1);

        Assert.Contains("  ·  taken with X = 1  ·  ", detail, StringComparison.Ordinal);
        Assert.EndsWith("Done takes the action back", detail, StringComparison.Ordinal);
        Assert.Equal("the action is taken back", undone);
    }

    [Fact]
    public void An_x_the_page_did_not_announce_is_the_one_announced()
    {
        Assert.Contains("activated with the X announced", PaymentWords.LifeShort(Short(PaysForKinds.Activation), "Krumar Initiate", 1, null).Detail, StringComparison.Ordinal);
        Assert.Contains("cast with the X announced", PaymentWords.LifeShort(Short(PaysForKinds.Cast), "Fireball", 1, null).Detail, StringComparison.Ordinal);
        Assert.Contains("turned face up with the X announced", PaymentWords.LifeShort(Short(PaysForKinds.TurnFaceUp), "the face-down permanent", 1, null).Detail, StringComparison.Ordinal);
    }

    [Fact]
    public void A_cost_without_x_says_no_x_and_life_not_payable_for_another_reason_says_so()
    {
        var prompt = new PayCostsPromptMessage { Total = "{1}{R}", Life = 3, ManaAbilities = true, PaysFor = PaysForKinds.Activation };

        (_, string detail, _) = PaymentWords.LifeShort(prompt, "Source", 5, null);

        Assert.Equal("your pool covers {1}{R}  ·  you can't pay the 3 life now  ·  activate a mana ability that gains life first  ·  Done takes the activation back", detail);
    }

    [Fact]
    public void A_face_down_object_is_named_as_what_it_is_to_everyone_never_what_it_really_is()
    {
        // Cast face down for {3}, a morph or disguise card is a face-down spell (CR 708.4); on the battlefield, being turned
        // face up, a face-down permanent (CR 116.2b). The view the page reads gives neither a name.
        static ObjectView FaceDown(ZoneKindView zone) =>
            new() { Name = string.Empty, FaceDown = true, FaceDownName = "Aurelia's Vindicator", Zone = zone };

        Assert.Equal("the face-down spell", PaymentWords.Subject(FaceDown(ZoneKindView.Stack)));
        Assert.Equal("the face-down permanent", PaymentWords.Subject(FaceDown(ZoneKindView.Battlefield)));
        Assert.Equal("Fireball", PaymentWords.Subject(new ObjectView { Name = "Fireball", Zone = ZoneKindView.Stack }));
        Assert.Equal("the spell", PaymentWords.Subject(null));
    }

    [Fact]
    public void An_action_taken_back_says_what_and_why_and_how_to_have_the_window_for_mana_abilities()
    {
        // War Room's draw at 4 life, with auto-mana: the {3} paid from the pool at once and the 5 life not payable (CR 119.4),
        // so the activation is taken back (CR 734.1). The option's LifeCost is the 5 its cost change adds (#3859), the reason.
        var warRoom = new ActionOptionMessage { Kind = ActionKindView.ActivateAbility, Description = "Draw a card. (costs {3} and 5 life)", LifeCost = 5 };
        Assert.Equal(
            "The activation of War Room was taken back: its 5 life is more than your 4  ·  hold Shift as you click it, or turn auto-mana off, to activate a mana ability first",
            PaymentWords.TakenBack(warRoom, "War Room", 4, "hold Shift as you click it, or turn auto-mana off,"));
        // At 5 life the 5 could be paid, so something else was: the reason is not known.
        Assert.Equal(
            "The activation of War Room was taken back: its costs couldn't all be paid",
            PaymentWords.TakenBack(warRoom, "War Room", 5, null));

        // Life the option says it costs, more than the player has, is the reason.
        var griselbrand = new ActionOptionMessage { Kind = ActionKindView.ActivateAbility, LifeCost = 7 };
        Assert.Equal("The activation of Griselbrand was taken back: its 7 life is more than your 5", PaymentWords.TakenBack(griselbrand, "Griselbrand", 5, null));
        Assert.Equal("The activation of Griselbrand was taken back: its costs couldn't all be paid", PaymentWords.TakenBack(griselbrand, "Griselbrand", null, null));

        // A cast names the spell, the face it casts where the row names one.
        var adventure = new ActionOptionMessage { Kind = ActionKindView.CastSpell, SpellName = "Stomp" };
        Assert.Equal("Stomp was taken back: its costs couldn't all be paid", PaymentWords.TakenBack(adventure, "Bonecrusher Giant", 20, string.Empty));
        Assert.Equal(
            "Phlage, Titan of Fire's Fury was taken back: its costs couldn't all be paid  ·  click it without holding Shift to activate a mana ability first",
            PaymentWords.TakenBack(new ActionOptionMessage { Kind = ActionKindView.CastSpell }, "Phlage, Titan of Fire's Fury", 20, "click it without holding Shift"));
    }

    [Fact]
    public void The_x_button_and_the_question_say_what_is_done()
    {
        Assert.Equal("Cast with X = 2", PaymentWords.ConfirmX(Short(PaysForKinds.Cast)));
        Assert.Equal("Activate with X = 2", PaymentWords.ConfirmX(Short(PaysForKinds.Activation)));
        Assert.Equal("Turn face up with X = 1", PaymentWords.ConfirmX(Short(PaysForKinds.TurnFaceUp, x: 1)));
        Assert.Equal("Take the action with X = 1", PaymentWords.ConfirmX(Short(PaysForKinds.SpecialAction, x: 1)));
        Assert.Equal("You are casting Fireball", PaymentWords.Doing(Short(PaysForKinds.Cast), "Fireball"));
        Assert.Equal("You are activating an ability of Krumar Initiate", PaymentWords.Doing(Short(PaysForKinds.Activation), "Krumar Initiate"));
        Assert.Equal("You are turning Aurelia's Vindicator face up", PaymentWords.Doing(Short(PaysForKinds.TurnFaceUp), "Aurelia's Vindicator"));
        Assert.Equal("You are taking a special action with Source", PaymentWords.Doing(Short(PaysForKinds.SpecialAction), "Source"));
    }
}
