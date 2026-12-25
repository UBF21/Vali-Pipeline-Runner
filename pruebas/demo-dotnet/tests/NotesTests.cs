using Xunit;

namespace Demo.Tests;

public class NotesTests
{
    [Fact]
    public void AcceptsANormalNote() => Assert.True(Notes.IsValid("comprar pan"));

    [Fact]
    public void RejectsAnEmptyNote() => Assert.False(Notes.IsValid("  "));
}
