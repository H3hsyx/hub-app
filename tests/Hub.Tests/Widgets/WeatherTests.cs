using Hub.Widgets;

namespace Hub.Tests.Widgets;

public class WeatherTests
{
    [Fact]
    public void ParsePlace_PremierResultat()
    {
        var p = WeatherApi.ParsePlace("""{"results":[{"name":"Brest","latitude":48.39,"longitude":-4.49},{"name":"Autre","latitude":1,"longitude":2}]}""");
        Assert.Equal(new Place("Brest", 48.39, -4.49), p);
    }

    [Theory]
    [InlineData("{}")]
    [InlineData("""{"results":[]}""")]
    [InlineData("pas du json")]
    [InlineData("""{"results":[{"name":"X"}]}""")]
    public void ParsePlace_Aucun(string json) => Assert.Null(WeatherApi.ParsePlace(json));

    [Fact]
    public void ParseNow_Valeurs() =>
        Assert.Equal(new WeatherNow(7.3, 3), WeatherApi.ParseNow("""{"current":{"temperature_2m":7.3,"weather_code":3}}"""));

    [Theory]
    [InlineData("""{"current":{}}""")]
    [InlineData("""{"current":{"temperature_2m":"chaud","weather_code":3}}""")]
    [InlineData("[]")]
    [InlineData("")]
    public void ParseNow_ChampManquant(string json) => Assert.Null(WeatherApi.ParseNow(json));

    [Fact]
    public void Describe_CodesConnusEtInconnu()
    {
        Assert.Equal(("Ensoleillé", "☀"), WeatherApi.Describe(0));
        Assert.Equal(("Couvert", "☁"), WeatherApi.Describe(3));
        Assert.Equal(("Pluie", "🌧"), WeatherApi.Describe(61));
        Assert.Equal(("Neige", "❄"), WeatherApi.Describe(71));
        Assert.Equal(("Orage", "⛈"), WeatherApi.Describe(95));
        Assert.Equal(("—", "·"), WeatherApi.Describe(1234));
    }
}

public class WeatherFormatTests
{
    [Theory]
    [InlineData(-0.3, "0°")]
    [InlineData(-0.6, "-1°")]
    [InlineData(6.8, "7°")]
    [InlineData(0, "0°")]
    public void FormatTemp(double c, string expected) => Assert.Equal(expected, WeatherApi.FormatTemp(c));
}

public class ForecastTests
{
    private const string Json = """
    {"current":{"temperature_2m":13.4,"weather_code":61},
     "hourly":{"time":["2026-12-03T16:00","2026-12-03T17:00","2026-12-03T18:00","2026-12-03T19:00"],
               "temperature_2m":[14.0,13.5,12.1,11.0],"weather_code":[3,61,61,2],"precipitation_probability":[20,70,null,5]},
     "daily":{"time":["2026-12-03"],"temperature_2m_max":[15.2],"temperature_2m_min":[8.9],"precipitation_probability_max":[80]}}
    """;

    [Fact]
    public void Previsions_APartirDeLHeureEnCours()
    {
        var f = WeatherApi.ParseForecast(Json, new DateTime(2026, 12, 3, 17, 25, 0), hours: 6)!;
        Assert.Equal(13.4, f.Now.TemperatureC);
        Assert.Equal((8.9, 15.2, 80), (f.MinC!.Value, f.MaxC!.Value, f.RainChance!.Value));
        Assert.Equal(new[] { 17, 18, 19 }, f.Hours.Select(h => h.Time.Hour)); // 16 h est passee
        Assert.Equal(70, f.Hours[0].RainChance);
        Assert.Null(f.Hours[1].RainChance);                                    // valeur absente : pas inventee
    }

    [Fact]
    public void ReponseInvalide_Null() => Assert.Null(WeatherApi.ParseForecast("{}", DateTime.Now));
}

public class AmbienceTests
{
    [Theory]
    [InlineData(0, false, "sun")]
    [InlineData(0, true, "")]       // la nuit : pas de soleil
    [InlineData(3, false, "clouds")]
    [InlineData(61, false, "rain")]
    [InlineData(95, false, "rain")] // orage : pluie, jamais de flash
    [InlineData(73, false, "snow")]
    [InlineData(45, false, "fog")]
    public void FamilleDAnimation(int code, bool night, string expected) => Assert.Equal(expected, WeatherAmbience.KindOf(code, night));
}
