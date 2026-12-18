/*
 * Copyright (C) 2022 Red Hat Inc.
 *
 * This program is free software; you can redistribute it and/or
 * modify it under the terms of the GNU General Public License as
 * published by the Free Software Foundation; either version 2 of the
 * License, or (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful, but
 * WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the GNU
 * General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program; if not, see <http://www.gnu.org/licenses/>.
 *
 * Author: Carlos Garnacho <carlosg@gnome.org>
 */

#include "config.h"

#include "meta-frames-client.h"
#include "meta-window-tracker.h"

#include <gdk/x11/gdkx.h>
#include <glib-unix.h>
#include <gmodule.h>
#include <X11/extensions/Xfixes.h>

static gboolean should_monitor_color_scheme = TRUE;

typedef void (* InitFunc) (void);

static gboolean
should_load_libadwaita (void)
{
  g_auto(GStrv) desktops = NULL;
  const char *current_desktop;
  const char *platform_library;

  platform_library = g_getenv ("MUTTER_FRAMES_PLATFORM_LIBRARY");

  if (g_strcmp0 (platform_library, "none") == 0)
    return FALSE;

  if (g_strcmp0 (platform_library, "adwaita") == 0)
    return TRUE;

  current_desktop = g_getenv ("XDG_CURRENT_DESKTOP");
  if (current_desktop != NULL)
    desktops = g_strsplit (current_desktop, ":", -1);

  return desktops && g_strv_contains ((const char * const *) desktops, "GNOME");
}

static void
load_libadwaita (void)
{
  GModule *libadwaita;
  InitFunc adw_init;

  libadwaita = g_module_open ("libadwaita-1.so.0", G_MODULE_BIND_LAZY);
  if (!libadwaita)
    return;

  if (!g_module_symbol (libadwaita, "adw_init", (gpointer *) &adw_init))
    return;

  should_monitor_color_scheme = FALSE;
  adw_init ();
}

static gboolean
on_sigterm (gpointer user_data)
{
  exit (0);

  return G_SOURCE_REMOVE;
}

gboolean
meta_frames_client_should_monitor_color_scheme (void)
{
  return should_monitor_color_scheme;
}

int
main (int   argc,
      char *argv[])
{
  g_autoptr (MetaWindowTracker) window_tracker = NULL;
  GdkDisplay *display;
  GMainLoop *loop;
  Display *xdisplay;

  g_setenv ("GSK_RENDERER", "cairo", TRUE);

  /* We do know the desired GDK backend, don't let
   * anyone tell us otherwise.
   */
  g_unsetenv ("GDK_BACKEND");

  gdk_set_allowed_backends ("x11");

  g_set_prgname ("mutter-x11-frames");

  gtk_init ();

  display = gdk_display_get_default ();

  if (should_load_libadwaita ())
    load_libadwaita ();

  /* Enforce macOS traffic lights on every GTK4 server-side frame from single unified controls.css */
  g_object_set (gtk_settings_get_default (),
                "gtk-decoration-layout", "close,minimize,maximize:", NULL);
  {
    GtkCssProvider *controls_css = gtk_css_provider_new ();
    g_autofree char *css_path = g_build_filename (g_get_user_config_dir (),
                                                  "macos-unified-buttons",
                                                  "controls.css", NULL);
    /* A fresh account has no controls.css yet: fall back to the built-in
     * traffic lights instead of leaving frames unstyled. */
    if (g_file_test (css_path, G_FILE_TEST_IS_REGULAR))
      gtk_css_provider_load_from_path (controls_css, css_path);
    else
      gtk_css_provider_load_from_string (controls_css,
        "headerbar.default-decoration { min-height:32px; padding:0 8px; } headerbar windowcontrols { border-spacing:0; margin:0; padding:0; } headerbar windowcontrols button { min-width:12px; min-height:12px; padding:0; margin:0 4px; border:none; box-shadow:none; color:transparent; background-color:transparent; background-size:12px 12px; background-position:center; background-repeat:no-repeat; } headerbar windowcontrols button image { opacity:0; min-width:12px; min-height:12px; -gtk-icon-size:12px; }headerbar windowcontrols button.close { background-image:url(\"data:image/svg+xml,%3Csvg xmlns=%22http://www.w3.org/2000/svg%22 width=%2212%22 height=%2212%22%3E%3Ccircle cx=%226%22 cy=%226%22 r=%225.5%22 fill=%22%23ff5f57%22/%3E%3C/svg%3E\"); }headerbar windowcontrols button.minimize { background-image:url(\"data:image/svg+xml,%3Csvg xmlns=%22http://www.w3.org/2000/svg%22 width=%2212%22 height=%2212%22%3E%3Ccircle cx=%226%22 cy=%226%22 r=%225.5%22 fill=%22%23febc2e%22/%3E%3C/svg%3E\"); }headerbar windowcontrols button.maximize { background-image:url(\"data:image/svg+xml,%3Csvg xmlns=%22http://www.w3.org/2000/svg%22 width=%2212%22 height=%2212%22%3E%3Ccircle cx=%226%22 cy=%226%22 r=%225.5%22 fill=%22%2328c840%22/%3E%3C/svg%3E\"); }");
    gtk_style_context_add_provider_for_display (display,
      GTK_STYLE_PROVIDER (controls_css), GTK_STYLE_PROVIDER_PRIORITY_USER + 2);
    g_object_unref (controls_css);
  }

  G_GNUC_BEGIN_IGNORE_DEPRECATIONS
  xdisplay = gdk_x11_display_get_xdisplay (display);
  G_GNUC_END_IGNORE_DEPRECATIONS
  XFixesSetClientDisconnectMode (xdisplay,
                                 XFixesClientDisconnectFlagTerminate);

  window_tracker = meta_window_tracker_new (display);

  loop = g_main_loop_new (NULL, FALSE);
  g_unix_signal_add (SIGTERM, on_sigterm, NULL);
  g_main_loop_run (loop);
  g_main_loop_unref (loop);

  return 0;
}
