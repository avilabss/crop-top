using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Rect = Windows.Foundation.Rect;

namespace Desktop;

/// <summary>What to make of the picture: its shape, size, file size and format.</summary>
public sealed partial class SettingsPanel : UserControl
{
    private static readonly Unit[] AllUnits = [Unit.Pixels, Unit.Millimetres, Unit.Centimetres, Unit.Inches];
    private static readonly FileUnit[] AllFileUnits = [FileUnit.Kb, FileUnit.Mb];

    private readonly List<(Shape? Shape, RadioButton Chip)> shapes = [];
    private readonly List<(Format Format, RadioButton Chip)> formats = [];
    /// <summary>In the place of the less common formats, until somebody wants them.</summary>
    private readonly Button more = new() { HorizontalAlignment = HorizontalAlignment.Stretch, VerticalAlignment = VerticalAlignment.Stretch };
    private CropTop core = null!;
    /// <summary>What it shows. The controls tell of a change in the same way when it's only shown.</summary>
    private SettingsState? shown;

    public SettingsPanel() => InitializeComponent();

    internal void Begin(CropTop core, Words words, Offer offer)
    {
        this.core = core;
        (ShapeHeading.Text, SizeHeading.Text, FileSizeHeading.Text, FormatHeading.Text) = (words.Shape, words.Size, words.FileSize, words.Format);
        (Width_.Header, Height_.Header, Units.Header, Print.Header, Dpi.Header) = (words.Width, words.Height, words.Unit, words.Print, words.Resolution);
        (Min.Header, Max.Header, FileUnits.Header, more.Content) = (words.AtLeast, words.AtMost, words.Unit, words.More);

        AddShape(null, words.AnyShape);
        foreach (var shape in offer.Shapes) AddShape(shape, $"{shape.Across} × {shape.Down}");
        AutomationProperties.SetName(Shapes, words.Shape);
        foreach (var format in offer.Formats)
        {
            var chip = Chip(format.Name, "format", () => core.ChooseFormat(format.Format));
            if (formats.Count < offer.CommonFormats) Formats.Children.Add(chip);
            formats.Add((format.Format, chip));
        }
        AutomationProperties.SetName(Formats, words.Format);
        Formats.Children.Add(more);
        more.Click += (_, _) =>
        {
            var focus = more.FocusState;
            ShowAllFormats();
            Formats.UpdateLayout();
            // Else the keyboard would start over at the top. A screen reader presses without focus
            if (focus != FocusState.Unfocused) formats[(int)offer.CommonFormats].Chip.Focus(focus);
            formats[^1].Chip.StartBringIntoView();
        };

        foreach (var name in (string[])[words.Pixels, "mm", "cm", words.Inches]) Units.Items.Add(name);
        foreach (var name in (string[])["KB", "MB"]) FileUnits.Items.Add(name);
        foreach (var (field, box, problem) in Fields)
        {
            box.TextChanged += (_, _) => core.TypeText(field, box.Text);
            AutomationProperties.GetDescribedBy(box).Add(problem);
        }
    }

    private (Field, TextBox, TextBlock)[] Fields =>
        [(Field.Width, Width_, WidthProblem), (Field.Height, Height_, HeightProblem), (Field.Dpi, Dpi, DpiProblem), (Field.MinSize, Min, MinProblem), (Field.MaxSize, Max, MaxProblem)];

    internal void Show(SettingsState state, string? partly)
    {
        shown = state;
        Partly.Tell(partly);
        foreach (var (shape, chip) in shapes) chip.IsChecked = !state.SidesSayTheShape && shape == state.Shape;
        foreach (var (format, chip) in formats)
        {
            chip.IsChecked = format == state.Format;
            // A link can ask for one that is out of sight
            if (chip.IsChecked == true && !Formats.Children.Contains(chip)) ShowAllFormats();
        }
        Units.SelectedIndex = Array.IndexOf(AllUnits, state.Unit);
        FileUnits.SelectedIndex = Array.IndexOf(AllFileUnits, state.FileUnit);
        if (state.Dpi.Problem != null) Print.IsExpanded = true;
        foreach (var (field, box, problem) in Fields)
        {
            var now = field switch
            {
                Field.Width => state.Width,
                Field.Height => state.Height,
                Field.Dpi => state.Dpi,
                Field.MinSize => state.Min,
                _ => state.Max,
            };
            // Only what a link brought: what somebody types is there already, and setting it would move the cursor
            if (box.Text != now.Text) box.Text = now.Text;
            box.PlaceholderText = now.Hint;
            problem.Tell(now.Problem);
        }
    }

    private void ShowAllFormats()
    {
        Formats.Children.Remove(more);
        foreach (var (_, chip) in formats)
        {
            if (!Formats.Children.Contains(chip)) Formats.Children.Add(chip);
        }
    }

    private void ChooseUnit(object sender, SelectionChangedEventArgs args)
    {
        if (Units.SelectedIndex >= 0 && AllUnits[Units.SelectedIndex] is var unit && unit != shown?.Unit) core.ChooseUnit(unit);
    }

    private void ChooseFileUnit(object sender, SelectionChangedEventArgs args)
    {
        if (FileUnits.SelectedIndex >= 0 && AllFileUnits[FileUnits.SelectedIndex] is var unit && unit != shown?.FileUnit) core.ChooseFileUnit(unit);
    }

    private void AddShape(Shape? shape, string name)
    {
        var chip = Chip(name, "shape", () => core.ChooseShape(shape));
        chip.Content = new StackPanel
        {
            Spacing = 4,
            Children = { Drawing(shape), new TextBlock { Text = name, HorizontalAlignment = HorizontalAlignment.Center } },
        };
        Shapes.Children.Add(chip);
        shapes.Add((shape, chip));
    }

    private static RadioButton Chip(string name, string group, Action choose)
    {
        var chip = new RadioButton { Style = (Style)Application.Current.Resources["Chip"], Content = name, GroupName = group };
        AutomationProperties.SetName(chip, name);
        // Also when it's pressed already: a shape chosen again undoes what a hand did to the crop
        chip.Click += (_, _) => choose();
        return chip;
    }

    /// <summary>The shape itself, in a square that keeps all chips the same height. For a free one the marks that a hand moves.</summary>
    private static Grid Drawing(Shape? shape)
    {
        const double Side = 20, Line = 2, Mark = 7;
        var (across, down) = shape == null ? (1.0, 1.0) : (shape.Across, shape.Down);
        var (width, height) = (Math.Round(Side * across / Math.Max(across, down)), Math.Round(Side * down / Math.Max(across, down)));
        // Where two lie over each other, nothing is drawn
        var lines = new GeometryGroup { FillRule = FillRule.EvenOdd };
        void Add(double x, double y, double wide, double high) => lines.Children.Add(new RectangleGeometry { Rect = new Rect(x, y, wide, high) });
        Add(0, 0, width, height);
        Add(Line, Line, width - 2 * Line, height - 2 * Line);
        if (shape == null)
        {
            Add(Mark, 0, width - 2 * Mark, Line);
            Add(Mark, height - Line, width - 2 * Mark, Line);
            Add(0, Mark, Line, height - 2 * Mark);
            Add(width - Line, Mark, Line, height - 2 * Mark);
        }
        // An icon has the colour of the text around it, also when the chip is pressed
        var icon = new PathIcon { Data = lines, Width = width, Height = height, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
        return new() { Width = Side, Height = Side, HorizontalAlignment = HorizontalAlignment.Center, Children = { icon } };
    }
}
