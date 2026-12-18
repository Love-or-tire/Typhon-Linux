/* Typhon page of Settings: health report and repairs.
 * All privileged work is done by the tyhelpd system service (io.typhon.Help1),
 * which asks for the password through polkit.
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#include "config.h"

#include <json-glib/json-glib.h>

#include "cc-typhon-panel.h"
#include "cc-typhon-island.h"
#include "cc-typhon-tweaks.h"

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

  self->adblock = add_row (group, "Chặn quảng cáo toàn hệ thống (AdGuard DNS)", "");
  update_adblock (self);
  add_action (self, group, "Quét lại", "Đọc lại tình trạng phần cứng và dịch vụ", "Quét", G_CALLBACK (on_rescan_clicked));

  group = add_group (page, "Sửa lỗi tự động");
  add_action (self, group, "Tự động sửa toàn bộ", "Chạy lần lượt mọi mục bên dưới",
              "Sửa tất cả", G_CALLBACK (on_fix_all_clicked));
  add_repair (self, group, "packages", "Sửa gói phần mềm", "Hoàn tất các gói cài dở");
  add_repair (self, group, "network", "Khôi phục mạng", "Khởi động lại Wi-Fi và phân giải tên miền");
  add_repair (self, group, "cleanup", "Dọn dẹp hệ thống", "Xoá bộ nhớ đệm và nhật ký cũ");
  add_action (self, group, "Dịch vụ Typhon", "Khởi động lại Dynamic Island, Share ByHand và quản lý pin",
              "Khởi động lại", G_CALLBACK (on_restart_clicked));

  group = add_group (page, "Báo lỗi");
  add_action (self, group, "Báo cáo chẩn đoán", "Tạo báo cáo đã ẩn thông tin riêng để bạn tự gửi",
              "Sao chép", G_CALLBACK (on_report_clicked));

  self->bus = g_bus_get_sync (G_BUS_TYPE_SYSTEM, NULL, &error);
  if (!self->bus)
    g_warning ("No system bus: %s", error->message);
  refresh (self);
}

/* ── Dedicated Dynamic Island Panel ──────────────────────────────────────── */

struct _CcDynamicIslandPanel
{
  CcPanel parent_instance;
};

G_DEFINE_TYPE (CcDynamicIslandPanel, cc_dynamic_island_panel, CC_TYPE_PANEL)

static void
cc_dynamic_island_panel_class_init (CcDynamicIslandPanelClass *klass)
{
}

static void
cc_dynamic_island_panel_init (CcDynamicIslandPanel *self)
{
  GtkWidget *view = adw_toolbar_view_new ();
  AdwToastOverlay *toasts = ADW_TOAST_OVERLAY (adw_toast_overlay_new ());
  GtkWidget *page = cc_typhon_build_island_page (toasts);

  adw_toolbar_view_add_top_bar (ADW_TOOLBAR_VIEW (view), adw_header_bar_new ());
  adw_toast_overlay_set_child (toasts, page);
  adw_toolbar_view_set_content (ADW_TOOLBAR_VIEW (view), GTK_WIDGET (toasts));
  adw_navigation_page_set_child (ADW_NAVIGATION_PAGE (self), view);
}

/* ── Dedicated Tweaks Panel ──────────────────────────────────────────────── */

struct _CcTweaksPanel
{
  CcPanel parent_instance;
};

G_DEFINE_TYPE (CcTweaksPanel, cc_tweaks_panel, CC_TYPE_PANEL)

static void
cc_tweaks_panel_class_init (CcTweaksPanelClass *klass)
{
}

static void
cc_tweaks_panel_init (CcTweaksPanel *self)
{
  GtkWidget *view = adw_toolbar_view_new ();
  AdwToastOverlay *toasts = ADW_TOAST_OVERLAY (adw_toast_overlay_new ());
  GtkWidget *page = cc_typhon_build_tweaks_page (toasts);

  adw_toolbar_view_add_top_bar (ADW_TOOLBAR_VIEW (view), adw_header_bar_new ());
  adw_toast_overlay_set_child (toasts, page);
  adw_toolbar_view_set_content (ADW_TOOLBAR_VIEW (view), GTK_WIDGET (toasts));
  adw_navigation_page_set_child (ADW_NAVIGATION_PAGE (self), view);
}
