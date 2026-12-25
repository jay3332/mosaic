#include <gtk/gtk.h>

#define RESOURCES "/dev/mosaic/bench/todo/"

/* An item of the list */

struct _Item
{
  GObject parent_instance;

  char *text;
  gboolean done;
};

enum { ITEM_CHANGED, ITEM_DELETED, N_ITEM_SIGNALS };

static guint item_signals[N_ITEM_SIGNALS];

G_DECLARE_FINAL_TYPE (Item, item, BENCH, ITEM, GObject)
G_DEFINE_FINAL_TYPE (Item, item, G_TYPE_OBJECT)

static void
item_finalize (GObject *object)
{
  g_free (BENCH_ITEM (object)->text);
  G_OBJECT_CLASS (item_parent_class)->finalize (object);
}

static void
item_class_init (ItemClass *class)
{
  G_OBJECT_CLASS (class)->finalize = item_finalize;
  item_signals[ITEM_CHANGED] = g_signal_new ("changed", G_TYPE_FROM_CLASS (class), G_SIGNAL_RUN_LAST, 0, NULL, NULL, NULL, G_TYPE_NONE, 0);
  item_signals[ITEM_DELETED] = g_signal_new ("deleted", G_TYPE_FROM_CLASS (class), G_SIGNAL_RUN_LAST, 0, NULL, NULL, NULL, G_TYPE_NONE, 0);
}

static void
item_init (Item *self)
{
}

/* What shows an item, or a field to edit it */

struct _ItemView
{
  GtkWidget parent_instance;

  Item *item;
  GtkStack *stack;
  GtkCheckButton *done;
  GtkEntry *editor;
};

G_DECLARE_FINAL_TYPE (ItemView, item_view, ITEM, VIEW, GtkWidget)
G_DEFINE_FINAL_TYPE (ItemView, item_view, GTK_TYPE_WIDGET)

static void
item_view_show (ItemView *self)
{
  gtk_check_button_set_label (self->done, self->item->text);
  gtk_check_button_set_active (self->done, self->item->done);
  if (self->item->done)
    gtk_widget_add_css_class (GTK_WIDGET (self->done), "done");
  else
    gtk_widget_remove_css_class (GTK_WIDGET (self->done), "done");
}

static void
toggled (ItemView *self)
{
  gboolean done = gtk_check_button_get_active (self->done);

  if (self->item->done == done)
    return;
  self->item->done = done;
  item_view_show (self);
  g_signal_emit (self->item, item_signals[ITEM_CHANGED], 0);
}

static void
edit (ItemView *self)
{
  gtk_editable_set_text (GTK_EDITABLE (self->editor), self->item->text);
  gtk_stack_set_visible_child_name (self->stack, "edit");
  gtk_widget_grab_focus (GTK_WIDGET (self->editor));
}

static void
cancel (ItemView *self)
{
  gtk_stack_set_visible_child_name (self->stack, "show");
}

static void
cancel_action (GtkWidget  *widget,
               const char *name,
               GVariant   *parameter)
{
  cancel (ITEM_VIEW (widget));
}

static void
delete (ItemView *self)
{
  g_signal_emit (self->item, item_signals[ITEM_DELETED], 0);
}

static void
save (ItemView *self)
{
  char *text = g_strstrip (g_strdup (gtk_editable_get_text (GTK_EDITABLE (self->editor))));

  if (*text)
    {
      g_free (self->item->text);
      self->item->text = text;
      item_view_show (self);
      cancel (self);
    }
  else
    {
      g_free (text);
      delete (self);
    }
}

static void
item_view_dispose (GObject *object)
{
  g_clear_object (&ITEM_VIEW (object)->item);
  gtk_widget_dispose_template (GTK_WIDGET (object), item_view_get_type ());
  G_OBJECT_CLASS (item_view_parent_class)->dispose (object);
}

static void
item_view_class_init (ItemViewClass *class)
{
  GtkWidgetClass *widget_class = GTK_WIDGET_CLASS (class);

  G_OBJECT_CLASS (class)->dispose = item_view_dispose;
  gtk_widget_class_set_template_from_resource (widget_class, RESOURCES "item.ui");
  gtk_widget_class_bind_template_child (widget_class, ItemView, stack);
  gtk_widget_class_bind_template_child (widget_class, ItemView, done);
  gtk_widget_class_bind_template_child (widget_class, ItemView, editor);
  gtk_widget_class_bind_template_callback (widget_class, toggled);
  gtk_widget_class_bind_template_callback (widget_class, edit);
  gtk_widget_class_bind_template_callback (widget_class, delete);
  gtk_widget_class_bind_template_callback (widget_class, save);
  gtk_widget_class_bind_template_callback (widget_class, cancel);
  gtk_widget_class_install_action (widget_class, "item.cancel", NULL, cancel_action);
}

static void
item_view_init (ItemView *self)
{
  gtk_widget_init_template (GTK_WIDGET (self));
}

static GtkWidget *
create_view (gpointer item,
             gpointer data)
{
  ItemView *view = g_object_new (item_view_get_type (), NULL);

  view->item = g_object_ref (item);
  item_view_show (view);
  return GTK_WIDGET (view);
}

/* The window */

struct _TodoWindow
{
  GtkApplicationWindow parent_instance;

  GListStore *items;
  GtkFilterListModel *shown;
  GtkCustomFilter *filter;
  GtkEntry *draft;
  GtkWidget *add;
  GtkToggleButton *open;
  GtkToggleButton *done;
  GtkLabel *left;
  GtkListBox *list;
  GtkWidget *empty;
  GtkWidget *clear;
};

G_DECLARE_FINAL_TYPE (TodoWindow, todo_window, TODO, WINDOW, GtkApplicationWindow)
G_DEFINE_FINAL_TYPE (TodoWindow, todo_window, GTK_TYPE_APPLICATION_WINDOW)

static gboolean
is_shown (gpointer item,
          gpointer data)
{
  TodoWindow *self = data;

  if (gtk_toggle_button_get_active (self->open))
    return !BENCH_ITEM (item)->done;
  if (gtk_toggle_button_get_active (self->done))
    return BENCH_ITEM (item)->done;
  return TRUE;
}

static void
update (TodoWindow *self)
{
  guint n_items = g_list_model_get_n_items (G_LIST_MODEL (self->items));
  guint n_open = 0;
  g_autofree char *text = NULL;
  gboolean empty;

  for (guint i = 0; i < n_items; i++)
    {
      g_autoptr (Item) item = g_list_model_get_item (G_LIST_MODEL (self->items), i);

      n_open += !item->done;
    }
  text = g_strdup_printf ("%u left", n_open);
  gtk_label_set_label (self->left, text);
  gtk_filter_changed (GTK_FILTER (self->filter), GTK_FILTER_CHANGE_DIFFERENT);
  empty = g_list_model_get_n_items (G_LIST_MODEL (self->shown)) == 0;
  gtk_widget_set_visible (self->empty, empty);
  gtk_widget_set_visible (GTK_WIDGET (self->list), !empty);
  gtk_widget_set_visible (self->clear, n_open < n_items);
}

static void
item_deleted (TodoWindow *self,
              Item       *item)
{
  guint position;

  if (g_list_store_find (self->items, item, &position))
    g_list_store_remove (self->items, position);
  update (self);
}

static void
draft_changed (TodoWindow *self)
{
  g_autofree char *text = g_strstrip (g_strdup (gtk_editable_get_text (GTK_EDITABLE (self->draft))));

  gtk_widget_set_sensitive (self->add, *text != 0);
}

static void
add (TodoWindow *self)
{
  g_autofree char *text = g_strstrip (g_strdup (gtk_editable_get_text (GTK_EDITABLE (self->draft))));
  g_autoptr (Item) item = NULL;

  if (!*text)
    return;
  item = g_object_new (item_get_type (), NULL);
  item->text = g_steal_pointer (&text);
  g_signal_connect_object (item, "changed", G_CALLBACK (update), self, G_CONNECT_SWAPPED);
  g_signal_connect_object (item, "deleted", G_CALLBACK (item_deleted), self, G_CONNECT_SWAPPED);
  g_list_store_append (self->items, item);
  gtk_editable_set_text (GTK_EDITABLE (self->draft), "");
  update (self);
}

static void
clear_done (TodoWindow *self)
{
  for (guint i = g_list_model_get_n_items (G_LIST_MODEL (self->items)); i-- > 0;)
    {
      g_autoptr (Item) item = g_list_model_get_item (G_LIST_MODEL (self->items), i);

      if (item->done)
        g_list_store_remove (self->items, i);
    }
  update (self);
}

static void
todo_window_dispose (GObject *object)
{
  gtk_widget_dispose_template (GTK_WIDGET (object), todo_window_get_type ());
  G_OBJECT_CLASS (todo_window_parent_class)->dispose (object);
}

static void
todo_window_class_init (TodoWindowClass *class)
{
  GtkWidgetClass *widget_class = GTK_WIDGET_CLASS (class);

  G_OBJECT_CLASS (class)->dispose = todo_window_dispose;
  g_type_ensure (item_get_type ());
  gtk_widget_class_set_template_from_resource (widget_class, RESOURCES "window.ui");
  gtk_widget_class_bind_template_child (widget_class, TodoWindow, items);
  gtk_widget_class_bind_template_child (widget_class, TodoWindow, shown);
  gtk_widget_class_bind_template_child (widget_class, TodoWindow, filter);
  gtk_widget_class_bind_template_child (widget_class, TodoWindow, draft);
  gtk_widget_class_bind_template_child (widget_class, TodoWindow, add);
  gtk_widget_class_bind_template_child (widget_class, TodoWindow, open);
  gtk_widget_class_bind_template_child (widget_class, TodoWindow, done);
  gtk_widget_class_bind_template_child (widget_class, TodoWindow, left);
  gtk_widget_class_bind_template_child (widget_class, TodoWindow, list);
  gtk_widget_class_bind_template_child (widget_class, TodoWindow, empty);
  gtk_widget_class_bind_template_child (widget_class, TodoWindow, clear);
  gtk_widget_class_bind_template_callback (widget_class, add);
  gtk_widget_class_bind_template_callback (widget_class, draft_changed);
  gtk_widget_class_bind_template_callback (widget_class, update);
  gtk_widget_class_bind_template_callback (widget_class, clear_done);
}

static void
todo_window_init (TodoWindow *self)
{
  gtk_widget_init_template (GTK_WIDGET (self));
  gtk_custom_filter_set_filter_func (self->filter, is_shown, self, NULL);
  gtk_list_box_bind_model (self->list, G_LIST_MODEL (self->shown), create_view, NULL, NULL);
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
    window = g_object_new (todo_window_get_type (), "application", app, NULL);
  gtk_window_present (window);
}

int
main (int    argc,
      char **argv)
{
  g_autoptr (GtkApplication) app = gtk_application_new ("dev.mosaic.bench.todo", G_APPLICATION_DEFAULT_FLAGS);

  g_signal_connect_after (app, "startup", G_CALLBACK (startup), NULL);
  g_signal_connect (app, "activate", G_CALLBACK (activate), NULL);
  return g_application_run (G_APPLICATION (app), argc, argv);
}
