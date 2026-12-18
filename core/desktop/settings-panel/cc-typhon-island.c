/* Dynamic Island & Share ByHand integrated settings page for Typhon Settings.
 * Replaces the standalone typhon-island-settings application.
 *
 * SPDX-License-Identifier: GPL-2.0-or-later
 */
#include "config.h"

#include <json-glib/json-glib.h>

#include "cc-typhon-island.h"

#define ISLE_UUID      "isle@zickrian.github.io"
#define SHARE_EXT_UUID "sharebyhand@typhon.os"
#define ISLE_SCHEMA    "org.gnome.shell.extensions.isle"
#define SHARE_NAME     "io.typhon.Share1"
#define SHARE_PATH     "/io/typhon/Share1"

typedef struct
{
  AdwToastOverlay *toasts;
  GSettings       *isle;
  AdwActionRow    *share_status_row;
  char            *cfg_path;
} IslandCtx;

static void
island_ctx_free (gpointer data)
{
  IslandCtx *ctx = data;
  if (!ctx)
    return;
  g_clear_object (&ctx->isle);
  g_free (ctx->cfg_path);
  g_free (ctx);
}

static void
show_toast (IslandCtx *ctx, const char *msg)
{
  if (ctx && ctx->toasts)
    adw_toast_overlay_add_toast (ctx->toasts, adw_toast_new (msg));
}

static void
spawn_quiet (const char *const *argv)
{
  g_autoptr(GError) error = NULL;
  g_autoptr(GSubprocess) proc = g_subprocess_newv (argv, G_SUBPROCESS_FLAGS_STDERR_SILENCE | G_SUBPROCESS_FLAGS_STDOUT_SILENCE, &error);
  if (!proc && error)
    g_warning ("spawn %s failed: %s", argv[0], error->message);
}

static GSettings *
open_isle_settings (void)
{
  GSettingsSchemaSource *def = g_settings_schema_source_get_default ();
  g_autoptr(GSettingsSchema) schema = NULL;

  if (def)
    schema = g_settings_schema_source_lookup (def, ISLE_SCHEMA, TRUE);

  if (!schema)
    {
      const char *dirs[] = {
        "/usr/share/gnome-shell/extensions/isle@zickrian.github.io/schemas",
        "/usr/share/typhon/core/airdrop/schemas",
        NULL
      };
      for (int i = 0; dirs[i] && !schema; i++)
        {
          if (g_file_test (dirs[i], G_FILE_TEST_IS_DIR))
            {
              g_autoptr(GSettingsSchemaSource) src =
                g_settings_schema_source_new_from_directory (dirs[i], def, FALSE, NULL);
              if (src)
                schema = g_settings_schema_source_lookup (src, ISLE_SCHEMA, TRUE);
            }
        }
    }

  return schema ? g_settings_new_full (schema, NULL, NULL) : NULL;
}

static gboolean
has_key (GSettings *settings, const char *key)
{
  g_autoptr(GSettingsSchema) schema = NULL;
  if (!settings)
    return FALSE;
  g_object_get (settings, "settings-schema", &schema, NULL);
  return schema && g_settings_schema_has_key (schema, key);
}

static gboolean
extension_is_enabled (const char *uuid)
{
  GSettingsSchemaSource *source = g_settings_schema_source_get_default ();
  g_autoptr(GSettingsSchema) schema = source ? g_settings_schema_source_lookup (source, "org.gnome.shell", TRUE) : NULL;
  g_autoptr(GSettings) shell = NULL;
  g_auto(GStrv) enabled = NULL;

  if (!schema)
    return FALSE;
  shell = g_settings_new ("org.gnome.shell");
  enabled = g_settings_get_strv (shell, "enabled-extensions");
  return enabled && g_strv_contains ((const char *const *) enabled, uuid);
}

static void
on_isle_master_toggled (AdwSwitchRow *row, GParamSpec *pspec, gpointer user_data)
{
  gboolean on = adw_switch_row_get_active (row);
  const char *ext_cmd[] = { "gnome-extensions", on ? "enable" : "disable", ISLE_UUID, NULL };
  const char *svc_cmd[] = { "systemctl", "--user", on ? "enable" : "disable", "--now", "isled.service", NULL };
  spawn_quiet (ext_cmd);
  spawn_quiet (svc_cmd);
}

static void
bind_bool_row (GSettings *gs, AdwPreferencesGroup *group,
               const char *key, const char *title, const char *subtitle)
{
  AdwSwitchRow *row;
  if (!has_key (gs, key))
    return;
  row = ADW_SWITCH_ROW (adw_switch_row_new ());
  adw_preferences_row_set_title (ADW_PREFERENCES_ROW (row), title);
  adw_action_row_set_subtitle (ADW_ACTION_ROW (row), subtitle);
  g_settings_bind (gs, key, row, "active", G_SETTINGS_BIND_DEFAULT);
  adw_preferences_group_add (group, GTK_WIDGET (row));
}

typedef struct
{
  GSettings   *gs;
  char        *key;
  const char **values;
  guint        n_values;
} ComboBind;

static void
combo_bind_free (gpointer data)
{
  ComboBind *cb = data;
  if (!cb)
    return;
  g_clear_object (&cb->gs);
  g_free (cb->key);
  g_free (cb);
}

static void
on_combo_selected (AdwComboRow *row, GParamSpec *pspec, gpointer user_data)
{
  ComboBind *cb = user_data;
  guint idx = adw_combo_row_get_selected (row);
  if (idx < cb->n_values)
    g_settings_set_string (cb->gs, cb->key, cb->values[idx]);
}

static void
add_string_combo (GSettings *gs, AdwPreferencesGroup *group,
                  const char *key, const char *title, const char *subtitle,
                  const char *const *labels, const char **values, guint count)
{
  AdwComboRow *row;
  GtkStringList *list;
  g_autofree char *cur = NULL;
  guint selected = 0;
  ComboBind *cb;

  if (!has_key (gs, key))
    return;

  list = gtk_string_list_new (NULL);
  cur = g_settings_get_string (gs, key);
  for (guint i = 0; i < count; i++)
    {
      gtk_string_list_append (list, labels[i]);
      if (g_strcmp0 (cur, values[i]) == 0)
        selected = i;
    }

  row = ADW_COMBO_ROW (adw_combo_row_new ());
  adw_preferences_row_set_title (ADW_PREFERENCES_ROW (row), title);
  adw_action_row_set_subtitle (ADW_ACTION_ROW (row), subtitle);
  adw_combo_row_set_model (row, G_LIST_MODEL (list));
  adw_combo_row_set_selected (row, selected);

  cb = g_new0 (ComboBind, 1);
  cb->gs = g_object_ref (gs);
  cb->key = g_strdup (key);
  cb->values = values;
  cb->n_values = count;

  g_signal_connect_data (row, "notify::selected", G_CALLBACK (on_combo_selected),
                         cb, (GClosureNotify) combo_bind_free, 0);
  adw_preferences_group_add (group, GTK_WIDGET (row));
}

static void
add_int_spin (GSettings *gs, AdwPreferencesGroup *group,
              const char *key, const char *title, const char *subtitle,
              double min_v, double max_v, double step_v)
{
  AdwSpinRow *row;
  GtkAdjustment *adj;

  if (!has_key (gs, key))
    return;

  adj = gtk_adjustment_new (g_settings_get_int (gs, key), min_v, max_v, step_v, step_v * 2, 0);
  row = ADW_SPIN_ROW (adw_spin_row_new (adj, step_v, 0));
  adw_preferences_row_set_title (ADW_PREFERENCES_ROW (row), title);
  adw_action_row_set_subtitle (ADW_ACTION_ROW (row), subtitle);
  g_settings_bind (gs, key, adj, "value", G_SETTINGS_BIND_DEFAULT);
  adw_preferences_group_add (group, GTK_WIDGET (row));
}

static void
on_open_full_isle_prefs (GtkButton *btn, gpointer user_data)
{
  const char *argv[] = { "gnome-extensions", "prefs", ISLE_UUID, NULL };
  spawn_quiet (argv);
}

/* ── Share ByHand JSON & HTTP / D-Bus management ─────────────────────────── */

static JsonObject *
load_airdrop_json (const char *path)
{
  g_autoptr(JsonParser) parser = json_parser_new ();
  JsonObject *obj = NULL;

  if (g_file_test (path, G_FILE_TEST_EXISTS) &&
      json_parser_load_from_file (parser, path, NULL) &&
      JSON_NODE_HOLDS_OBJECT (json_parser_get_root (parser)))
    {
      obj = json_object_ref (json_node_get_object (json_parser_get_root (parser)));
    }
  else
    {
      obj = json_object_new ();
    }

  if (!json_object_has_member (obj, "enabled"))
    json_object_set_boolean_member (obj, "enabled", TRUE);
  if (!json_object_has_member (obj, "lan_enabled"))
    json_object_set_boolean_member (obj, "lan_enabled", TRUE);
  if (!json_object_has_member (obj, "require_pairing"))
    json_object_set_boolean_member (obj, "require_pairing", TRUE);
  if (!json_object_has_member (obj, "auto_clipboard_cam"))
    json_object_set_boolean_member (obj, "auto_clipboard_cam", TRUE);
  if (!json_object_has_member (obj, "auto_open_images"))
    json_object_set_boolean_member (obj, "auto_open_images", TRUE);
  if (!json_object_has_member (obj, "cam_timeout_secs"))
    json_object_set_int_member (obj, "cam_timeout_secs", 30);
  if (!json_object_has_member (obj, "device_name"))
    json_object_set_string_member (obj, "device_name", g_get_host_name ());
  if (!json_object_has_member (obj, "inbox_dir"))
    {
      g_autofree char *def_inbox = g_build_filename (g_get_home_dir (), "Downloads", "AirDrop ByHand", NULL);
      json_object_set_string_member (obj, "inbox_dir", def_inbox);
    }
  return obj;
}

static void
save_airdrop_json (const char *path, JsonObject *obj)
{
  g_autoptr(JsonGenerator) gen = json_generator_new ();
  g_autoptr(JsonNode) root = json_node_new (JSON_NODE_OBJECT);
  g_autofree char *dir = g_path_get_dirname (path);

  g_mkdir_with_parents (dir, 0755);
  json_node_set_object (root, obj);
  json_generator_set_root (gen, root);
  json_generator_set_pretty (gen, TRUE);
  json_generator_to_file (gen, path, NULL);
}

static GVariant *
share_dbus_call (const char *iface, const char *method, GVariant *args, const char *reply_type)
{
  g_autoptr(GDBusConnection) session = g_bus_get_sync (G_BUS_TYPE_SESSION, NULL, NULL);
  if (!session)
    {
      if (args)
        g_variant_unref (args);
      return NULL;
    }
  return g_dbus_connection_call_sync (session, SHARE_NAME, SHARE_PATH, iface, method, args,
                                      reply_type ? G_VARIANT_TYPE (reply_type) : NULL,
                                      G_DBUS_CALL_FLAGS_NONE, 1500, NULL, NULL);
}

static void
refresh_share_status (IslandCtx *ctx)
{
  g_autofree char *out = NULL;
  const char *argv[] = { "curl", "-fsS", "--max-time", "1", "http://127.0.0.1:5890/api/status", NULL };

  if (!ctx || !ctx->share_status_row)
    return;

  if (g_spawn_sync (NULL, (char **) argv, NULL, G_SPAWN_SEARCH_PATH | G_SPAWN_STDERR_TO_DEV_NULL,
                    NULL, NULL, &out, NULL, NULL, NULL) && out && *out)
    {
      g_autoptr(JsonParser) p = json_parser_new ();
      if (json_parser_load_from_data (p, out, -1, NULL) &&
          JSON_NODE_HOLDS_OBJECT (json_parser_get_root (p)))
        {
          JsonObject *o = json_node_get_object (json_parser_get_root (p));
          g_autofree char *txt = g_strdup_printf (
            "Đang chạy • Thiết bị: %s • IP LAN: %s:5890 • Chế độ: %s",
            json_object_get_string_member_with_default (o, "pc", "Typhon"),
            json_object_get_string_member_with_default (o, "ip", "127.0.0.1"),
            json_object_get_string_member_with_default (o, "mode", "LAN"));
          adw_action_row_set_subtitle (ctx->share_status_row, txt);
          return;
        }
    }
  adw_action_row_set_subtitle (ctx->share_status_row, "Dịch vụ Share ByHand đang nghỉ hoặc chưa bật cổng 5890");
}

static void
on_test_gesture_clicked (GtkButton *btn, gpointer user_data)
{
  IslandCtx *ctx = user_data;
  const char *argv[] = { "curl", "-fsS", "--max-time", "2", "-X", "POST", "http://127.0.0.1:5890/api/pc-start-send", NULL };
  spawn_quiet (argv);
  show_toast (ctx, "Đã bật camera cử chỉ tay (giơ 5 ngón → nắm tay để gửi)");
}

static void
on_stop_cam_clicked (GtkButton *btn, gpointer user_data)
{
  IslandCtx *ctx = user_data;
  const char *argv[] = { "curl", "-fsS", "--max-time", "2", "-X", "POST", "http://127.0.0.1:5890/api/pc-stop-cam", NULL };
  spawn_quiet (argv);
  show_toast (ctx, "Đã tắt camera cử chỉ");
  refresh_share_status (ctx);
}

static void
on_refresh_share_clicked (GtkButton *btn, gpointer user_data)
{
  IslandCtx *ctx = user_data;
  refresh_share_status (ctx);
  show_toast (ctx, "Đã cập nhật trạng thái Share ByHand");
}

static void
on_cfg_bool_toggled (AdwSwitchRow *row, GParamSpec *pspec, gpointer user_data)
{
  IslandCtx *ctx = user_data;
  const char *key = g_object_get_data (G_OBJECT (row), "cfg-key");
  gboolean val = adw_switch_row_get_active (row);
  JsonObject *obj = load_airdrop_json (ctx->cfg_path);

  json_object_set_boolean_member (obj, key, val);
  save_airdrop_json (ctx->cfg_path, obj);
  json_object_unref (obj);

  if (g_strcmp0 (key, "enabled") == 0)
    {
      const char *svc[] = { "systemctl", "--user", val ? "enable" : "disable", "--now", "airdrop-byhand.service", NULL };
      const char *ext[] = { "gnome-extensions", val ? "enable" : "disable", SHARE_EXT_UUID, NULL };
      spawn_quiet (svc);
      spawn_quiet (ext);
      refresh_share_status (ctx);
    }
  else if (g_strcmp0 (key, "lan_enabled") == 0)
    {
      g_autoptr(GVariant) r = share_dbus_call ("org.freedesktop.DBus.Properties", "Set",
                                               g_variant_new ("(ssv)", SHARE_NAME, "LanEnabled", g_variant_new_boolean (val)),
                                               "()");
    }
}

static void
add_cfg_switch (IslandCtx *ctx, AdwPreferencesGroup *group, JsonObject *cfg,
                const char *key, const char *title, const char *subtitle)
{
  AdwSwitchRow *row = ADW_SWITCH_ROW (adw_switch_row_new ());
  adw_preferences_row_set_title (ADW_PREFERENCES_ROW (row), title);
  adw_action_row_set_subtitle (ADW_ACTION_ROW (row), subtitle);
  adw_switch_row_set_active (row, json_object_get_boolean_member_with_default (cfg, key, TRUE));
  g_object_set_data_full (G_OBJECT (row), "cfg-key", g_strdup (key), g_free);
  g_signal_connect (row, "notify::active", G_CALLBACK (on_cfg_bool_toggled), ctx);
  adw_preferences_group_add (group, GTK_WIDGET (row));
}

static void
on_cfg_entry_changed (GtkEditable *editable, gpointer user_data)
{
  IslandCtx *ctx = user_data;
  const char *key = g_object_get_data (G_OBJECT (editable), "cfg-key");
  const char *txt = gtk_editable_get_text (editable);
  JsonObject *obj = load_airdrop_json (ctx->cfg_path);

  json_object_set_string_member (obj, key, (txt && *txt) ? txt : "Typhon");
  save_airdrop_json (ctx->cfg_path, obj);
  json_object_unref (obj);
}

static void
on_cfg_timeout_changed (AdwSpinRow *row, GParamSpec *pspec, gpointer user_data)
{
  IslandCtx *ctx = user_data;
  JsonObject *obj = load_airdrop_json (ctx->cfg_path);
  json_object_set_int_member (obj, "cam_timeout_secs", (gint64) adw_spin_row_get_value (row));
  save_airdrop_json (ctx->cfg_path, obj);
  json_object_unref (obj);
}

static void
on_forget_paired_clicked (GtkButton *button, AdwExpanderRow *list)
{
  const char *code = g_object_get_data (G_OBJECT (button), "code");
  g_autoptr(GVariant) reply = share_dbus_call (SHARE_NAME, "ForgetDevice", g_variant_new ("(s)", code), "(u)");
  if (reply)
    adw_expander_row_remove (list, gtk_widget_get_ancestor (GTK_WIDGET (button), ADW_TYPE_ACTION_ROW));
}

GtkWidget *
cc_typhon_build_island_page (AdwToastOverlay *toasts)
{
  GtkWidget *page = adw_preferences_page_new ();
  IslandCtx *ctx = g_new0 (IslandCtx, 1);
  AdwPreferencesGroup *grp_shape, *grp_alerts, *grp_features, *grp_share;
  AdwSwitchRow *master_sw;
  JsonObject *cfg;

  ctx->toasts = toasts;
  ctx->isle = open_isle_settings ();
  ctx->cfg_path = g_build_filename (g_get_user_config_dir (), "typhon", "airdrop-byhand.json", NULL);
  g_object_set_data_full (G_OBJECT (page), "island-ctx", ctx, island_ctx_free);

  /* 1. Nhóm Giao diện & Hình dáng Dynamic Island */
  grp_shape = ADW_PREFERENCES_GROUP (adw_preferences_group_new ());
  adw_preferences_group_set_title (grp_shape, "Giao diện Dynamic Island");
  adw_preferences_group_set_description (grp_shape, "Tùy chỉnh hình dáng, vị trí, thanh trên cùng và hiệu ứng hiển thị");
  adw_preferences_page_add (ADW_PREFERENCES_PAGE (page), grp_shape);

  master_sw = ADW_SWITCH_ROW (adw_switch_row_new ());
  adw_preferences_row_set_title (ADW_PREFERENCES_ROW (master_sw), "Bật Dynamic Island");
  adw_action_row_set_subtitle (ADW_ACTION_ROW (master_sw), "Hiển thị đảo thông minh, Face ID & thông báo ở đỉnh màn hình");
  /* Typhon: the island is built into gnome-shell (always on, not an extension), so there is no
   * switch to turn it off and no separate extension preferences window. */
  (void) extension_is_enabled;
  (void) on_isle_master_toggled;
  g_object_ref_sink (master_sw);
  g_object_unref (master_sw);

  if (ctx->isle)
    {
      static const char *shape_vals[] = { "pill", "notch" };
      const char *const shape_lbls[] = { "Viên thuốc nổi (Pill)", "Tai thỏ liền cạnh (Notch)" };
      add_string_combo (ctx->isle, grp_shape, "island-shape", "Kiểu dáng đảo", "Hình dạng khi thu gọn trên màn hình",
                        shape_lbls, shape_vals, 2);

      static const char *size_vals[] = { "default", "large" };
      const char *const size_lbls[] = { "Tiêu chuẩn", "Lớn" };
      add_string_combo (ctx->isle, grp_shape, "open-size", "Kích thước khi mở rộng", "Độ rộng khung trang khi bung ra",
                        size_lbls, size_vals, 2);

      static const char *open_vals[] = { "hover", "click" };
      const char *const open_lbls[] = { "Di chuột lên (Hover)", "Bấm chuột (Click)" };
      add_string_combo (ctx->isle, grp_shape, "open-on", "Thao tác mở đảo", "Cách mở nhanh các trang điều khiển",
                        open_lbls, open_vals, 2);

      static const char *bar_vals[] = { "glass", "solid", "default" };
      const char *const bar_lbls[] = { "Kính mờ (Glass)", "Màu đặc (Solid)", "Mặc định hệ thống" };
      add_string_combo (ctx->isle, grp_shape, "top-bar-style", "Kiểu thanh trên cùng", "Hiệu ứng nền của thanh trạng thái",
                        bar_lbls, bar_vals, 3);

      add_int_spin (ctx->isle, grp_shape, "top-bar-opacity", "Độ đậm nền thanh trên cùng (%)", "0% là trong suốt hoàn toàn", 0, 100, 5);
      bind_bool_row (ctx->isle, grp_shape, "island-in-top-bar", "Nằm gọn trong thanh trên cùng", "Tắt để treo nổi ngay dưới thanh trên cùng");
      bind_bool_row (ctx->isle, grp_shape, "clock-date", "Hiện thứ & ngày trên đảo", "Hiển thị ngày tháng bên cạnh đồng hồ");
      bind_bool_row (ctx->isle, grp_shape, "compact-song-title", "Hiện tên bài hát khi thu gọn", "Chạy chữ bài hát đang phát ngay trên đảo");
      bind_bool_row (ctx->isle, grp_shape, "seekbar-wave", "Hiệu ứng sóng nhạc chuyển động", "Thanh tiến trình nhạc dạng sóng âm");

      /* 2. Nhóm Thông báo & Cảnh báo hệ thống */
      grp_alerts = ADW_PREFERENCES_GROUP (adw_preferences_group_new ());
      adw_preferences_group_set_title (grp_alerts, "Thông báo & Cảnh báo");
      adw_preferences_page_add (ADW_PREFERENCES_PAGE (page), grp_alerts);

      add_int_spin (ctx->isle, grp_alerts, "notification-seconds", "Thời gian hiện thông báo (giây)", "Thời lượng bung tin nhắn mới trên đảo", 2, 15, 1);
      bind_bool_row (ctx->isle, grp_alerts, "tall-notifications", "Khung danh sách thông báo cao hơn", "Hiển thị được nhiều nhóm tin nhắn hơn khi mở");
      bind_bool_row (ctx->isle, grp_alerts, "alerts-over-fullscreen", "Hiện thông báo đè trên toàn màn hình", "Vẫn thấy tin nhắn Zalo/cảnh báo khi xem phim toàn màn hình");
      bind_bool_row (ctx->isle, grp_alerts, "replace-osd", "Thay thế thanh âm lượng & độ sáng gốc", "Hiển thị mức âm lượng, độ sáng ngay trong Dynamic Island");
      bind_bool_row (ctx->isle, grp_alerts, "alert-power", "Cảnh báo sạc & pin yếu", "Hiệu ứng khi cắm sạc hoặc pin thấp");
      bind_bool_row (ctx->isle, grp_alerts, "alert-network", "Cảnh báo kết nối mạng", "Thông báo khi chuyển đổi Wi-Fi / mất mạng");
      bind_bool_row (ctx->isle, grp_alerts, "alert-bluetooth", "Cảnh báo thiết bị Bluetooth", "Thông báo tai nghe, loa, chuột kết nối");
      bind_bool_row (ctx->isle, grp_alerts, "alert-bluetooth-battery", "Cảnh báo pin phụ kiện Bluetooth", "Báo khi tai nghe/chuột sắp hết pin");
      bind_bool_row (ctx->isle, grp_alerts, "alert-caps-lock", "Báo bật/tắt Caps Lock", "Hiện biểu tượng khóa chữ hoa trên đảo");
      bind_bool_row (ctx->isle, grp_alerts, "event-alerts", "Nhắc lịch sự kiện sắp diễn ra", "Cảnh báo cuộc họp và sự kiện trên lịch");

      /* 3. Nhóm Tiện ích thông minh */
      grp_features = ADW_PREFERENCES_GROUP (adw_preferences_group_new ());
      adw_preferences_group_set_title (grp_features, "Tiện ích thông minh trên Đảo");
      adw_preferences_page_add (ADW_PREFERENCES_PAGE (page), grp_features);

      bind_bool_row (ctx->isle, grp_features, "clipboard-history", "Lịch sử bộ nhớ tạm (Clipboard)", "Lưu nhanh các đoạn văn bản và ảnh vừa sao chép");
      bind_bool_row (ctx->isle, grp_features, "super-v", "Mở bộ nhớ tạm bằng phím Win + V", "Nhấn Super + V để mở trang Clipboard trên đảo");
      bind_bool_row (ctx->isle, grp_features, "lyrics-online", "Lời bài hát đồng bộ trực tuyến", "Tự tải lời bài hát chạy theo nhạc");
      bind_bool_row (ctx->isle, grp_features, "devices-page", "Trang quản lý thiết bị âm thanh & Bluetooth", "Chuyển nhanh đầu ra loa/tai nghe trên đảo");
      bind_bool_row (ctx->isle, grp_features, "system-enabled", "Trang theo dõi CPU / RAM / GPU", "Biểu đồ tài nguyên thời gian thực trong đảo");
      bind_bool_row (ctx->isle, grp_features, "voice-assistant", "Trợ lý AI & Giọng nói", "Tích hợp hội thoại nhanh với các mô hình AI");

      {
        AdwActionRow *adv = ADW_ACTION_ROW (adw_action_row_new ());
        GtkWidget *btn = gtk_button_new_with_label ("Mở bảng chi tiết");
        gtk_widget_set_valign (btn, GTK_ALIGN_CENTER);
        adw_preferences_row_set_title (ADW_PREFERENCES_ROW (adv), "Tùy chỉnh sâu các trang & phím tắt riêng");
        adw_action_row_set_subtitle (adv, "Sắp xếp thứ tự tab, cấu hình API trợ lý AI, đồng hồ thế giới");
        adw_action_row_add_suffix (adv, btn);
        g_signal_connect (btn, "clicked", G_CALLBACK (on_open_full_isle_prefs), NULL);
        g_object_ref_sink (adv);
        g_object_unref (adv);
      }
    }

  /* 4. Nhóm Share ByHand (Toàn bộ tính năng từ app typhon_island_settings.py) */
  cfg = load_airdrop_json (ctx->cfg_path);
  grp_share = ADW_PREFERENCES_GROUP (adw_preferences_group_new ());
  adw_preferences_group_set_title (grp_share, "Chia sẻ không chạm (Share ByHand)");
  adw_preferences_group_set_description (grp_share, "Gửi & nhận ảnh, tệp, đường link giữa máy Typhon và điện thoại bằng cử chỉ tay hoặc Wi-Fi/USB");
  adw_preferences_page_add (ADW_PREFERENCES_PAGE (page), grp_share);

  ctx->share_status_row = ADW_ACTION_ROW (adw_action_row_new ());
  adw_preferences_row_set_title (ADW_PREFERENCES_ROW (ctx->share_status_row), "Trạng thái dịch vụ");
  {
    GtkWidget *box_btns = gtk_box_new (GTK_ORIENTATION_HORIZONTAL, 6);
    GtkWidget *b_test = gtk_button_new_with_label ("Thử cử chỉ");
    GtkWidget *b_stop = gtk_button_new_with_label ("Tắt cam");
    GtkWidget *b_ref  = gtk_button_new_from_icon_name ("view-refresh-symbolic");

    gtk_widget_add_css_class (b_test, "suggested-action");
    gtk_widget_set_valign (box_btns, GTK_ALIGN_CENTER);
    gtk_box_append (GTK_BOX (box_btns), b_test);
    gtk_box_append (GTK_BOX (box_btns), b_stop);
    gtk_box_append (GTK_BOX (box_btns), b_ref);

    g_signal_connect (b_test, "clicked", G_CALLBACK (on_test_gesture_clicked), ctx);
    g_signal_connect (b_stop, "clicked", G_CALLBACK (on_stop_cam_clicked), ctx);
    g_signal_connect (b_ref,  "clicked", G_CALLBACK (on_refresh_share_clicked), ctx);

    adw_action_row_add_suffix (ctx->share_status_row, box_btns);
    adw_preferences_group_add (grp_share, GTK_WIDGET (ctx->share_status_row));
  }
  refresh_share_status (ctx);

  add_cfg_switch (ctx, grp_share, cfg, "enabled", "Bật Share ByHand",
                  "Cho phép điện thoại tìm thấy máy Typhon qua Wi-Fi LAN (cổng 5890/5891) & cáp USB");
  add_cfg_switch (ctx, grp_share, cfg, "lan_enabled", "Cho phép truyền qua Wi-Fi LAN",
                  "Tắt để chỉ gửi/nhận qua cáp USB (ADB)");
  add_cfg_switch (ctx, grp_share, cfg, "require_pairing", "Bắt buộc xác nhận ghép đôi",
                  "Thiết bị lạ phải được bạn bấm Cho phép trước khi gửi tệp");
  add_cfg_switch (ctx, grp_share, cfg, "auto_clipboard_cam", "Tự bật camera cử chỉ khi sao chép tệp / link",
                  "Sao chép rồi giơ 5 ngón tay → nắm lại để bắn thẳng sang điện thoại");
  add_cfg_switch (ctx, grp_share, cfg, "auto_open_images", "Tự mở ảnh ngay sau khi nhận",
                  "Hiển thị ảnh vừa nhận từ điện thoại bằng trình xem ảnh");

  {
    AdwEntryRow *name_row = ADW_ENTRY_ROW (adw_entry_row_new ());
    adw_preferences_row_set_title (ADW_PREFERENCES_ROW (name_row), "Tên thiết bị hiển thị");
    gtk_editable_set_text (GTK_EDITABLE (name_row),
                           json_object_get_string_member_with_default (cfg, "device_name", "Typhon"));
    g_object_set_data_full (G_OBJECT (name_row), "cfg-key", g_strdup ("device_name"), g_free);
    g_signal_connect (name_row, "changed", G_CALLBACK (on_cfg_entry_changed), ctx);
    adw_preferences_group_add (grp_share, GTK_WIDGET (name_row));
  }

  {
    GtkAdjustment *adj = gtk_adjustment_new (
      (double) json_object_get_int_member_with_default (cfg, "cam_timeout_secs", 30),
      10, 90, 5, 10, 0);
    AdwSpinRow *tm_row = ADW_SPIN_ROW (adw_spin_row_new (adj, 5, 0));
    adw_preferences_row_set_title (ADW_PREFERENCES_ROW (tm_row), "Thời gian chờ camera cử chỉ (giây)");
    adw_action_row_set_subtitle (ADW_ACTION_ROW (tm_row), "Tự tắt camera nếu không phát hiện cử chỉ tay");
    g_signal_connect (tm_row, "notify::value", G_CALLBACK (on_cfg_timeout_changed), ctx);
    adw_preferences_group_add (grp_share, GTK_WIDGET (tm_row));
  }

  {
    AdwEntryRow *dir_row = ADW_ENTRY_ROW (adw_entry_row_new ());
    adw_preferences_row_set_title (ADW_PREFERENCES_ROW (dir_row), "Thư mục lưu tệp nhận về");
    gtk_editable_set_text (GTK_EDITABLE (dir_row),
                           json_object_get_string_member_with_default (cfg, "inbox_dir", ""));
    g_object_set_data_full (G_OBJECT (dir_row), "cfg-key", g_strdup ("inbox_dir"), g_free);
    g_signal_connect (dir_row, "changed", G_CALLBACK (on_cfg_entry_changed), ctx);
    adw_preferences_group_add (grp_share, GTK_WIDGET (dir_row));
  }

  /* Danh sách thiết bị đã ghép đôi qua D-Bus io.typhon.Share1 */
  {
    g_autoptr(GVariant) devices = share_dbus_call (SHARE_NAME, "ListDevices", NULL, "(a(sst))");
    if (devices)
      {
        g_autoptr(GVariantIter) iter = NULL;
        const char *code, *address;
        guint64 paired;
        AdwExpanderRow *list = ADW_EXPANDER_ROW (adw_expander_row_new ());

        adw_preferences_row_set_title (ADW_PREFERENCES_ROW (list), "Thiết bị đã ghép đôi");
        g_variant_get (devices, "(a(sst))", &iter);
        adw_expander_row_set_subtitle (list, g_variant_iter_n_children (iter) ? "" : "Chưa có thiết bị nào");
        while (g_variant_iter_next (iter, "(&s&st)", &code, &address, &paired))
          {
            AdwActionRow *r = ADW_ACTION_ROW (adw_action_row_new ());
            GtkWidget *forget = gtk_button_new_with_label ("Quên");
            adw_preferences_row_set_title (ADW_PREFERENCES_ROW (r), code);
            adw_action_row_set_subtitle (r, address);
            gtk_widget_set_valign (forget, GTK_ALIGN_CENTER);
            g_object_set_data_full (G_OBJECT (forget), "code", g_strdup (code), g_free);
            g_signal_connect (forget, "clicked", G_CALLBACK (on_forget_paired_clicked), list);
            adw_action_row_add_suffix (r, forget);
            adw_expander_row_add_row (list, GTK_WIDGET (r));
          }
        adw_preferences_group_add (grp_share, GTK_WIDGET (list));
      }
  }

  json_object_unref (cfg);
  return page;
}
