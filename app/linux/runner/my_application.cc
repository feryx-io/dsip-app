#include "my_application.h"

#include <flutter_linux/flutter_linux.h>

#include <cstring>
#ifdef GDK_WINDOWING_X11
#include <gdk/gdkx.h>
#endif

#include "flutter/generated_plugin_registrant.h"

struct _MyApplication {
  GtkApplication parent_instance;
  char** dart_entrypoint_arguments;
  // The channel the app hears links on (`link`, lib/src/tray.dart), once
  // there is a window.
  FlMethodChannel* links;
};

// The longest link taken (the app's own bound, lib/src/invite_link.dart).
static const size_t kLinkMax = 2048;

// Whether `argument` is a dsip: link ("Open in DSIP" on an invitation's page).
static gboolean is_link(const gchar* argument) {
  size_t length = strlen(argument);
  return length > 5 && length <= kLinkMax &&
         g_ascii_strncasecmp(argument, "dsip:", 5) == 0;
}

// The `link` action: DSIP started again with a dsip: link hands it to the one
// running (my_application_local_command_line), which gives it to the app and
// comes forward.
static void link_cb(GSimpleAction* action, GVariant* parameter,
                    gpointer user_data) {
  MyApplication* self = MY_APPLICATION(user_data);
  const gchar* link = g_variant_get_string(parameter, nullptr);
  if (self->links != nullptr && is_link(link)) {
    g_autoptr(FlValue) argument = fl_value_new_string(link);
    fl_method_channel_invoke_method(self->links, "link", argument, nullptr,
                                    nullptr, nullptr);
  }
  GtkWindow* window =
      gtk_application_get_active_window(GTK_APPLICATION(self));
  if (window != nullptr) {
    gtk_window_present(window);
  }
}

G_DEFINE_TYPE(MyApplication, my_application, GTK_TYPE_APPLICATION)

// Called when first Flutter frame received.
static void first_frame_cb(MyApplication* self, FlView* view) {
  gtk_widget_show(gtk_widget_get_toplevel(GTK_WIDGET(view)));
}

// Implements GApplication::activate.
static void my_application_activate(GApplication* application) {
  MyApplication* self = MY_APPLICATION(application);
  // One DSIP a user: started again, it is the one running that comes forward,
  // not a second with the same identity.
  GtkWindow* running =
      gtk_application_get_active_window(GTK_APPLICATION(application));
  if (running != nullptr) {
    gtk_window_present(running);
    return;
  }
  GtkWindow* window =
      GTK_WINDOW(gtk_application_window_new(GTK_APPLICATION(application)));

  // Use a header bar when running in GNOME as this is the common style used
  // by applications and is the setup most users will be using (e.g. Ubuntu
  // desktop).
  // If running on X and not using GNOME then just use a traditional title bar
  // in case the window manager does more exotic layout, e.g. tiling.
  // If running on Wayland assume the header bar will work (may need changing
  // if future cases occur).
  gboolean use_header_bar = TRUE;
#ifdef GDK_WINDOWING_X11
  GdkScreen* screen = gtk_window_get_screen(window);
  if (GDK_IS_X11_SCREEN(screen)) {
    const gchar* wm_name = gdk_x11_screen_get_window_manager_name(screen);
    if (g_strcmp0(wm_name, "GNOME Shell") != 0) {
      use_header_bar = FALSE;
    }
  }
#endif
  if (use_header_bar) {
    GtkHeaderBar* header_bar = GTK_HEADER_BAR(gtk_header_bar_new());
    gtk_widget_show(GTK_WIDGET(header_bar));
    gtk_header_bar_set_title(header_bar, "DSIP");
    gtk_header_bar_set_show_close_button(header_bar, TRUE);
    gtk_window_set_titlebar(window, GTK_WIDGET(header_bar));
  } else {
    gtk_window_set_title(window, "DSIP");
  }

  gtk_window_set_default_size(window, 1280, 720);

  g_autoptr(FlDartProject) project = fl_dart_project_new();
  fl_dart_project_set_dart_entrypoint_arguments(
      project, self->dart_entrypoint_arguments);

  FlView* view = fl_view_new(project);
  GdkRGBA background_color;
  // Background defaults to black, override it here if necessary, e.g. #00000000
  // for transparent.
  gdk_rgba_parse(&background_color, "#000000");
  fl_view_set_background_color(view, &background_color);
  gtk_widget_show(GTK_WIDGET(view));
  gtk_container_add(GTK_CONTAINER(window), GTK_WIDGET(view));

  // Show the window when Flutter renders.
  // Requires the view to be realized so we can start rendering.
  g_signal_connect_swapped(view, "first-frame", G_CALLBACK(first_frame_cb),
                           self);
  gtk_widget_realize(GTK_WIDGET(view));

  fl_register_plugins(FL_PLUGIN_REGISTRY(view));

  g_autoptr(FlStandardMethodCodec) codec = fl_standard_method_codec_new();
  self->links = fl_method_channel_new(
      fl_engine_get_binary_messenger(fl_view_get_engine(view)), "dsip/tray",
      FL_METHOD_CODEC(codec));

  gtk_widget_grab_focus(GTK_WIDGET(view));
}

// Implements GApplication::local_command_line.
static gboolean my_application_local_command_line(GApplication* application,
                                                  gchar*** arguments,
                                                  int* exit_status) {
  MyApplication* self = MY_APPLICATION(application);
  // Strip out the first argument as it is the binary name.
  self->dart_entrypoint_arguments = g_strdupv(*arguments + 1);

  g_autoptr(GError) error = nullptr;
  if (!g_application_register(application, nullptr, &error)) {
    g_warning("Failed to register: %s", error->message);
    *exit_status = 1;
    return TRUE;
  }

  // The one running is handed a dsip: link this one was started with (its
  // `link` action); the first DSIP started has it as an argument, which the
  // app opens itself (lib/main.dart).
  gboolean handed = FALSE;
  if (g_application_get_is_remote(application)) {
    for (gchar** argument = self->dart_entrypoint_arguments;
         argument != nullptr && *argument != nullptr; argument++) {
      if (is_link(*argument)) {
        g_action_group_activate_action(G_ACTION_GROUP(application), "link",
                                       g_variant_new_string(*argument));
        handed = TRUE;
        break;
      }
    }
  }
  if (!handed) {
    g_application_activate(application);
  }
  *exit_status = 0;

  return TRUE;
}

// Implements GApplication::startup.
static void my_application_startup(GApplication* application) {
  G_APPLICATION_CLASS(my_application_parent_class)->startup(application);

  g_autoptr(GSimpleAction) link =
      g_simple_action_new("link", G_VARIANT_TYPE_STRING);
  g_signal_connect(link, "activate", G_CALLBACK(link_cb), application);
  g_action_map_add_action(G_ACTION_MAP(application), G_ACTION(link));
}

// Implements GApplication::shutdown.
static void my_application_shutdown(GApplication* application) {
  // MyApplication* self = MY_APPLICATION(object);

  // Perform any actions required at application shutdown.

  G_APPLICATION_CLASS(my_application_parent_class)->shutdown(application);
}

// Implements GObject::dispose.
static void my_application_dispose(GObject* object) {
  MyApplication* self = MY_APPLICATION(object);
  g_clear_pointer(&self->dart_entrypoint_arguments, g_strfreev);
  g_clear_object(&self->links);
  G_OBJECT_CLASS(my_application_parent_class)->dispose(object);
}

static void my_application_class_init(MyApplicationClass* klass) {
  G_APPLICATION_CLASS(klass)->activate = my_application_activate;
  G_APPLICATION_CLASS(klass)->local_command_line =
      my_application_local_command_line;
  G_APPLICATION_CLASS(klass)->startup = my_application_startup;
  G_APPLICATION_CLASS(klass)->shutdown = my_application_shutdown;
  G_OBJECT_CLASS(klass)->dispose = my_application_dispose;
}

static void my_application_init(MyApplication* self) {}

MyApplication* my_application_new() {
  // Set the program name to the application ID, which helps various systems
  // like GTK and desktop environments map this running application to its
  // corresponding .desktop file. This ensures better integration by allowing
  // the application to be recognized beyond its binary name.
  g_set_prgname(APPLICATION_ID);

  return MY_APPLICATION(g_object_new(my_application_get_type(),
                                     "application-id", APPLICATION_ID, "flags",
                                     // none: one DSIP a user (the default
                                     // flags, whose name changed in GLib 2.74)
                                     0, nullptr));
}
