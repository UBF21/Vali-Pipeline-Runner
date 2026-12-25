namespace Demo;

public static class Notes
{
    public static bool IsValid(string text) => !string.IsNullOrWhiteSpace(text) && text.Length <= 200;
}
