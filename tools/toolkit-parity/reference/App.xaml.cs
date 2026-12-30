// WinUI reference harness. All controls come from the pinned ProjectReferences.
// Capture only this application's visual tree. Do not enumerate input devices.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices.WindowsRuntime;
using System.Text;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.Foundation;
using Windows.Graphics;
using Windows.Graphics.Imaging;
using Windows.Storage.Streams;

namespace Reference;

public sealed partial class App : Application
{
    static readonly string Output = Environment.GetEnvironmentVariable("TOOLKIT_FRAMES") ?? throw new InvalidOperationException("Missing TOOLKIT_FRAMES");
    static readonly string Tools = Environment.GetEnvironmentVariable("TOOLKIT_TOOLS") ?? throw new InvalidOperationException("Missing TOOLKIT_TOOLS");
    static readonly string Components = Path.GetFullPath(Path.Combine(Tools, "../../vendor/community-toolkit-windows/components"));
    Window window = null!;
    Grid root = null!;
    WriteableBitmap owl = null!;
    bool dark;

    public App()
    {
        InitializeComponent();
        Directory.CreateDirectory(Output);
        UnhandledException += (_, e) => File.AppendAllText(Path.Combine(Output, "error.txt"), e.Exception.ToString());
    }

    protected override async void OnLaunched(LaunchActivatedEventArgs args)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        try
        {
            window = new Window();
            if (Environment.GetEnvironmentVariable("FLUENT_EXTRA_CONTROLS") == "1")
            {
                var types = typeof(Button).Assembly.GetExportedTypes()
                    .Where(t => t.IsClass && !t.IsAbstract && typeof(FrameworkElement).IsAssignableFrom(t)
                        && t.Namespace?.StartsWith("Microsoft.UI.Xaml.Controls", StringComparison.Ordinal) == true)
                    .OrderBy(t => t.FullName)
                    .Select(t => $"{t.FullName}\t{t.BaseType?.Name}\t{t.GetConstructor(Type.EmptyTypes) != null}");
                File.WriteAllLines(Path.Combine(Output, "controls.tsv"), types);
            }
            root = new Grid { Width = 640, Height = 360, VerticalAlignment = VerticalAlignment.Top, HorizontalAlignment = HorizontalAlignment.Left };
            window.Content = root;
            var display = Microsoft.UI.Windowing.DisplayArea.Primary.OuterBounds;
            window.AppWindow.IsShownInSwitchers = false;
            window.AppWindow.MoveAndResize(new RectInt32(display.X, display.Y-1080, 1520, 1020));
            window.AppWindow.Show(false);
            await Task.Delay(240);
            var bytes = File.ReadAllBytes(Path.Combine(Components, "ImageCropper/samples/Assets/Owl.jpg"));
            using var stream = new InMemoryRandomAccessStream();
            await stream.WriteAsync(bytes.AsBuffer());
            stream.Seek(0);
            owl = new WriteableBitmap(1, 1);
            await owl.SetSourceAsync(stream);
            await Run();
            File.WriteAllText(Path.Combine(Output, "complete.txt"), $"Scale = {root.XamlRoot.RasterizationScale}");
        }
        catch (Exception e)
        {
            File.WriteAllText(Path.Combine(Output, "error.txt"), e.ToString());
        }
        finally { window?.Close(); Exit(); }
    }

    static IEnumerable<FrameworkElement> Descendants(DependencyObject parent)
    {
        for (int i = 0; i < VisualTreeHelper.GetChildrenCount(parent); i++)
        {
            var child = VisualTreeHelper.GetChild(parent, i);
            if (child is FrameworkElement element) yield return element;
            foreach (var descendant in Descendants(child)) yield return descendant;
        }
    }

    // Logical positions help distinguish a wrong control measurement from AA differences.
    void Trace(string path)
    {
        var trace = new StringBuilder();
        foreach (var e in Descendants(root))
        {
            if (e.ActualWidth == 0 || e.ActualHeight == 0) continue;
            var p = e.TransformToVisual(root).TransformPoint(new Point(0, 0));
            string detail = e switch {
                TextBlock t => $"{t.Text} {t.FontSize} {t.FontWeight.Weight} {(t.Foreground as SolidColorBrush)?.Color}",
                Border b => $"{(b.Background as SolidColorBrush)?.Color} r={b.CornerRadius.TopLeft}",
                Panel panel => $"{(panel.Background as SolidColorBrush)?.Color}",
                _ => ""
            };
            trace.AppendLine($"{e.GetType().Name} {e.Name} {p.X:F2},{p.Y:F2} {e.ActualWidth:F2}x{e.ActualHeight:F2} {detail}");
        }
        File.WriteAllText(path, trace.ToString());
    }

    async Task Save(string name)
    {
        root.UpdateLayout();
        var b = new RenderTargetBitmap();
        // Render at the monitor's physical resolution, with no bitmap upscaling.
        await b.RenderAsync(root);
        var bytes = await b.GetPixelsAsync();
        using var stream = new InMemoryRandomAccessStream();
        var encoder = await BitmapEncoder.CreateAsync(BitmapEncoder.PngEncoderId, stream);
        encoder.SetPixelData(BitmapPixelFormat.Bgra8, BitmapAlphaMode.Premultiplied,
            (uint)b.PixelWidth, (uint)b.PixelHeight, 96, 96, bytes.ToArray());
        await encoder.FlushAsync();
        stream.Seek(0);
        await using var file = File.Create(name + ".png");
        await stream.AsStreamForRead().CopyToAsync(file);
        Trace(name + ".txt");
    }

    async Task Run()
    {
        var selected = Environment.GetEnvironmentVariable("TOOLKIT_CASES")?.Split(',');
        var phases = Environment.GetEnvironmentVariable("TOOLKIT_PHASES")?.Split(',').Select(int.Parse);
        string[] themes = Environment.GetEnvironmentVariable("TOOLKIT_THEMES")?.Split(',') ?? ["light", "dark"];
        foreach (var theme in themes)
        {
            dark = theme == "dark";
            root.RequestedTheme = dark ? ElementTheme.Dark : ElementTheme.Light;
            root.Background = Brush(dark ? 0x202020 : 0xf3f3f3);
            var cases = Environment.GetEnvironmentVariable("FLUENT_EXTRA_CONTROLS") == "1"
                ? "extra.tsv" : "cases.tsv";
            foreach (var line in File.ReadAllLines(Path.Combine(Tools, cases)))
            {
                var cols = line.Split('\t');
                var name = cols[0];
                int count = int.Parse(cols[2]);
                if (selected != null && !selected.Contains(name)) continue;
                string folder = Path.Combine(Output, theme, name);
                Directory.CreateDirectory(folder);
                if (name == "RangeMotion")
                {
                    await SampleThumbMotion(folder);
                    continue;
                }
                foreach (int i in phases ?? Enumerable.Range(0, count))
                {
                    if (i >= count) continue;
                    File.WriteAllText(Path.Combine(Output,"last.txt"), $"{theme}/{name}/{i}");
                    root.Children.Clear();
                    if (cases == "extra.tsv" && root.Height == 520 && name != "ToolkitColorPicker")
                        await Task.Delay(480); // Let outgoing Segmented visuals detach before resizing.
                    root.Height = name == "ToolkitColorPicker" ? 520 : 360;
                    var child = Scene(name, i, i / (count - 1.0));
                    if (child is not CommunityToolkit.WinUI.Controls.ImageCropper)
                    {
                        child.HorizontalAlignment = HorizontalAlignment.Center;
                        child.VerticalAlignment = VerticalAlignment.Center;
                    }
                    root.Children.Add(child);
                    var parking = new Button { Width=1, Height=1, Opacity=0, HorizontalAlignment=HorizontalAlignment.Left };
                    root.Children.Add(parking);
                    root.UpdateLayout();
                    await Task.Delay(36);
                    await Populate(child, name, i, i / (count - 1.0));
                    if (name != "FocusTracker") parking.Focus(FocusState.Programmatic);
                    root.UpdateLayout();
                    await Task.Delay(name switch {
                        "TabbedCommandBar" or "ImageCropper" or "TokenizingTextBox" or "HeaderedTreeView" => 480,
                        "RichSuggestBox" or "CameraPreview" => 100,
                        "ToolkitColorPicker" => 380,
                        "Hub" or "AppBar" => 500,
                        "ColorPickerSlider" => 260,
                        "ParallaxView" or "ColorPreviewer" => 120,
                        _ => 36
                    });
                    await Save(Path.Combine(folder, i.ToString("D3")));
                }
            }
        }
    }
}
