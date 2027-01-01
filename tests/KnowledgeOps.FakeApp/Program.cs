using System.Text.Json;

// Arguments: what to do, then anything else. "echo" returns its arguments as one result.
switch (args[0])
{
    case "echo":
        Console.WriteLine(JsonSerializer.Serialize(new { hits = new[] { new { record = new { title = "guide.md [lines 1-2]", body = string.Join('|', args[1..]) }, score = 0.5 } } }));
        return 0;
    case "fail":
        Console.Error.WriteLine("the index is missing");
        return 7;
    case "flood":
        for (var i = 0; i < 100_000; i++)
            Console.WriteLine("0123456789");
        return 0;
    case "hang":
        Thread.Sleep(TimeSpan.FromMinutes(5));
        return 0;
    default:
        Console.WriteLine("not JSON");
        return 0;
}
