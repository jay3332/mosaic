#include <gtk/gtk.h>

#define RESOURCES "/dev/mosaic/bench/rows/"

/* A row. The labels are those of bench/web/shared/data.js. */

struct _Row
{
  GObject parent_instance;

  guint id;
  char *label;
};

enum { PROP_LABEL = 1, N_PROPS };

static GParamSpec *properties[N_PROPS];

G_DECLARE_FINAL_TYPE (Row, row, BENCH, ROW, GObject)
G_DEFINE_FINAL_TYPE (Row, row, G_TYPE_OBJECT)

static void
row_finalize (GObject *object)
{
  g_free (BENCH_ROW (object)->label);
  G_OBJECT_CLASS (row_parent_class)->finalize (object);
}

static void
row_get_property (GObject    *object,
                  guint       id,
                  GValue     *value,
                  GParamSpec *pspec)
{
  if (id == PROP_LABEL)
    g_value_set_string (value, BENCH_ROW (object)->label);
  else
    G_OBJECT_WARN_INVALID_PROPERTY_ID (object, id, pspec);
}

static void
row_class_init (RowClass *class)
{
  GObjectClass *object_class = G_OBJECT_CLASS (class);

  object_class->finalize = row_finalize;
  object_class->get_property = row_get_property;
  properties[PROP_LABEL] = g_param_spec_string ("label", NULL, NULL, NULL, G_PARAM_READABLE | G_PARAM_STATIC_STRINGS);
  g_object_class_install_properties (object_class, N_PROPS, properties);
}

static void
row_init (Row *self)
{
}

static const char *const adjectives[] = { "pretty", "large", "big", "small", "tall", "short", "long", "handsome", "plain", "quaint", "clean", "elegant", "easy", "angry", "crazy", "helpful", "mushy", "odd", "unsightly", "adorable", "important", "inexpensive", "cheap", "expensive", "fancy" };
static const char *const colours[] = { "red", "yellow", "blue", "green", "pink", "brown", "purple", "brown", "white", "black", "orange" };
static const char *const nouns[] = { "table", "chair", "house", "bbq", "desk", "car", "pony", "cookie", "sandwich", "burger", "pizza", "mouse", "keyboard" };

static const char *
pick (guint             *seed,
      const char *const *words,
      guint              n_words)
{
  *seed = *seed * 2141 % 1000003;
  return words[*seed % n_words];
}

static GListModel *
create_rows (guint n_rows)
{
  GListStore *store = g_list_store_new (row_get_type ());
  g_autoptr (GPtrArray) rows = g_ptr_array_new_full (n_rows, g_object_unref);
  guint seed = 1;

  for (guint i = 0; i < n_rows; i++)
    {
      Row *row = g_object_new (row_get_type (), NULL);
      const char *adjective = pick (&seed, adjectives, G_N_ELEMENTS (adjectives));
      const char *colour = pick (&seed, colours, G_N_ELEMENTS (colours));
      const char *noun = pick (&seed, nouns, G_N_ELEMENTS (nouns));

      row->id = i + 1;
      row->label = g_strjoin (" ", adjective, colour, noun, NULL);
      g_ptr_array_add (rows, row);
    }
  g_list_store_splice (store, 0, 0, rows->pdata, rows->len);
  return G_LIST_MODEL (store);
}

/* The window */

struct _RowsWindow
{
  GtkApplicationWindow parent_instance;

  GtkFilterListModel *shown;
  GtkLabel *count;
  GtkListView *list;
};

G_DECLARE_FINAL_TYPE (RowsWindow, rows_window, ROWS, WINDOW, GtkApplicationWindow)
G_DEFINE_FINAL_TYPE (RowsWindow, rows_window, GTK_TYPE_APPLICATION_WINDOW)

static void
show_count (RowsWindow *self)
{
  GListModel *all = gtk_filter_list_model_get_model (self->shown);
  g_autofree char *text = g_strdup_printf ("%u of %u", g_list_model_get_n_items (G_LIST_MODEL (self->shown)), all ? g_list_model_get_n_items (all) : 0);

  gtk_label_set_label (self->count, text);
}

static void
go_to_top (RowsWindow *self)
{
  if (g_list_model_get_n_items (G_LIST_MODEL (self->shown)) > 0)
    gtk_list_view_scroll_to (self->list, 0, GTK_LIST_SCROLL_NONE, NULL);
}

static void
set_up_row (GtkSignalListItemFactory *factory,
            GtkListItem              *item)
{
  GtkWidget *box = gtk_box_new (GTK_ORIENTATION_HORIZONTAL, 0);
  GtkWidget *number = gtk_label_new (NULL);

  gtk_label_set_xalign (GTK_LABEL (number), 0);
  gtk_widget_add_css_class (number, "number");
  gtk_widget_add_css_class (number, "dim-label");
  gtk_box_append (GTK_BOX (box), number);
  gtk_box_append (GTK_BOX (box), gtk_label_new (NULL));
  gtk_list_item_set_child (item, box);
}

static void
bind_row (GtkSignalListItemFactory *factory,
          GtkListItem              *item)
{
  GtkWidget *number = gtk_widget_get_first_child (gtk_list_item_get_child (item));
  Row *row = gtk_list_item_get_item (item);
  char text[16];

  g_snprintf (text, sizeof text, "%u", row->id);
  gtk_label_set_label (GTK_LABEL (number), text);
  gtk_label_set_label (GTK_LABEL (gtk_widget_get_next_sibling (number)), row->label);
}

static void
rows_window_dispose (GObject *object)
{
  gtk_widget_dispose_template (GTK_WIDGET (object), rows_window_get_type ());
  G_OBJECT_CLASS (rows_window_parent_class)->dispose (object);
}

static void
rows_window_class_init (RowsWindowClass *class)
{
  GtkWidgetClass *widget_class = GTK_WIDGET_CLASS (class);

  G_OBJECT_CLASS (class)->dispose = rows_window_dispose;
  g_type_ensure (row_get_type ());
  gtk_widget_class_set_template_from_resource (widget_class, RESOURCES "window.ui");
  gtk_widget_class_bind_template_child (widget_class, RowsWindow, shown);
  gtk_widget_class_bind_template_child (widget_class, RowsWindow, count);
  gtk_widget_class_bind_template_child (widget_class, RowsWindow, list);
  gtk_widget_class_bind_template_callback (widget_class, show_count);
  gtk_widget_class_bind_template_callback (widget_class, go_to_top);
  gtk_widget_class_bind_template_callback (widget_class, set_up_row);
  gtk_widget_class_bind_template_callback (widget_class, bind_row);
}

static void
rows_window_init (RowsWindow *self)
{
  g_autoptr (GListModel) rows = create_rows (10000);

  gtk_widget_init_template (GTK_WIDGET (self));
  gtk_filter_list_model_set_model (self->shown, rows);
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
    window = g_object_new (rows_window_get_type (), "application", app, NULL);
  gtk_window_present (window);
}

int
main (int    argc,
      char **argv)
{
  g_autoptr (GtkApplication) app = gtk_application_new ("dev.mosaic.bench.rows", G_APPLICATION_DEFAULT_FLAGS);

  g_signal_connect_after (app, "startup", G_CALLBACK (startup), NULL);
  g_signal_connect (app, "activate", G_CALLBACK (activate), NULL);
  return g_application_run (G_APPLICATION (app), argc, argv);
}
