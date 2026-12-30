using System;
using System.Collections.Generic;
using System.Linq;
using System.IO;
using System.Text.Json;
using System.Runtime.InteropServices.WindowsRuntime;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.Foundation;
using Windows.UI;
using W = CommunityToolkit.WinUI.Controls;

namespace Reference;

public sealed partial class App
{
    static SolidColorBrush Brush(int rgb) => new(Color.FromArgb(255, (byte)(rgb >> 16), (byte)(rgb >> 8), (byte)rgb));
    static readonly int[] Palette = [0xc7e5ff, 0xc3efda, 0xffd6c2, 0xded2fc, 0xffedb9, 0xc2edf2];
    static readonly JsonElement Data = JsonSerializer.Deserialize<JsonElement>(File.ReadAllText(Path.Combine(Tools, "inputs.json")));
    static T Track<T>(string key) => Data.GetProperty(key).Deserialize<T>()!;
    static readonly int[] Heights = Track<int[]>("heights");
    static readonly int[] Widths = Track<int[]>("widths");

    static TextBlock Text(string text) => new() { Text = text };
    static Border Tile(int index, string? title = null, double width = double.NaN, double height = double.NaN)
    {
        var label = Text(title ?? (index + 1).ToString());
        label.HorizontalAlignment = HorizontalAlignment.Center;
        label.VerticalAlignment = VerticalAlignment.Center;
        label.Foreground = Brush(0x192b3a);
        return new Border { Width = width, Height = height, Child = label,
            Background = Brush(Palette[index % Palette.Length]), CornerRadius = new CornerRadius(4) };
    }
    static int Span(double t, int min, int max) => min + (int)Math.Floor(t * (max - min) + 0.5);

    FrameworkElement Scene(string name, int i, double t)
    {
        switch (name)
        {
            case "UniformGrid":
                var uniform = new W.UniformGrid { Width = 536, Height = 240, Columns = Track<int[]>("columns")[i],
                    ColumnSpacing = 6, RowSpacing = 6, FirstColumn = i % 3, Orientation = i >= 5 ? Orientation.Vertical : Orientation.Horizontal };
                for (var k = 0; k < 11; k++)
                {
                    var tile = Tile(k);
                    if (k == 0) { Grid.SetRow(tile, 1); Grid.SetColumn(tile, 1); Grid.SetColumnSpan(tile, 2); }
                    uniform.Children.Add(tile);
                }
                return uniform;
            case "DockPanel":
                var dock = new W.DockPanel { Width = 544, Height = 240, HorizontalSpacing = 6, VerticalSpacing = 6, LastChildFill = true };
                var left = Span(t, 80, 200);
                var top = Span(t, 42, 76);
                void Add(W.Dock edge, Border b) { W.DockPanel.SetDock(b,edge); dock.Children.Add(b); }
                Add(W.Dock.Top, Tile(0,"Top",height:top));
                Add(W.Dock.Left, Tile(1,"Left",width:left));
                Add(W.Dock.Bottom, Tile(2,"Bottom",height:44));
                Add(W.Dock.Right, Tile(3,"Right",width:78));
                dock.Children.Add(Tile(4,"Content"));
                return dock;
            case "GridSplitter":
            case "ContentSizer":
                return Resize(name,i,t);
            case "PropertySizer":
                var value=Span(t,20,100);
                var stack=new StackPanel{ Orientation=Orientation.Horizontal, Height=144, Spacing=10 };
                var preview=Tile(0,"Opacity",260,144);
                var property=new W.PropertySizer { Width=12, Orientation=Orientation.Vertical, Minimum=0,Maximum=100, Binding=value };
                preview.Opacity=property.Binding/100;
                stack.Children.Add(preview);
                stack.Children.Add(property);
                stack.Children.Add(new TextBlock{ Text=$"{value}%", Width=54, VerticalAlignment=VerticalAlignment.Center });
                return stack;
            case "RadialGauge":
                return new W.RadialGauge { Width = 280, Height = 280, Minimum = 0, Maximum = 240, Unit = "km/h",
                    Value = Span(t,0,240), TickSpacing = 15, NeedleLength = 60, NeedleWidth = 4 };
            case "TokenizingTextBox":
                return new W.TokenizingTextBox { Width = 520, MaximumTokens = 5, TokenDelimiter = ",",
                    Header = "Start typing and select up to 5 actions", PlaceholderText = "Add actions",
                    QueryIcon = new FontIconSource { Glyph = "\uE721", FontSize = 12 }, IsEnabled = i != 8 };
            case "RichSuggestBox":
                return new W.RichSuggestBox { Width = 504, Header = "Review comment", Description = "Use @ for people and # for topics",
                    PlaceholderText = "Write a comment", Prefixes = "@#", IsEnabled = i != 8 };
            case "TabbedCommandBar":
                return Ribbon(i);
            case "ImageCropper":
                var crop = new W.ImageCropper { Width = 336, Height = 336, Padding = new Thickness(44),
                    CropShape = i >= 8 ? W.CropShape.Circular : W.CropShape.Rectangular,
                    ThumbPlacement = i == 7 ? W.ThumbPlacement.Corners : W.ThumbPlacement.All, Source = owl };
                if (i==6) crop.AspectRatio=16.0/9.0;
                if (i==7) crop.AspectRatio=9.0/16.0;
                return crop;
            case "CameraPreview":
                return new W.CameraPreview { Width = 480, Height = 270 };
            case "ConstrainedBox":
                var holder = new Grid { Width = 520, Height = 272, Background = Brush(dark ? 0x303030 : 0xe5e5e5) };
                holder.Children.Add(new W.ConstrainedBox { ScaleX = 0.4 + t*0.6, ScaleY = 1, MultipleX = 8, MultipleY = 4,
                    AspectRatio = new W.AspectRatio(16,9), Content = Tile(0,"16 × 9"),
                    HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center,
                    HorizontalContentAlignment = HorizontalAlignment.Stretch, VerticalContentAlignment = VerticalAlignment.Stretch });
                return holder;
            case "StaggeredPanel":
                var panel = new W.StaggeredPanel { DesiredColumnWidth = 112, ColumnSpacing = 8, RowSpacing = 8 };
                foreach (var k in Enumerable.Range(0,Heights.Length)) panel.Children.Add(Tile(k,height:Heights[k]));
                return Top(panel, Span(1-t,364,560), 272);
            case "StaggeredLayout":
            case "WrapLayout":
                bool wrap = name == "WrapLayout";
                var elements = Enumerable.Range(0, wrap ? Widths.Length : Heights.Length)
                    .Select(k => wrap ? Tile(k,width:Widths[k],height:42) : Tile(k,height:Heights[k])).ToList();
                var repeater = new ItemsRepeater {
                    ItemsSource = elements,
                    Layout = wrap ? new W.WrapLayout { HorizontalSpacing = 8, VerticalSpacing = 8 } :
                        new W.StaggeredLayout { DesiredColumnWidth = 112, ColumnSpacing = 8, RowSpacing = 8,
                            ItemsStretch = i < 12 ? W.StaggeredLayoutItemsStretch.None : W.StaggeredLayoutItemsStretch.Fill } };
                return Top(repeater, Span(1-t,364,560), 272);
            case "HeaderedContentControl":
                return new W.HeaderedContentControl { Header = "Preview", Content = Tile(0,"Content", 320, 64+(i%4)*26),
                    Orientation = i<4 ? Orientation.Vertical : Orientation.Horizontal };
            case "HeaderedItemsControl":
                return new W.HeaderedItemsControl { Width = 320, Header = "Recent files", Footer = "All changes saved",
                    ItemsSource = Enumerable.Range(1,2+i).Select(k=>$"Document {k}.md").ToArray() };
            case "HeaderedTreeView":
                var tree = new W.HeaderedTreeView { Width = 360, Height = 272, Header = "Folders", Footer = "Project files", SelectionMode = TreeViewSelectionMode.Single };
                var folder = new TreeViewNode { Content = "Documents" };
                foreach (var item in new[]{"Overview.md","Presentation.pdf","Notes.txt"}) folder.Children.Add(new TreeViewNode { Content=item });
                tree.RootNodes.Add(folder);
                tree.RootNodes.Add(new TreeViewNode { Content="Pictures" });
                tree.RootNodes.Add(new TreeViewNode { Content="Music" });
                folder.IsExpanded = i > 0 && i < 5;
                return tree;
            case "MetadataControl":
                var labels = new[]{"Project","Design","Shared","Review","December"};
                return new W.MetadataControl { Separator = i >= 4 ? " / " : " • ",
                    Items = labels.Take(2+(i<4 ? i : 6-i)).Select(label=>label=="Shared" ?
                        new W.MetadataItem { Label=label, Command=new Microsoft.UI.Xaml.Input.XamlUICommand() } :
                        new W.MetadataItem { Label=label }).ToList() };
            case "LayoutTransformControl":
                var group = new TransformGroup();
                group.Children.Add(new RotateTransform { Angle=Span(t,-55,55) });
                group.Children.Add(new ScaleTransform { ScaleX=1.15,ScaleY=1.15 });
                group.Children.Add(new SkewTransform { AngleX=-10 });
                return new W.LayoutTransformControl { Child = new Border { Width=180, Height=42, Padding=new Thickness(12,0,12,0),
                    Background=Brush(Palette[0]),CornerRadius=new CornerRadius(4), Child=new TextBlock{Text="Layout Fixed Size.",Foreground=Brush(0x192b3a),VerticalAlignment=VerticalAlignment.Center} }, Transform = group };
            case "SwitchPresenter":
                var presenter = new W.SwitchPresenter();
                presenter.SwitchCases.Add(new W.Case { Value = "file", Content = Tile(0,"Files", 292,96) });
                presenter.SwitchCases.Add(new W.Case { Value = "edit", Content = Tile(1,"Review", 372,136) });
                presenter.SwitchCases.Add(new W.Case { IsDefault = true, Content = Tile(2,"No recent activity", 260,70) });
                presenter.Value = Track<string[]>("states")[i];
                return presenter;
            default: return ExtraScene(name, i, t);
        }
    }

    static Grid Top(FrameworkElement child,int width,int height)
    {
        var grid = new Grid {Width=width,Height=height};
        child.VerticalAlignment=VerticalAlignment.Top;
        grid.Children.Add(child);
        return grid;
    }

    static Grid Resize(string name, int i, double t)
    {
        var grid = new Grid { Width = 520, Height = 200 };
        bool rows = name == "ContentSizer";
        int n = rows ? Span(t,52,140) : Span(t,124,352);
        var first = Tile(0, rows?"Preview":"Folders");
        var second = Tile(1,rows?"Notes":"Files");
        var axis = rows ? Orientation.Horizontal : Orientation.Vertical;
        W.SizerBase grip = name switch {
            "GridSplitter" => new W.GridSplitter(),
            _ => new W.ContentSizer { TargetControl = first }
        };
        grip.Orientation = axis;
        if (rows)
        {
            grid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(n) });
            grid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(12) });
            grid.RowDefinitions.Add(new RowDefinition());
            Grid.SetRow(grip,1); Grid.SetRow(second,2);
        }
        else
        {
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(n) });
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(12) });
            grid.ColumnDefinitions.Add(new ColumnDefinition());
            Grid.SetColumn(grip,1); Grid.SetColumn(second,2);
        }
        grid.Children.Add(first); grid.Children.Add(grip); grid.Children.Add(second);
        return grid;
    }

    static W.TabbedCommandBar Ribbon(int i)
    {
        var bar=new W.TabbedCommandBar {Width=600};
        void Tab(string label, params (string,Symbol)[] commands)
        {
            var tab=new W.TabbedCommandBarItem {Header=label, IsContextual=label=="Picture Format"};
            foreach (var (text,icon) in commands)
                tab.PrimaryCommands.Add(new AppBarButton { Label=text, Icon=new SymbolIcon(icon) });
            bar.MenuItems.Add(tab);
        }
        Tab("Home", ("Undo",Symbol.Undo),("Redo",Symbol.Redo),("Paste",Symbol.Paste),("Copy",Symbol.Copy));
        Tab("Insert", ("Pictures",Symbol.Pictures),("Link",Symbol.Link),("Add",Symbol.Add));
        Tab("View", ("Zoom in",Symbol.ZoomIn),("Zoom out",Symbol.ZoomOut));
        if(i>=3) Tab("Picture Format",("Crop",Symbol.Crop),("Rotate",Symbol.Rotate));
        return bar;
    }

    async Task Populate(FrameworkElement child,string name,int i,double t)
    {
        PopulateExtra(child, name, i, t);
        if(child is W.TokenizingTextBox tokens)
        {
            var labels=Track<string[]>("tokenNames");
            foreach(var label in labels.Take(Track<int[]>("tokenCounts")[i])) tokens.AddTokenItem(label,true);
            if(i==3) tokens.Text="Att";
        }
        if(child is W.RichSuggestBox rich)
        {
            var texts=Track<string[]>("comments");
            var text=texts[i].Replace("@Alex Chen","\u200b@Alex Chen\u200b").Replace("#Design","\u200b#Design\u200b");
            rich.TextDocument!.SetText(Microsoft.UI.Text.TextSetOptions.None,text);
            // Exercise the actual editable ranges and token collection, not a text overlay.
            foreach (var label in new[] { "#Design", "@Alex Chen" })
            {
                int start=text.IndexOf(label,StringComparison.Ordinal);
                if(start < 0) continue;
                var id=Guid.NewGuid();
                rich.AddTokens(new[] {new W.RichSuggestToken(id,label)});
                var range=rich.TextDocument.GetRange(start-1,start+label.Length+1);
                range.CharacterFormat.ForegroundColor=rich.TokenForeground.Color;
                range.CharacterFormat.BackgroundColor=rich.TokenBackground.Color;
                range.Link=$"\"{id}\"";
            }
        }
        if(child is W.TabbedCommandBar tabs)
            tabs.SelectedItem=tabs.MenuItems[Track<int[]>("tabs")[i]];
        if(child is W.HeaderedTreeView tree && i>=2 && i<=4)
            tree.SelectedNode=tree.RootNodes[0].Children[i-2];
        if(name.EndsWith("Sizer") || name=="GridSplitter")
        {
            var grip = Descendants(root).OfType<W.SizerBase>().First();
            VisualStateManager.GoToState(grip,i is 0 or 23 ? "Normal" : i is 1 or 22 ? "PointerOver" : "Pressed",false);
            await Task.Delay(100);
        }
        if(child is W.ImageCropper crop)
        {
            var r=Track<int[][]>("crop")[i];
            if(!crop.TrySetCroppedRegion(new Rect(r[0],r[1],r[2],r[3]))) throw new Exception("Crop rejected");
        }
        if(child is W.CameraPreview)
        {
            // Use the actual MediaPlayerElement poster surface, never a hardware camera.
            var frame=new WriteableBitmap(480,270);
            var bytes=new byte[480*270*4];
            for(int y=0;y<270;y++) for(int x=0;x<480;x++)
            {
                int p=4*(480*y+x);
                int color=Palette[(x/80)%6];
                if(y>=216) color=0x1e2d42;
                if(Math.Abs(x-Span(t,10,470))<=3) color=y>=216?0xffffff:0x18334b;
                bytes[p]=(byte)color; bytes[p+1]=(byte)(color>>8);bytes[p+2]=(byte)(color>>16);bytes[p+3]=255;
            }
            using(var buffer=frame.PixelBuffer.AsStream()) buffer.Write(bytes);
            frame.Invalidate();
            Descendants(root).OfType<MediaPlayerElement>().First().PosterSource=frame;
        }
    }
}
