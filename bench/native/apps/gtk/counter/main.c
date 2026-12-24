#include <gtk/gtk.h>

#define RESOURCES "/dev/mosaic/bench/counter/"

struct _CounterWindow
{
  GtkApplicationWindow parent_instance;

  GtkLabel *count;
  GtkWidget *less;
  int value;
};

G_DECLARE_FINAL_TYPE (CounterWindow, counter_window, COUNTER, WINDOW, GtkApplicationWindow)
G_DEFINE_FINAL_TYPE (CounterWindow, counter_window, GTK_TYPE_APPLICATION_WINDOW)

static void
add (CounterWindow *self,
     int            by)
{
  g_autofree char *text = g_strdup_printf ("%d", self->value += by);

  gtk_label_set_label (self->count, text);
  gtk_widget_set_sensitive (self->less, self->value > 0);
}

static void
less (CounterWindow *self)
{
  add (self, -1);
}

static void
more (CounterWindow *self)
{
  add (self, 1);
}

static void
counter_window_dispose (GObject *object)
{
  gtk_widget_dispose_template (GTK_WIDGET (object), counter_window_get_type ());
  G_OBJECT_CLASS (counter_window_parent_class)->dispose (object);
}

static void
counter_window_class_init (CounterWindowClass *class)
{
  GtkWidgetClass *widget_class = GTK_WIDGET_CLASS (class);

  G_OBJECT_CLASS (class)->dispose = counter_window_dispose;
  gtk_widget_class_set_template_from_resource (widget_class, RESOURCES "window.ui");
  gtk_widget_class_bind_template_child (widget_class, CounterWindow, count);
  gtk_widget_class_bind_template_child (widget_class, CounterWindow, less);
  gtk_widget_class_bind_template_callback (widget_class, less);
  gtk_widget_class_bind_template_callback (widget_class, more);
}

static void
counter_window_init (CounterWindow *self)
{
  gtk_widget_init_template (GTK_WIDGET (self));
}

static void
startup (GApplication *app)
{
  g_autoptr (GtkCssProvider) css = gtk_css_provider_new ();

  gtk_css_provider_load_from_resource (css, RESOURCES "style.css");
  gtk_style_context_add_provider_for_display (gdk_display_get_default (), GTK_STYLE_PROVIDER (css), GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);
}

static void
activate (GtkApplication *app)
{
  GtkWindow *window = gtk_application_get_active_window (app);

  if (!window)
    window = g_object_new (counter_window_get_type (), "application", app, NULL);
  gtk_window_present (window);
}

int
main (int    argc,
      char **argv)
{
  g_autoptr (GtkApplication) app = gtk_application_new ("dev.mosaic.bench.counter", G_APPLICATION_DEFAULT_FLAGS);

  g_signal_connect_after (app, "startup", G_CALLBACK (startup), NULL);
  g_signal_connect (app, "activate", G_CALLBACK (activate), NULL);
  return g_application_run (G_APPLICATION (app), argc, argv);
}
