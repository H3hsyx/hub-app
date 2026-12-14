using Hub.Widgets;

namespace Hub.Tests.Widgets;

public class MusicTests
{
    [Theory]
    [InlineData(72, "1:12")]
    [InlineData(725, "12:05")]
    [InlineData(3723, "1:02:03")]
    [InlineData(0, "0:00")]
    [InlineData(-5, "0:00")]
    public void Time(int seconds, string expected) => Assert.Equal(expected, MusicFormat.Time(TimeSpan.FromSeconds(seconds)));

    [Fact]
    public void Progress_Borne()
    {
        Assert.Equal(0, MusicFormat.Progress(TimeSpan.FromSeconds(5), TimeSpan.Zero));
        Assert.Equal(0.5, MusicFormat.Progress(TimeSpan.FromSeconds(30), TimeSpan.FromSeconds(60)));
        Assert.Equal(1, MusicFormat.Progress(TimeSpan.FromSeconds(90), TimeSpan.FromSeconds(60)));
    }
}
