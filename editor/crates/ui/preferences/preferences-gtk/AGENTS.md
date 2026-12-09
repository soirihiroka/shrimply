# GTK settings layout

The Settings, Shortcuts, and Project dialogs share the category sidebar in
`src/page.rs`. Confirm with a human before changing its row sizing, spacing,
sidebar width, or search layout and motion. Show the proposed change with the
search field open and closed.

- Keep category rows compact. Use a plain `GtkListBoxRow` in the native
  `navigation-sidebar` list, with 8 px vertical content margins, 6 px horizontal
  content margins, and 12 px between the icon and label. A single-line row measured
  38 logical px on the reference GTK theme. Let labels wrap and allow GTK to size
  the rows for the theme and text scale.
- Keep the sidebar width range at 210–244 sp and collapse the split at 550 sp.
- Keep the sidebar title and search toggle visible in the header. Put the
  expanding search entry in a separate `GtkSearchBar` below the header and above
  the category list. GTK animates it open and closed. The header toggle and Escape
  close search, and Ctrl+F opens and focuses it, including in the collapsed view.
  Let the entry use the available sidebar width.

[GNOME Settings sidebar source](https://github.com/GNOME/gnome-control-center/blob/main/shell/cc-window.blp#L18-L53)
