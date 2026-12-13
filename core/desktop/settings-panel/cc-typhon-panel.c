/* Typhon page of Settings: health report and repairs.
 * All privileged work is done by the tyhelpd system service (io.typhon.Help1),
 * which asks for the password through polkit.
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#include "config.h"

#include <json-glib/json-glib.h>

#include "cc-typhon-panel.h"

#define HELP_NAME "io.typhon.Help1"
#define HELP_PATH "/io/typhon/Help1"
#define REPORT_TOOL "/usr/libexec/typhon/tyhelp-report"

struct _CcTyphonPanel
{
  CcPanel parent_instance;

  GDBusConnection *bus;
  AdwToastOverlay *toasts;
  AdwActionRow    *battery;
  AdwActionRow    *memory;
  AdwActionRow    *disk;
  AdwActionRow    *services;
  AdwActionRow    *packages;
  AdwActionRow    *adblock;
  guint            step;
};

G_DEFINE_TYPE (CcTyphonPanel, cc_typhon_panel, CC_TYPE_PANEL)

static void refresh (CcTyphonPanel *self);

static void
toast (CcTyphonPanel *self, const char *text)
{
  adw_toast_overlay_add_toast (self->toasts, adw_toast_new (text));
}

static void
on_diagnosed (GObject *source, GAsyncResult *result, gpointer user_data)
{
  g_autoptr(CcTyphonPanel) self = user_data;
  g_autoptr(GError) error = NULL;
  g_autoptr(GVariant) reply = NULL;
  g_autoptr(JsonParser) parser = json_parser_new ();
  g_autoptr(GString) failed = g_string_new (NULL);
  JsonObject *report;
  JsonArray *units;
  const char *json = NULL;

  reply = g_dbus_connection_call_finish (G_DBUS_CONNECTION (source), result, &error);
  if (reply)
    g_variant_get (reply, "(&s)", &json);
  if (!json || !json_parser_load_from_data (parser, json, -1, &error) ||
      !JSON_NODE_HOLDS_OBJECT (json_parser_get_root (parser)))
    {
      adw_action_row_set_subtitle (self->services, "Không đọc được chẩn đoán");
      if (error)
        g_warning ("Diagnose failed: %s", error->message);
      return;
    }
  report = json_node_get_object (json_parser_get_root (parser));

  if (json_object_has_member (report, "battery") &&
      JSON_NODE_HOLDS_OBJECT (json_object_get_member (report, "battery")))
    {
      JsonObject *battery = json_object_get_object_member (report, "battery");
      g_autoptr(GString) text = g_string_new (NULL);

      g_string_printf (text, "%" G_GINT64_FORMAT "%% (%s)",
                       json_object_get_int_member (battery, "percent"),
                       json_object_get_string_member_with_default (battery, "status", "?"));
      if (json_object_has_member (battery, "health_percent") &&
          !json_object_get_null_member (battery, "health_percent"))
        g_string_append_printf (text, " · dung lượng còn %" G_GINT64_FORMAT "%% so với lúc mới",
                                json_object_get_int_member (battery, "health_percent"));
      adw_action_row_set_subtitle (self->battery, text->str);
    }
  else
    adw_action_row_set_subtitle (self->battery, "Không có pin");

  adw_action_row_set_subtitle (self->memory,
                               json_object_get_string_member_with_default (report, "memory", "?"));
  adw_action_row_set_subtitle (self->disk,
                               json_object_get_string_member_with_default (report, "disk", "?"));
  adw_action_row_set_subtitle (self->packages,
                               json_object_get_boolean_member_with_default (report, "broken_packages", FALSE)
                               ? "Có gói cài dở, bấm Sửa gói phần mềm" : "Bình thường");

  units = json_object_get_array_member (report, "failed_units");
  for (guint i = 0; units && i < json_array_get_length (units); i++)
    g_string_append_printf (failed, "%s%s", i ? ", " : "", json_array_get_string_element (units, i));
  adw_action_row_set_subtitle (self->services, failed->len ? failed->str : "Không có dịch vụ lỗi");
}

static void
refresh (CcTyphonPanel *self)
{
  if (!self->bus)
    return;
  g_dbus_connection_call (self->bus, HELP_NAME, HELP_PATH, HELP_NAME, "Diagnose", NULL,
                          G_VARIANT_TYPE ("(s)"), G_DBUS_CALL_FLAGS_NONE, 20000,
                          cc_panel_get_cancellable (CC_PANEL (self)),
                          on_diagnosed, g_object_ref (self));
}

static void
on_repaired (GObject *source, GAsyncResult *result, gpointer user_data)
{
  GtkWidget *button = user_data;
  CcTyphonPanel *self = CC_TYPHON_PANEL (gtk_widget_get_ancestor (button, CC_TYPE_TYPHON_PANEL));
  g_autoptr(GError) error = NULL;
  g_autoptr(GVariant) reply = NULL;
  gint32 code = -1;

  reply = g_dbus_connection_call_finish (G_DBUS_CONNECTION (source), result, &error);
  if (reply)
    g_variant_get (reply, "(i&s)", &code, NULL);
  gtk_widget_set_sensitive (button, TRUE);

  if (self)
    {
      toast (self, code == 0 ? "Đã sửa xong" : "Chưa sửa được");
      refresh (self);
    }
  if (error)
    g_warning ("Repair failed: %s", error->message);
  g_object_unref (button);
}

static void
on_repair_clicked (GtkButton *button, CcTyphonPanel *self)
{
  const char *name = g_object_get_data (G_OBJECT (button), "repair");

  if (!self->bus)
    return;
  gtk_widget_set_sensitive (GTK_WIDGET (button), FALSE);
  /* No cancellable: closing the page must not abandon a running package repair. */
  g_dbus_connection_call (self->bus, HELP_NAME, HELP_PATH, HELP_NAME, "Repair",
                          g_variant_new ("(s)", name), G_VARIANT_TYPE ("(is)"),
                          G_DBUS_CALL_FLAGS_ALLOW_INTERACTIVE_AUTHORIZATION, 600000,
                          NULL, on_repaired, g_object_ref (button));
}

static void on_restart_clicked (GtkButton *button, CcTyphonPanel *self);
static void fix_next (GtkWidget *button);

/* "Fix everything": the three repairs one after another, then the user services. */
static const char *const all_repairs[] = { "packages", "network", "cleanup" };

static void
on_fix_step (GObject *source, GAsyncResult *result, gpointer user_data)
{
  GtkWidget *button = user_data;
  CcTyphonPanel *self = CC_TYPHON_PANEL (gtk_widget_get_ancestor (button, CC_TYPE_TYPHON_PANEL));
  g_autoptr(GError) error = NULL;
  g_autoptr(GVariant) reply = NULL;
  gint32 code = -1;

  reply = g_dbus_connection_call_finish (G_DBUS_CONNECTION (source), result, &error);
  if (reply)
    g_variant_get (reply, "(i&s)", &code, NULL);
  if (error)
    g_warning ("Repair failed: %s", error->message);

  if (!self || code != 0)
    {
      gtk_widget_set_sensitive (button, TRUE);
      if (self)
        {
          toast (self, "Chưa sửa được hết");
          refresh (self);
        }
      g_object_unref (button);
      return;
    }
  self->step++;
  fix_next (button);
  g_object_unref (button);
}

static void
fix_next (GtkWidget *button)
{
  CcTyphonPanel *self = CC_TYPHON_PANEL (gtk_widget_get_ancestor (button, CC_TYPE_TYPHON_PANEL));

  if (self->step >= G_N_ELEMENTS (all_repairs))
    {
      on_restart_clicked (NULL, self);
      gtk_widget_set_sensitive (button, TRUE);
      toast (self, "Đã sửa xong toàn bộ");
      refresh (self);
      return;
    }
  g_dbus_connection_call (self->bus, HELP_NAME, HELP_PATH, HELP_NAME, "Repair",
                          g_variant_new ("(s)", all_repairs[self->step]), G_VARIANT_TYPE ("(is)"),
                          G_DBUS_CALL_FLAGS_ALLOW_INTERACTIVE_AUTHORIZATION, 600000,
                          NULL, on_fix_step, g_object_ref (button));
}

static void
on_fix_all_clicked (GtkButton *button, CcTyphonPanel *self)
{
  if (!self->bus)
    return;
  gtk_widget_set_sensitive (GTK_WIDGET (button), FALSE);
  self->step = 0;
  fix_next (GTK_WIDGET (button));
}

static void
on_rescan_clicked (GtkButton *button, CcTyphonPanel *self)
{
  refresh (self);
  toast (self, "Đang quét lại");
}

static void
update_adblock (CcTyphonPanel *self)
{
  g_autofree char *output = NULL;
  gboolean on = FALSE;

  if (g_spawn_command_line_sync ("resolvectl status", &output, NULL, NULL, NULL) && output)
    on = strstr (output, "94.140.14.14") != NULL || strstr (output, "adguard") != NULL;
  adw_action_row_set_subtitle (self->adblock, on ? "Đang bật" : "Chưa bật");
}

static void
on_restart_clicked (GtkButton *button, CcTyphonPanel *self)
{
  const char *units[] = { "airdrop-byhand.service", "isled.service", "typhon-powerd.service" };

  for (guint i = 0; i < G_N_ELEMENTS (units); i++)
    {
      g_autoptr(GError) error = NULL;
      g_autoptr(GSubprocess) process = NULL;

      /* try-restart leaves units that are not running or not installed alone. */
      process = g_subprocess_new (G_SUBPROCESS_FLAGS_STDERR_SILENCE, &error,
                                  "systemctl", "--user", "try-restart", units[i], NULL);
      if (!process)
        g_warning ("Restart failed: %s", error->message);
    }
  toast (self, "Đã khởi động lại dịch vụ Typhon");
}

static void
on_report_ready (GObject *source, GAsyncResult *result, gpointer user_data)
{
  g_autoptr(CcTyphonPanel) self = user_data;
  g_autoptr(GError) error = NULL;
  g_autofree char *output = NULL;

  if (!g_subprocess_communicate_utf8_finish (G_SUBPROCESS (source), result, &output, NULL, &error) || !output)
    {
      toast (self, "Không tạo được báo cáo");
      return;
    }
  gdk_clipboard_set_text (gtk_widget_get_clipboard (GTK_WIDGET (self)), output);
  toast (self, "Đã chép báo cáo (đã ẩn thông tin riêng). Máy không gửi gì đi.");
}

static void
on_report_clicked (GtkButton *button, CcTyphonPanel *self)
{
  g_autoptr(GError) error = NULL;
  g_autoptr(GSubprocess) process = NULL;

  process = g_subprocess_new (G_SUBPROCESS_FLAGS_STDOUT_PIPE, &error, REPORT_TOOL, "preview", NULL);
  if (!process)
    {
      toast (self, "Không tạo được báo cáo");
      return;
    }
  g_subprocess_communicate_utf8_async (process, NULL, cc_panel_get_cancellable (CC_PANEL (self)),
                                       on_report_ready, g_object_ref (self));
}

static AdwActionRow *
add_row (AdwPreferencesGroup *group, const char *title, const char *subtitle)
{
  AdwActionRow *row = ADW_ACTION_ROW (adw_action_row_new ());

  adw_preferences_row_set_use_markup (ADW_PREFERENCES_ROW (row), FALSE);
  adw_preferences_row_set_title (ADW_PREFERENCES_ROW (row), title);
  adw_action_row_set_subtitle (row, subtitle);
  adw_preferences_group_add (group, GTK_WIDGET (row));
  return row;
}

static GtkWidget *
add_action (CcTyphonPanel *self, AdwPreferencesGroup *group, const char *title,
            const char *subtitle, const char *label, GCallback callback)
{
  AdwActionRow *row = add_row (group, title, subtitle);
  GtkWidget *button = gtk_button_new_with_label (label);

  gtk_widget_set_valign (button, GTK_ALIGN_CENTER);
  adw_action_row_add_suffix (row, button);
  g_signal_connect (button, "clicked", callback, self);
  return button;
}

static void
add_repair (CcTyphonPanel *self, AdwPreferencesGroup *group, const char *name,
            const char *title, const char *subtitle)
{
  GtkWidget *button = add_action (self, group, title, subtitle, "Sửa", G_CALLBACK (on_repair_clicked));

  g_object_set_data (G_OBJECT (button), "repair", (gpointer) name);
}

static AdwPreferencesGroup *
add_group (GtkWidget *page, const char *title)
{
  AdwPreferencesGroup *group = ADW_PREFERENCES_GROUP (adw_preferences_group_new ());

  adw_preferences_group_set_title (group, title);
  adw_preferences_page_add (ADW_PREFERENCES_PAGE (page), group);
  return group;
}

/* ShareByHand: the bar at the top of the screen (a shell extension with the
 * isled helper) and file sharing with phones (airdrop-byhand). */
#define ISLAND_UUID "sharebyhand@typhon.os"

static void
run (const char *const *argv)
{
  g_autoptr(GError) error = NULL;
  g_autoptr(GSubprocess) process = g_subprocess_newv (argv, G_SUBPROCESS_FLAGS_STDERR_SILENCE, &error);

  if (!process)
    g_warning ("%s failed: %s", argv[0], error->message);
}

static gboolean
island_enabled (void)
{
  GSettingsSchemaSource *source = g_settings_schema_source_get_default ();
  g_autoptr(GSettingsSchema) schema = g_settings_schema_source_lookup (source, "org.gnome.shell", TRUE);
  g_autoptr(GSettings) shell = NULL;
  g_auto(GStrv) enabled = NULL;

  if (!schema)
    return FALSE;
  shell = g_settings_new ("org.gnome.shell");
  enabled = g_settings_get_strv (shell, "enabled-extensions");
  return g_strv_contains ((const char *const *) enabled, ISLAND_UUID);
}

static gboolean
unit_enabled (const char *unit)
{
  const char *argv[] = { "systemctl", "--user", "--quiet", "is-enabled", unit, NULL };
  int status = 1;

  if (!g_spawn_sync (NULL, (char **) argv, NULL, G_SPAWN_SEARCH_PATH, NULL, NULL, NULL, NULL, &status, NULL))
    return FALSE;
  return g_spawn_check_wait_status (status, NULL);
}

static void
on_island_toggled (AdwSwitchRow *row)
{
  gboolean on = adw_switch_row_get_active (row);
  const char *extension[] = { "gnome-extensions", on ? "enable" : "disable", ISLAND_UUID, NULL };
  const char *helper[] = { "systemctl", "--user", on ? "enable" : "disable", "--now", "isled.service", NULL };

  run (extension);
  run (helper);
}

static void
on_sharing_toggled (AdwSwitchRow *row)
{
  gboolean on = adw_switch_row_get_active (row);
  const char *unit[] = { "systemctl", "--user", on ? "enable" : "disable", "--now", "airdrop-byhand.service", NULL };

  run (unit);
}

static void
on_island_options_clicked (GtkButton *button, CcTyphonPanel *self)
{
  const char *argv[] = { "gnome-extensions", "prefs", ISLAND_UUID, NULL };

  run (argv);
}

static void
add_switch (AdwPreferencesGroup *group, const char *title, const char *subtitle,
            gboolean active, GCallback callback)
{
  AdwSwitchRow *row = ADW_SWITCH_ROW (adw_switch_row_new ());

  adw_preferences_row_set_title (ADW_PREFERENCES_ROW (row), title);
  adw_action_row_set_subtitle (ADW_ACTION_ROW (row), subtitle);
  adw_switch_row_set_active (row, active);
  /* Connected after set_active, so showing the state changes nothing. */
  g_signal_connect (row, "notify::active", callback, NULL);
  adw_preferences_group_add (group, GTK_WIDGET (row));
}

/* Settings and pairings come from the sharing service itself (io.typhon.Share1, session bus). */
#define SHARE_NAME "io.typhon.Share1"
#define SHARE_PATH "/io/typhon/Share1"

static GVariant *
share_call (const char *interface, const char *method, GVariant *args, const char *reply)
{
  g_autoptr(GDBusConnection) session = g_bus_get_sync (G_BUS_TYPE_SESSION, NULL, NULL);
  g_autoptr(GError) error = NULL;
  GVariant *result;

  if (!session)
    {
      g_clear_pointer (&args, g_variant_unref);
      return NULL;
    }
  result = g_dbus_connection_call_sync (session, SHARE_NAME, SHARE_PATH, interface, method, args,
                                        G_VARIANT_TYPE (reply), G_DBUS_CALL_FLAGS_NONE, 2000,
                                        NULL, &error);
  if (!result)
    g_warning ("%s failed: %s", method, error->message);
  return result;
}

static void
on_lan_toggled (AdwSwitchRow *row)
{
  g_autoptr(GVariant) reply =
    share_call ("org.freedesktop.DBus.Properties", "Set",
                g_variant_new ("(ssv)", SHARE_NAME, "LanEnabled",
                               g_variant_new_boolean (adw_switch_row_get_active (row))),
                "()");
}

static void
on_forget_clicked (GtkButton *button, AdwExpanderRow *list)
{
  const char *code = g_object_get_data (G_OBJECT (button), "code");
  g_autoptr(GVariant) reply = share_call (SHARE_NAME, "ForgetDevice", g_variant_new ("(s)", code), "(u)");

  if (reply)
    adw_expander_row_remove (list, gtk_widget_get_ancestor (GTK_WIDGET (button), ADW_TYPE_ACTION_ROW));
}

/* Nothing is shown when the sharing service is not running: there is nothing it could change. */
static void
add_sharing_rows (AdwPreferencesGroup *group)
{
  g_autoptr(GVariant) lan =
    share_call ("org.freedesktop.DBus.Properties", "Get",
                g_variant_new ("(ss)", SHARE_NAME, "LanEnabled"), "(v)");
  g_autoptr(GVariant) devices = NULL;
  g_autoptr(GVariant) value = NULL;
  g_autoptr(GVariantIter) iter = NULL;
  AdwExpanderRow *list;
  const char *code, *address;
  guint64 paired;

  if (!lan)
    return;
  g_variant_get (lan, "(v)", &value);
  add_switch (group, "Cho phép qua Wi-Fi", "Tắt thì chỉ gửi nhận qua cáp USB",
              g_variant_get_boolean (value), G_CALLBACK (on_lan_toggled));

  list = ADW_EXPANDER_ROW (adw_expander_row_new ());
  adw_preferences_row_set_title (ADW_PREFERENCES_ROW (list), "Thiết bị đã ghép đôi");
  adw_preferences_group_add (group, GTK_WIDGET (list));
  devices = share_call (SHARE_NAME, "ListDevices", NULL, "(a(sst))");
  if (!devices)
    return;
  g_variant_get (devices, "(a(sst))", &iter);
  adw_expander_row_set_subtitle (list, g_variant_iter_n_children (iter) ? "" : "Chưa có thiết bị nào");
  while (g_variant_iter_next (iter, "(&s&st)", &code, &address, &paired))
    {
      AdwActionRow *row = ADW_ACTION_ROW (adw_action_row_new ());
      GtkWidget *forget = gtk_button_new_with_label ("Quên");

      adw_preferences_row_set_use_markup (ADW_PREFERENCES_ROW (row), FALSE);
      adw_preferences_row_set_title (ADW_PREFERENCES_ROW (row), code);
      adw_action_row_set_subtitle (row, address);
      gtk_widget_set_valign (forget, GTK_ALIGN_CENTER);
      g_object_set_data_full (G_OBJECT (forget), "code", g_strdup (code), g_free);
      g_signal_connect (forget, "clicked", G_CALLBACK (on_forget_clicked), list);
      adw_action_row_add_suffix (row, forget);
      adw_expander_row_add_row (list, GTK_WIDGET (row));
    }
}

static void
cc_typhon_panel_dispose (GObject *object)
{
  g_clear_object (&CC_TYPHON_PANEL (object)->bus);
  G_OBJECT_CLASS (cc_typhon_panel_parent_class)->dispose (object);
}

static void
cc_typhon_panel_class_init (CcTyphonPanelClass *klass)
{
  G_OBJECT_CLASS (klass)->dispose = cc_typhon_panel_dispose;
}

static void
cc_typhon_panel_init (CcTyphonPanel *self)
{
  g_autoptr(GError) error = NULL;
  GtkWidget *view = adw_toolbar_view_new ();
  GtkWidget *page = adw_preferences_page_new ();
  AdwPreferencesGroup *group;

  adw_toolbar_view_add_top_bar (ADW_TOOLBAR_VIEW (view), adw_header_bar_new ());
  self->toasts = ADW_TOAST_OVERLAY (adw_toast_overlay_new ());
  adw_toast_overlay_set_child (self->toasts, page);
  adw_toolbar_view_set_content (ADW_TOOLBAR_VIEW (view), GTK_WIDGET (self->toasts));
  adw_navigation_page_set_child (ADW_NAVIGATION_PAGE (self), view);

  group = add_group (page, "Tình trạng máy");
  self->battery = add_row (group, "Pin", "Đang đọc…");
  self->memory = add_row (group, "Bộ nhớ", "Đang đọc…");
  self->disk = add_row (group, "Ổ đĩa", "Đang đọc…");
  self->services = add_row (group, "Dịch vụ", "Đang đọc…");
  self->packages = add_row (group, "Gói phần mềm", "Đang đọc…");

  self->adblock = add_row (group, "Chặn quảng cáo (DNS)", "");
  update_adblock (self);
  add_action (self, group, "Quét lại", "Đọc lại tình trạng máy", "Quét", G_CALLBACK (on_rescan_clicked));

  group = add_group (page, "Sửa lỗi");
  add_action (self, group, "Tự động sửa toàn bộ", "Chạy lần lượt mọi mục bên dưới",
              "Sửa tất cả", G_CALLBACK (on_fix_all_clicked));
  add_repair (self, group, "packages", "Sửa gói phần mềm", "Hoàn tất các gói cài dở");
  add_repair (self, group, "network", "Khôi phục mạng", "Khởi động lại Wi-Fi và phân giải tên miền");
  add_repair (self, group, "cleanup", "Dọn dẹp", "Xoá bộ nhớ đệm và nhật ký cũ");
  add_action (self, group, "Dịch vụ Typhon", "Khởi động lại ShareByHand và quản lý pin",
              "Khởi động lại", G_CALLBACK (on_restart_clicked));

  group = add_group (page, "ShareByHand");
  add_switch (group, "Thanh ShareByHand", "Thanh thông báo và điều khiển ở đỉnh màn hình",
              island_enabled (), G_CALLBACK (on_island_toggled));
  add_switch (group, "Chia sẻ tệp", "Gửi và nhận tệp với máy khác",
              unit_enabled ("airdrop-byhand.service"), G_CALLBACK (on_sharing_toggled));
  add_sharing_rows (group);
  add_action (self, group, "Tuỳ chỉnh", "Giao diện và tiện ích của ShareByHand",
              "Mở", G_CALLBACK (on_island_options_clicked));

  group = add_group (page, "Báo lỗi");
  add_action (self, group, "Báo cáo chẩn đoán", "Tạo báo cáo đã ẩn thông tin riêng để bạn tự gửi",
              "Sao chép", G_CALLBACK (on_report_clicked));

  self->bus = g_bus_get_sync (G_BUS_TYPE_SYSTEM, NULL, &error);
  if (!self->bus)
    g_warning ("No system bus: %s", error->message);
  refresh (self);
}
