using System;
using System.IO;

namespace ReaderApp.Services;

public static class AppPaths
{
    public static string DataRoot => Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "ReaderApp");
}
