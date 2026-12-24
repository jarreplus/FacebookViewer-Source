using System;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Threading;

namespace ViewerTimeline
{
    public sealed class Host
    {
        [UnmanagedFunctionPointer(CallingConvention.Winapi)]
        private delegate int Command(int operation, int index, IntPtr text);
        // One callback and one selection per list. All windows are created once at startup.
        private static readonly System.Collections.Generic.List<Host> Lists = new System.Collections.Generic.List<Host>();
        private Command handler;
        private HwndSource source;
        private ListBox list;
        private bool updating;

        [DllImport("user32.dll")]
        private static extern IntPtr GetFocus();
        [DllImport("user32.dll")]
        private static extern bool PostMessage(IntPtr hwnd, int msg, IntPtr w, IntPtr l);

        public static int CreateList(string args)
        {
            return new Host().Create(args);
        }

        private int Create(string args)
        {
            try {
                string[] fields = args.Split(' ');
                IntPtr parent = new IntPtr(long.Parse(fields[0], CultureInfo.InvariantCulture));
                IntPtr bridge = new IntPtr(long.Parse(fields[1], CultureInfo.InvariantCulture));
                var settings = new HwndSourceParameters(fields[2], 400, 300);
                settings.ParentWindow = parent;
                settings.WindowStyle = 0x50010000; // WS_CHILD | WS_VISIBLE | WS_TABSTOP
                source = new HwndSource(settings);
                list = new ListBox {
                    SelectionMode = SelectionMode.Single,
                    HorizontalContentAlignment = HorizontalAlignment.Stretch,
                    FontSize = 16, IsTextSearchEnabled = false
                };
                AutomationProperties.SetAutomationId(list, fields[2]);
                ScrollViewer.SetHorizontalScrollBarVisibility(list, ScrollBarVisibility.Disabled);
                ScrollViewer.SetCanContentScroll(list, true);
                list.SelectionChanged += delegate {
                    if (!updating && list.SelectedIndex >= 0)
                        PostMessage(parent, 0x8004, IntPtr.Zero, source.Handle); // SELECT
                };
                list.MouseDoubleClick += delegate(object sender, MouseButtonEventArgs e) {
                    var item = ItemsControl.ContainerFromElement(list, e.OriginalSource as DependencyObject);
                    if (item is ListBoxItem) PostMessage(parent, 0x8003, IntPtr.Zero, source.Handle);
                };
                source.RootVisual = list;
                source.AddHook(WindowMessage);
                handler = Update;
                Marshal.WriteIntPtr(bridge, source.Handle);
                Marshal.WriteIntPtr(bridge, IntPtr.Size, Marshal.GetFunctionPointerForDelegate(handler));
                Lists.Add(this);
                return 0;
            } catch (Exception e) {
                if (source != null) source.Dispose();
                return e.HResult;
            }
        }

        private IntPtr WindowMessage(IntPtr hwnd, int msg, IntPtr w, IntPtr l, ref bool handled)
        {
            if (msg == 7) // WM_SETFOCUS, including return from a native dialog
                list.Dispatcher.BeginInvoke(DispatcherPriority.Input, new Action(FocusSelection));
            return IntPtr.Zero;
        }

        private void FocusSelection()
        {
            if (GetFocus() != source.Handle) return;
            var item = list.SelectedItem as ListBoxItem;
            if (item == null) { list.Focus(); return; }
            list.ScrollIntoView(item);
            list.UpdateLayout();
            item.Focus();
        }

        private ScrollViewer Scroller()
        {
            list.ApplyTemplate();
            return list.Template.FindName("PART_ScrollViewer", list) as ScrollViewer
                ?? FindScroll(list);
        }

        private static ScrollViewer FindScroll(DependencyObject parent)
        {
            for (int i = 0; i < VisualTreeHelper.GetChildrenCount(parent); ++i) {
                var child = VisualTreeHelper.GetChild(parent, i);
                var view = child as ScrollViewer ?? FindScroll(child);
                if (view != null) return view;
            }
            return null;
        }

        private int Update(int operation, int index, IntPtr text)
        {
            bool prior = updating;
            updating = true;
            try {
                switch (operation) {
                    case 0: return list.SelectedIndex;
                    case 1: list.Items.Clear(); break;
                    case 2:
                        string label = Marshal.PtrToStringUni(text);
                        var body = new TextBlock { Text = label, TextWrapping = TextWrapping.Wrap };
                        AutomationProperties.SetAutomationId(body, "Message");
                        var item = new ListBoxItem { Content = body, Padding = new Thickness(6) };
                        AutomationProperties.SetName(item, label);
                        list.Items.Add(item);
                        break;
                    case 3:
                        if (index < 0 || index >= list.Items.Count) return -1;
                        list.SelectedIndex = index;
                        list.ScrollIntoView(list.SelectedItem);
                        FocusSelection();
                        break;
                    case 4:
                        var current = Scroller();
                        return current == null ? 0 : (int)current.VerticalOffset;
                    case 5:
                        var view = Scroller();
                        if (view != null) view.ScrollToVerticalOffset(index);
                        break;
                    case 6: AutomationProperties.SetName(list, Marshal.PtrToStringUni(text)); break;
                    case 7:
                        if (index < 0 || index >= list.Items.Count) return -1;
                        var existing = (ListBoxItem)list.Items[index];
                        var updated = Marshal.PtrToStringUni(text);
                        ((TextBlock)existing.Content).Text = updated;
                        AutomationProperties.SetName(existing, updated);
                        return 7; // distinguish older DLLs that ignore this operation
                }
                return 0;
            } catch (Exception) {
                // Never propagate a managed exception through the native callback.
                return -2;
            } finally { updating = prior; }
        }
    }
}
