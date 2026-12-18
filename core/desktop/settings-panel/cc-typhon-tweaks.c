/* Full GNOME Tweaks + Dock + Tiling Shell + Startup Apps integrated into Typhon Settings.
 * Replaces the standalone gnome-tweaks application.
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#include "config.h"

#include <gio/gdesktopappinfo.h>
#include <glib/gstdio.h>

#include "cc-typhon-tweaks.h"

typedef struct
{
  AdwToastOverlay     *toasts;
  GSettings           *iface;
  GSettings           *sound;
  GSettings           *wm;
  GSettings           *mutter;
  GSettings           *mouse;
  GSettings           *touchpad;
  GSettings           *inputs;
  GSettings           *dock;
  GSettings           *tiling;

  AdwSwitchRow        *sw_min;
  AdwSwitchRow        *sw_max;
  AdwComboRow         *combo_side;
  gboolean             updating_buttons;

  AdwPreferencesGroup *autostart_group;
  GPtrArray           *autostart_rows;
} TweaksCtx;

static void
tweaks_ctx_free (gpointer data)
{
  TweaksCtx *ctx = data;
  if (!ctx)
    return;
  g_clear_object (&ctx->iface);
  g_clear_object (&ctx->sound);
  g_clear_object (&ctx->wm);
  g_clear_object (&ctx->mutter);
  g_clear_object (&ctx->mouse);
  g_clear_object (&ctx->touchpad);
  g_clear_object (&ctx->inputs);
  g_clear_object (&ctx->dock);
  g_clear_object (&ctx->tiling);
  if (ctx->autostart_rows)
    g_ptr_array_unref (ctx->autostart_rows);
  g_free (ctx);
}

static GSettings *
try_open_settings (const char *schema_id)
{
  GSettingsSchemaSource *def = g_settings_schema_source_get_default ();
  g_autoptr(GSettingsSchema) schema = NULL;
  if (!def)
    return NULL;
  schema = g_settings_schema_source_lookup (def, schema_id, TRUE);
  return schema ? g_settings_new_full (schema, NULL, NULL) : NULL;
}

static gboolean
gs_has_key (GSettings *gs, const char *key)
{
  g_autoptr(GSettingsSchema) s = NULL;
  if (!gs)
    return FALSE;
  g_object_get (gs, "settings-schema", &s, NULL);
  return s && g_settings_schema_has_key (s, key);
}

static void
add_gs_switch (GSettings *gs, AdwPreferencesGroup *grp, const char *key,
               const char *title, const char *subtitle)
{
  AdwSwitchRow *row;
  if (!gs_has_key (gs, key))
    return;
  row = ADW_SWITCH_ROW (adw_switch_row_new ());
  adw_preferences_row_set_title (ADW_PREFERENCES_ROW (row), title);
  adw_action_row_set_subtitle (ADW_ACTION_ROW (row), subtitle);
  g_settings_bind (gs, key, row, "active", G_SETTINGS_BIND_DEFAULT);
  adw_preferences_group_add (grp, GTK_WIDGET (row));
}

static void
add_gs_spin_int (GSettings *gs, AdwPreferencesGroup *grp, const char *key,
                 const char *title, const char *subtitle,
                 double min_v, double max_v, double step_v)
{
  AdwSpinRow *row;
  GtkAdjustment *adj;
  if (!gs_has_key (gs, key))
    return;
  adj = gtk_adjustment_new (g_settings_get_int (gs, key), min_v, max_v, step_v, step_v * 2, 0);
  row = ADW_SPIN_ROW (adw_spin_row_new (adj, step_v, 0));
  adw_preferences_row_set_title (ADW_PREFERENCES_ROW (row), title);
  adw_action_row_set_subtitle (ADW_ACTION_ROW (row), subtitle);
  g_settings_bind (gs, key, adj, "value", G_SETTINGS_BIND_DEFAULT);
  adw_preferences_group_add (grp, GTK_WIDGET (row));
}

static void
add_gs_spin_uint (GSettings *gs, AdwPreferencesGroup *grp, const char *key,
                  const char *title, const char *subtitle,
                  double min_v, double max_v, double step_v)
{
  AdwSpinRow *row;
  GtkAdjustment *adj;
  if (!gs_has_key (gs, key))
    return;
  adj = gtk_adjustment_new (g_settings_get_uint (gs, key), min_v, max_v, step_v, step_v * 2, 0);
  row = ADW_SPIN_ROW (adw_spin_row_new (adj, step_v, 0));
  adw_preferences_row_set_title (ADW_PREFERENCES_ROW (row), title);
  adw_action_row_set_subtitle (ADW_ACTION_ROW (row), subtitle);
  g_settings_bind (gs, key, adj, "value", G_SETTINGS_BIND_DEFAULT);
  adw_preferences_group_add (grp, GTK_WIDGET (row));
}

static void
add_gs_spin_double (GSettings *gs, AdwPreferencesGroup *grp, const char *key,
                    const char *title, const char *subtitle,
                    double min_v, double max_v, double step_v, guint digits)
{
  AdwSpinRow *row;
  GtkAdjustment *adj;
  if (!gs_has_key (gs, key))
    return;
  adj = gtk_adjustment_new (g_settings_get_double (gs, key), min_v, max_v, step_v, step_v * 2, 0);
  row = ADW_SPIN_ROW (adw_spin_row_new (adj, step_v, digits));
  adw_preferences_row_set_title (ADW_PREFERENCES_ROW (row), title);
  adw_action_row_set_subtitle (ADW_ACTION_ROW (row), subtitle);
  g_settings_bind (gs, key, adj, "value", G_SETTINGS_BIND_DEFAULT);
  adw_preferences_group_add (grp, GTK_WIDGET (row));
}

typedef struct
{
  GSettings  *gs;
  char       *key;
  GPtrArray  *values;
} StrComboData;

static void
str_combo_data_free (gpointer p)
{
  StrComboData *d = p;
  if (!d)
    return;
  g_clear_object (&d->gs);
  g_free (d->key);
  if (d->values)
    g_ptr_array_unref (d->values);
  g_free (d);
}

static void
on_str_combo_changed (AdwComboRow *row, GParamSpec *pspec, gpointer user_data)
{
  StrComboData *d = user_data;
  guint idx = adw_combo_row_get_selected (row);
  if (d && idx < d->values->len)
    g_settings_set_string (d->gs, d->key, g_ptr_array_index (d->values, idx));
}

static void
add_gs_combo_fixed (GSettings *gs, AdwPreferencesGroup *grp, const char *key,
                    const char *title, const char *subtitle,
                    const char *const *labels, const char *const *values, guint n)
{
  AdwComboRow *row;
  GtkStringList *model;
  StrComboData *d;
  g_autofree char *cur = NULL;
  guint sel = 0;

  if (!gs_has_key (gs, key))
    return;

  cur = g_settings_get_string (gs, key);
  model = gtk_string_list_new (NULL);
  d = g_new0 (StrComboData, 1);
  d->gs = g_object_ref (gs);
  d->key = g_strdup (key);
  d->values = g_ptr_array_new_with_free_func (g_free);

  for (guint i = 0; i < n; i++)
    {
      gtk_string_list_append (model, labels[i]);
      g_ptr_array_add (d->values, g_strdup (values[i]));
      if (g_strcmp0 (cur, values[i]) == 0)
        sel = i;
    }

  row = ADW_COMBO_ROW (adw_combo_row_new ());
  adw_preferences_row_set_title (ADW_PREFERENCES_ROW (row), title);
  adw_action_row_set_subtitle (ADW_ACTION_ROW (row), subtitle);
  adw_combo_row_set_model (row, G_LIST_MODEL (model));
  adw_combo_row_set_selected (row, sel);

  g_signal_connect_data (row, "notify::selected", G_CALLBACK (on_str_combo_changed),
                         d, (GClosureNotify) str_combo_data_free, 0);
  adw_preferences_group_add (grp, GTK_WIDGET (row));
}

/* ── Theme scanning (GTK, Icons, Cursors, Sounds) ────────────────────────── */

static int
cmp_str_ptr (gconstpointer a, gconstpointer b)
{
  return g_ascii_strcasecmp (*(const char **) a, *(const char **) b);
}

static GPtrArray *
scan_themes (int mode) /* 0=gtk, 1=icons, 2=cursors, 3=sounds */
{
  GHashTable *seen = g_hash_table_new_full (g_str_hash, g_str_equal, g_free, NULL);
  GPtrArray *list = g_ptr_array_new_with_free_func (g_free);
  g_autofree char *home_dir1 = NULL;
  g_autofree char *home_dir2 = NULL;
  const char *dirs[5] = { NULL, NULL, NULL, NULL, NULL };

  if (mode == 0)
    {
      home_dir1 = g_build_filename (g_get_home_dir (), ".themes", NULL);
      home_dir2 = g_build_filename (g_get_user_data_dir (), "themes", NULL);
      dirs[0] = "/usr/share/themes";
      dirs[1] = home_dir1;
      dirs[2] = home_dir2;
    }
  else if (mode == 1 || mode == 2)
    {
      home_dir1 = g_build_filename (g_get_home_dir (), ".icons", NULL);
      home_dir2 = g_build_filename (g_get_user_data_dir (), "icons", NULL);
      dirs[0] = "/usr/share/icons";
      dirs[1] = home_dir1;
      dirs[2] = home_dir2;
    }
  else
    {
      home_dir1 = g_build_filename (g_get_user_data_dir (), "sounds", NULL);
      dirs[0] = "/usr/share/sounds";
      dirs[1] = home_dir1;
    }

  for (int i = 0; dirs[i]; i++)
    {
      GDir *d;
      const char *name;
      if (!g_file_test (dirs[i], G_FILE_TEST_IS_DIR))
        continue;
      d = g_dir_open (dirs[i], 0, NULL);
      if (!d)
        continue;
      while ((name = g_dir_read_name (d)) != NULL)
        {
          g_autofree char *sub = g_build_filename (dirs[i], name, NULL);
          gboolean ok = FALSE;

          if (name[0] == '.' || g_strcmp0 (name, "default") == 0)
            continue;

          if (mode == 0)
            {
              g_autofree char *gtk3 = g_build_filename (sub, "gtk-3.0", NULL);
              g_autofree char *gtk4 = g_build_filename (sub, "gtk-4.0", NULL);
              ok = g_file_test (gtk3, G_FILE_TEST_IS_DIR) || g_file_test (gtk4, G_FILE_TEST_IS_DIR);
            }
          else if (mode == 1)
            {
              g_autofree char *idx = g_build_filename (sub, "index.theme", NULL);
              g_autofree char *s16 = g_build_filename (sub, "16x16", NULL);
              g_autofree char *sca = g_build_filename (sub, "scalable", NULL);
              g_autofree char *app = g_build_filename (sub, "apps", NULL);
              ok = g_file_test (idx, G_FILE_TEST_EXISTS) &&
                   (g_file_test (s16, G_FILE_TEST_IS_DIR) ||
                    g_file_test (sca, G_FILE_TEST_IS_DIR) ||
                    g_file_test (app, G_FILE_TEST_IS_DIR));
            }
          else if (mode == 2)
            {
              g_autofree char *cur = g_build_filename (sub, "cursors", NULL);
              ok = g_file_test (cur, G_FILE_TEST_IS_DIR);
            }
          else
            {
              g_autofree char *idx = g_build_filename (sub, "index.theme", NULL);
              ok = g_file_test (idx, G_FILE_TEST_EXISTS);
            }

          if (ok && !g_hash_table_contains (seen, name))
            {
              g_hash_table_add (seen, g_strdup (name));
              g_ptr_array_add (list, g_strdup (name));
            }
        }
      g_dir_close (d);
    }

  g_hash_table_destroy (seen);
  g_ptr_array_sort (list, cmp_str_ptr);
  return list;
}

static void
add_theme_combo (GSettings *gs, AdwPreferencesGroup *grp, const char *key,
                 const char *title, const char *subtitle, int mode)
{
  GPtrArray *themes;
  AdwComboRow *row;
  GtkStringList *model;
  StrComboData *d;
  g_autofree char *cur = NULL;
  guint sel = 0;
  gboolean found = FALSE;

  if (!gs_has_key (gs, key))
    return;

  cur = g_settings_get_string (gs, key);
  themes = scan_themes (mode);
  if (cur && *cur)
    {
      for (guint i = 0; i < themes->len; i++)
        if (g_strcmp0 (cur, g_ptr_array_index (themes, i)) == 0)
          found = TRUE;
      if (!found)
        g_ptr_array_insert (themes, 0, g_strdup (cur));
    }
  if (themes->len == 0)
    {
      g_ptr_array_unref (themes);
      return;
    }

  model = gtk_string_list_new (NULL);
  d = g_new0 (StrComboData, 1);
  d->gs = g_object_ref (gs);
  d->key = g_strdup (key);
  d->values = themes;

  for (guint i = 0; i < themes->len; i++)
    {
      const char *name = g_ptr_array_index (themes, i);
      gtk_string_list_append (model, name);
      if (g_strcmp0 (cur, name) == 0)
        sel = i;
    }

  row = ADW_COMBO_ROW (adw_combo_row_new ());
  adw_preferences_row_set_title (ADW_PREFERENCES_ROW (row), title);
  adw_action_row_set_subtitle (ADW_ACTION_ROW (row), subtitle);
  adw_combo_row_set_model (row, G_LIST_MODEL (model));
  adw_combo_row_set_selected (row, sel);

  g_signal_connect_data (row, "notify::selected", G_CALLBACK (on_str_combo_changed),
                         d, (GClosureNotify) str_combo_data_free, 0);
  adw_preferences_group_add (grp, GTK_WIDGET (row));
}

/* ── Font chooser rows (replaces Fonts tweak group) ──────────────────────── */

typedef struct
{
  GSettings *gs;
  char      *key;
} FontBind;

static void
font_bind_free (gpointer p)
{
  FontBind *fb = p;
  if (!fb)
    return;
  g_clear_object (&fb->gs);
  g_free (fb->key);
  g_free (fb);
}

static void
on_font_desc_changed (GtkFontDialogButton *btn, GParamSpec *pspec, gpointer user_data)
{
  FontBind *fb = user_data;
  PangoFontDescription *desc = gtk_font_dialog_button_get_font_desc (btn);
  if (desc)
    {
      g_autofree char *str = pango_font_description_to_string (desc);
      if (str && *str)
        g_settings_set_string (fb->gs, fb->key, str);
    }
}

static void
add_font_row (GSettings *gs, AdwPreferencesGroup *grp, const char *key,
              const char *title, const char *subtitle)
{
  AdwActionRow *row;
  GtkFontDialog *dlg;
  GtkWidget *btn;
  g_autofree char *cur = NULL;
  PangoFontDescription *desc;
  FontBind *fb;

  if (!gs_has_key (gs, key))
    return;

  cur = g_settings_get_string (gs, key);
  desc = pango_font_description_from_string (cur && *cur ? cur : "Sans 11");
  dlg = gtk_font_dialog_new ();
  btn = gtk_font_dialog_button_new (dlg);
  gtk_font_dialog_button_set_font_desc (GTK_FONT_DIALOG_BUTTON (btn), desc);
  pango_font_description_free (desc);
  gtk_widget_set_valign (btn, GTK_ALIGN_CENTER);

  fb = g_new0 (FontBind, 1);
  fb->gs = g_object_ref (gs);
  fb->key = g_strdup (key);
  g_signal_connect_data (btn, "notify::font-desc", G_CALLBACK (on_font_desc_changed),
                         fb, (GClosureNotify) font_bind_free, 0);

  row = ADW_ACTION_ROW (adw_action_row_new ());
  adw_preferences_row_set_title (ADW_PREFERENCES_ROW (row), title);
  adw_action_row_set_subtitle (row, subtitle);
  adw_action_row_add_suffix (row, btn);
  adw_preferences_group_add (grp, GTK_WIDGET (row));
}

/* ── Window titlebar buttons (Minimize / Maximize / Left vs Right) ───────── */

static void
sync_button_layout_to_gsettings (TweaksCtx *ctx)
{
  gboolean has_min, has_max, left_side;
  g_autoptr(GString) btns = g_string_new (NULL);
  g_autofree char *layout = NULL;

  if (ctx->updating_buttons || !ctx->wm)
    return;

  has_min   = adw_switch_row_get_active (ctx->sw_min);
  has_max   = adw_switch_row_get_active (ctx->sw_max);
  left_side = adw_combo_row_get_selected (ctx->combo_side) == 0;

  if (left_side)
    {
      g_string_append (btns, "close");
      if (has_min)
        g_string_append (btns, ",minimize");
      if (has_max)
        g_string_append (btns, ",maximize");
      layout = g_strdup_printf ("%s:appmenu", btns->str);
    }
  else
    {
      g_string_append (btns, "appmenu:");
      if (has_min)
        g_string_append (btns, "minimize,");
      if (has_max)
        g_string_append (btns, "maximize,");
      g_string_append (btns, "close");
      layout = g_strdup (btns->str);
    }

  g_settings_set_string (ctx->wm, "button-layout", layout);
}

static void
on_titlebar_btn_ui_changed (GObject *obj, GParamSpec *pspec, gpointer user_data)
{
  sync_button_layout_to_gsettings ((TweaksCtx *) user_data);
}

/* ── Startup Applications (~/.config/autostart) ──────────────────────────── */

static void rebuild_autostart_list (TweaksCtx *ctx);

static void
on_autostart_toggled (AdwSwitchRow *row, GParamSpec *pspec, gpointer user_data)
{
  const char *path = g_object_get_data (G_OBJECT (row), "desktop-path");
  gboolean on = adw_switch_row_get_active (row);
  g_autoptr(GKeyFile) kf = g_key_file_new ();

  if (!path || !g_key_file_load_from_file (kf, path, G_KEY_FILE_KEEP_COMMENTS | G_KEY_FILE_KEEP_TRANSLATIONS, NULL))
    return;

  g_key_file_set_boolean (kf, G_KEY_FILE_DESKTOP_GROUP, "X-GNOME-Autostart-enabled", on);
  g_key_file_set_boolean (kf, G_KEY_FILE_DESKTOP_GROUP, "Hidden", !on);
  g_key_file_save_to_file (kf, path, NULL);
}

static void
on_autostart_delete_clicked (GtkButton *btn, gpointer user_data)
{
  TweaksCtx *ctx = user_data;
  const char *path = g_object_get_data (G_OBJECT (btn), "desktop-path");
  if (path)
    {
      g_unlink (path);
      rebuild_autostart_list (ctx);
      if (ctx->toasts)
        adw_toast_overlay_add_toast (ctx->toasts, adw_toast_new ("Đã gỡ khỏi danh sách khởi động cùng máy"));
    }
}

typedef struct
{
  TweaksCtx *ctx;
  AdwDialog *dialog;
} AddAppCtx;

static void
on_pick_startup_app_clicked (GtkButton *btn, gpointer user_data)
{
  AddAppCtx *ac = user_data;
  GAppInfo *info = g_object_get_data (G_OBJECT (btn), "app-info");
  const char *src_file = NULL;
  g_autofree char *autostart_dir = g_build_filename (g_get_user_config_dir (), "autostart", NULL);

  g_mkdir_with_parents (autostart_dir, 0755);

  if (G_IS_DESKTOP_APP_INFO (info))
    src_file = g_desktop_app_info_get_filename (G_DESKTOP_APP_INFO (info));

  if (src_file && g_file_test (src_file, G_FILE_TEST_EXISTS))
    {
      g_autofree char *base = g_path_get_basename (src_file);
      g_autofree char *dst = g_build_filename (autostart_dir, base, NULL);
      g_autoptr(GKeyFile) kf = g_key_file_new ();

      if (g_key_file_load_from_file (kf, src_file, G_KEY_FILE_KEEP_TRANSLATIONS, NULL))
        {
          g_key_file_set_boolean (kf, G_KEY_FILE_DESKTOP_GROUP, "X-GNOME-Autostart-enabled", TRUE);
          g_key_file_remove_key (kf, G_KEY_FILE_DESKTOP_GROUP, "Hidden", NULL);
          g_key_file_save_to_file (kf, dst, NULL);
        }
    }

  rebuild_autostart_list (ac->ctx);
  if (ac->ctx->toasts)
    adw_toast_overlay_add_toast (ac->ctx->toasts, adw_toast_new ("Đã thêm ứng dụng khởi động cùng máy"));
  adw_dialog_close (ac->dialog);
}

static void
on_add_startup_search_changed (GtkSearchEntry *entry, GtkListBox *listbox)
{
  const char *q = gtk_editable_get_text (GTK_EDITABLE (entry));
  g_autofree char *ql = q ? g_utf8_strdown (q, -1) : g_strdup ("");
  GtkWidget *child = gtk_widget_get_first_child (GTK_WIDGET (listbox));

  while (child)
    {
      const char *hay = g_object_get_data (G_OBJECT (child), "search-text");
      gboolean vis = (!ql || !*ql || (hay && strstr (hay, ql) != NULL));
      gtk_widget_set_visible (child, vis);
      child = gtk_widget_get_next_sibling (child);
    }
}

static void
on_open_add_startup_dialog (GtkButton *btn, gpointer user_data)
{
  TweaksCtx *ctx = user_data;
  AdwDialog *dlg = adw_dialog_new ();
  GtkWidget *tb = adw_toolbar_view_new ();
  GtkWidget *hb = adw_header_bar_new ();
  GtkWidget *vbox = gtk_box_new (GTK_ORIENTATION_VERTICAL, 8);
  GtkWidget *search = gtk_search_entry_new ();
  GtkWidget *scroll = gtk_scrolled_window_new ();
  GtkWidget *listbox = gtk_list_box_new ();
  GList *apps, *l;
  AddAppCtx *ac = g_new0 (AddAppCtx, 1);

  ac->ctx = ctx;
  ac->dialog = dlg;
  g_object_set_data_full (G_OBJECT (dlg), "add-ctx", ac, g_free);

  adw_dialog_set_title (dlg, "Chọn ứng dụng khởi động cùng máy");
  adw_dialog_set_content_width (dlg, 460);
  adw_dialog_set_content_height (dlg, 500);

  adw_toolbar_view_add_top_bar (ADW_TOOLBAR_VIEW (tb), hb);
  gtk_widget_set_margin_start (vbox, 14);
  gtk_widget_set_margin_end (vbox, 14);
  gtk_widget_set_margin_top (vbox, 8);
  gtk_widget_set_margin_bottom (vbox, 14);

  gtk_search_entry_set_placeholder_text (GTK_SEARCH_ENTRY (search), "Tìm ứng dụng...");
  gtk_box_append (GTK_BOX (vbox), search);

  gtk_list_box_set_selection_mode (GTK_LIST_BOX (listbox), GTK_SELECTION_NONE);
  gtk_widget_add_css_class (listbox, "boxed-list");
  gtk_widget_set_vexpand (scroll, TRUE);
  gtk_scrolled_window_set_child (GTK_SCROLLED_WINDOW (scroll), listbox);
  gtk_box_append (GTK_BOX (vbox), scroll);

  apps = g_app_info_get_all ();
  for (l = apps; l != NULL; l = l->next)
    {
      GAppInfo *app = G_APP_INFO (l->data);
      const char *name;
      AdwActionRow *row;
      GtkWidget *add_b;
      GIcon *ic;
      g_autofree char *low = NULL;

      if (!g_app_info_should_show (app))
        continue;
      name = g_app_info_get_display_name (app);
      if (!name || !*name)
        continue;

      row = ADW_ACTION_ROW (adw_action_row_new ());
      adw_preferences_row_set_title (ADW_PREFERENCES_ROW (row), name);
      adw_action_row_set_subtitle (row, g_app_info_get_description (app) ? g_app_info_get_description (app) : "");

      ic = g_app_info_get_icon (app);
      if (ic)
        {
          GtkWidget *img = gtk_image_new_from_gicon (ic);
          gtk_image_set_pixel_size (GTK_IMAGE (img), 24);
          adw_action_row_add_prefix (row, img);
        }

      add_b = gtk_button_new_with_label ("Thêm");
      gtk_widget_set_valign (add_b, GTK_ALIGN_CENTER);
      gtk_widget_add_css_class (add_b, "suggested-action");
      g_object_set_data_full (G_OBJECT (add_b), "app-info", g_object_ref (app), g_object_unref);
      g_signal_connect (add_b, "clicked", G_CALLBACK (on_pick_startup_app_clicked), ac);
      adw_action_row_add_suffix (row, add_b);

      low = g_utf8_strdown (name, -1);
      g_object_set_data_full (G_OBJECT (row), "search-text", g_steal_pointer (&low), g_free);
      gtk_list_box_append (GTK_LIST_BOX (listbox), GTK_WIDGET (row));
    }
  g_list_free_full (apps, g_object_unref);

  g_signal_connect (search, "search-changed", G_CALLBACK (on_add_startup_search_changed), listbox);

  adw_toolbar_view_set_content (ADW_TOOLBAR_VIEW (tb), vbox);
  adw_dialog_set_child (dlg, tb);
  adw_dialog_present (dlg, GTK_WIDGET (btn));
}

static void
rebuild_autostart_list (TweaksCtx *ctx)
{
  g_autofree char *dir_path = g_build_filename (g_get_user_config_dir (), "autostart", NULL);
  GDir *dir;
  const char *fname;
  guint count = 0;

  if (!ctx || !ctx->autostart_group)
    return;

  for (guint i = 0; i < ctx->autostart_rows->len; i++)
    adw_preferences_group_remove (ctx->autostart_group, g_ptr_array_index (ctx->autostart_rows, i));
  g_ptr_array_set_size (ctx->autostart_rows, 0);

  if (g_file_test (dir_path, G_FILE_TEST_IS_DIR) && (dir = g_dir_open (dir_path, 0, NULL)) != NULL)
    {
      while ((fname = g_dir_read_name (dir)) != NULL)
        {
          g_autofree char *full = NULL;
          g_autoptr(GKeyFile) kf = NULL;
          g_autofree char *name = NULL;
          g_autofree char *exec_s = NULL;
          gboolean enabled = TRUE;
          AdwSwitchRow *row;
          GtkWidget *del_btn;

          if (!g_str_has_suffix (fname, ".desktop"))
            continue;
          full = g_build_filename (dir_path, fname, NULL);
          kf = g_key_file_new ();
          if (!g_key_file_load_from_file (kf, full, G_KEY_FILE_NONE, NULL))
            continue;

          name = g_key_file_get_locale_string (kf, G_KEY_FILE_DESKTOP_GROUP, "Name", NULL, NULL);
          exec_s = g_key_file_get_string (kf, G_KEY_FILE_DESKTOP_GROUP, "Exec", NULL);
          if (g_key_file_has_key (kf, G_KEY_FILE_DESKTOP_GROUP, "Hidden", NULL) &&
              g_key_file_get_boolean (kf, G_KEY_FILE_DESKTOP_GROUP, "Hidden", NULL))
            enabled = FALSE;
          if (g_key_file_has_key (kf, G_KEY_FILE_DESKTOP_GROUP, "X-GNOME-Autostart-enabled", NULL) &&
              !g_key_file_get_boolean (kf, G_KEY_FILE_DESKTOP_GROUP, "X-GNOME-Autostart-enabled", NULL))
            enabled = FALSE;

          row = ADW_SWITCH_ROW (adw_switch_row_new ());
          adw_preferences_row_set_title (ADW_PREFERENCES_ROW (row), (name && *name) ? name : fname);
          adw_action_row_set_subtitle (ADW_ACTION_ROW (row), exec_s ? exec_s : "");
          adw_switch_row_set_active (row, enabled);
          g_object_set_data_full (G_OBJECT (row), "desktop-path", g_strdup (full), g_free);
          g_signal_connect (row, "notify::active", G_CALLBACK (on_autostart_toggled), ctx);

          del_btn = gtk_button_new_from_icon_name ("user-trash-symbolic");
          gtk_widget_add_css_class (del_btn, "flat");
          gtk_widget_set_valign (del_btn, GTK_ALIGN_CENTER);
          g_object_set_data_full (G_OBJECT (del_btn), "desktop-path", g_strdup (full), g_free);
          g_signal_connect (del_btn, "clicked", G_CALLBACK (on_autostart_delete_clicked), ctx);
          adw_action_row_add_suffix (ADW_ACTION_ROW (row), del_btn);

          adw_preferences_group_add (ctx->autostart_group, GTK_WIDGET (row));
          g_ptr_array_add (ctx->autostart_rows, GTK_WIDGET (row));
          count++;
        }
      g_dir_close (dir);
    }

  if (count == 0)
    {
      AdwActionRow *empty = ADW_ACTION_ROW (adw_action_row_new ());
      adw_preferences_row_set_title (ADW_PREFERENCES_ROW (empty), "Chưa có ứng dụng khởi động tự động");
      adw_action_row_set_subtitle (empty, "Bấm \"+ Thêm ứng dụng\" ở góc phải để chọn app mở sẵn khi bật máy");
      adw_preferences_group_add (ctx->autostart_group, GTK_WIDGET (empty));
      g_ptr_array_add (ctx->autostart_rows, GTK_WIDGET (empty));
    }
}

/* ── Main builder ────────────────────────────────────────────────────────── */

GtkWidget *
cc_typhon_build_tweaks_page (AdwToastOverlay *toasts)
{
  GtkWidget *page = adw_preferences_page_new ();
  TweaksCtx *ctx = g_new0 (TweaksCtx, 1);
  AdwPreferencesGroup *grp_theme, *grp_font, *grp_win, *grp_dock, *grp_tiling, *grp_input;

  ctx->toasts   = toasts;
  ctx->iface    = try_open_settings ("org.gnome.desktop.interface");
  ctx->sound    = try_open_settings ("org.gnome.desktop.sound");
  ctx->wm       = try_open_settings ("org.gnome.desktop.wm.preferences");
  ctx->mutter   = try_open_settings ("org.gnome.mutter");
  ctx->mouse    = try_open_settings ("org.gnome.desktop.peripherals.mouse");
  ctx->touchpad = try_open_settings ("org.gnome.desktop.peripherals.touchpad");
  ctx->inputs   = try_open_settings ("org.gnome.desktop.input-sources");
  ctx->dock     = try_open_settings ("org.gnome.shell.extensions.dash-to-dock");
  ctx->tiling   = try_open_settings ("org.gnome.shell.extensions.tilingshell");
  ctx->autostart_rows = g_ptr_array_new ();

  g_object_set_data_full (G_OBJECT (page), "tweaks-ctx", ctx, tweaks_ctx_free);

  /* 1. Giao diện, Chủ đề & Âm thanh */
  grp_theme = ADW_PREFERENCES_GROUP (adw_preferences_group_new ());
  adw_preferences_group_set_title (grp_theme, "Giao diện, Chủ đề & Âm thanh");
  adw_preferences_group_set_description (grp_theme, "Tùy chỉnh bộ biểu tượng, con trỏ chuột, chủ đề ứng dụng và âm thanh hệ thống");
  adw_preferences_page_add (ADW_PREFERENCES_PAGE (page), grp_theme);

  if (ctx->iface)
    {
      add_theme_combo (ctx->iface, grp_theme, "gtk-theme", "Chủ đề ứng dụng (GTK)", "Giao diện cho các cửa sổ ứng dụng cổ điển", 0);
      add_theme_combo (ctx->iface, grp_theme, "icon-theme", "Bộ biểu tượng (Icons)", "Biểu tượng ứng dụng và thư mục toàn hệ thống", 1);
      add_theme_combo (ctx->iface, grp_theme, "cursor-theme", "Chủ đề con trỏ chuột", "Hình dáng mũi tên chuột", 2);
      add_gs_spin_int (ctx->iface, grp_theme, "cursor-size", "Kích thước con trỏ chuột", "Mặc định: 24 px", 16, 64, 4);
      add_gs_switch   (ctx->iface, grp_theme, "enable-animations", "Hiệu ứng chuyển động mượt", "Hiệu ứng đóng mở cửa sổ và chuyển trang");
      add_gs_switch   (ctx->iface, grp_theme, "show-battery-percentage", "Hiện phần trăm pin trên thanh trạng thái", "Hiển thị con số % cạnh biểu tượng pin");
    }
  if (ctx->sound)
    {
      add_theme_combo (ctx->sound, grp_theme, "theme-name", "Chủ đề âm thanh hệ thống", "Bộ âm báo sự kiện", 3);
      add_gs_switch   (ctx->sound, grp_theme, "event-sounds", "Âm thanh sự kiện & chụp ảnh màn hình", "Tắt để chụp ảnh màn hình im lặng hoàn toàn");
      add_gs_switch   (ctx->sound, grp_theme, "allow-volume-above-100-percent", "Khuếch đại âm lượng vượt 100%", "Cho phép tăng loa lớn hơn mức tiêu chuẩn");
    }

  /* 2. Phông chữ & Độ sắc nét */
  if (ctx->iface)
    {
      grp_font = ADW_PREFERENCES_GROUP (adw_preferences_group_new ());
      adw_preferences_group_set_title (grp_font, "Phông chữ & Hiển thị văn bản");
      adw_preferences_page_add (ADW_PREFERENCES_PAGE (page), grp_font);

      add_font_row (ctx->iface, grp_font, "font-name", "Phông chữ giao diện", "Phông mặc định của hệ điều hành");
      add_font_row (ctx->iface, grp_font, "document-font-name", "Phông chữ tài liệu", "Phông mặc định khi đọc văn bản");
      add_font_row (ctx->iface, grp_font, "monospace-font-name", "Phông chữ đơn cách (Terminal / Code)", "Phông độ rộng cố định cho dòng lệnh");
      add_gs_spin_double (ctx->iface, grp_font, "text-scaling-factor", "Tỷ lệ phóng chữ toàn hệ thống", "1.00 là kích thước chuẩn", 0.75, 2.00, 0.05, 2);

      {
        const char *const aa_lbls[] = { "Subpixel (Màn hình LCD/IPS sắc nét nhất)", "Chuẩn (Grayscale)", "Tắt" };
        const char *const aa_vals[] = { "rgba", "grayscale", "none" };
        add_gs_combo_fixed (ctx->iface, grp_font, "font-antialiasing", "Khử răng cưa chữ (Antialiasing)", "Làm mịn viền ký tự", aa_lbls, aa_vals, 3);
      }
      {
        const char *const ht_lbls[] = { "Nhẹ (Slight - Khuyên dùng)", "Vừa (Medium)", "Đầy đủ (Full)", "Tắt (None)" };
        const char *const ht_vals[] = { "slight", "medium", "full", "none" };
        add_gs_combo_fixed (ctx->iface, grp_font, "font-hinting", "Độ sắc nét phông chữ (Hinting)", "Căn chỉnh nét chữ theo lưới điểm ảnh", ht_lbls, ht_vals, 4);
      }
    }

  /* 3. Cửa sổ & Thanh tiêu đề */
  if (ctx->wm)
    {
      g_autofree char *cur_layout = g_settings_get_string (ctx->wm, "button-layout");
      const char *colon = cur_layout ? strchr (cur_layout, ':') : NULL;
      gboolean is_left = colon && cur_layout && (strstr (cur_layout, "close") < colon);
      gboolean has_min = cur_layout && strstr (cur_layout, "minimize") != NULL;
      gboolean has_max = cur_layout && strstr (cur_layout, "maximize") != NULL;
      GtkStringList *side_model;

      grp_win = ADW_PREFERENCES_GROUP (adw_preferences_group_new ());
      adw_preferences_group_set_title (grp_win, "Cửa sổ & Thanh tiêu đề");
      adw_preferences_page_add (ADW_PREFERENCES_PAGE (page), grp_win);

      ctx->updating_buttons = TRUE;

      side_model = gtk_string_list_new (NULL);
      gtk_string_list_append (side_model, "Bên trái (Phong cách macOS / Typhon)");
      gtk_string_list_append (side_model, "Bên phải (Phong cách Windows)");
      ctx->combo_side = ADW_COMBO_ROW (adw_combo_row_new ());
      adw_preferences_row_set_title (ADW_PREFERENCES_ROW (ctx->combo_side), "Vị trí nút điều khiển cửa sổ");
      adw_combo_row_set_model (ctx->combo_side, G_LIST_MODEL (side_model));
      adw_combo_row_set_selected (ctx->combo_side, is_left ? 0 : 1);
      adw_preferences_group_add (grp_win, GTK_WIDGET (ctx->combo_side));

      ctx->sw_min = ADW_SWITCH_ROW (adw_switch_row_new ());
      adw_preferences_row_set_title (ADW_PREFERENCES_ROW (ctx->sw_min), "Hiện nút Thu nhỏ (Minimize)");
      adw_switch_row_set_active (ctx->sw_min, has_min);
      adw_preferences_group_add (grp_win, GTK_WIDGET (ctx->sw_min));

      ctx->sw_max = ADW_SWITCH_ROW (adw_switch_row_new ());
      adw_preferences_row_set_title (ADW_PREFERENCES_ROW (ctx->sw_max), "Hiện nút Phóng to (Maximize)");
      adw_switch_row_set_active (ctx->sw_max, has_max);
      adw_preferences_group_add (grp_win, GTK_WIDGET (ctx->sw_max));

      ctx->updating_buttons = FALSE;
      g_signal_connect (ctx->combo_side, "notify::selected", G_CALLBACK (on_titlebar_btn_ui_changed), ctx);
      g_signal_connect (ctx->sw_min, "notify::active", G_CALLBACK (on_titlebar_btn_ui_changed), ctx);
      g_signal_connect (ctx->sw_max, "notify::active", G_CALLBACK (on_titlebar_btn_ui_changed), ctx);

      {
        const char *const act_lbls[] = { "Phóng to / Khôi phục", "Thu nhỏ", "Cuộn gọn", "Menu cửa sổ", "Không làm gì" };
        const char *const act_vals[] = { "toggle-maximize", "minimize", "toggle-shade", "menu", "none" };
        add_gs_combo_fixed (ctx->wm, grp_win, "action-double-click-titlebar", "Nhấp đúp thanh tiêu đề", "Hành động khi bấm đôi chuột trái", act_lbls, act_vals, 5);
        add_gs_combo_fixed (ctx->wm, grp_win, "action-middle-click-titlebar", "Bấm chuột giữa lên thanh tiêu đề", "Hành động khi bấm con lăn chuột", act_lbls, act_vals, 5);
      }
      {
        const char *const foc_lbls[] = { "Bấm chuột để chọn (Click)", "Rê chuột tự chọn (Sloppy)", "Theo con trỏ nghiêm ngặt (Mouse)" };
        const char *const foc_vals[] = { "click", "sloppy", "mouse" };
        add_gs_combo_fixed (ctx->wm, grp_win, "focus-mode", "Chế độ lấy tiêu điểm cửa sổ", "Cách chuyển cửa sổ đang hoạt động", foc_lbls, foc_vals, 3);
      }
      {
        const char *const mod_lbls[] = { "Phím Super (Win)", "Phím Alt" };
        const char *const mod_vals[] = { "<Super>", "<Alt>" };
        add_gs_combo_fixed (ctx->wm, grp_win, "mouse-button-modifier", "Phím giữ để kéo cửa sổ bất kỳ đâu", "Giữ phím này + kéo chuột trái để di chuyển cửa sổ", mod_lbls, mod_vals, 2);
      }
      if (ctx->mutter)
        {
          add_gs_switch (ctx->mutter, grp_win, "center-new-windows", "Luôn căn giữa cửa sổ mới mở", "Mở ứng dụng mới ngay chính giữa màn hình");
          add_gs_switch (ctx->mutter, grp_win, "attach-modal-dialogs", "Đính hộp thoại con vào cửa sổ chính", "Tắt để di chuyển hộp thoại con tự do");
        }
    }

  /* 4. Thanh Dock & Bộ khung chia cửa sổ */
  if (ctx->dock)
    {
      grp_dock = ADW_PREFERENCES_GROUP (adw_preferences_group_new ());
      adw_preferences_group_set_title (grp_dock, "Thanh Dock ứng dụng");
      adw_preferences_page_add (ADW_PREFERENCES_PAGE (page), grp_dock);

      {
        const char *const pos_lbls[] = { "Cạnh dưới (Bottom)", "Cạnh trái (Left)", "Cạnh phải (Right)" };
        const char *const pos_vals[] = { "BOTTOM", "LEFT", "RIGHT" };
        add_gs_combo_fixed (ctx->dock, grp_dock, "dock-position", "Vị trí thanh Dock", "Cạnh màn hình đặt thanh Dock", pos_lbls, pos_vals, 3);
      }
      add_gs_spin_int (ctx->dock, grp_dock, "dash-max-icon-size", "Kích thước biểu tượng trên Dock (px)", "Từ 24 đến 64 px", 24, 64, 4);
      add_gs_switch   (ctx->dock, grp_dock, "dock-fixed", "Luôn hiển thị thanh Dock", "Tắt để tự động ẩn thông minh khi cửa sổ đè lên");
      add_gs_switch   (ctx->dock, grp_dock, "extend-height", "Kéo dài Dock hết cạnh màn hình", "Tắt để để kiểu thanh nổi macOS");
      add_gs_switch   (ctx->dock, grp_dock, "show-trash", "Hiện biểu tượng Thùng rác trên Dock", "Hiển thị thùng rác ở cuối thanh Dock");
      add_gs_switch   (ctx->dock, grp_dock, "show-mounts", "Hiện USB & Ổ đĩa gắn ngoài trên Dock", "Tự hiện biểu tượng khi cắm USB");
    }

  if (ctx->tiling)
    {
      grp_tiling = ADW_PREFERENCES_GROUP (adw_preferences_group_new ());
      adw_preferences_group_set_title (grp_tiling, "Bộ khung chia cửa sổ (Window Tiling)");
      adw_preferences_group_set_description (grp_tiling, "Tính năng chia bố cục khung cửa sổ tích hợp sẵn trong hệ thống");
      adw_preferences_page_add (ADW_PREFERENCES_PAGE (page), grp_tiling);

      add_gs_spin_uint (ctx->tiling, grp_tiling, "inner-gaps", "Khoảng cách giữa các cửa sổ (px)", "Khe hở giữa hai cửa sổ ghép cạnh nhau", 0, 32, 2);
      add_gs_spin_uint (ctx->tiling, grp_tiling, "outer-gaps", "Khoảng cách với mép màn hình (px)", "Khe hở quanh viền màn hình", 0, 32, 2);
      add_gs_switch    (ctx->tiling, grp_tiling, "top-edge-maximize", "Kéo cửa sổ chạm đỉnh để phóng to", "Kéo lên mép trên cùng để toàn màn hình");
      add_gs_switch    (ctx->tiling, grp_tiling, "show-indicator", "Hiện nút bố cục khung trên thanh trạng thái", "Mặc định tắt cho gọn thanh trên cùng");
    }

  /* 5. Chuột, Bàn di chuột & Bàn phím nâng cao */
  grp_input = ADW_PREFERENCES_GROUP (adw_preferences_group_new ());
  adw_preferences_group_set_title (grp_input, "Chuột & Bàn phím nâng cao");
  adw_preferences_page_add (ADW_PREFERENCES_PAGE (page), grp_input);

  if (ctx->iface)
    {
      add_gs_switch (ctx->iface, grp_input, "gtk-enable-primary-paste", "Dán nhanh bằng nút chuột giữa", "Bôi đen văn bản rồi bấm con lăn chuột để dán");
      add_gs_switch (ctx->iface, grp_input, "locate-pointer", "Nhấn phím Ctrl để nháy vị trí con trỏ", "Giúp tìm nhanh chuột trên màn hình lớn");
    }
  if (ctx->mouse)
    {
      const char *const acc_lbls[] = { "Mặc định", "Thích ứng (Adaptive)", "Tắt gia tốc (Flat - Chơi game)" };
      const char *const acc_vals[] = { "default", "adaptive", "flat" };
      add_gs_combo_fixed (ctx->mouse, grp_input, "accel-profile", "Gia tốc con trỏ chuột", "Chế độ Flat giữ tốc độ chuột tuyến tính 1:1", acc_lbls, acc_vals, 3);
    }
  if (ctx->touchpad)
    {
      const char *const clk_lbls[] = { "Chạm 2 ngón = Chuột phải (Fingers)", "Góc dưới bên phải = Chuột phải (Areas)", "Mặc định" };
      const char *const clk_vals[] = { "fingers", "areas", "default" };
      add_gs_switch (ctx->touchpad, grp_input, "disable-while-typing", "Tự khóa bàn di chuột khi đang gõ phím", "Tránh chạm nhầm lòng bàn tay");
      add_gs_combo_fixed (ctx->touchpad, grp_input, "click-method", "Kiểu bấm chuột phải trên Touchpad", "Cách nhận diện bấm phải và bấm giữa", clk_lbls, clk_vals, 3);
    }
  if (ctx->inputs)
    add_gs_switch (ctx->inputs, grp_input, "show-all-sources", "Mở rộng toàn bộ bộ gõ & bố cục bàn phím hiếm", "Hiện thêm các biến thể bàn phím chuyên dụng");

  /* 6. Ứng dụng khởi động cùng máy (Startup Applications) */
  ctx->autostart_group = ADW_PREFERENCES_GROUP (adw_preferences_group_new ());
  adw_preferences_group_set_title (ctx->autostart_group, "Ứng dụng khởi động cùng máy");
  adw_preferences_group_set_description (ctx->autostart_group, "Các phần mềm tự động chạy nền khi bạn đăng nhập vào Typhon");
  {
    GtkWidget *add_btn = gtk_button_new_with_label ("+ Thêm ứng dụng");
    gtk_widget_add_css_class (add_btn, "flat");
    g_signal_connect (add_btn, "clicked", G_CALLBACK (on_open_add_startup_dialog), ctx);
    adw_preferences_group_set_header_suffix (ctx->autostart_group, add_btn);
  }
  adw_preferences_page_add (ADW_PREFERENCES_PAGE (page), ctx->autostart_group);
  rebuild_autostart_list (ctx);

  return page;
}
