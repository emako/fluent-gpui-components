using System;
using System.Linq;
using System.IO;
using System.Threading.Tasks;
using Microsoft.UI.Xaml.Media.Animation;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Windows.UI;
using W = CommunityToolkit.WinUI.Controls;
using D = CommunityToolkit.WinUI.DeveloperTools;
using P = CommunityToolkit.WinUI.Controls.Primitives;
using X = Microsoft.UI.Xaml.Controls.Primitives;

namespace Reference;

public sealed partial class App
{
    // Sample the actual storyboard on the native template. Pausing and
    // seeking removes disk encoding time from the animation time axis.
    async Task SampleThumbMotion(string folder)
    {
        root.Children.Clear();
        root.Height = 360;
        var range = new W.RangeSelector { Width = 384, Minimum = 0, Maximum = 100,
            RangeStart = 25, RangeEnd = 75, HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center };
        root.Children.Add(range);
        root.UpdateLayout();
        await Task.Delay(320);
        var thumb = Descendants(range).OfType<X.Thumb>().Single(t => t.Name == "MinThumb");
        var template = (FrameworkElement)Microsoft.UI.Xaml.Media.VisualTreeHelper.GetChild(thumb, 0);
        var states = VisualStateManager.GetVisualStateGroups(template).First(g => g.Name == "CommonStates");
        using var trace = new StreamWriter(Path.Combine(folder, "clock.tsv"));
        int step = 0;
        await Save(Path.Combine(folder, (step++).ToString("D3")));
        foreach (var state in new[] { "PointerOver", "Pressed", "PointerOver", "Normal" })
        {
            var storyboard = states.States.Single(s => s.Name == state).Storyboard;
            var frame = (SplineDoubleKeyFrame)storyboard.Children.OfType<DoubleAnimationUsingKeyFrames>().First().KeyFrames.Last();
            var spline = frame.KeySpline;
            VisualStateManager.GoToState(range, state == "Pressed" ? "MinPressed" : state, false);
            if (!VisualStateManager.GoToState(thumb, state, true)) throw new Exception(state);
            storyboard.Pause();
            for (int j = 0; j < 17; j++)
            {
                var ms = j*16;
                storyboard.SeekAlignedToLastTick(TimeSpan.FromMilliseconds(ms));
                await Task.Delay(20);
                await Save(Path.Combine(folder, step.ToString("D3")));
                await trace.WriteLineAsync($"{step++}\t{state}\t{ms}\t{frame.KeyTime.TimeSpan.TotalMilliseconds}\t{frame.Value}\t{spline.ControlPoint1}\t{spline.ControlPoint2}");
            }
            storyboard.Resume();
            await Task.Delay(200);
        }
    }

    FrameworkElement ExtraScene(string name, int i, double t)
    {
        var color = Color.FromArgb((byte)Span(t, 95, 255), (byte)Span(t, 34, 234), 96, (byte)Span(t, 205, 55));
        switch (name)
        {
            case "InfoBarPanel":
                var panel = new X.InfoBarPanel { Width = Span(t, 300, 556), Height = 188,
                    HorizontalOrientationPadding = new Thickness(8), VerticalOrientationPadding = new Thickness(16) };
                for (int k = 0; k < 3; k++)
                {
                    var item = Tile(k, width: new[] { 96, 204, 104 }[k], height: 44);
                    X.InfoBarPanel.SetHorizontalOrientationMargin(item, new Thickness(8,0,8,0));
                    X.InfoBarPanel.SetVerticalOrientationMargin(item, new Thickness(0,4,0,4));
                    panel.Children.Add(item);
                }
                return panel;
            case "AppBar":
                return new AppBar { Width = 480, ClosedDisplayMode = i % 2 == 0 ? AppBarClosedDisplayMode.Compact : AppBarClosedDisplayMode.Minimal,
                    Content = Tile(i, "Workspace", 184, 32) };
            case "Thumb":
                var track = new Canvas { Width = 480, Height = 60 };
                var grip = new X.Thumb { Width = 32, Height = 32, Background = Brush(0x2783ad) };
                Canvas.SetLeft(grip, Span(t, 0, 448));
                Canvas.SetTop(grip, 14);
                track.Children.Add(grip);
                return track;
            case "AppBarButtons":
                var commands = new StackPanel { Orientation = Orientation.Horizontal };
                commands.Children.Add(new AppBarButton { Label = "New", Icon = new SymbolIcon(Symbol.Add), IsCompact = i >= 3 });
                commands.Children.Add(new AppBarSeparator { IsCompact = i >= 3 });
                commands.Children.Add(new AppBarToggleButton { Label = "Pin", Icon = new SymbolIcon(Symbol.Pin), IsChecked = i % 3 == 1, IsCompact = i >= 3 });
                commands.Children.Add(new AppBarButton { Label = "Save", Icon = new SymbolIcon(Symbol.Save), IsEnabled = i % 3 != 2, IsCompact = i >= 3 });
                return commands;
            case "Hub":
                var hub = new Hub { Width = 560, Height = 280, Header = "Library", DefaultSectionIndex = i % 3 };
                foreach (var title in new[] {"Albums", "Artists", "Playlists"})
                {
                    var section = new HubSection { Width = 300, Header = title, IsHeaderInteractive = i > 2 };
                    hub.Sections.Add(section);
                }
                return hub;
            case "ContentControl":
            case "ContentPresenter":
            case "UserControl":
                var tile = Tile(i, "Content", 112, 52);
                var horizontal = new[] { HorizontalAlignment.Left, HorizontalAlignment.Center, HorizontalAlignment.Right }[i % 3];
                var vertical = new[] { VerticalAlignment.Top, VerticalAlignment.Center, VerticalAlignment.Bottom }[i / 3];
                if (name == "UserControl") return new UserControl { Content = tile };
                if (name == "ContentPresenter") return new ContentPresenter { Width = 400, Height = 220,
                    HorizontalContentAlignment = horizontal, VerticalContentAlignment = vertical, Content = tile, Padding = new Thickness(12) };
                return new ContentControl { Width = 400, Height = 220, HorizontalContentAlignment = horizontal,
                    VerticalContentAlignment = vertical, Content = tile, Padding = new Thickness(12) };
            case "CarouselPanel":
                var carousel = (ComboBox)Microsoft.UI.Xaml.Markup.XamlReader.Load("""
                    <ComboBox xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
                              xmlns:p="using:Microsoft.UI.Xaml.Controls.Primitives" Width="240" Height="240">
                        <ComboBox.Template><ControlTemplate TargetType="ComboBox">
                            <ScrollViewer VerticalScrollBarVisibility="Hidden"><ItemsPresenter /></ScrollViewer>
                        </ControlTemplate></ComboBox.Template>
                        <ComboBox.ItemsPanel><ItemsPanelTemplate><p:CarouselPanel /></ItemsPanelTemplate></ComboBox.ItemsPanel>
                    </ComboBox>
                    """);
                // Strip the ComboBoxItem selection chrome to isolate the panel geometry.
                var template = (ControlTemplate)Microsoft.UI.Xaml.Markup.XamlReader.Load(
                    "<ControlTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' TargetType='ComboBoxItem'><ContentPresenter Content='{TemplateBinding Content}' /></ControlTemplate>");
                for (int k=0;k<5;k++) carousel.Items.Add(new ComboBoxItem { Content = Tile(i+k, k.ToString(),240,48),
                    Template = template, Height = 48, Width = 240, Padding = new Thickness(0), Margin = new Thickness(0) });
                return carousel;
            case "ItemsControl":
            case "ItemsStackPanel":
            case "ItemsWrapGrid":
            case "WrapGrid":
            case "VirtualizingStackPanel":
                var control = new ItemsControl { Width = 492, Height = 240 };
                bool wrap = name.EndsWith("Grid");
                if (name != "ItemsControl")
                {
                    string axis = i < 4 ? "Horizontal" : "Vertical";
                    string dims = wrap ? $"ItemWidth='82' ItemHeight='48' MaximumRowsOrColumns='{3+i%4}'" : "";
                    control.ItemsPanel = (ItemsPanelTemplate)Microsoft.UI.Xaml.Markup.XamlReader.Load(
                        $"<ItemsPanelTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation'><{name} Orientation='{axis}' {dims}/></ItemsPanelTemplate>");
                }
                for (int k = 0; k < (wrap ? 14 : 5); k++)
                {
                    var item = Tile((i+k)%6, k.ToString(), 78, 44);
                    item.Margin = new Thickness(2);
                    item.HorizontalAlignment = HorizontalAlignment.Left;
                    item.VerticalAlignment = VerticalAlignment.Top;
                    control.Items.Add(item);
                }
                return control;
            case "ItemsRepeaterScrollHost":
                var stack = new StackPanel();
                for (int k=0;k<10;k++) stack.Children.Add(Tile(k, height: 60));
                return new ItemsRepeaterScrollHost { Width = 360, Height = 240,
                    ScrollViewer = new ScrollViewer { VerticalScrollBarVisibility = ScrollBarVisibility.Hidden, Content = stack } };
            case "ImageCropperThumb":
                var crop = new Grid { Width = 420, Height = 216, Background = Brush(0x456989) };
                var x = Span(t, 24, 160);
                var y = Span(t, 24, 84);
                foreach (int tx in new[] {x, 420 - x})
                    foreach (int ty in new[] {y, 216 - y})
                        crop.Children.Add(new W.ImageCropperThumb { X = tx, Y = ty, HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top });
                return crop;
            case "TokenizingTextBoxItem":
                var group = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
                for (int k = 0; k < 3; k++)
                    group.Children.Add(new W.TokenizingTextBoxItem { Content = new[]{"Design","Photos","Music"}[k],
                        IsSelected = k == i%3, IsEnabled = i<3 || k!=1 });
                return group;
            case "RangeSelector":
                var ranges = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 54 };
                ranges.Children.Add(new W.RangeSelector { Width = 384, Minimum = 0, Maximum = 100,
                    RangeStart = Span(t, 5, 48), RangeEnd = Span(t, 98, 52), VerticalAlignment = VerticalAlignment.Center });
                ranges.Children.Add(new W.RangeSelector { Height = 240, Minimum = 0, Maximum = 100,
                    Orientation = Orientation.Vertical, RangeStart = Span(t, 32, 0), RangeEnd = Span(t, 56, 100) });
                return ranges;
            case "EqualPanel":
                var equal = new W.EqualPanel { Width = i < 6 ? 480 : 184, Height = i < 6 ? 48 : 264,
                    Spacing = i % 6 * 4, Orientation = i < 6 ? Orientation.Horizontal : Orientation.Vertical };
                for (int k = 0; k < 4; k++)
                    equal.Children.Add(Tile(k, height: i < 6 ? 48 : double.NaN, width: i < 6 ? double.NaN : 184));
                return equal;
            case "AlignmentGrid":
                return new D.AlignmentGrid { Width = 480, Height = 240, HorizontalStep = 12 + i * 4,
                    VerticalStep = 54 - i * 4, LineBrush = Brush(0x2783ad) };
            case "FocusTracker":
                var focus = new Grid { Name = "Actions" };
                focus.Children.Add(new D.FocusTracker { IsActive = true, Width = 248 });
                var anchor = new Button { Name = new[] {"Create","Edit","Save","Close"}[i], Width = 1, Height = 1, Opacity = 0 };
                AutomationProperties.SetName(anchor, anchor.Name + " file");
                focus.Children.Add(anchor);
                return focus;
            case "ColorPreviewer":
                return new P.ColorPreviewer { Width = 392, Height = 64,
                    HsvColor = new() { H = i * 20, S = 0.8, V = 0.75, A = 1 } };
            case "ColorPickerSlider":
                var sliders = new StackPanel { Width = 384, Spacing = 24 };
                foreach (var channel in new[] { W.ColorChannel.Channel1, W.ColorChannel.Channel2, W.ColorChannel.Channel3, W.ColorChannel.Alpha })
                    sliders.Children.Add(new P.ColorPickerSlider { Width = 384, Height = 32, Color = Color.FromArgb(255, 34, 96, 205),
                        ColorChannel = channel, ColorRepresentation = i < 11 ? W.ColorRepresentation.Hsva : W.ColorRepresentation.Rgba,
                        Minimum = 0, Maximum = 100, Value = Span(t, 0, 100) });
                return sliders;
            case "ColorPickerButton":
                return new W.ColorPickerButton { Width = 144, SelectedColor = color };
            case "ToolkitColorPicker":
                return new W.ColorPicker { IsAlphaEnabled = i >= 3, Color = color, ShowAccentColors = i != 5 };
            case "ParallaxView":
                var host = new Grid { Width = 360, Height = 200 };
                var source = new ScrollViewer { Content = new Border { Height = 1000 }, VerticalScrollBarVisibility = ScrollBarVisibility.Hidden };
                var bands = new StackPanel { Width = 360, Height = 360 };
                for (int k = 0; k < 6; k++) bands.Children.Add(Tile(k, height:60));
                host.Children.Add(new ParallaxView { Source = source, Child = bands, VerticalShift = 160,
                    VerticalSourceOffsetKind = ParallaxSourceOffsetKind.Absolute, VerticalSourceEndOffset = 800 });
                host.Children.Add(source);
                return host;
            case "VariableSizedWrapGrid":
                var grid = new VariableSizedWrapGrid { ItemWidth = 60, ItemHeight = 48, Width = 480, Height = 288,
                    Orientation = i < 6 ? Orientation.Horizontal : Orientation.Vertical, MaximumRowsOrColumns = 6 };
                for (int k = 0; k < 14; k++)
                {
                    var b = Tile(k);
                    b.Margin = new Thickness(2);
                    if (k == i % 6) VariableSizedWrapGrid.SetColumnSpan(b, 3);
                    if (k == 6 - i % 6) VariableSizedWrapGrid.SetRowSpan(b, 2);
                    grid.Children.Add(b);
                }
                return grid;
            default: throw new InvalidOperationException(name);
        }
    }

    void PopulateExtra(FrameworkElement child, string name, int i, double t)
    {
        if (child is ItemsRepeaterScrollHost host) host.ScrollViewer.ChangeView(null, t * 360, null, true);
        if (name == "FocusTracker")
            ((Button)((Grid)child).Children[1]).Focus(FocusState.Programmatic);
        if (name == "ToolkitColorPicker")
            Descendants(child).OfType<W.Segmented>().First().SelectedIndex = i % 3;
        if (name == "ColorPickerSlider")
            foreach (var slider in Descendants(child).OfType<P.ColorPickerSlider>()) slider.UpdateColors();
        if (child is P.ColorPreviewer preview) preview.ShowAccentColors = i < 14;
        if (name == "ParallaxView")
            ((ScrollViewer)((Grid)child).Children[1]).ChangeView(null, t * 800, null, true);
    }
}
