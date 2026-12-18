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

#include "meta-frame-header.h"

struct _MetaFrameHeader
{
  GtkWidget parent_instance;
};

G_DEFINE_TYPE (MetaFrameHeader, meta_frame_header, GTK_TYPE_WIDGET)

static void
meta_frame_header_dispose (GObject *object)
{
  GtkWidget *widget = GTK_WIDGET (object);
  GtkWidget *child;

  child = gtk_widget_get_first_child (widget);
  if (child)
    gtk_widget_unparent (child);

  G_OBJECT_CLASS (meta_frame_header_parent_class)->dispose (object);
}

static void
meta_frame_header_measure (GtkWidget      *widget,
                           GtkOrientation  orientation,
                           int             for_size,
                           int            *minimum,
                           int            *natural,
                           int            *minimum_baseline,
                           int            *natural_baseline)
{
  *minimum_baseline = *natural_baseline = -1;

  if (orientation == GTK_ORIENTATION_HORIZONTAL)
    {
      *minimum = *natural = 1;
    }
  else
    {
      GtkWidget *child;

      child = gtk_widget_get_first_child (widget);
      gtk_widget_measure (child,
                          orientation, for_size,
                          minimum, natural,
                          minimum_baseline,
                          natural_baseline);
    }
}

static void
meta_frame_header_size_allocate (GtkWidget *widget,
                                 int        width,
                                 int        height,
                                 int        baseline)
{
  GtkWidget *child;
  int minimum;
  gboolean shrunk;
  GtkAllocation child_allocation;

  child = gtk_widget_get_first_child (widget);

  gtk_widget_measure (child,
                      GTK_ORIENTATION_HORIZONTAL,
                      height,
                      &minimum, NULL, NULL, NULL);

  shrunk = width < minimum;

  child_allocation.x = shrunk ? width - minimum : 0;
  child_allocation.y = 0;
  child_allocation.width = shrunk ? minimum : width;
  child_allocation.height = height;

  gtk_widget_size_allocate (child, &child_allocation, baseline);
}

static void
meta_frame_header_class_init (MetaFrameHeaderClass *klass)
{
  GObjectClass *object_class = G_OBJECT_CLASS (klass);
  GtkWidgetClass *widget_class = GTK_WIDGET_CLASS (klass);

  object_class->dispose = meta_frame_header_dispose;

  widget_class->measure = meta_frame_header_measure;
  widget_class->size_allocate = meta_frame_header_size_allocate;
}

static void
close_frame (GtkButton *button,
             gpointer   user_data)
{
  GtkRoot *root = gtk_widget_get_root (GTK_WIDGET (button));
  if (GTK_IS_WINDOW (root))
    gtk_window_close (GTK_WINDOW (root));
}

static void
minimize_frame (GtkButton *button,
                gpointer   user_data)
{
  GtkRoot *root = gtk_widget_get_root (GTK_WIDGET (button));
  if (GTK_IS_WINDOW (root))
    gtk_window_minimize (GTK_WINDOW (root));
}

static void
maximize_frame (GtkButton *button,
                gpointer   user_data)
{
  GtkRoot *root = gtk_widget_get_root (GTK_WIDGET (button));
  if (!GTK_IS_WINDOW (root))
    return;
  if (gtk_window_is_maximized (GTK_WINDOW (root)))
    gtk_window_unmaximize (GTK_WINDOW (root));
  else
    gtk_window_maximize (GTK_WINDOW (root));
}

static GtkWidget *
new_traffic_light (const char *css_class,
                   GCallback   callback)
{
  GtkWidget *button = gtk_button_new ();
  gtk_widget_add_css_class (button, "titlebutton");
  gtk_widget_add_css_class (button, css_class);
  gtk_widget_set_size_request (button, 20, 16);
  g_signal_connect (button, "clicked", callback, NULL);
  return button;
}

static void
meta_frame_header_init (MetaFrameHeader *content)
{
  GtkWidget *header_bar;
  GtkWidget *controls;

  header_bar = gtk_header_bar_new ();
  gtk_header_bar_set_show_title_buttons (GTK_HEADER_BAR (header_bar), FALSE);
  gtk_widget_add_css_class (header_bar, "titlebar");
  gtk_widget_add_css_class (header_bar, "default-decoration");

  controls = gtk_box_new (GTK_ORIENTATION_HORIZONTAL, 0);
  gtk_widget_add_css_class (controls, "windowcontrols");
  gtk_widget_add_css_class (controls, "start");
  gtk_box_append (GTK_BOX (controls),
                  new_traffic_light ("close", G_CALLBACK (close_frame)));
  gtk_box_append (GTK_BOX (controls),
                  new_traffic_light ("minimize", G_CALLBACK (minimize_frame)));
  gtk_box_append (GTK_BOX (controls),
                  new_traffic_light ("maximize", G_CALLBACK (maximize_frame)));
  gtk_header_bar_pack_start (GTK_HEADER_BAR (header_bar), controls);

  gtk_widget_insert_before (header_bar, GTK_WIDGET (content), NULL);
  gtk_widget_add_css_class (GTK_WIDGET (content), "default-decoration");
}

GtkWidget *
meta_frame_header_new (void)
{
  return g_object_new (META_TYPE_FRAME_HEADER, NULL);
}
